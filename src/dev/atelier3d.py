"""Atelier 3D d’Issou.AI. La géométrie et la projection restent utilisables sans fenêtre."""
from math import cos, sin, tau, pi, sqrt
from time import perf_counter

METAUX = {
    "acier": (166, 188, 219), "cuivre": (234, 133, 87),
    "or": (241, 184, 83), "bleu": (66, 156, 229),
    "rouge": (233, 81, 65), "vert": (61, 190, 160),
}
FOND = "#0b111c"
CLAIR = "#edf3ff"
DOUX = "#a1b3c9"
ACCENT = "#ff946c"


def cercle(rayon, z, n):
    return [(rayon * cos(tau * i / n), rayon * sin(tau * i / n), z, 0) for i in range(n)]


class Piece:
    def __init__(self, objet, metal, tours, vitesse, mouvement, curseur=False, moderne=False):
        if objet not in ("vis", "ressort") or metal not in METAUX:
            raise ValueError("Objet ou métal inconnu")
        if not (4 <= tours <= 16 and 5 <= vitesse <= 240):
            raise ValueError("Entre 4 et 16 spires et entre 5 et 240 tr/min")
        if mouvement not in ("rotation", "vissage" if objet == "vis" else "compression"):
            raise ValueError("Mouvement incompatible avec la pièce")
        self.objet, self.metal = objet, metal
        self.curseur, self.moderne = curseur, moderne
        self.tours, self.vitesse, self.mouvement = tours, vitesse, mouvement
        self.pas = 5.4 / tours
        self.sommets, self.faces = [], []
        if objet == "vis":
            self._vis()
        else:
            self._ressort()

    def _relier(self, anneaux, matiere=0):
        """Chaque nouvelle section partage son bord avec la précédente."""
        n = len(anneaux[0])
        base = len(self.sommets)
        self.sommets.extend(anneaux[0])
        for anneau in anneaux[1:]:
            self.sommets.extend(anneau)
            for i in range(n):
                j = (i + 1) % n
                self.faces.append((base + i, base + j, base + j + n, base + i + n, matiere))
            base += n

    def _vis(self):
        # Tête cylindrique chanfreinée et empreinte hexagonale creuse.
        n = 48

        def six_pans(r, z):
            a = cercle(r, z, 6)
            rang = []
            for i in range(6):
                x, y = a[i][:2]
                u, v = a[(i + 1) % 6][:2]
                for j in range(n // 6):
                    k = j * 6 / n
                    rang.append((x + k * (u - x), y + k * (v - y), z, 0))
            return rang

        self._relier([cercle(0, -2.80, n), six_pans(.61, -2.80), six_pans(.61, -3.27)], 1)
        self._relier([six_pans(.61, -3.27), six_pans(.68, -3.34),
                      cercle(1.05, -3.34, n), cercle(1.16, -3.24, n),
                      cercle(1.16, -2.57, n), cercle(1.09, -2.50, n),
                      cercle(1.09, -2.45, n), cercle(1.16, -2.39, n),
                      cercle(1.16, -2.33, n), cercle(1.06, -2.23, n),
                      cercle(.63, -2.23, n), cercle(.57, -2.14, n)])
        # Le rayon et la cote axiale suivent la même hélice. Les deux lèvres
        # du filet ont des pentes opposées et la pointe est conique.
        n = 36
        profils = [(0, .57), (.18, .57), (.53, .78), (.64, .78)]

        def section(k):
            a = tau * k / n
            points = []
            for tour in range(-1, self.tours + 1):
                for f, r in profils:
                    z = min(3.26, max(-2.14, -2.14 + (tour + k / n + f) * self.pas))
                    rayon = r * min(1., (3.26 - z) / .86)
                    points.append((rayon * cos(a), rayon * sin(a), z, 0))
            return points

        debut = len(self.sommets)
        sections = [section(k) for k in range(n + 1)]
        m = len(sections[0])
        for ligne in sections:
            self.sommets.extend(ligne)
        for k in range(n):
            for j in range(m - 1):
                u = debut + k * m + j
                self.faces.append((u, u + m, u + m + 1, u + 1, 0))

    def _ressort(self):
        # Le fil a une section circulaire. J'applique la compression aux
        # centres des spires pour préserver l'épaisseur du fil.
        nb = self.tours * 32
        rayon = min(.15, self.pas * .23)
        n = 10
        anneaux = []
        for i in range(nb + 1):
            t = i / nb
            a = tau * self.tours * t
            x, y, z = cos(a), sin(a), 5.4 * (t - .5)
            anneau = []
            for j in range(n):
                b = -tau * j / n
                r = .94 + rayon * cos(b)
                anneau.append((r * x, r * y, rayon * sin(b), z))
            anneaux.append(anneau)
        debut = [(1, 0, 0, -2.7)] * n
        fin = [(1, 0, 0, 2.7)] * n
        self._relier([debut] + anneaux + [fin])

    def pose(self, angle):
        """Rotation, déplacement axial et longueur relative à un angle moteur donné."""
        if self.mouvement == "compression":
            return 0., 0., .78 + .22 * cos(angle)
        if self.mouvement == "vissage":
            return angle, self.pas * angle / tau, 1.
        return angle, 0., 1.

    def etat(self, secondes):
        a = secondes * self.vitesse * tau / 60
        if self.mouvement == "vissage":
            # La vitesse nominale est tenue sur au moins un tour complet.
            # J'adoucis seulement les changements de sens en bout de course.
            limite = max(1.28, 1. / self.pas)
            phase = (a / tau + limite) % (4 * limite)
            tours = limite - abs(phase - 2 * limite)
            marge = .20
            reste = limite - abs(tours)
            if reste < marge:
                extremite = limite - marge / 2 - reste * reste / (2 * marge)
                tours = extremite if tours > 0 else -extremite
            a = tau * tours
        return self.pose(a)

    def camera(self, secondes, inclinaison=.42, pente=-.36):
        """La profondeur est positive vers l'observateur. Je conserve les trois coordonnées."""
        angle, decalage, compression = self.etat(secondes)
        ca, sa = cos(angle), sin(angle)
        ci, si = cos(inclinaison), sin(inclinaison)
        cp, sp = cos(pente), sin(pente)
        monde = []
        for x, y, z, centre in self.sommets:
            axe = z + decalage + centre * compression
            u, v = ca * x - sa * y, sa * x + ca * y
            h = -si * u + ci * axe
            monde.append((cp * h - sp * v, sp * h + cp * v, -ci * u - si * axe))
        return monde

    def projeter(self, secondes, inclinaison=.42, pente=-.36):
        """Projection orthographique. Les faces visibles sont peintes du fond vers l'avant."""
        sommets = self.camera(secondes, inclinaison, pente)
        tons = (BROSSE if self.moderne else PALETTES)[self.metal]
        visibles = []
        for a, b, c, d, mat in self.faces:
            x, y, z = sommets[a]
            bx, by, bz = sommets[b]
            cx, cy, cz = sommets[c]
            dx, dy, dz = sommets[d]
            # Le produit vectoriel des diagonales donne la normale du quadrilatère.
            u, v, w = cx - x, cy - y, cz - z
            p, q, r = dx - bx, dy - by, dz - bz
            nz = u * q - v * p
            if nz <= 1e-10:
                continue
            nx, ny = v * r - w * q, w * p - u * r
            norme = 1. / sqrt(nx * nx + ny * ny + nz * nz)
            nx, ny, nz = nx * norme, ny * norme, nz * norme
            # Une source large au-dessus, un reflet oblique et un contre-jour.
            cle = max(0., -.32 * nx + .78 * ny + .53 * nz)
            bord = max(0., .46 * nx - .85 * ny + .22 * nz)
            reflet = max(0., -.14 * nx + .47 * ny + .87 * nz) ** 36
            lueur = .19 + .56 * cle + .24 * bord + .20 * (1 - nz) ** 3 + .58 * reflet
            if self.moderne:
                # Deux bandes de réflexion suivent la normale de la surface.
                ruban = max(0., .20 * nx - .53 * ny + .823 * nz) ** 54
                chant = max(0., .52 * nx + .80 * ny + .29 * nz) ** 15
                lueur = .12 + .89 * lueur + .37 * chant + .74 * ruban + .11 * (1 - nz)
            if mat:
                lueur *= .34
            couleur = tons[min(399, int(255 * lueur))]
            visibles.append(((z + bz + cz + dz) * .25, couleur, x, y, bx, by, cx, cy, dx, dy))
        visibles.sort(key=lambda face: face[0])
        return visibles


def palette(rgb):
    def canal(c, lumiere):
        return min(255, int(c * min(1., lumiere) + 188 * max(0., lumiere - 1)))
    return ["#%02x%02x%02x" % tuple(canal(c, i / 255) for c in rgb) for i in range(400)]


PALETTES = {nom: palette(rgb) for nom, rgb in METAUX.items()}


def brosse(rgb):
    """Les ombres reprennent le bleu du studio. Le reflet reste blanc chaud."""
    resultat = []
    for i in range(400):
        intensite = min(1., i / 230)
        brillant = min(1., max(0., (i - 224) / 158))
        tons = []
        for canal, nuit, eclat in zip(rgb, (8, 24, 45), (255, 249, 235)):
            couleur = nuit * (1 - intensite) + canal * intensite
            tons.append(round(couleur * (1 - brillant) + eclat * brillant))
        resultat.append("#%02x%02x%02x" % tuple(tons))
    return resultat


BROSSE = {nom: brosse(rgb) for nom, rgb in METAUX.items()}


class Atelier:
    def __init__(self, piece, verification):
        import tkinter as tk
        self.piece = piece
        self.fenetre = racine = tk.Tk()
        if verification:
            racine.withdraw()
        racine.geometry("940x640")
        racine.minsize(600, 440)
        racine.title("Issou.AI   /   Atelier 3D   ·   " + piece.objet.capitalize())
        self.nuit = "#08111f" if piece.moderne else FOND
        self.signal = "#6ce9d7" if piece.moderne else ACCENT
        panneau = "#111f34" if piece.moderne else "#141f30"
        racine.configure(bg=self.nuit)
        self.temps, self.depart = 0., perf_counter()
        self.images = 0
        self.pause = False
        self.echelle, self.inclinaison, self.pente, self.vitesse = 1., .42, -.36, 1.
        self.largeur, self.hauteur = 940, 545
        self.formes = []
        self.teintes = []
        titre = tk.Frame(racine, background=self.nuit)
        titre.pack(side="top", fill="x", padx=23, pady=(16, 5))
        tk.Label(titre, text="ISSOU   /   ATELIER 3D", font=("Segoe UI", 10, "bold"),
                 bg=self.nuit, fg=self.signal).pack(side="left")
        self.legende = tk.Label(titre, font=("Consolas", 12, "bold"), bg=self.nuit, fg=CLAIR)
        self.legende.pack(side="right")
        commandes = tk.Frame(racine, bg=panneau)
        commandes.pack(side="bottom", fill="x")
        if piece.moderne:
            tk.Frame(commandes, height=1, bg="#28415a").pack(side="top", fill="x")
        outils = tk.Frame(commandes, bg=panneau)
        outils.pack(side="bottom", fill="x", padx=12, pady=10)
        def bouton(texte, fonction, principal=False):
            fort = piece.moderne and principal
            b = tk.Button(outils, text=texte, command=fonction, font=("Segoe UI", 10, "bold"),
                          bg=self.signal if fort else "#23334b", fg=self.nuit if fort else CLAIR,
                          activebackground="#faf2db", activeforeground=self.nuit,
                          borderwidth=0, cursor="hand2", relief="flat", padx=12, pady=6)
            b.pack(side="left", padx=(0, 7))
            return b
        self.stop = bouton("Pause", self.basculer_pause, True)
        self.stop.configure(width=8)
        self.centre = bouton("Recentrer", self.recentrer)
        self.curseur = None
        if piece.curseur:
            barre = tk.Frame(commandes, bg=panneau)
            barre.pack(side="top", fill="x", padx=22, pady=(9, 0))
            tk.Label(barre, text="Vitesse", font=("Segoe UI", 10, "bold"), bg=panneau,
                     fg=CLAIR).pack(side="left", padx=(0, 14))
            self.regime = tk.IntVar(value=piece.vitesse)
            self.curseur = tk.Scale(barre, orient="horizontal", from_=5, to=240,
                                    resolution=1, variable=self.regime, showvalue=False,
                                    takefocus=True, sliderlength=21, width=13, bg=self.signal,
                                    sliderrelief="flat", troughcolor="#344a62", borderwidth=0,
                                    activebackground="#fff5df", highlightthickness=1,
                                    highlightbackground=panneau, highlightcolor=self.signal)
            self.curseur.pack(side="left", fill="x", expand=True)
            self.regime.trace_add("write", self.regler)
        else:
            bouton("−", lambda: self.accelerer(.8))
            bouton("+", lambda: self.accelerer(1.25))
        self.info = tk.Label(outils, text="Glisser pour pivoter   ·   Molette pour zoomer",
                             fg=DOUX, bg=panneau, font=("Segoe UI", 9))
        self.info.pack(side="right", padx=8)
        self.toile = tk.Canvas(racine, bg=self.nuit, highlightthickness=0)
        self.toile.pack(fill="both", expand=True)
        self.toile.bind("<Configure>", self.redimensionner)
        self.toile.bind("<ButtonPress-1>", self.ancrer)
        self.toile.bind("<B1-Motion>", self.pivoter)
        self.toile.bind("<MouseWheel>", self.zoomer)
        racine.bind("<Escape>", lambda e: racine.destroy())
        # Quand un bouton a le focus, Tk gère déjà la touche Espace.
        racine.bind("<space>", lambda e: self.basculer_pause() if not isinstance(e.widget, tk.Button) else None)
        self.ancre = None
        self.accelerer(1.)

    def redimensionner(self, e):
        self.largeur, self.hauteur = e.width, e.height
        self.fond()
        self.dessiner()

    def fond(self):
        t = self.toile
        t.delete("fond")
        x, y = self.largeur / 2, self.hauteur / 2
        if self.piece.moderne:
            self.studio(x, y)
            t.tag_lower("fond")
            return
        for i in range(36, 0, -1):
            k = 36 - i
            r = i * self.largeur / 62
            couleur = "#%02x%02x%02x" % (11 + k // 3, 17 + k // 2, 28 + k * 4 // 5)
            t.create_oval(x-r, y-r*.66, x+r, y+r*.66, fill=couleur, outline="", tags="fond")
        for i in range(-10, 11):
            a = x + i * self.largeur / 24
            t.create_line(a, self.hauteur-25, a, self.hauteur-18 if i%5 else self.hauteur-13,
                          fill="#465975", tags="fond")
        t.create_text(24, 9, text=self.piece.objet.capitalize() + "  /  " + self.piece.mouvement,
                      anchor="nw", font=("Segoe UI", 16, "bold"), fill=CLAIR, tags="fond")
        t.create_text(26, 48, text=f"{self.piece.tours} spires   ·   {self.piece.metal}",
                      anchor="nw", font=("Segoe UI", 10), fill=DOUX, tags="fond")
        t.tag_lower("fond")

    def studio(self, x, y):
        t = self.toile
        # Le décor reste statique. Seul le maillage est redessiné à chaque image.
        for i in range(60, 0, -1):
            k = 60 - i
            couleur = "#%02x%02x%02x" % (8 + k // 3, 17 + k // 2, 31 + k * 2 // 3)
            r = i * self.largeur / 90
            t.create_oval(x-r, y-r*.55, x+r, y+r*.55, fill=couleur, outline="", tags="fond")
        r = min(y*.81, x*.6)
        for a in range(0, 360, 5):
            u, v = cos(a*pi/180), sin(a*pi/180)
            d = 8 if not a % 30 else 3
            t.create_line(x+r*u, y+r*v, x+(r+d)*u, y+(r+d)*v,
                          fill="#446580" if d == 8 else "#233d54", tags="fond")
        for a in (15, 195):
            t.create_arc(x-r, y-r, x+r, y+r, start=a, extent=94, style="arc",
                         outline="#355470", tags="fond")
        t.create_line(24, 16, 24, 68, fill=self.signal, width=3, tags="fond")
        titre = "Vis à six pans" if self.piece.objet == "vis" else "Ressort hélicoïdal"
        t.create_text(37, 10, text=titre, anchor="nw", font=("Segoe UI", 16, "bold"),
                      fill=CLAIR, tags="fond")
        t.create_text(38, 48, text=f"{self.piece.tours} spires   ·   {self.piece.metal} brossé",
                      anchor="nw", font=("Segoe UI", 10), fill=DOUX, tags="fond")
        t.create_text(2*x-23, 2*y-19, text=self.piece.mouvement.upper(), anchor="se",
                      font=("Consolas", 10, "bold"), fill=self.signal, tags="fond")

    def dessiner(self):
        x, y = self.largeur * .5, self.hauteur * .51
        taille = min(self.largeur / 10.1, self.hauteur / 5.7) * self.echelle
        faces = self.piece.projeter(self.temps, self.inclinaison, self.pente)
        t = self.toile
        # J’envoie les coordonnées à Tk en une fois. Le cache des couleurs évite
        # de recréer les pinceaux des faces dont la lumière est inchangée.
        appel, toile = t.tk.call, str(t)
        for i, (_, couleur, a, b, c, d, e, f, g, h) in enumerate(faces):
            points = (x+a*taille, y-b*taille, x+c*taille, y-d*taille,
                      x+e*taille, y-f*taille, x+g*taille, y-h*taille)
            if i == len(self.formes):
                self.formes.append(t.create_polygon(*points, fill=couleur, outline=couleur))
                self.teintes.append(couleur)
            else:
                identifiant = self.formes[i]
                appel(toile, "coords", identifiant, *points)
                if self.teintes[i] != couleur:
                    appel(toile, "itemconfigure", identifiant, "-fill", couleur, "-outline", couleur)
                    self.teintes[i] = couleur
        for identifiant in self.formes[len(faces):]:
            t.delete(identifiant)
        del self.formes[len(faces):]
        del self.teintes[len(faces):]

    def ancrer(self, e):
        self.ancre = e.x, e.y, self.inclinaison, self.pente

    def pivoter(self, e):
        if self.ancre:
            x, y, i, p = self.ancre
            self.inclinaison = i + .009 * (e.x - x)
            self.pente = p - .009 * (e.y - y)
            self.dessiner()

    def zoomer(self, e):
        self.echelle = min(2.6, max(.45, self.echelle * (1.09 if e.delta > 0 else .92)))
        self.dessiner()

    def recadrer(self):
        self.echelle, self.inclinaison, self.pente = 1., .42, -.36

    def recentrer(self):
        self.recadrer()
        self.temps = 0.
        self.depart = perf_counter()
        self.dessiner()

    def accelerer(self, facteur):
        self.vitesse = max(.1, min(4., self.vitesse * facteur))
        self.afficher_regime()

    def regler(self, *_):
        self.vitesse = self.regime.get() / self.piece.vitesse
        self.afficher_regime()

    def afficher_regime(self):
        valeur = self.piece.vitesse * self.vitesse
        self.legende.config(text=f"{valeur:g} tr/min")

    def basculer_pause(self):
        self.pause = not self.pause
        self.depart = perf_counter()
        self.stop.config(text="Lecture" if self.pause else "Pause")

    def image(self):
        debut = perf_counter()
        if not self.pause:
            self.temps += self.vitesse * (debut - self.depart)
            self.images += 1
            self.dessiner()
        self.depart = debut
        return debut

    def avancer(self):
        debut = self.image()
        self.fenetre.after(max(1, 33-int(1000*(perf_counter()-debut))), self.avancer)

    def verifier(self):
        # Même toile et mêmes polygones qu'en lecture normale. Je contrôle aussi le relief.
        self.fond()
        traces = set()
        for instant, angle in [(0, .42), (.17, .42), (.38, -.67)]:
            self.temps, self.inclinaison = instant, angle
            self.dessiner()
            self.fenetre.update_idletasks()
            if len(self.formes) < 70 or len(self.formes) >= len(self.piece.faces):
                raise RuntimeError("Surfaces visibles incohérentes")
            traces.add(tuple(tuple(self.toile.coords(i)) for i in self.formes[:30]))
        if len(traces) != 3:
            raise RuntimeError("La projection n’a pas changé entre les trois images")
        print("Animation vérifiée · 3 images, 2 vues et", len(self.formes), "faces visibles")


def qualifier(atelier):
    """Je manipule seulement les contrôles de cette fenêtre, sans saisie globale."""
    import hashlib
    import json
    from math import atan2
    from time import sleep

    def exiger(condition, message):
        if not condition:
            raise RuntimeError(message)

    def empreinte(objet):
        return hashlib.sha256(repr(objet).encode()).hexdigest()

    p, fenetre, toile = atelier.piece, atelier.fenetre, atelier.toile
    fenetre.update()
    atelier.recentrer()
    fenetre.update()
    exiger(fenetre.winfo_viewable() and toile.winfo_width() > 200
           and len(atelier.formes) > 70, "La fenêtre est vide ou inaccessible")
    exiger(p.objet == "vis" and p.mouvement == "vissage", "Vis en translation attendue")
    for controle in [atelier.stop, atelier.centre, atelier.legende, atelier.curseur]:
        if controle is not None:
            exiger(controle.winfo_viewable() and controle.winfo_width() >= controle.winfo_reqwidth(),
                   "Commande masquée ou tronquée")

    def trace():
        return empreinte([toile.coords(i) for i in atelier.formes])

    def action_pause(etat):
        atelier.stop.invoke()
        fenetre.update()
        exiger(atelier.pause == etat, "Le bouton de pause est inactif")

    def glisser(valeur):
        barre = atelier.curseur
        x, y = barre.coords()
        cible = barre.coords(valeur)[0]
        barre.event_generate("<ButtonPress-1>", x=x, y=y)
        barre.event_generate("<B1-Motion>", x=cible, y=y, state=0x100)
        barre.event_generate("<ButtonRelease-1>", x=cible, y=y)
        fenetre.update()
        exiger(abs(barre.get() - valeur) <= 1, "Le curseur ne se déplace pas")
        return barre.get()

    def mesurer(attendu):
        # J'observe l'angle réel d'un sommet des six pans en vue de côté,
        # puis son déplacement axial et les coordonnées dessinées par Tk.
        atelier.centre.invoke()
        fenetre.update()
        debut = atelier.depart
        initial = trace()
        echantillons = []
        dernier = 0.
        angle = 0.
        position = p.camera(0, 0, 0)[48][0]
        cadence = []
        while True:
            avant = perf_counter()
            instant = atelier.image()
            fenetre.update()
            x, y, z = p.camera(atelier.temps, 0, 0)[48]
            phase = atan2(y, -z)
            angle += (phase - dernier + pi) % tau - pi
            dernier = phase
            temps = instant - debut
            echantillons.append((temps, angle, x - position))
            if len(echantillons) >= 2:
                cadence.append(temps - echantillons[-2][0])
            # Je mesure au moins trois intervalles complets, même si le premier
            # affichage de la fenêtre a pris une partie du temps de mesure.
            if temps >= .36 and (len(cadence) >= 3 or temps > 1.):
                break
            sleep(max(.002, .033 - (perf_counter() - avant)))
        exiger(len(cadence) >= 3 and max(cadence) < .20,
               f"Cadence instable. Intervalles observés en secondes : {cadence}")
        exiger(trace() != initial and angle > 0 and x > position, "Rotation ou avance absente")
        vitesse = 60 * angle / (tau * temps)
        pas = tau * (x - position) / angle
        exiger(abs(vitesse - attendu) <= max(.5, attendu*.03), "Régime réel incorrect")
        exiger(abs(pas - 5.4 / p.tours) < 1e-6, "Avance par tour incorrecte")
        return {"tr_min": round(vitesse, 3), "pas": round(pas, 6), "images": len(cadence),
                "duree": round(temps, 4), "fps": round(len(cadence) / temps, 2)}

    couleur = empreinte([toile.itemcget(i, "fill") for i in atelier.formes])
    bilan = {"geometrie": empreinte((p.sommets, p.faces)), "materiau": couleur,
             "fond": toile.cget("bg"), "faces": len(atelier.formes),
             "initial": mesurer(p.vitesse), "curseur": []}
    action_pause(True)
    arret = trace()
    depart = atelier.temps
    if p.curseur:
        lent = glisser(30)
    sleep(.10)
    atelier.image()
    fenetre.update()
    exiger(atelier.temps == depart and arret == trace(), "Déplacement en pause")
    action_pause(False)
    if p.curseur:
        bilan["curseur"].append(mesurer(lent))
        rapide = glisser(110)
        bilan["curseur"].append(mesurer(rapide))
    else:
        atelier.image()
        fenetre.update()
        exiger(atelier.temps > depart and arret != trace(), "La reprise est bloquée")
    bilan["pause"] = True
    print("ISSOU_ATELIER " + json.dumps(bilan, ensure_ascii=True))


def lancer(piece, verification=False, apercu=False, qualification=False):
    atelier = Atelier(piece, verification)
    if qualification:
        try:
            qualifier(atelier)
        finally:
            atelier.fenetre.destroy()
    elif verification:
        try:
            atelier.verifier()
        finally:
            atelier.fenetre.destroy()
    else:
        if apercu:
            atelier.fenetre.after(20000, atelier.fenetre.destroy)
        debut = perf_counter()
        atelier.avancer()
        atelier.fenetre.mainloop()
        if apercu:
            duree = perf_counter() - debut
            print(f"Aperçu terminé · {atelier.images} images · {duree:.1f} s · {atelier.images / duree:.1f} images/s")
