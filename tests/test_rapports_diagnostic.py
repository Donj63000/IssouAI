"""Contrôle 33. Sans argument, lance les tests. Avec un dossier app-*, relit ses rapports."""

import json
import re
import sys
import tempfile
import unicodedata
import unittest
from html import unescape
from html.parser import HTMLParser
from itertools import groupby
from pathlib import Path

import pymupdf


TITRE = "Étude des températures en montagne"
TABLEAU = [("Étape", "Celsius", "Fahrenheit"), ("Gel", "0 °C", "32 °F"),
           ("Hiver", "−40 °C", "−40 °F")]
SOURCES = "Sources consultées"


def exiger(condition, message):
    if not condition:
        raise ValueError(message)


def normal(texte):
    # La pagination change les espaces. Les accents, signes et unités restent significatifs.
    return " ".join(unicodedata.normalize("NFC", texte).split())


def comparer(attendu, lu, origine):
    a, b = normal(attendu), normal(lu)
    if a != b:
        i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        raise ValueError(f"{origine} · différence au caractère {i + 1} · "
                         f"attendu {a[i:i+38]!r}, obtenu {b[i:i+38]!r}")


class Article(HTMLParser):
    def __init__(self):
        super().__init__()
        self.actif = self.cellule = False
        self.texte, self.lignes, self.liens = [], [], []

    def handle_starttag(self, tag, attrs):
        if tag == "h1":
            self.actif = True
        if not self.actif:
            return
        if tag == "tr":
            self.lignes.append([])
        if tag in ("td", "th"):
            self.lignes[-1].append("")
            self.cellule = True
        if tag == "a":
            self.liens.append(dict(attrs).get("href"))
        if tag == "br":
            self.texte.append(" ")

    def handle_endtag(self, tag):
        if tag in ("h1", "h2", "h3", "li", "p", "td", "th", "pre", "aside", "article"):
            self.texte.append(" ")
        if tag in ("td", "th"):
            self.lignes[-1][-1] = normal(self.lignes[-1][-1])
            self.cellule = False
        if tag == "main":
            self.actif = False

    def handle_data(self, data):
        if self.actif:
            self.texte.append(data)
            if self.cellule:
                self.lignes[-1][-1] += data


def markdown(texte):
    corps, sep, bibliographie = texte.partition("\n## " + SOURCES + "\n")
    contenu, lignes, indices, liens = [], [], [], []
    code = False
    for ligne in corps.splitlines():
        if ligne.startswith(("~~~", "\x60" * 3)):
            code = not code
            continue
        if code:
            contenu.append(ligne)
            continue
        if ligne.startswith("*Issou.AI · "):
            continue
        ligne = re.sub(r"^#{1,6}\s+|^[-+*]\s+", "", ligne)
        ligne = unescape(ligne.replace("**", "").replace("\x60", ""))
        indices.extend(int(v) for v in re.findall(r"\[(\d+)]", ligne))
        if ligne.startswith("|"):
            cellules = tuple(normal(v) for v in ligne.strip("|").split("|"))
            if all(re.fullmatch(r":?-{3,}:?", c) for c in cellules):
                continue
            lignes.append(cellules)
            ligne = " ".join(cellules)
        contenu.append(ligne)
    exiger(not code, "Bloc de code Markdown interrompu")
    if sep:
        contenu.append(SOURCES)
        refs = [v.strip() for v in bibliographie.splitlines() if v.strip()]
        exiger(refs and not len(refs) % 2, "Bibliographie incomplète")
        for i in range(0, len(refs), 2):
            prefixe = f"[{i // 2 + 1}] "
            exiger(refs[i].startswith(prefixe), "Ordre des références incorrect")
            exiger(refs[i + 1].startswith("https://"), "Adresse de référence invalide")
            contenu.extend((unescape(refs[i][len(prefixe):]), refs[i + 1]))
            liens.append(refs[i + 1])
    exiger(all(1 <= i <= len(liens) for i in indices), "Citation sans source")
    return normal(" ".join(contenu)), lignes, liens


