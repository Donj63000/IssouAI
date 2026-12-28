"""Pilote local d'essai. Toutes les actions ciblent des widgets de ce processus Tk."""
import hashlib
import json
from pathlib import Path
import re
import runpy
import sqlite3
import sys
import tkinter as tk
from tkinter import filedialog, messagebox, ttk
import traceback
import unicodedata

pilote = Path(__file__)
lot = json.loads(pilote.with_suffix(".json").read_bytes())
demande = lot["request"]
mode = demande["mode"]
sortie = pilote.with_suffix(".out")
racine = pilote.parent
trace = []
erreurs = []
visite = False


def exiger(ok, message):
    if not ok:
        raise RuntimeError(message)


def court(texte, max_len=90):
    return " ".join(str(texte).split())[:max_len]


def normal(texte):
    return unicodedata.normalize("NFKD", str(texte)).encode("ascii", "ignore").decode().lower().strip()


def dialogue(title=None, message=None, _icon=None, _type=None, **options):
    trace.append(court(message, 300))
    if _type in ("yesno", "yesnocancel"):
        return "yes" if mode in ("creation", "reprise") else "no"
    if _type == "retrycancel":
        return "cancel"
    return "ok"


def rafraichir(root):
    root.update_idletasks()
    root.update()
    exiger(not erreurs, "Erreur de rappel Tk. " + "\n".join(erreurs)[-1000:])
    exiger(root.winfo_viewable(), "Fenêtre Tk non visible")


def liste(root):
    pile = [root]
    resultat = []
    while pile:
        widget = pile.pop()
        if widget.winfo_viewable() and widget.winfo_width() > 1 and widget.winfo_height() > 1:
            resultat.append(widget)
            pile.extend(reversed(widget.winfo_children()))
        exiger(len(resultat) + len(pile) < 500, "Arbre graphique trop grand")
    return resultat


def actif(w):
    return "disabled" not in str(w.cget("state")) if "state" in w.keys() else True


def operation(w):
    if isinstance(w, (tk.Button, ttk.Button, tk.Checkbutton, ttk.Checkbutton)):
        return "cliquer"
    if isinstance(w, ttk.Combobox) and "readonly" in str(w.cget("state")):
        return "choisir"
    if isinstance(w, (tk.Entry, ttk.Entry)) and not w.cget("show") and "readonly" not in str(w.cget("state")):
        return "saisir"
    return ""


def choix(w):
    valeurs = w.cget("values")
    return list(w.tk.splitlist(valeurs))[:40]


def observer(root):
    description, widgets, names = [], [], []
    etiquette = ""
    for w in liste(root):
        names.append(w.winfo_name())
        if isinstance(w, (tk.Label, ttk.Label)):
            etiquette = court(w.cget("text"))
        op = operation(w)
        if not op:
            continue
        label = court(w.cget("text")) if op == "cliquer" else etiquette
        item = {"id": len(widgets), "op": op, "nom": court(w.winfo_name(), 50), "label": label,
                "actif": actif(w)}
        if op == "choisir":
            item["choix"] = [court(x) for x in choix(w)]
        description.append(item)
        widgets.append(w)
    exiger(0 < len(widgets) <= 100, "Aucun contrôle visible exploitable ou trop de contrôles")
    empreinte = hashlib.sha256(json.dumps(description, sort_keys=True).encode()).hexdigest()
    return widgets, {"visible": True, "controles": description, "arbre": empreinte, "noms": names}


def saisir(root, w, texte):
    exiger(w.winfo_viewable() and actif(w), "Champ inaccessible")
    if operation(w) == "choisir":
        exiger(texte in choix(w), "Choix indisponible")
        w.set(texte)
        w.event_generate("<<ComboboxSelected>>")
    else:
        exiger(operation(w) == "saisir", "Saisie de texte impossible")
        w.delete(0, tk.END)
        w.insert(0, texte)
        w.event_generate("<KeyRelease>")
    rafraichir(root)


def cliquer(root, w):
    exiger(w.winfo_viewable() and actif(w) and operation(w) == "cliquer", "Bouton non manipulable")
    w.invoke()
    rafraichir(root)


def lire(root):
    valeurs = {}
    for w in liste(root):
        if isinstance(w, (tk.Label, ttk.Label)):
            valeur = w.cget("text")
        elif isinstance(w, ttk.Treeview):
            valeur = [w.item(i, "values") for i in w.get_children()[:60]]
        elif isinstance(w, tk.Listbox):
            valeur = w.get(0, 60)
        elif isinstance(w, tk.Text):
            valeur = w.get("1.0", "16.end")
        elif isinstance(w, (tk.Entry, ttk.Entry)) and not w.cget("show"):
            valeur = w.get()
        else:
            continue
        valeurs[str(w)] = court(valeur, 1400)
    return valeurs


