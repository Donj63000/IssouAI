import csv
import sqlite3
import shutil
import unittest
from contextlib import closing
from pathlib import Path
from secrets import randbelow, token_hex


def identifiant(nom):
    # Les noms proviennent de la définition du formulaire. Les valeurs sont
    # comparées en Python, sans jamais les interpoler dans la requête.
    return '"' + nom.replace('"', '""') + '"'


class TestFormulaire(unittest.TestCase):
    def setUp(self):
        # Chaque cas possède son propre dossier. Je n'ouvre jamais la base de l'utilisateur.
        # Sous Windows, un TemporaryDirectory privé peut exclure le jeton
        # du conteneur. Ce sous-dossier hérite des droits du projet d'essai.
        dossier = Path.cwd() / ("essai-" + token_hex(16))
        dossier.mkdir()
        self.addCleanup(shutil.rmtree, dossier)
        self.base = dossier / Path(SPEC["database"]).name
        self.repo = Repository(str(self.base))
        self.addCleanup(self.repo.close)
        self.champs = [champ["key"] for champ in SPEC["fields"]]
        self.cle = SPEC["primary"]
        self.filtre = SPEC["filter_by"]
        self.a, self.b = self.exemple(), self.exemple()

    def exemple(self):
        # Les valeurs sont inédites à chaque exécution, y compris les caractères
        # qui exigent un encodage et un échappement corrects dans un fichier CSV.
        valeurs = {}
        for champ in SPEC["fields"]:
            nom = champ["key"]
            if champ["kind"] == "integer":
                nombre_actions = len((SPEC.get("ledger") or {}).get("actions", []))
                valeurs[nom] = randbelow(80) + 1 + 6 * nombre_actions
            elif nom == self.cle:
                valeurs[nom] = token_hex(8)
            else:
                valeurs[nom] = f'{token_hex(3)} é, "{token_hex(5)}"; {token_hex(2)}'
        return valeurs

    def ligne(self, valeurs):
        return tuple(valeurs[k] for k in self.champs)

    def lire_base(self, table, colonnes):
        # Une connexion indépendante ne peut observer que les transactions validées.
        with closing(sqlite3.connect(self.base.as_uri() + "?mode=ro", uri=True)) as db:
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchall(), [("ok",)])
            projection = ", ".join(map(identifiant, colonnes))
            return db.execute(f"SELECT {projection} FROM {identifiant(table)}").fetchall()

    def verifier_lignes(self, *fiches):
        attendues = [self.ligne(f) for f in fiches]
        self.assertCountEqual(self.repo.rows(), attendues)
        self.assertCountEqual(self.lire_base(SPEC["table"], self.champs), attendues)

    def test_creation_modification_recherche_et_reouverture(self):
        self.repo.create(self.a.copy())
        self.repo.create(self.b.copy())
        self.verifier_lignes(self.a, self.b)
        modifiee = {**self.exemple(), self.cle: self.a[self.cle]}
        self.repo.update(self.a[self.cle], modifiee.copy(), original=self.a)
        self.verifier_lignes(modifiee, self.b)
        with closing(Repository(str(self.base))) as autre:
            self.assertEqual(autre.rows(query=self.a[self.cle]), [self.ligne(modifiee)])
            self.assertEqual(autre.rows(category=self.b[self.filtre]), [self.ligne(self.b)])
            self.assertEqual(autre.rows(category=self.a[self.filtre]), [])

    def test_doublon_refuse_sans_ecrasement(self):
        self.repo.create(self.a.copy())
        with self.assertRaises(ValueError):
            self.repo.create({**self.b, self.cle: self.a[self.cle]})
        self.verifier_lignes(self.a)

    def test_champs_obligatoires_et_types(self):
        self.repo.create(self.a.copy())
        for champ in SPEC["fields"]:
            essais = ["  "]
            if champ["kind"] == "integer":
                essais.extend(["1.5", "abc", "-1"])
            for invalide in essais:
                with self.subTest(champ=champ["key"], valeur=invalide):
                    with self.assertRaises(ValueError):
                        self.repo.create({**self.b, champ["key"]: invalide})
                    self.verifier_lignes(self.a)
                    if champ["kind"] == "integer" and champ["key"] != self.cle:
                        modifiee = {**self.b, self.cle: self.a[self.cle], champ["key"]: invalide}
                        with self.assertRaises(ValueError):
                            self.repo.update(self.a[self.cle], modifiee, original=self.a)
                        self.verifier_lignes(self.a)
                        if SPEC.get("ledger"):
                            self.verifier_journal([])

    def test_csv_lisible_et_complet(self):
        self.repo.create(self.a.copy())
        self.repo.create(self.b.copy())
        fichier = self.base.with_name(Path(SPEC["csv"]).name)
        self.repo.export(str(fichier))
        with fichier.open(encoding="utf-8-sig", newline="") as flux:
            # L'en-tête détermine le séparateur. Ses seules clés ne permettent
            # pas de deviner la convention des guillemets dans les valeurs.
            separateur = csv.Sniffer().sniff(flux.readline(), delimiters=",;\t|").delimiter
            flux.seek(0)
            lecteur = csv.reader(flux, delimiter=separateur, strict=True)
            self.assertEqual(next(lecteur), self.champs)
            self.assertCountEqual(list(lecteur), [list(map(str, self.ligne(v))) for v in (self.a, self.b)])

    # Aucun test ignoré ou vide pour un formulaire qui n'a pas de journal.
    if SPEC.get("ledger"):
        def verifier_journal(self, attendus):
            schema = SPEC["ledger"]
            colonnes = [schema[k] for k in ("ref", "operation", "amount")]
            self.assertCountEqual(self.lire_base(schema["table"], colonnes), attendus)
            self.assertCountEqual(self.repo.events(), attendus)
            for fiche in (self.a, self.b):
                cle = fiche[self.cle]
                self.assertEqual(self.repo.events(cle), [e for e in attendus if e[0] == cle])

        def test_actions_et_journal_persistant(self):
            schema = SPEC["ledger"]
            cle = self.a[self.cle]
            self.repo.create(self.a.copy())
            self.repo.create(self.b.copy())
            attendus = []
            for action in sorted(schema["actions"], key=lambda a: a["sign"]):
                quantite = randbelow(6) + 1
                self.repo.adjust(cle, action["key"], quantite)
                self.a[schema["field"]] += quantite if action["sign"] == "+" else -quantite
                attendus.append((cle, action["value"], quantite))
                self.verifier_lignes(self.a, self.b)
                self.verifier_journal(attendus)
            with closing(Repository(str(self.base))) as autre:
                self.assertEqual(autre.events(cle), attendus)
                self.assertEqual(autre.rows(query=cle), [self.ligne(self.a)])

        def test_refus_sans_mutation_partielle(self):
            schema = SPEC["ledger"]
            self.repo.create(self.a.copy())
            self.repo.create(self.b.copy())
            for action in schema["actions"]:
                essais = ["abc", "1.5", 0, -1]
                if action["sign"] == "-":
                    essais.append(self.a[schema["field"]] + 1)
                for invalide in essais:
                    with self.subTest(action=action["key"], valeur=invalide):
                        with self.assertRaises(ValueError):
                            self.repo.adjust(self.a[self.cle], action["key"], invalide)
                        self.verifier_lignes(self.a, self.b)
                        self.verifier_journal([])


if __name__ == "__main__":
    unittest.main()
