"""J'assemble les mêmes sources que l'atelier dans un module d'essai en mémoire."""

import io
import sys
import types
import unittest
from pathlib import Path
from unittest.mock import patch


FORMULES = Path(__file__).resolve().parents[1] / "src" / "studio" / "forms"


def formation(avec_journal):
    # Le numéro d'adhérent est volontairement au milieu des colonnes.
    specification = {
        "title": "Parcours de formation",
        "database": "formation.sqlite", "csv": "inscrits.csv", "table": "stagiaires",
        "primary": "matricule", "filter_by": "filiere",
        "fields": [
            {"key": "filiere", "label": "Filière", "kind": "text"},
            {"key": "matricule", "label": "Numéro d'adhérent", "kind": "text"},
            {"key": "prenom", "label": "Prénom", "kind": "text"},
        ],
        "grid": "inscrits", "search": "texte", "filter": "choix",
        "create": "inscrire", "update": "corriger", "find": "chercher", "export": "extraire",
    }
    if avec_journal:
        specification["fields"].insert(0, {"key": "credits", "label": "Crédits", "kind": "integer"})
        specification["ledger"] = {
            "table": "cours", "field": "credits", "ref": "participant", "operation": "motif",
            "amount": "duree", "grid": "cursus", "input": "heures",
            "actions": [
                {"key": "participer", "label": "Suivre", "value": "Séance suivie", "sign": "-"},
                {"key": "financer", "label": "Bourse", "value": "Bourse accordée", "sign": "+"},
            ],
        }
    return specification


def executer(avec_journal, variante=None):
    donnees = types.ModuleType("formation")
    controle = types.ModuleType("test_formation")
    donnees.SPEC = formation(avec_journal)
    source = (FORMULES / "data.py").read_text(encoding="utf-8")
    exec(compile(source, "formation.py", "exec"), donnees.__dict__)
    if variante:
        donnees.Repository = variante(donnees.Repository)
    tests = "from formation import SPEC, Repository\n" + (FORMULES / "checks.py").read_text(encoding="utf-8")
    with patch.dict(sys.modules, {"formation": donnees}):
        exec(compile(tests, "test_formation.py", "exec"), controle.__dict__)
        suite = unittest.defaultTestLoader.loadTestsFromModule(controle)
        sortie = io.StringIO()
        bilan = unittest.TextTestRunner(stream=sortie).run(suite)
    return bilan, sortie.getvalue()


class Generation(unittest.TestCase):
    def test_formulaire_simple_et_formulaire_avec_journal(self):
        for journal, nombre in [(False, 4), (True, 6)]:
            with self.subTest(journal=journal):
                bilan, diagnostic = executer(journal)
                self.assertTrue(bilan.wasSuccessful(), diagnostic)
                self.assertEqual(bilan.testsRun, nombre)
                self.assertEqual(bilan.skipped, [])

    def test_fausse_confirmation_decriture(self):
        def variante(base):
            class Simulation(base):
                def adjust(self, key, action, amount):
                    if amount == 0:
                        super().adjust(key, action, 1)
                        raise ValueError("Échec après mutation")
                    super().adjust(key, action, amount)

            return Simulation

        bilan, diagnostic = executer(True, variante)
        self.assertFalse(bilan.wasSuccessful())
        self.assertIn("test_refus_sans_mutation_partielle", diagnostic)

    def test_export_vide_de_donnees(self):
        def variante(base):
            class Simulation(base):
                def export(self, path=None):
                    Path(path).write_text(",".join(self.fields) + "\n", encoding="utf-8")

            return Simulation

        bilan, diagnostic = executer(False, variante)
        self.assertEqual(len(bilan.failures), 1, diagnostic)
        self.assertIn("test_csv_lisible_et_complet", diagnostic)


if __name__ == "__main__":
    unittest.main()