def adresses_imprimees(refs, liens):
    # WebView2 peut couper une adresse sur plusieurs lignes, même après un tiret.
    # Je ne réunis que les lignes dont la concaténation est exactement l'URL attendue.
    lignes = refs.splitlines()
    debut = 0
    for lien in liens:
        while debut < len(lignes) and not lignes[debut].startswith("https://"):
            debut += 1
        if debut == len(lignes):
            break
        fin = debut + 1
        adresse = lignes[debut]
        while fin < len(lignes) and adresse != lien and lien.startswith(adresse):
            adresse += lignes[fin]
            fin += 1
        if adresse == lien:
            lignes[debut:fin] = [adresse]
        debut += 1
    return normal(" ".join(lignes))


def pdf(fichier, liens):
    exiger(fichier.read_bytes().rstrip().endswith(b"%%EOF"), "Fin du PDF absente")
    with pymupdf.open(fichier) as document:
        exiger(not document.is_repaired and 0 < len(document) <= 100, "PDF incomplet ou réparé")
        textes, cibles = [], []
        for i, page in enumerate(document, 1):
            t = "\n".join(filter(None, map(normal, page.get_text().splitlines())))
            t = re.sub(rf"^{i} / {len(document)}\s+Issou\.AI\s+", "", t).strip()
            exiger(t, f"Page {i} vide")
            textes.append(t)
            cibles.extend(lien.get("uri") for lien in page.get_links())
    # Une URL à cheval sur deux lignes peut donner deux zones cliquables.
    # Certains PDF de test sont du texte seul, sans aucune annotation.
    if cibles:
        exiger([url for url, _ in groupby(cibles)] == [url for url, _ in groupby(liens)],
               "Cibles PDF différentes des références Markdown")
    texte = re.sub(r"^Issou\.AI\s+Qwen [^/]+ / \d{2}/\d{2}/\d{4}\s+", "", "\n".join(textes))
    corps, sep, refs = texte.partition(SOURCES)
    if sep:
        # Le navigateur numérote la liste des références lors de l'impression.
        refs = re.sub(r"(?:^| )\d+\. ", " ", adresses_imprimees(refs, liens))
    return " ".join((corps, sep, refs)), len(textes)


def verifier(md):
    fichiers = [md.with_suffix("." + ext) for ext in ("md", "html", "pdf")]
    for f in fichiers:
        exiger(f.is_file() and 0 < f.stat().st_size <= 64 * 1024**2, f"{f.name} absent, vide ou trop grand")
    texte = md.read_text(encoding="utf-8-sig")
    corps, lignes, liens = markdown(texte)
    exiger(corps, "Rapport vide")
    if texte.startswith("# " + TITRE + "\n"):
        exiger(lignes == TABLEAU * 12, "Les douze tableaux attendus ne concordent pas")
        exiger(re.findall(r"Chapitre (\d+) · Mesure et précision", corps)
               == [str(i) for i in range(1, 13)], "Chapitres manquants ou désordonnés")
        exiger(corps.count("Les mesures du jour confirment les écarts.") == 12, "Texte incomplet")
        exiger(corps.count("return c * 9 / 5 + 32") == 12, "Exemples Python incomplets")
    page = Article()
    page.feed(fichiers[1].read_text(encoding="utf-8-sig"))
    page.close()
    comparer(corps, "".join(page.texte), "HTML")
    exiger(lignes == list(map(tuple, page.lignes)), "Cellules HTML différentes")
    exiger(liens == page.liens, "Cibles HTML différentes des références Markdown")
    imprime, pages = pdf(fichiers[2], liens)
    comparer(corps, imprime, "PDF")
    return {"rapport": md.stem, "pages": pages, "lignes_de_tableau": len(lignes),
            "references": len(liens), "caracteres": len(corps)}


def diagnostic(dossier):
    exiger(dossier.name.startswith("app-"), "Profil de diagnostic attendu")
    resultat = json.loads((dossier / "resultat.json").read_text(encoding="utf-8-sig"))
    exiger(resultat.get("ok") is True, "Diagnostic non validé")
    documents = dossier / "Documents"
    rapports = sorted({f.with_suffix(".md") for f in documents.glob("*/*/Issou-*")
                       if f.suffix in (".pdf", ".md", ".html")})
    exiger(rapports, "Aucun rapport exporté")
    return [verifier(f) for f in rapports]