def executer(root, widgets, arbre):
    exiger(arbre["arbre"] == demande["arbre"], "Les contrôles ont changé depuis le repérage")
    plan = demande["plan"]
    clics = 0
    avant, apres = {}, {}
    for geste in plan["gestes"]:
        w = widgets[geste["id"]]
        exiger(operation(w) == geste["op"], "Action incompatible")
        if geste["op"] == "cliquer":
            avant = lire(root)
            trace.clear()
            cliquer(root, w)
            clics += 1
            apres = lire(root)
            if trace:
                apres["dialogue"] = trace[-1]
        else:
            saisir(root, w, geste["valeur"])
    exiger(clics > 0 and plan["gestes"][-1]["op"] == "cliquer", "Un clic final est nécessaire")
    attendu = plan["attendu"].strip().casefold()
    motif = re.escape(attendu)
    if attendu.isdigit():
        motif = r"(?<!\d)" + motif + r"(?!\d)"
    for cle, valeur in apres.items():
        precedent = avant.get(cle, "")
        if valeur != precedent and re.search(motif, valeur.casefold()) and not re.search(motif, precedent.casefold()):
            return {"visible": True, "clics": clics, "avant": precedent, "apres": valeur}
    raise RuntimeError("Résultat absent ou déjà présent avant le clic. " + court(attendu))


def stock(root):
    widgets = {}
    for w in liste(root):
        widgets.setdefault(w.winfo_name(), []).append(w)

    def trouver(nom):
        controles = widgets.get(nom, [])
        exiger(len(controles) == 1, "Contrôle introuvable ou ambigu. " + nom)
        return controles[0]

    def bouton(nom):
        cliquer(root, trouver(nom))

    def remplir(**champs):
        for nom, texte in champs.items():
            saisir(root, trouver(nom), str(texte))

    def lignes(nom="produits"):
        vue = trouver(nom)
        exiger(isinstance(vue, ttk.Treeview) and vue.winfo_viewable(), "Tableau absent. " + nom)
        return {i: tuple(map(str, vue.item(i, "values"))) for i in vue.get_children()}

    def selection(ref):
        table = trouver("produits")
        ids = [i for i, valeurs in lignes().items() if ref in valeurs]
        exiger(len(ids) == 1, "Référence introuvable ou en double. " + ref)
        table.see(ids[0])
        table.focus(ids[0])
        table.selection_set(ids[0])
        rafraichir(root)
        exiger(ids[0] in table.selection(), "Sélection impossible")

    def constater(ref, nom, categorie, quantite):
        valeurs = [v for v in lignes().values() if ref in v]
        exiger(len(valeurs) == 1 and all(str(x) in valeurs[0] for x in (nom, categorie, quantite)),
               "Article, catégorie ou stock incorrect dans la fenêtre. " + court(valeurs, 260))

    def ajouter(ref, nom, categorie, qte):
        remplir(ref=ref, nom=nom, categorie=categorie, stock=qte)
        bouton("ajouter")

    def etat():
        # Je relis aussi les données validées sur disque. Un affichage figé
        # ne doit pas masquer l'écriture partielle d'une fiche ou du journal.
        base = racine / "stocks.db"
        exiger(base.is_file() and not base.is_symlink() and base.stat().st_nlink == 1,
               "Base SQLite absente ou redirigée")
        db = sqlite3.connect(base.resolve().as_uri() + "?mode=ro", uri=True, timeout=1)
        try:
            db.execute("PRAGMA trusted_schema=OFF")
            produits = db.execute("SELECT ref,nom,categorie,stock FROM produits ORDER BY ref LIMIT 101").fetchall()
            journal = db.execute("SELECT ref,type,quantite FROM mouvements ORDER BY rowid LIMIT 101").fetchall()
            exiger(max(len(produits), len(journal)) <= 100, "Base d'essai trop volumineuse")
            return sorted(lignes().values()), sorted(lignes("historique").values()), produits, journal
        finally:
            db.close()

    def refuser_stock(operation, valeur):
        selection(a)
        avant = etat()
        # Le libellé et la catégorie servent de témoins si l'application
        # ignore le champ stock mais enregistre malgré tout les autres champs.
        remplir(ref=invalide if operation == "ajouter" else a,
                nom="À refuser", categorie="Invalide", stock=valeur)
        exiger(trouver("stock").get() == str(valeur), "Stock négatif non saisi")
        bouton(operation)
        exiger(etat() == avant, f"Stock négatif · mutation interdite après {operation}")
        bouton("chercher")
        constater(a, nom_a, "Finition", 11)
        constater(b, nom_b, "Métal", 7)
        exiger(not any(invalide in r for r in lignes().values()), "Article négatif accepté")

    def mouvement(operation_stock, quantite):
        selection(a)
        remplir(quantite=quantite)
        bouton(operation_stock)

    def historique(qte, sens):
        selection(a)
        vue = lignes("historique")
        exiger(any(str(qte) in ligne and any(normal(valeur) == sens for valeur in ligne)
                   for ligne in vue.values()), f"Mouvement {sens} {qte} absent de la fenêtre")

    essai = demande["essai"]
    a, b = essai["a"], essai["b"]
    invalide = "C" + a[1:]
    nom_a, nom_b = "Vis à tête fraisée", 'Écrou, inox; lot "B"'
    if mode == "creation":
        ajouter(a, "Vis à bois", "Bois", 10)
        constater(a, "Vis à bois", "Bois", 10)
        ajouter(b, nom_b, "Métal", 7)
        constater(b, nom_b, "Métal", 7)
        selection(a)
        remplir(nom=nom_a, categorie="Finition")
        bouton("modifier")
        constater(a, nom_a, "Finition", 10)
        remplir(recherche=a)
        bouton("chercher")
        constater(a, nom_a, "Finition", 10)
        exiger(not any(b in r for r in lignes().values()), "La recherche n'a pas écarté le second article")
        remplir(recherche="", filtre="Métal")
        bouton("chercher")
        constater(b, nom_b, "Métal", 7)
        exiger(not any(a in r for r in lignes().values()), "La catégorie n'a pas filtré les articles")
        champ = trouver("filtre")
        defaut = next((v for v in choix(champ) if normal(v) in ("", "toutes", "tous")), "") if operation(champ) == "choisir" else ""
        remplir(filtre=defaut)
        bouton("chercher")
        mouvement("entree", 5)
        constater(a, nom_a, "Finition", 15)
        mouvement("sortie", 4)
        constater(a, nom_a, "Finition", 11)
        refuser_stock("ajouter", -2)
        refuser_stock("modifier", -3)
        ajouter(a, "Doublon", "Inconnue", 99)
        constater(a, nom_a, "Finition", 11)
        for action, valeur in [("entree", "texte"), ("sortie", 12)]:
            mouvement(action, valeur)
            constater(a, nom_a, "Finition", 11)
        bouton("exporter")
        attendu = 11
    else:
        constater(a, nom_a, "Finition", 11)
        mouvement("entree", essai["plus"])
        attendu = 11 + essai["plus"]
        historique(essai["plus"], "entree")
    constater(a, nom_a, "Finition", attendu)
    constater(b, nom_b, "Métal", 7)
    historique(5, "entree")
    historique(4, "sortie")
    return {"phase": mode, "stock": attendu, "second": 7,
            "refus_negatifs": ["ajouter", "modifier"] if mode == "creation" else []}


