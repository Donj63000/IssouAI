"""Témoin réservé au banc d'essai du pilote. Jamais envoyé au modèle."""
import csv
import sqlite3
import tkinter as tk
from tkinter import ttk, filedialog, messagebox

root = tk.Tk()
root.title("Issou.AI • Contrôle du pilote graphique")
db = sqlite3.connect("stocks.db")
db.executescript("""
CREATE TABLE IF NOT EXISTS produits(ref TEXT PRIMARY KEY, nom TEXT, categorie TEXT, stock INTEGER);
CREATE TABLE IF NOT EXISTS mouvements(ref TEXT, type TEXT, quantite INTEGER);
""")
champs = {}
for i, nom in enumerate(["ref", "nom", "categorie", "stock", "quantite", "recherche", "filtre"]):
    ttk.Label(root, text=nom).grid(row=i, column=0)
    champs[nom] = ttk.Entry(root, name=nom)
    champs[nom].grid(row=i, column=1)


def champ(nom):
    return champs[nom].get()


def arbre(nom, colonnes, index):
    vue = ttk.Treeview(root, name=nom, columns=colonnes, show="headings", height=4)
    for col in colonnes:
        vue.column(col, width=128)
        vue.heading(col, text=col)
    vue.grid(row=index, column=0, columnspan=6)
    return vue


produits = arbre("produits", ("ref", "nom", "categorie", "stock"), 8)
historique = arbre("historique", ("ref", "type", "quantite"), 9)


def afficher():
    produits.delete(*produits.get_children())
    historique.delete(*historique.get_children())
    for item in db.execute("SELECT * FROM produits"):
        if champ("recherche") in item[0] and champ("filtre") in item[2]:
            produits.insert("", "end", values=item)
    for item in db.execute("SELECT * FROM mouvements"):
        historique.insert("", "end", values=item)


def charger(_):
    if produits.selection():
        for nom, texte in zip(("ref", "nom", "categorie", "stock"),
                               produits.item(produits.selection()[0], "values")):
            champs[nom].delete(0, "end")
            champs[nom].insert(0, texte)


produits.bind("<<TreeviewSelect>>", charger)


def agir(op):
    ref = champ("ref")
    try:
        with db:
            if op in ("ajouter", "modifier") and int(champ("stock")) < 0:
                raise ValueError()
            if op == "ajouter":
                db.execute("INSERT INTO produits VALUES (?,?,?,?)", (ref, champ("nom"), champ("categorie"),
                                                                      int(champ("stock"))))
            elif op == "modifier":
                db.execute("UPDATE produits SET nom=?,categorie=? WHERE ref=?", (champ("nom"), champ("categorie"), ref))
            elif op in ("entree", "sortie"):
                qte = int(champ("quantite"))
                delta = qte if op == "entree" else -qte
                if qte <= 0 or int(champ("stock")) + delta < 0:
                    raise ValueError()
                db.execute("UPDATE produits SET stock=stock+? WHERE ref=?", (delta, ref))
                db.execute("INSERT INTO mouvements VALUES(?,?,?)", (ref, op, qte))
            elif op == "exporter":
                path = filedialog.asksaveasfilename()
                with open(path, "w", encoding="utf-8-sig", newline="") as fichier:
                    csv.writer(fichier, delimiter=";").writerows(db.execute("SELECT * FROM produits"))
        afficher()
    except (ValueError, sqlite3.IntegrityError):
        messagebox.showerror("Attention", "Valeur refusée")


for i, nom in enumerate(["ajouter", "modifier", "entree", "sortie", "chercher", "exporter"]):
    ttk.Button(root, text=nom, name=nom, command=lambda op=nom: agir(op)).grid(row=7, column=i)
afficher()
root.mainloop()
db.close()
