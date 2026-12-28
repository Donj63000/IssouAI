"""Je vérifie la configuration du moteur sans utiliser le profil du développeur."""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

OUTILS = Path(__file__).resolve().parents[1] / "tools"
sys.path.insert(0, str(OUTILS))
import verifier_livraison as controle


class Fabrication(unittest.TestCase):
    def setUp(self):
        temporaire = tempfile.TemporaryDirectory()
        self.addCleanup(temporaire.cleanup)
        self.racine = Path(temporaire.name) / "projet"
        self.profil = self.racine / "resources/developpement.txt"
        self.profil.parent.mkdir(parents=True)

    def test_verification_des_chemins_locaux(self):
        # Seuls les en-têtes lus par le vérificateur sont nécessaires.
        pe = bytearray(256)
        pe[:2] = b"MZ"
        struct.pack_into("<I", pe, 60, 64)
        pe[64:70] = b"PE\0\0\x64\x86"
        struct.pack_into("<H", pe, 64 + 24 + 68, 2)
        with patch.object(controle, "ROOT", self.racine):
            controle.executables(pe)
            self.profil.write_text("Atelier fictif/runtime\n", encoding="utf-8-sig")
            controle.executables(pe + b"moteur/llama-server.exe")
            for chemin in ("Atelier fictif/runtime", r"Atelier fictif\runtime", str(Path.home())):
                for codage in ("utf-8", "utf-16-le"):
                    with self.assertRaisesRegex(ValueError, "référence locale"):
                        controle.executables(pe + chemin.encode(codage))

    @unittest.skipUnless(os.name == "nt", "Fabrication Windows")
    def test_choix_du_moteur_avant_compilation(self):
        outils = self.racine / "tools"
        outils.mkdir()
        script = shutil.copy(OUTILS / "fabriquer.ps1", outils)
        moteur = self.racine.parent / "Atelier fictif"
        (moteur / "moteur").mkdir(parents=True)

        def essayer(attendu, *options, variable=""):
            # L'archive absente arrête le vrai script hors ligne juste après le choix du moteur.
            resultat = subprocess.run(
                ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File", script,
                 "-HorsLigne", "-Redist", "VC143", *options],
                env={**os.environ, "ISSOU_MODELS": variable}, capture_output=True, timeout=30,
            )
            self.assertNotEqual(resultat.returncode, 0)
            self.assertIn(attendu, resultat.stderr)

        essayer(b"Indiquez avec -Moteur")
        self.profil.write_text("Atelier fictif\n", encoding="utf-8")
        essayer(b"Archive Python")
        self.profil.write_text("../hors-profil", encoding="utf-8")
        essayer(b"Chemin relatif attendu")
        essayer(b"Archive Python", variable=str(moteur))
        essayer(b"Archive Python", "-Moteur", moteur, variable="inexistant")


if __name__ == "__main__":
    unittest.main()
