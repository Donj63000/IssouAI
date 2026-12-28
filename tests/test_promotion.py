"""Essais de publication sur des dossiers jetables et des exécutables fictifs."""
from hashlib import sha256
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import promouvoir as p
import paquet


def fabriquer(dossier, version, noms=p.FICHIERS):
    dossier.mkdir(parents=True, exist_ok=True)
    sommes = []
    for nom in noms:
        donnees = json.dumps({"nom": nom, "version": version, "edition": p.EDITION}).encode()
        (dossier / nom).write_bytes(donnees)
        sommes.append(f"{sha256(donnees).hexdigest()}  {nom}\r\n")
    manifeste = ("\ufeff" + "".join(sommes)).encode()
    (dossier / p.SOMMES).write_bytes(manifeste)
    return sha256(manifeste).hexdigest()


class Promotion(unittest.TestCase):
    def setUp(self):
        temporaire = tempfile.TemporaryDirectory()
        self.addCleanup(temporaire.cleanup)
        self.racine = Path(temporaire.name).resolve()
        self.dist = self.racine / "dist"
        self.candidat = self.racine / "target/candidat"
        self.base = self.racine / "target/promotion"
        self.rapport = self.racine / "target/qualification.json"
        self.avant = fabriquer(self.dist, "0.3.0", p.ANCIENS)
        self.apres = fabriquer(self.candidat, p.VERSION)
        self.resultat = {"profil": "candidat", "version": p.VERSION, "sha256": self.apres, "modele": "9B",
                         "cible": {"version": p.VERSION, "edition": p.EDITION,
                                   "application_sha256": p.empreinte(self.candidat / p.FICHIERS[0]),
                                   "installateur_sha256": p.empreinte(self.candidat / p.FICHIERS[1]),
                                   "backend": "Vulkan", "carte": "AMD Radeon RX 7900 XT",
                                   "contexte": 8192, "contexte_demande": 8192, "contexte_confirme": True,
                                   "poids_empruntes": False, "ouverture": True, "modele": "Qwen 3.8 27B",
                                   "essais": [{"essai": nom, "valide": True}
                                              for nom in ("premier", "structure", "raisonnement")]},
                         "controles": dict.fromkeys(p.CONTROLES, True)}
        self.ecrire()
        # Seul l’examen des vrais PE est remplacé. Les cinq fichiers et leurs
        # empreintes, les copies, le journal et les renommages restent réels.
        simulation = patch.object(p, "verifier_paquet")
        self.verification = simulation.start()
        self.addCleanup(simulation.stop)

    def ecrire(self):
        self.rapport.write_text(json.dumps(self.resultat), encoding="utf-8-sig")

    def promouvoir(self):
        p.executer(self.racine, self.rapport)

    def intact(self):
        self.assertEqual(p.verifier_fichiers(self.dist), self.avant)
        self.assertFalse((self.base / "en-cours.json").exists())

    def test_fabrication_limitee_au_candidat(self):
        cible = self.candidat.parent
        demo = self.racine / "demo"
        ressources = self.racine / "resources"
        ressources.mkdir()
        (demo / "licences").mkdir(parents=True)
        (cible / "release").mkdir()
        (cible / "release/IssouAI.exe").write_bytes(b"MZapplication")
        for nom in ("llama-b13605.sha256", "vc143.sha256", "Composants.txt"):
            (ressources / nom).write_bytes(b"")
        for nom in ("llama.cpp-MIT.txt", "LICENSE-LLVM-OpenMP", "Qwen3.5-9B-APACHE-2.0.txt"):
            (demo / "licences" / nom).write_bytes(b"licence")
        python = cible / paquet.PYTHON
        with zipfile.ZipFile(python, "w") as archive:
            archive.writestr("LICENSE.txt", b"licence")
        with patch.multiple(paquet, PROJET=self.racine, CIBLE=cible, RESSOURCES=ressources,
                            PYTHON_SHA=p.empreinte(python)), patch.object(
                                paquet, "composants_rust", return_value=(b"liste", {})):
            args = [str(demo), str(self.racine / "crt")]
            for supplement in ([], ["--autre"], ["--candidat", "--autre"]):
                with self.assertRaisesRegex(SystemExit, "--candidat"):
                    paquet.main(args + supplement)
                self.intact()
                self.assertEqual(p.verifier_fichiers(self.candidat), self.apres)
                self.assertFalse((cible / "issou-package.zip").exists())
            # Même si deux versions partagent l'inventaire sur disque, la
            # nouvelle fabrication doit remplacer uniquement celui du candidat.
            inventaire = self.candidat / "Inventaire.json"
            inventaire.unlink()
            try:
                inventaire.hardlink_to(self.dist / "Inventaire.json")
            except PermissionError:
                # Certains bacs à sable refusent la création de liens NTFS.
                inventaire.write_bytes((self.dist / "Inventaire.json").read_bytes())
            original = inventaire.stat()
            paquet.main(args + ["--candidat"])
            self.assertNotEqual(original.st_ino, inventaire.stat().st_ino)
            self.intact()
            with zipfile.ZipFile(cible / "issou-package.zip") as archive:
                self.assertEqual(json.loads(inventaire.read_bytes()), json.loads(archive.read("index.json")))
            avant = p.empreinte(cible / "issou-package.zip"), p.empreinte(inventaire)
            python.write_bytes(b"archive corrompue")
            with self.assertRaisesRegex(ValueError, "Empreinte invalide"):
                paquet.main(args + ["--candidat"])
            self.assertEqual(avant, (p.empreinte(cible / "issou-package.zip"), p.empreinte(inventaire)))
            self.intact()

    def test_paire_complete_relance_et_restauration(self):
        self.promouvoir()
        self.assertTrue((self.dist / p.FICHIERS[0]).is_file())
        self.assertTrue((self.dist / p.FICHIERS[1]).is_file())
        self.assertEqual(p.verifier_fichiers(self.dist), self.apres)
        self.assertEqual(p.verifier_fichiers(self.candidat), self.apres)
        self.assertEqual([appel.args[1] for appel in self.verification.call_args_list], [True, False])
        etape = (self.base / "derniere.json").read_bytes()
        self.promouvoir()
        self.assertEqual((self.base / "derniere.json").read_bytes(), etape)
        p.executer(self.racine, restaurer=True)
        self.intact()
        self.assertTrue((self.dist / "IssouAI.exe").is_file())

    def test_refus_rapport_cible_incomplet_ou_incompatible(self):
        cible = self.resultat["cible"]
        for cle, valeur in (("carte", "RX 7900 XTX"), ("backend", "CPU"), ("ouverture", False),
                            ("contexte", None), ("contexte_confirme", False), ("contexte_demande", 4096),
                            ("application_sha256", "0" * 64), ("installateur_sha256", "0" * 64),
                            ("edition", "ancienne"), ("poids_empruntes", True),
                            ("essais", cible["essais"][:1]), ("essais", cible["essais"][:1] * 3)):
            with self.subTest(cle=cle), patch.dict(cible, {cle: valeur}):
                self.ecrire()
                with self.assertRaises(ValueError):
                    self.promouvoir()
                self.intact()
        self.verification.assert_not_called()

    def test_rapport_absent_mauvaise_version_profil_empreinte_ou_modele(self):
        self.rapport.unlink()
        with self.assertRaises(FileNotFoundError):
            self.promouvoir()
        for champ in ("version", "profil", "sha256", "modele"):
            with self.subTest(champ=champ), patch.dict(self.resultat, {champ: "autre"}):
                self.ecrire()
                with self.assertRaises(ValueError):
                    self.promouvoir()
                self.intact()
        self.verification.assert_not_called()

    def test_tous_les_controles_doivent_etre_confirmes(self):
        for controle in p.CONTROLES:
            for valeur in (False, None, "true", 1):
                with self.subTest(controle=controle, valeur=valeur):
                    with patch.dict(self.resultat["controles"], {controle: valeur}):
                        self.ecrire()
                        with self.assertRaises(ValueError):
                            self.promouvoir()
                        self.intact()

    def test_fichier_altere_fichier_manquant_et_archive_invalide(self):
        cible = self.candidat / p.FICHIERS[1]
        cible.write_bytes(b"ALTERATION")
        with self.assertRaises(ValueError):
            self.promouvoir()
        cible.unlink()
        with self.assertRaises(ValueError):
            self.promouvoir()
        fabriquer(self.candidat, p.VERSION)
        self.verification.side_effect = ValueError("archive invalide")
        with self.assertRaisesRegex(ValueError, "archive"):
            self.promouvoir()
        self.intact()

    def test_fichier_etranger_preserve(self):
        autre = self.dist / "personnel.txt"
        autre.write_text("à conserver", encoding="utf8")
        with self.assertRaises(ValueError):
            self.promouvoir()
        self.assertEqual(autre.read_text(encoding="utf8"), "à conserver")

    def test_copie_interrompue_et_relance(self):
        with patch.object(p.shutil, "copyfileobj", side_effect=OSError("disque plein")):
            with self.assertRaisesRegex(OSError, "disque plein"):
                self.promouvoir()
        self.intact()
        self.promouvoir()
        self.assertEqual(p.verifier_fichiers(self.dist), self.apres)

    def test_destination_verrouillee_pendant_les_renommages(self):
        normal = p.deplacer
        for verrouille in ("dist", "copie"):
            def renommer(source, cible):
                if source.name == verrouille:
                    raise PermissionError("verrouillé")
                normal(source, cible)
            with self.subTest(verrouille=verrouille), patch.object(p, "deplacer", renommer):
                with self.assertRaises(PermissionError):
                    self.promouvoir()
                self.intact()

    def test_controle_final_en_echec_retour_automatique(self):
        def verifier(racine, candidat):
            if not candidat:
                (racine / "dist" / p.FICHIERS[0]).write_bytes(b"tronque")
        self.verification.side_effect = verifier
        with self.assertRaises(ValueError):
            self.promouvoir()
        self.intact()

    def test_interruption_brutale_avant_la_fin_puis_reprise(self):
        self.verification.side_effect = [None, KeyboardInterrupt()]
        with self.assertRaises(KeyboardInterrupt):
            self.promouvoir()
        self.assertTrue((self.base / "en-cours.json").is_file())
        self.verification.side_effect = None
        self.promouvoir()
        self.assertEqual(p.verifier_fichiers(self.dist), self.apres)
        p.executer(self.racine, restaurer=True)
        self.intact()

    def test_recuperation_apres_coupure_entre_les_deux_renommages(self):
        normal = p.deplacer

        def interrompre(source, cible):
            if source.name == "copie":
                raise KeyboardInterrupt
            normal(source, cible)

        with patch.object(p, "deplacer", interrompre):
            with self.assertRaises(KeyboardInterrupt):
                self.promouvoir()
        self.assertFalse(self.dist.exists())
        p.executer(self.racine, recuperation=True)
        self.intact()

    def test_sauvegarde_alteree_bloque_la_restauration(self):
        self.promouvoir()
        dossier, _ = p.lire_journal(self.base / "derniere.json")
        (dossier / "avant/IssouAI.exe").write_bytes(b"nouveau")
        with self.assertRaises(ValueError):
            p.executer(self.racine, restaurer=True)
        self.assertEqual(p.verifier_fichiers(self.dist), self.apres)

    def test_premiere_livraison_sans_version_precedente(self):
        self.dist.rename(self.racine / "inutilise")
        self.promouvoir()
        self.assertEqual(p.verifier_fichiers(self.dist), self.apres)
        with self.assertRaises(ValueError):
            p.executer(self.racine, restaurer=True)


if __name__ == "__main__":
    unittest.main()
