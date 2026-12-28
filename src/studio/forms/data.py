
import csv
import os
import sqlite3
import tempfile
from contextlib import contextmanager
from pathlib import Path
from weakref import finalize


def _identifier(name):
    # Les noms du schéma sont les seuls fragments SQL variables.
    # Je protège aussi les identifiants qui sont des mots réservés SQLite.
    if not isinstance(name, str) or not name.isidentifier():
        raise ValueError("Identifiant de colonne ou de table incorrect.")
    return f'"{name}"'


def _integer(value, label):
    if isinstance(value, str):
        digits = value.strip()
        if digits.isascii() and digits.isdecimal():
            digits = digits.lstrip("0") or "0"
            if len(digits) <= 19:
                value = int(digits)
    if type(value) is not int or not 0 <= value <= 2**63 - 1:
        raise ValueError(f"{label} exige un entier positif ou nul compatible avec SQLite.")
    return value


def _value(field, raw):
    if field["kind"] == "integer":
        return _integer(raw, field["label"])
    if not isinstance(raw, str) or not raw.strip() or "\0" in raw:
        raise ValueError(f"Le champ « {field['label']} » est obligatoire.")
    return raw.strip()


def _fold(value):
    return str(value).strip().casefold()


class Repository:
    """Je conserve les données du formulaire et son éventuel journal."""

    def __init__(self, path=None):
        self.path = Path(SPEC["database"] if path is None else path).absolute()
        self.fields = {field["key"]: field for field in SPEC["fields"]}
        self.primary = SPEC["primary"]
        self.table = _identifier(SPEC["table"])
        self.pk = _identifier(self.primary)
        self.columns = ", ".join(map(_identifier, self.fields))
        self.ledger = SPEC.get("ledger")
        self.closed = False
        self._memory = sqlite3.connect(":memory:") if str(path) == ":memory:" else None
        if self._memory is not None:
            self._release = finalize(self, self._memory.close)
        with self._session(write=True) as db:
            definitions = []
            for name, field in self.fields.items():
                column = _identifier(name)
                if field["kind"] == "integer":
                    rule = f"INTEGER NOT NULL CHECK(typeof({column})='integer' AND {column} >= 0)"
                else:
                    rule = f"TEXT NOT NULL CHECK(length(trim({column})) > 0)"
                if name == self.primary:
                    rule += " PRIMARY KEY"
                definitions.append(f"{column} {rule}")
            db.execute(f"CREATE TABLE IF NOT EXISTS {self.table} ({', '.join(definitions)})")
            if self.ledger:
                self.journal = _identifier(self.ledger["table"])
                self.ref = _identifier(self.ledger["ref"])
                self.operation = _identifier(self.ledger["operation"])
                self.amount = _identifier(self.ledger["amount"])
                self.counter = _identifier(self.ledger["field"])
                key_type = "INTEGER" if self.fields[self.primary]["kind"] == "integer" else "TEXT"
                db.execute(
                    f"CREATE TABLE IF NOT EXISTS {self.journal} ("
                    f"{self.ref} {key_type} NOT NULL REFERENCES {self.table}({self.pk}), "
                    f"{self.operation} TEXT NOT NULL, "
                    f"{self.amount} INTEGER NOT NULL CHECK(typeof({self.amount})='integer' "
                    f"AND {self.amount} > 0))"
                )

    @contextmanager
    def _session(self, write=False):
        if self.closed:
            raise ValueError("La base est fermée.")
        db = self._memory or sqlite3.connect(self.path, timeout=5)
        try:
            db.execute("PRAGMA foreign_keys=ON")
            db.execute("PRAGMA trusted_schema=OFF")
            db.create_function("fold", 1, _fold)
            with db:
                if write:
                    # Je réserve l'écriture avant de lire la valeur à modifier.
                    db.execute("BEGIN IMMEDIATE")
                yield db
        except sqlite3.IntegrityError as exc:
            raise ValueError("Une contrainte de la base empêche cette modification.") from exc
        finally:
            if self._memory is None:
                db.close()

    def close(self):
        if self._memory is not None:
            self._release()
        self.closed = True

    def _key(self, key):
        return _value(self.fields[self.primary], key)

    def _validated(self, values):
        if not isinstance(values, dict) or values.keys() - self.fields.keys():
            raise ValueError("Le formulaire contient des champs inconnus.")
        return {k: _value(field, values.get(k)) for k, field in self.fields.items()}

    def create(self, values):
        record = self._validated(values)
        placeholders = ", ".join("?" for _ in record)
        with self._session(write=True) as db:
            key = record[self.primary]
            if db.execute(f"SELECT 1 FROM {self.table} WHERE {self.pk}=?", (key,)).fetchone():
                raise ValueError("Cet identifiant existe déjà.")
            db.execute(f"INSERT INTO {self.table} ({self.columns}) VALUES ({placeholders})",
                       tuple(record.values()))

    def update(self, key, values, *, original=None):
        key = self._key(key)
        if not isinstance(values, dict) or values.keys() - self.fields.keys():
            raise ValueError("Données de modification invalides.")
        # La version est la copie des valeurs lues à l'ouverture. Je compare
        # seulement les colonnes corrigées, dans la même requête que l'écriture.
        before = self._validated(original)
        if before[self.primary] != key or self._key(values.get(self.primary, key)) != key:
            raise ValueError("L'identifiant ne peut pas être modifié.")
        record = {}
        for name, value in values.items():
            value = _value(self.fields[name], value)
            if value != before[name]:
                record[name] = value
        if not record:
            return
        setters = ", ".join(f"{_identifier(name)}=?" for name in record)
        version = " AND ".join(f"{_identifier(name)}=?" for name in record)
        with self._session(write=True) as db:
            result = db.execute(f"UPDATE {self.table} SET {setters} WHERE {self.pk}=? AND {version}",
                                (*record.values(), key, *(before[name] for name in record)))
            if result.rowcount != 1:
                raise ValueError("Conflit de modification. Rechargez la fiche avant de corriger.")

    def rows(self, query="", category=""):
        # La recherche est littérale. Les signes % et _ ne sont pas des jokers.
        sql = f"SELECT {self.columns} FROM {self.table}"
        conditions, params = [], []
        if _fold(query):
            terms = [f"instr(fold({_identifier(k)}), ?) > 0" for k in self.fields]
            conditions.append("(" + " OR ".join(terms) + ")")
            params.extend([_fold(query)] * len(terms))
        if _fold(category):
            conditions.append(f"fold({_identifier(SPEC['filter_by'])}) = ?")
            params.append(_fold(category))
        if conditions:
            sql += " WHERE " + " AND ".join(conditions)
        with self._session() as db:
            return db.execute(sql + f" ORDER BY {self.pk}", params).fetchall()

    def adjust(self, key, action, amount):
        if not self.ledger:
            raise ValueError("Ce formulaire ne comporte pas de journal.")
        key = self._key(key)
        choice = next((a for a in self.ledger["actions"] if a["key"] == action), None)
        if not choice or choice["sign"] not in ("+", "-"):
            raise ValueError("Opération inconnue.")
        field = self.fields[self.ledger["field"]]
        amount = _integer(amount, field["label"])
        if amount == 0:
            raise ValueError("La variation doit être strictement positive.")
        with self._session(write=True) as db:
            row = db.execute(f"SELECT {self.counter} FROM {self.table} WHERE {self.pk}=?",
                             (key,)).fetchone()
            if row is None:
                raise ValueError("Identifiant introuvable.")
            total = row[0] + (amount if choice["sign"] == "+" else -amount)
            _integer(total, field["label"])
            # Une erreur dans le journal annule aussi le changement de valeur.
            db.execute(f"UPDATE {self.table} SET {self.counter}=? WHERE {self.pk}=?", (total, key))
            db.execute(f"INSERT INTO {self.journal} ({self.ref}, {self.operation}, {self.amount}) "
                       "VALUES (?, ?, ?)", (key, choice["value"], amount))

    def events(self, key=None):
        if not self.ledger:
            return []
        sql = f"SELECT {self.ref}, {self.operation}, {self.amount} FROM {self.journal}"
        params = ()
        if key is not None:
            sql += f" WHERE {self.ref}=?"
            params = (self._key(key),)
        with self._session() as db:
            return db.execute(sql + " ORDER BY rowid", params).fetchall()

    def export(self, path=None):
        target = self.path.parent / SPEC["csv"] if path is None else Path(path)
        if target.resolve() == self.path.resolve() or (
            self.path.exists() and target.exists() and target.samefile(self.path)
        ):
            raise ValueError("Le fichier d'export doit être distinct de la base.")
        rows = self.rows()
        # Le fichier précédent reste disponible si l'écriture est interrompue.
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", newline="",
                                         dir=target.parent, delete=False) as stream:
            temp = Path(stream.name)
            try:
                writer = csv.writer(stream)
                writer.writerow(self.fields)
                writer.writerows(rows)
                stream.flush()
                os.fsync(stream.fileno())
            except BaseException:
                stream.close()
                temp.unlink(missing_ok=True)
                raise
        try:
            os.replace(temp, target)
        finally:
            temp.unlink(missing_ok=True)
        return target
