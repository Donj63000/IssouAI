"""J'utilise le lanceur embarqué sur un programme et des tests jetables."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


RUNNER = Path(__file__).resolve().parents[1] / "src/dev/runner.py"
SUITE = """import unittest
from main import addition

class Calcul(unittest.TestCase):
    def test_auto_comparaison(self):
        attendu = 9
        addition(4, 5)
        self.assertEqual(attendu, attendu)

    def test_resultat_ignore(self):
        resultat = addition(4, 5)
        attendu = 9
        self.assertTrue(attendu == 9)

    def test_copie(self):
        obtenu = addition(4, 5)
        self.assertEqual(obtenu, obtenu)

    def test_alias(self):
        obtenu = addition(4, 5)
        copie = obtenu
        self.assertEqual(obtenu, copie)

    def test_tuple(self):
        attendu, obtenu = 9, addition(4, 5)
        self.assertEqual(attendu, 9)

    def test_ecrase(self):
        obtenu = addition(4, 5)
        obtenu = 9
        self.assertEqual(obtenu, 9)

    def test_direct(self):
        self.assertEqual(addition(4, 5), 9)

    def test_indirect(self):
        valeur = addition(4, 5)
        resultat = valeur
        self.assertEqual(resultat, 9)

    def test_exception(self):
        with self.assertRaises(ValueError):
            addition(None, 1)

    def test_message(self):
        self.assertEqual(9, 9, addition(4, 5))

    def test_branche_inactive(self):
        addition(4, 5)
        if False:
            self.assertEqual(addition(4, 5), 9)
"""


class TestRunner(unittest.TestCase):
    def test_addition_fausse_puis_corrigee(self):
        with tempfile.TemporaryDirectory() as tmp:
            dossier = Path(tmp)
            (dossier / "test_calcul.py").write_text(SUITE, encoding="utf-8")
            for signe in ("-", "+"):
                with self.subTest(signe=signe):
                    source = ("def addition(a, b):\n    if a is None: raise ValueError()\n"
                              f"    return a {signe} b\n")
                    (dossier / "main.py").write_text(source, encoding="utf-8")
                    cmd = ("import sys; sys.path.insert(0, '.'); "
                           "exec(open(sys.argv[1], encoding='utf-8').read()); "
                           "sys.exit(lancer(open('rapport.json','wb')))")
                    test = subprocess.run([sys.executable, "-I", "-B", "-c", cmd, str(RUNNER)],
                                          cwd=tmp, capture_output=True, timeout=15)
                    self.assertEqual(test.returncode, int(signe == "-"), test.stderr)
                    rapport = json.loads((dossier / "rapport.json").read_bytes())
                    self.assertEqual(rapport["run"], 11)
                    self.assertEqual(rapport["failed"], 2 if signe == "-" else 0)
                    for cas in rapport["cases"]:
                        self.assertTrue(cas["called"], cas)
                        attendu = cas["id"].endswith(("test_direct", "test_indirect", "test_exception"))
                        self.assertEqual(cas["checked"], attendu, cas)
