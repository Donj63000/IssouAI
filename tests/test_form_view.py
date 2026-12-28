"""J'exerce les contrôles du formulaire généré, sans base ni fichiers utilisateur."""
from pathlib import Path
import tkinter as tk
from tkinter import ttk
from types import ModuleType
import unittest
from unittest.mock import patch
import sys


VIEW = Path(__file__).resolve().parents[1] / "src/studio/forms/view.py"
PLAN = {
    "title": "Médiathèque du quartier", "table": "livres", "database": "bibliotheque.db",
    "csv": "catalogue.csv", "primary": "isbn", "filter_by": "rayon",
    "fields": [
        {"key": "ouvrage", "label": "Titre", "kind": "text"},
        {"key": "isbn", "label": "Code", "kind": "text"},
        {"key": "rayon", "label": "Rayon", "kind": "text"},
        {"key": "disponibles", "label": "Exemplaires", "kind": "integer"},
    ],
    "grid": "catalogue", "search": "terme", "filter": "section", "find": "consulter",
    "create": "inscrire", "update": "corriger", "export": "publier",
    "ledger": {
        "table": "prets", "field": "disponibles", "ref": "livre", "operation": "sens",
        "amount": "nombre", "grid": "journal", "input": "combien",
        "actions": [
            {"key": "rendre", "label": "Retour", "value": "Rendu", "sign": "+"},
            {"key": "emprunter", "label": "Prêt", "value": "Prêté", "sign": "-"},
        ],
    },
}


class Catalogue:
    def __init__(self):
        self.items = {}
        self.log = []
        self.exported = False

    def rows(self, query="", category=""):
        return [r for key, r in self.items.items()
                if query in key and (not category or category == r[2])]

    def create(self, values):
        if values["isbn"] in self.items:
            raise ValueError("Ouvrage déjà inscrit")
        self.update(values["isbn"], values)

    def update(self, key, values, *, original=None):
        values = {**(original or {}), **values}
        self.items[key] = tuple(values[f["key"]] for f in PLAN["fields"])

    def adjust(self, key, action, amount):
        row = self.items[key]
        count = row[-1] + (amount if action == "rendre" else -amount)
        if count < 0:
            raise ValueError("Exemplaires insuffisants")
        self.items[key] = (*row[:-1], count)
        self.log.append((key, "Rendu" if action == "rendre" else "Prêté", amount))

    def events(self, key=None):
        return [entry for entry in self.log if key is None or entry[0] == key]

    def export(self, path=None):
        self.exported = True
        return path or PLAN["csv"]


