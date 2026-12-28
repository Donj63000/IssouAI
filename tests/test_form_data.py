"""Vérification de la couche SQLite générée pour une école de musique."""
import csv
import sqlite3
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch


SOURCE = Path(__file__).resolve().parents[1] / "src/studio/forms/data.py"
SPEC = {
    "database": "école.db",
    "csv": "élèves.csv",
    "table": "select",
    "primary": "matricule",
    "fields": [
        {"key": "classe", "label": "Classe", "kind": "text"},
        {"key": "matricule", "label": "Matricule", "kind": "text"},
        {"key": "eleve", "label": "Élève", "kind": "text"},
        {"key": "minutes", "label": "Minutes de pratique", "kind": "integer"},
    ],
    "filter_by": "classe",
    "ledger": {
        "table": "cours", "field": "minutes", "ref": "participant",
        "operation": "exercice", "amount": "duree",
        "actions": [
            {"key": "seance", "value": "Répétition", "sign": "+"},
            {"key": "rectifier", "value": "Correction", "sign": "-"},
        ],
    },
}


def generated(spec):
    # Même concaténation que dans un projet généré, sans import de l'application.
    module = {}
    source = f"SPEC = {spec!r}\n" + SOURCE.read_text(encoding="utf-8")
    exec(compile(source, str(SOURCE), "exec"), module)
    return module["Repository"]