class Rapports(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.md = Path(tmp.name) / "Issou-essai-v1.md"
        self.html = self.md.with_suffix(".html")
        self.pdf = self.md.with_suffix(".pdf")
        # Exemple inspiré de reports.rs, avec une citation et une URL hors réseau.
        self.md.write_text("# Mesure en été\n\nMesure vérifiée [1].\n\n| Élément | Valeur |\n|---|---|\n"
                           "| Hauteur | 330 m |\n\n## Sources consultées\n\n"
                           "[1] Référence témoin · page lue  \nhttps://exemple.fr/tour\n", "utf8")
        self.html.write_text("<main><h1>Mesure en été</h1><article><p>Mesure vérifiée [1].</p>"
                             "<table><tr><th>Élément</th><th>Valeur</th></tr>"
                             "<tr><td>Hauteur</td><td>330 m</td></tr></table></article>"
                             "<h2>Sources consultées</h2><ol><li><b>Référence témoin</b> · page lue"
                             '<br><a href="https://exemple.fr/tour">https://exemple.fr/tour</a>'
                             "</li></ol></main>", "utf8")
        self.imprimer("330 m")

    def imprimer(self, valeur, adresse="https://exemple.fr/tour", cibles=()):
        with pymupdf.open() as doc:
            p = doc.new_page()
            p.insert_text((48, 70), "Mesure en été\nMesure vérifiée [1].\nÉlément Valeur\nHauteur " + valeur
                          + "\nSources consultées\n1. Référence témoin · page lue\n" + adresse)
            for fragment, cible in zip(adresse.splitlines(), cibles):
                p.insert_link({"kind": pymupdf.LINK_URI, "from": p.search_for(fragment)[-1],
                               "uri": cible})
            doc.save(self.pdf)

    def test_trois_formats(self):
        self.assertEqual(verifier(self.md)["references"], 1)

    def test_adresse_pdf_sur_deux_lignes_avec_deux_zones_cliquables(self):
        cible = "https://exemple.fr/tour"
        self.imprimer("330 m", "https://exemple.fr/\ntour", (cible, cible))
        self.assertEqual(verifier(self.md)["references"], 1)

    def test_adresse_pdf_modifiee_ou_espace_insere(self):
        for adresse in ("https://exemple.fr/\ntours", "https://exemple.fr/to ur"):
            with self.subTest(adresse=adresse):
                self.imprimer("330 m", adresse)
                with self.assertRaisesRegex(ValueError, "PDF · différence"):
                    verifier(self.md)

    def test_adresse_pdf_exacte_mais_seconde_cible_modifiee(self):
        self.imprimer("330 m", "https://exemple.fr/\ntour",
                      ("https://exemple.fr/tour", "https://exemple.fr/ailleurs"))
        with self.assertRaisesRegex(ValueError, "Cibles PDF"):
            verifier(self.md)

    def test_erreur_tableau_pdf(self):
        self.imprimer("303 m")
        with self.assertRaisesRegex(ValueError, "PDF · différence"):
            verifier(self.md)

    def test_accents_et_lien(self):
        initial = self.html.read_text("utf8")
        for copie in (initial.replace("vérifiée", "verifiee"), initial.replace('href="https', 'href="http')):
            self.html.write_text(copie, "utf8")
            with self.assertRaises(ValueError):
                verifier(self.md)

    def test_export_vide_ou_interrompu(self):
        self.pdf.write_bytes(self.pdf.read_bytes()[:-12])
        with self.assertRaisesRegex(ValueError, "Fin du PDF"):
            verifier(self.md)
        self.html.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "vide"):
            verifier(self.md)


if __name__ == "__main__":
    if len(sys.argv) > 1 and not sys.argv[1].startswith("-"):
        for arg in sys.argv[1:]:
            print(json.dumps(diagnostic(Path(arg)), ensure_ascii=False))
    else:
        unittest.main()