class TestFormView(unittest.TestCase):
    def launch(self, spec):
        data = ModuleType("catalogue_fictif")
        data.SPEC, data.Repository = spec, Catalogue
        source = "from catalogue_fictif import SPEC, Repository\n" + VIEW.read_text(encoding="utf-8")
        namespace = {"__name__": "__main__"}
        # Seule la boucle d'attente est remplacée. Les widgets, clics et sélections sont réels.
        with patch.dict(sys.modules, {data.__name__: data}), patch.object(tk.Misc, "mainloop") as loop:
            exec(compile(source, str(VIEW), "exec"), namespace)
            loop.assert_called_once()
        self.root = namespace["window"]
        self.addCleanup(self.root.destroy)
        self.app = namespace["application"]
        self.errors = []
        self.root.report_callback_exception = lambda _, error, tb: self.errors.append(error)
        self.root.geometry("680x440")
        self.flush()
        self.controls = {}
        pending = [self.root]
        while pending:
            widget = pending.pop()
            pending.extend(widget.winfo_children())
            if isinstance(widget, (ttk.Entry, ttk.Button, ttk.Treeview)):
                self.controls[widget.winfo_name()] = widget

    def flush(self):
        self.root.update()
        self.assertEqual(self.errors, [])

    def fill(self, **fields):
        for name, value in fields.items():
            entry = self.controls[name]
            entry.delete(0, tk.END)
            entry.insert(0, value)
            entry.event_generate("<KeyRelease>")
            self.flush()

    def click(self, name):
        self.controls[name].invoke()
        self.flush()

    def select(self, index):
        tree = self.controls["catalogue"]
        item = tree.get_children()[index]
        tree.focus(item)
        tree.selection_set(item)
        self.flush()
        self.assertEqual(tree.selection(), (item,))

    def lines(self, name):
        tree = self.controls[name]
        return [tuple(tree.item(i, "values")) for i in tree.get_children()]

    def test_deux_fiches_ouvertes_ne_perdent_ni_mouvement_ni_correction(self):
        self.launch(PLAN)
        module = {"SPEC": PLAN}
        source = VIEW.with_name("data.py")
        exec(compile(source.read_text(encoding="utf-8"), str(source), "exec"), module)
        repo = self.app.repo = module["Repository"](":memory:")
        self.addCleanup(repo.close)
        self.fill(ouvrage="Écume", isbn="A", rayon="Mer", disponibles="10")
        self.click("inscrire")
        autre = tk.Toplevel(self.root)
        autre.withdraw()
        seconde = type(self.app)(autre, repo)
        seconde._show(repo.rows()[0])
        seconde.amount.insert(0, "5")
        seconde.adjust("rendre")
        self.fill(ouvrage="Écumes")
        self.click("corriger")
        self.assertEqual(repo.rows(), [("Écumes", "A", "Mer", 15)])
        self.assertEqual(repo.events(), [("A", "Rendu", 5)])
        self.assertEqual(self.controls["disponibles"].get(), "15")

        seconde.entries["disponibles"].delete(0, tk.END)
        seconde.entries["disponibles"].insert(0, "17")
        seconde.save("update")
        self.fill(disponibles="19", rayon="Vagues")
        self.click("corriger")
        self.assertIn("conflit", self.app.status.cget("text").lower())
        self.assertEqual(repo.rows(), [("Écumes", "A", "Mer", 17)])
        self.assertEqual(repo.events(), [("A", "Rendu", 5)])
        self.assertEqual(self.controls["disponibles"].get(), "19")

    def test_journal_et_recherche(self):
        self.launch(PLAN)
        self.assertEqual(self.root.title(), PLAN["title"])
        for name in ("ouvrage", "isbn", "rayon", "disponibles", "terme", "section", "consulter",
                     "inscrire", "corriger", "publier", "catalogue", "journal", "combien",
                     "rendre", "emprunter"):
            widget = self.controls[name]
            self.assertTrue(widget.winfo_viewable(), name)
            bottom = widget.winfo_rooty() - self.root.winfo_rooty() + widget.winfo_height()
            self.assertLessEqual(bottom, self.app.status.winfo_y(), name)
        self.fill(ouvrage="Écume", isbn="A", rayon="Mer", disponibles="3")
        self.click("inscrire")
        self.fill(ouvrage="Arbres", isbn="B", rayon="Forêt", disponibles="5")
        self.click("inscrire")
        self.select(0)
        self.assertEqual(self.controls["ouvrage"].get(), "Écume")
        self.fill(ouvrage="Écumes")
        self.select(0)
        self.click("corriger")
        self.fill(terme="A")
        self.click("consulter")
        self.assertEqual(self.lines("catalogue"), [("Écumes", "A", "Mer", "3")])
        self.fill(terme="", section="Forêt")
        self.click("consulter")
        self.assertEqual(self.lines("catalogue"), [("Arbres", "B", "Forêt", "5")])
        self.assertEqual(self.controls["isbn"].get(), "")
        self.fill(section="")
        self.click("consulter")
        self.select(0)
        self.fill(combien="2")
        self.click("emprunter")
        self.assertEqual(self.controls["disponibles"].get(), "1")
        self.fill(combien="1")
        self.click("rendre")
        self.assertEqual(self.lines("catalogue")[0][-1], "2")
        self.select(1)
        self.assertEqual(self.lines("journal"), [])
        self.select(0)
        events = [("A", "Prêté", "2"), ("A", "Rendu", "1")]
        self.assertEqual(self.lines("journal"), events)
        self.fill(ouvrage="Doublon")
        self.click("inscrire")
        self.assertIn("déjà", self.app.status.cget("text"))
        for bad in ("texte", "0", "9", "-1"):
            self.fill(combien=bad)
            self.click("emprunter")
            self.assertEqual(self.lines("journal"), events)
            self.assertEqual(self.app.repo.items["A"], ("Écumes", "A", "Mer", 2))
        self.click("publier")
        self.assertTrue(self.app.repo.exported)
        self.assertIn("catalogue.csv", self.app.status.cget("text"))

    def test_sans_journal(self):
        self.launch({k: v for k, v in PLAN.items() if k != "ledger"})
        self.assertNotIn("journal", self.controls)
        self.assertNotIn("combien", self.controls)
        self.click("corriger")
        self.assertIn("Sélectionnez", self.app.status.cget("text"))
        self.fill(ouvrage="Comètes", isbn="C", rayon="Astronomie", disponibles="1,2")
        self.click("inscrire")
        self.assertEqual(self.lines("catalogue"), [])
        self.fill(disponibles="4")
        self.click("inscrire")
        self.app.new()
        self.flush()
        self.assertEqual(self.controls["ouvrage"].get(), "")
        self.assertEqual(self.lines("catalogue"), [("Comètes", "C", "Astronomie", "4")])

    def test_negatifs_refuses_avant_enregistrement_et_zero_accepte(self):
        self.launch(PLAN)
        self.fill(ouvrage="Écume", isbn="A", rayon="Mer", disponibles="-2")
        self.click("inscrire")
        self.assertIn("positif ou nul", self.app.status.cget("text"))
        self.assertEqual(self.app.repo.items, {})
        self.assertEqual(self.lines("catalogue"), [])
        self.fill(disponibles="0")
        self.click("inscrire")
        self.select(0)
        self.fill(ouvrage="Autre", rayon="Forêt", disponibles="-3")
        self.click("corriger")
        self.assertIn("positif ou nul", self.app.status.cget("text"))
        self.assertEqual(self.app.repo.items, {"A": ("Écume", "A", "Mer", 0)})
        self.assertEqual(self.lines("catalogue"), [("Écume", "A", "Mer", "0")])
        self.assertEqual(self.app.repo.log, [])

    def test_longue_fiche_defilable(self):
        extra = [{"key": f"ch{i}", "label": f"Champ {i}", "kind": "text"} for i in range(6)]
        self.launch({**PLAN, "fields": PLAN["fields"] + extra})
        button = self.controls["emprunter"]
        canvas = button.master.master.master
        self.assertIsInstance(canvas, tk.Canvas)
        self.assertLess(canvas.yview()[1], 1)
        canvas.yview_moveto(1)
        self.flush()
        bottom = button.winfo_rooty() - self.root.winfo_rooty() + button.winfo_height()
        self.assertLessEqual(bottom, self.app.status.winfo_y())
        self.assertTrue(button.winfo_viewable())


if __name__ == "__main__":
    unittest.main()
