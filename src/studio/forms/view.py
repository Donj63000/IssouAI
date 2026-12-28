
import sqlite3
import tkinter as tk
from tkinter import ttk


class FormView:
    """Relie les contrôles décrits dans SPEC au dépôt de l'application."""

    def __init__(self, root, repository):
        self.repo = repository
        self.fields = SPEC["fields"]
        self.labels = {field["key"]: field["label"] for field in self.fields}
        self.primary = list(self.labels).index(SPEC["primary"])
        self.ledger = SPEC.get("ledger")
        self.selected = None
        self.original = None
        self.records = {}
        self.criteria = ("", "")
        self.entries = {}

        root.title(SPEC["title"])
        root.geometry(f"{min(980, root.winfo_screenwidth() - 32)}x"
                      f"{min(620, root.winfo_screenheight() - 100)}")
        root.minsize(680, 440)
        root.configure(background="#edf1f6")
        self._style(root)
        root.columnconfigure(1, weight=1)
        root.rowconfigure(1, weight=1)

        header = ttk.Frame(root, padding=(16, 10), style="Header.TFrame")
        header.grid(row=0, column=0, columnspan=2, sticky="ew")
        header.columnconfigure(0, weight=1)
        ttk.Label(header, text=SPEC["title"], style="Title.TLabel", width=1).grid(
            row=0, column=0, sticky="ew")
        ttk.Button(header, name=SPEC["export"], text="Exporter en CSV",
                   command=self.export).grid(row=0, column=1, padx=(8, 0))

        self._editor_panel(root)
        results = ttk.Frame(root, padding=12)
        results.grid(row=1, column=1, sticky="nsew", padx=(6, 12), pady=(12, 0))
        self._results(results)
        self.status = ttk.Label(root, width=1, style="Status.TLabel", padding=(14, 8))
        self.status.grid(row=2, column=0, columnspan=2, sticky="ew")
        self._run(self._refresh)

    @staticmethod
    def _style(root):
        style = ttk.Style(root)
        if "clam" in style.theme_names():
            style.theme_use("clam")
        ink, accent = "#172942", "#086960"
        style.configure(".", background="#ffffff", foreground=ink, font=("Segoe UI", 10))
        style.configure("Header.TFrame", background=ink)
        style.configure("Title.TLabel", background=ink, foreground="white",
                        font=("Segoe UI", 14, "bold"))
        style.configure("Section.TLabel", foreground=accent, font=("Segoe UI", 11, "bold"))
        style.configure("Status.TLabel", background="#edf1f6")
        style.configure("TEntry", padding=4, bordercolor="#c5d1df", fieldbackground="white")
        style.configure("TButton", padding=(8, 5), background="#e4ebf3", borderwidth=0)
        style.map("TButton", background=[("pressed", "#bfcedf"), ("active", "#d4dfeb")])
        style.configure("Primary.TButton", foreground="white", background=accent)
        style.map("Primary.TButton", background=[("pressed", "#05473f"), ("active", "#098278")])
        style.configure("Treeview", rowheight=27, borderwidth=0, fieldbackground="white")
        style.configure("Treeview.Heading", background="#e4ebf3", padding=4)
        style.map("Treeview", background=[("selected", "#c5e8e4")],
                  foreground=[("selected", ink)])

    @staticmethod
    def _entry(parent, key, label, row, column=0, width=16):
        frame = ttk.Frame(parent)
        frame.grid(row=row, column=column, sticky="ew", padx=(0, 6), pady=(0, 6))
        frame.columnconfigure(0, weight=1)
        ttk.Label(frame, text=label, width=1).grid(row=0, column=0, sticky="ew")
        entry = ttk.Entry(frame, name=key, width=width)
        entry.grid(row=1, column=0, sticky="ew")
        return entry

    def _editor_panel(self, root):
        # Les fiches longues doivent rester accessibles même sur un petit écran.
        panel = ttk.Frame(root)
        panel.grid(row=1, column=0, sticky="nsew", padx=(12, 6), pady=(12, 0))
        canvas = tk.Canvas(panel, background="white", highlightthickness=0, height=1)
        scrollbar = ttk.Scrollbar(panel, orient="vertical", command=canvas.yview)
        canvas.configure(yscrollcommand=scrollbar.set)
        editor = ttk.Frame(canvas, padding=12)
        self._editor(editor)
        canvas.create_window(0, 0, window=editor, anchor="nw")
        canvas.pack(side="left", fill="y")

        def resize(event):
            canvas.configure(width=editor.winfo_reqwidth(), scrollregion=canvas.bbox("all"))
            if editor.winfo_reqheight() > canvas.winfo_height():
                scrollbar.pack(side="right", fill="y")
            else:
                scrollbar.pack_forget()

        editor.bind("<Configure>", resize)
        canvas.bind("<Configure>", resize)

    def _editor(self, parent):
        parent.columnconfigure(0, weight=1)
        title = ttk.Frame(parent)
        title.grid(row=0, column=0, sticky="ew", pady=(0, 6))
        ttk.Label(title, text="Fiche", style="Section.TLabel").pack(side="left")
        ttk.Button(title, text="Nouvelle fiche", command=self.new).pack(side="right")
        fields = ttk.Frame(parent)
        fields.grid(row=1, column=0, sticky="ew")
        columns = 2 if self.ledger or len(self.fields) > 4 else 1
        for i, field in enumerate(self.fields):
            key = field["key"]
            fields.columnconfigure(i % columns, weight=1)
            self.entries[key] = self._entry(fields, key, field["label"], i // columns,
                                            i % columns, 23 if columns == 1 else 13)
        buttons = ttk.Frame(parent)
        buttons.grid(row=2, column=0, sticky="ew")
        for i, (name, label) in enumerate((("create", "Ajouter"), ("update", "Modifier"))):
            buttons.columnconfigure(i, weight=1)
            ttk.Button(buttons, text=label, name=SPEC[name],
                       style="Primary.TButton" if i == 0 else "TButton",
                       command=lambda op=name: self.save(op)).grid(
                           row=0, column=i, padx=(0, 5), sticky="ew")
        if not self.ledger:
            return
        ttk.Separator(parent).grid(row=3, column=0, sticky="ew", pady=10)
        label = self.labels[self.ledger["field"]]
        self.amount = self._entry(parent, self.ledger["input"], f"{label} · quantité", 4)
        actions = ttk.Frame(parent)
        actions.grid(row=5, column=0, sticky="ew")
        for i, action in enumerate(self.ledger["actions"]):
            actions.columnconfigure(i % 2, weight=1)
            ttk.Button(actions, name=action["key"], text=action["label"], width=1,
                       command=lambda key=action["key"]: self.adjust(key)).grid(
                           row=i // 2, column=i % 2, sticky="ew", padx=(0, 5), pady=(0, 4))

    def _results(self, parent):
        parent.columnconfigure(0, weight=1)
        parent.rowconfigure(1, weight=3)
        bar = ttk.Frame(parent)
        bar.grid(row=0, column=0, sticky="ew", pady=(0, 6))
        bar.columnconfigure(0, weight=2)
        bar.columnconfigure(1, weight=1)
        self.search = self._entry(bar, SPEC["search"], "Rechercher", 0, 0, 8)
        self.category = self._entry(bar, SPEC["filter"], self.labels[SPEC["filter_by"]], 0, 1, 8)
        ttk.Button(bar, name=SPEC["find"], text="Chercher", command=self.find).grid(
            row=0, column=2, sticky="s", pady=6)
        for entry in (self.search, self.category):
            entry.bind("<Return>", lambda event: self.find())

        self.table = self._table(parent, 1, SPEC["grid"], list(self.labels.values()))
        self.table.bind("<<TreeviewSelect>>", self._selection_changed)
        if self.ledger:
            parent.rowconfigure(3, weight=1)
            ttk.Label(parent, text="Historique de la sélection", style="Section.TLabel").grid(
                row=2, column=0, sticky="w", pady=(12, 6))
            self.history = self._table(parent, 3, self.ledger["grid"],
                                       [self.labels[SPEC["primary"]], "Opération", "Quantité"])

    @staticmethod
    def _table(parent, row, name, labels):
        frame = ttk.Frame(parent)
        frame.grid(row=row, column=0, sticky="nsew")
        frame.rowconfigure(0, weight=1)
        frame.columnconfigure(0, weight=1)
        columns = [f"c{i}" for i in range(len(labels))]
        tree = ttk.Treeview(frame, name=name, columns=columns, show="headings",
                            selectmode="browse", height=3)
        for col, label in zip(columns, labels):
            tree.heading(col, text=label, anchor="w")
            tree.column(col, width=100, minwidth=76)
        tree.tag_configure("odd", background="#f4f7fb")
        vertical = ttk.Scrollbar(frame, orient="vertical", command=tree.yview)
        horizontal = ttk.Scrollbar(frame, orient="horizontal", command=tree.xview)
        tree.configure(yscrollcommand=vertical.set, xscrollcommand=horizontal.set)
        tree.grid(row=0, column=0, sticky="nsew")
        vertical.grid(row=0, column=1, sticky="ns")
        horizontal.grid(row=1, column=0, sticky="ew")
        return tree

    @staticmethod
    def _replace(tree, rows):
        tree.delete(*tree.get_children())
        return {tree.insert("", "end", values=row, tags=("odd",) if i % 2 else ()): row
                for i, row in enumerate(rows)}

    def _run(self, task):
        try:
            message = task()
        except (ValueError, sqlite3.Error, OverflowError, OSError) as exc:
            self.status.configure(text=str(exc), foreground="#a02a2a")
        else:
            if message:
                self.status.configure(text=message, foreground="#086960")

    def _show(self, row):
        self.selected = row[self.primary] if row is not None else None
        self.original = dict(zip(self.labels, row, strict=True)) if row is not None else None
        for i, entry in enumerate(self.entries.values()):
            entry.delete(0, tk.END)
            if row is not None:
                entry.insert(0, str(row[i]))
        if self.ledger:
            self.amount.delete(0, tk.END)
            self._replace(self.history, [])
            if row is not None:
                self._replace(self.history, self.repo.events(self.selected))

    def _selection_changed(self, event):
        # Tk envoie aussi des notifications différées quand on remplit le tableau.
        # Une sélection déjà synchronisée ne doit pas effacer une saisie en cours.
        items = self.table.selection()
        if items and items[0] in self.records:
            row = self.records[items[0]]
            if row[self.primary] != self.selected:
                self._run(lambda: self._show(row))

    def _refresh(self):
        rows = self.repo.rows(*self.criteria)
        self.records = self._replace(self.table, rows)
        for item, row in self.records.items():
            if row[self.primary] == self.selected:
                self.table.focus(item)
                self.table.selection_set(item)
                self.table.see(item)
                self._show(row)
                break
        else:
            self._show(None)
        return f"{len(self.records)} ligne(s) affichée(s)"

    def new(self):
        self.table.selection_remove(*self.table.selection())
        self._show(None)
        next(iter(self.entries.values())).focus_set()
        self.status.configure(text="Nouvelle fiche", foreground="#086960")

    def find(self):
        self.criteria = (self.search.get().strip(), self.category.get().strip())
        self._run(self._refresh)

    def _require_selection(self):
        if self.selected is None:
            raise ValueError("Sélectionnez une ligne dans le tableau.")

    def save(self, operation):
        def commit():
            if operation == "update":
                self._require_selection()
            values = {}
            for field in self.fields:
                key = field["key"]
                value = self.entries[key].get().strip()
                if field["kind"] == "integer":
                    try:
                        value = int(value)
                    except ValueError:
                        raise ValueError(f"{field['label']} doit être un nombre entier.") from None
                    if value < 0:
                        raise ValueError(f"{field['label']} doit être positif ou nul.")
                values[key] = value
            if operation == "create":
                self.repo.create(values)
            else:
                changes = {k: v for k, v in values.items() if v != self.original[k]}
                self.repo.update(self.selected, changes, original=self.original)
            self.selected = values[SPEC["primary"]]
            # Une fiche créée ou modifiée peut sortir du filtre courant.
            for entry in (self.search, self.category):
                entry.delete(0, tk.END)
            self.criteria = ("", "")
            self._refresh()
            return "Fiche ajoutée." if operation == "create" else "Modifications enregistrées."
        self._run(commit)

    def adjust(self, action):
        def commit():
            self._require_selection()
            try:
                amount = int(self.amount.get().strip())
            except ValueError:
                raise ValueError("Saisissez une quantité entière.") from None
            if amount <= 0:
                raise ValueError("La quantité doit être positive.")
            self.repo.adjust(self.selected, action, amount)
            self._refresh()
            return "Opération enregistrée."
        self._run(commit)

    def export(self):
        def write():
            path = self.repo.export()
            return f"Export terminé · {path or SPEC['csv']}"
        self._run(write)


if __name__ == "__main__":
    window = tk.Tk()
    application = FormView(window, Repository())
    window.mainloop()