class TestRepository(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.path = self.folder / "données.db"
        self.factory = generated(SPEC)
        self.repo = self.factory(self.path)
        self.addCleanup(self.repo.close)
        self.first = dict(matricule="E_51", eleve='Éloïse, "Lili"; O\'Neil', classe="Solfège", minutes="0037")
        self.second = dict(matricule="E%77", eleve="Zoé", classe="Piano", minutes=0)

    def test_creation_recherche_litterale_modification_et_reouverture(self):
        self.repo.create(self.first)
        self.repo.create(self.second)
        row = ("Solfège", "E_51", self.first["eleve"], 37)
        self.assertEqual(self.repo.rows("ÉLOÏ", "SOLFÈGE"), [row])
        self.assertEqual(self.repo.rows("O'Neil"), [row])
        self.assertEqual(self.repo.rows("_"), [row])
        self.assertEqual(self.repo.rows("%"), [("Piano", "E%77", "Zoé", 0)])
        self.assertEqual(self.repo.rows("' OR 1=1 --"), [])
        self.assertEqual(self.repo.rows("Éloïse", "Piano"), [])
        self.repo.update("E_51", {"eleve": "Lou", "minutes": 23, "classe": "Chant"}, original=self.first)
        with closing(self.factory(self.path)) as other:
            self.assertEqual(other.rows("E_51"), [("Chant", "E_51", "Lou", 23)])
        self.assertEqual(self.first["minutes"], "0037")

    def test_identifiant_immuable_et_erreurs_sans_ecrasement(self):
        self.repo.create(self.first)
        before = self.repo.rows()
        for invalid in (
            lambda: self.repo.create(self.first),
            lambda: self.repo.create({**self.second, "eleve": "   "}),
            lambda: self.repo.create({**self.second, "matricule": None}),
            lambda: self.repo.create({**self.second, "inconnu": 42}),
            lambda: self.repo.update("E_51", self.second, original=self.first),
            lambda: self.repo.update("E_51", {"classe": "Autre"}),
            lambda: self.repo.update("E%77", {**self.second, "eleve": "Lou"}, original=self.second),
            lambda: self.repo.adjust("E%77", "seance", 4),
            lambda: self.repo.adjust("E_51", "inconnu", 4),
        ):
            with self.assertRaises(ValueError):
                invalid()
            self.assertEqual(self.repo.rows(), before)
            self.assertEqual(self.repo.events(), [])

    def test_ancienne_fiche_apres_ajustement_et_echec_de_sauvegarde(self):
        opened = {**self.first, "minutes": 10}
        self.repo.create(opened)
        with closing(self.factory(self.path)) as other:
            other.adjust("E_51", "seance", 5)
        self.repo.update("E_51", {**opened, "eleve": "Lou"}, original=opened)
        self.assertEqual(self.repo.rows(), [("Solfège", "E_51", "Lou", 15)])
        with self.assertRaisesRegex(ValueError, "Conflit"):
            self.repo.update("E_51", {"eleve": "Léa", "classe": "Danse"}, original=opened)
        with closing(sqlite3.connect(self.path)) as db:
            db.execute('CREATE TRIGGER refus BEFORE UPDATE ON "select" '
                       "BEGIN SELECT RAISE(ABORT, 'écriture refusée'); END")
        with self.assertRaisesRegex(ValueError, "contrainte"):
            self.repo.update("E_51", {"classe": "Danse"}, original=opened)
        self.assertEqual(self.repo.rows(), [("Solfège", "E_51", "Lou", 15)])
        self.assertEqual(self.repo.events(), [("E_51", "Répétition", 5)])

    def test_entiers_stricts_et_debordement(self):
        self.repo.create(self.first)
        for value in (True, False, None, "-2", "1.5", 1.0, "4e2", "1_2", "+2", "²", "", 2**63, "9" * 8000):
            with self.subTest(value=str(value)[:20]):
                with self.assertRaises(ValueError):
                    self.repo.create({**self.second, "minutes": value})
                with self.assertRaises(ValueError):
                    self.repo.adjust("E_51", "seance", value)
        for key, amount in (("seance", 0), ("rectifier", 38), ("seance", 2**63 - 1)):
            with self.assertRaises(ValueError):
                self.repo.adjust("E_51", key, amount)
        self.assertEqual(self.repo.rows()[0][-1], 37)
        self.assertEqual(self.repo.events(), [])

    def test_journal_persistant_et_filtre(self):
        self.repo.create(self.first)
        self.repo.create(self.second)
        self.repo.adjust("E_51", "seance", "6")
        self.repo.adjust("E%77", "seance", 20)
        self.repo.adjust("E_51", "rectifier", 43)
        self.repo.close()
        with self.assertRaises(ValueError):
            self.repo.rows()
        with closing(self.factory(str(self.path))) as reopened:
            self.assertEqual(reopened.rows("E_51")[0][-1], 0)
            self.assertEqual(reopened.rows("E%77")[0][-1], 20)
            self.assertEqual(reopened.events("E_51"), [
                ("E_51", "Répétition", 6), ("E_51", "Correction", 43)
            ])
            self.assertEqual(len(reopened.events()), 3)

    def test_erreur_du_journal_annule_la_modification(self):
        self.repo.create(self.first)
        with closing(sqlite3.connect(self.path)) as independent:
            independent.execute(
                "CREATE TRIGGER refus BEFORE INSERT ON cours "
                "BEGIN SELECT RAISE(ABORT, 'journal indisponible'); END"
            )
        with self.assertRaises(ValueError):
            self.repo.adjust("E_51", "seance", 18)
        with closing(sqlite3.connect(self.path)) as independent:
            self.assertEqual(independent.execute('SELECT minutes FROM "select"').fetchall(), [(37,)])
            self.assertEqual(independent.execute("SELECT * FROM cours").fetchall(), [])

    def test_ecritures_concurrentes_sans_perdre_de_modification(self):
        self.repo.create(self.second)
        with ThreadPoolExecutor(max_workers=3) as pool:
            tasks = [pool.submit(self.repo.adjust, "E%77", "seance", 1) for _ in range(9)]
            for task in tasks:
                task.result()
        self.assertEqual(self.repo.rows()[0][-1], 9)
        self.assertEqual(len(self.repo.events()), 9)

    def test_csv_utf8_et_publication_interrompue(self):
        self.repo.create(self.first)
        target = self.repo.export()
        self.assertEqual(target, self.folder / SPEC["csv"])
        with target.open(encoding="utf-8", newline="") as stream:
            self.assertEqual(list(csv.reader(stream)), [
                ["classe", "matricule", "eleve", "minutes"],
                ["Solfège", "E_51", self.first["eleve"], "37"]
            ])
        before = target.read_bytes()
        self.repo.create(self.second)
        with self.assertRaises(ValueError):
            self.repo.export(self.path)
        with patch("os.replace", side_effect=PermissionError("verrou")), self.assertRaises(PermissionError):
            self.repo.export(target)
        self.assertEqual(target.read_bytes(), before)
        self.assertEqual(set(self.folder.iterdir()), {target, self.path})

    def test_autre_schema_sans_journal_et_cle_numerique(self):
        spec = deepcopy(SPEC)
        del spec["ledger"]
        spec["fields"][1]["kind"] = "integer"
        with closing(generated(spec)(":memory:")) as repo:
            repo.create({**self.first, "matricule": "79"})
            repo.update(79, {**self.second, "matricule": 79}, original={**self.first, "matricule": 79})
            self.assertEqual(repo.rows(), [("Piano", 79, "Zoé", 0)])
            self.assertEqual(repo.events(), [])
            with self.assertRaises(ValueError):
                repo.adjust(79, "seance", 20)


if __name__ == "__main__":
    unittest.main()