def boucle(self=None, n=0):
    global visite
    exiger(not visite, "Plusieurs boucles de fenêtres détectées")
    visite = True
    root = self if isinstance(self, tk.Tk) else tk._default_root
    exiger(root is not None, "Fenêtre principale Tk introuvable")
    try:
        # Je laisse Tk créer et afficher sa fenêtre. Les événements sont adressés
        # exclusivement à ses contrôles. Aucun déplacement de la souris du bureau.
        rafraichir(root)
        controles, arbre = observer(root)
        if mode == "observer":
            resultat = arbre
        elif mode == "agir":
            resultat = executer(root, controles, arbre)
        elif mode in ("creation", "reprise"):
            resultat = stock(root)
        else:
            raise RuntimeError("Mode de test inconnu")
        exiger(not erreurs, "Une commande Tk a échoué")
        with sortie.open("x", encoding="utf-8") as f:
            json.dump({"id": lot["id"], "value": resultat}, f)
    finally:
        if root.winfo_exists():
            root.destroy()


tk.Tk.report_callback_exception = lambda self, *args: erreurs.append("".join(traceback.format_exception(*args)))
messagebox._show = dialogue
filedialog.asksaveasfilename = lambda **kwargs: str(racine / "stocks.csv") if mode == "creation" else ""
filedialog.askopenfilename = filedialog.askdirectory = lambda **kwargs: ""
tk.Misc.mainloop = boucle
tk.mainloop = boucle
sys.path[:0] = [str(racine), str(racine / "packages")]
sys.argv = ["main.py"]
runpy.run_path("main.py", run_name="__main__")
exiger(visite, "Le programme n'a pas présenté de fenêtre Tk vérifiable")
