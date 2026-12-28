"""Lecture indépendante après fermeture du processus de test, sans import du projet."""
import csv
import io
import json
from pathlib import Path
import sqlite3
import unicodedata

pilote = Path(__file__)
lot = json.loads(pilote.with_suffix(".json").read_bytes())
phase = lot["request"]["mode"]
essai = lot["request"]["essai"]
a, b = essai["a"], essai["b"]
invalide = "C" + a[1:]
quantite = 11 if phase == "creation" else 11 + essai["plus"]
nom_a, nom_b = "Vis à tête fraisée", 'Écrou, inox; lot "B"'


def verifier(ok, detail):
    if not ok:
        raise RuntimeError(detail)


def local(nom, limite):
    p = pilote.parent / nom
    verifier(p.is_file() and not p.is_symlink() and not getattr(p, "is_junction", lambda: False)()
             and p.stat().st_nlink == 1 and p.stat().st_size <= limite,
             "Fichier absent, redirigé ou trop grand. " + nom)
    return p


def normal(texte):
    return unicodedata.normalize("NFKD", str(texte)).encode("ascii", "ignore").decode().lower().strip()


def contenu(items, ref, nom, categorie, valeur):
    lignes = [ligne for ligne in items if ref in ligne]
    return len(lignes) == 1 and all(v in lignes[0] for v in (nom, categorie, str(valeur)))


base = local("stocks.db", 24 * 1024 * 1024)
connexion = sqlite3.connect(base.resolve().as_uri() + "?mode=ro", uri=True, timeout=1)
try:
    connexion.execute("PRAGMA query_only=ON")
    connexion.execute("PRAGMA trusted_schema=OFF")
    verifier(connexion.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "Intégrité SQLite en échec")
    for nom in ("produits", "mouvements"):
        verifier(connexion.execute("SELECT 1 FROM sqlite_schema WHERE name=? COLLATE NOCASE AND type='table'",
                                   (nom,)).fetchone(), "Table SQLite absente. " + nom)
        verifier(not connexion.execute(f"SELECT 1 FROM {nom} WHERE ref=? LIMIT 1", (invalide,)).fetchone(),
                 "Stock négatif · référence refusée persistante dans " + nom)
    lignes = list(connexion.execute("SELECT ref,nom,categorie,stock FROM produits "
                                    "WHERE ref IN (?,?) AND typeof(stock)='integer' LIMIT 4", (a, b)))
    verifier(len(lignes) == 2 and (a, nom_a, "Finition", quantite) in lignes
             and (b, nom_b, "Métal", 7) in lignes, "Références, catégories ou stocks SQLite incohérents")
    journal = connexion.execute("SELECT ref,type,quantite FROM mouvements WHERE ref IN (?,?) ORDER BY rowid LIMIT 20",
                                (a, b)).fetchall()
    mouvements = [(normal(sens), qte) for ref, sens, qte in journal if ref == a]
    attendus = [("entree", 5), ("sortie", 4)]
    if phase == "reprise":
        attendus.append(("entree", essai["plus"]))
    verifier(mouvements == attendus or mouvements == [("entree", 10)] + attendus,
             "Historique incohérent ou mutation lors d'un refus")
    autres = [(normal(sens), qte) for ref, sens, qte in journal if ref == b]
    verifier(autres in ([], [("entree", 7)]), "Le second produit a été modifié")
finally:
    connexion.close()

# L'export est celui du premier lancement. La reprise n'a pas le droit de le réécrire.
csv.field_size_limit(4096)
fichier = local("stocks.csv", 2 * 1024 * 1024).read_bytes()
texte = fichier.decode("utf-16" if fichier.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig")
for separateur in (",", ";", "\t", "|"):
    try:
        table = list(csv.reader(io.StringIO(texte, newline=""), delimiter=separateur, strict=True))
        if (contenu(table, a, nom_a, "Finition", 11) and contenu(table, b, nom_b, "Métal", 7)
                and not any(invalide in ligne for ligne in table)
                and len({len(row) for row in table if row}) == 1):
            break
    except csv.Error:
        pass
else:
    raise RuntimeError("Export CSV incohérent. Vérifie les colonnes, l'encodage et les guillemets.")

with pilote.with_suffix(".out").open("x", encoding="utf-8") as f:
    json.dump({"id": lot["id"], "value": {"phase": phase, "sqlite": True, "csv": True,
                                          "stock": quantite, "second": 7, "refus_absent": True}}, f)
