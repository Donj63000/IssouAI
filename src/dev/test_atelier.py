"""Contrôles géométriques indépendants de la fenêtre Tk."""
import unittest
from math import hypot, tau
from main import creer_piece
from atelier3d import Piece


class TestPiece(unittest.TestCase):
    def test_volume_et_relief(self):
        piece = creer_piece()
        sommets = piece.camera(0, 0, 0)
        for axe in zip(*sommets):
            self.assertGreater(max(axe) - min(axe), 1.5)
        if piece.objet == "vis":
            # En vue de profil, l'axe de la pièce est horizontal.
            tete = [hypot(y, z) for x, y, z in sommets if x < -2.35]
            filet = [hypot(y, z) for x, y, z in sommets if abs(x) < 1.9]
            self.assertGreater(max(tete), max(filet))
            self.assertGreater(max(filet) - min(filet), .15)
            cretes = [x for x, y, z in sommets if abs(x) < 2 and abs(y) < 1e-8 and z < -.75]
            self.assertTrue(any(abs(x + piece.pas - u) < 1e-8 for x in cretes for u in cretes))

    def test_mouvement(self):
        piece = creer_piece()
        self.assertNotEqual(piece.camera(0), piece.camera(.13))
        if piece.mouvement == "vissage":
            angle, avance, _ = piece.pose(tau)
            self.assertAlmostEqual(angle, tau)
            self.assertAlmostEqual(avance, 5.4 / piece.tours)
            self.assertAlmostEqual(piece.pose(-tau)[1], -piece.pas)
            # La cadence s'observe sur les sommets transformés et sur le temps,
            # pas uniquement dans les paramètres de la scène.
            periode = 60 / piece.vitesse
            debut = piece.camera(0, 0, 0)[48]
            quart = piece.camera(periode/4, 0, 0)[48]
            fin = piece.camera(periode, 0, 0)[48]
            self.assertAlmostEqual(quart[0] - debut[0], piece.pas/4)
            self.assertAlmostEqual(quart[1], -debut[2])
            self.assertAlmostEqual(fin[0] - debut[0], piece.pas)
            self.assertAlmostEqual(fin[1], debut[1])
            self.assertAlmostEqual(fin[2], debut[2])
        if piece.mouvement == "compression":
            demi_cycle = 30 / piece.vitesse
            longueur = lambda t: max(x for x, _, _ in piece.camera(t, 0, 0))
            self.assertLess(longueur(demi_cycle), longueur(0) * .75)
            self.assertAlmostEqual(longueur(2 * demi_cycle), longueur(0))

    def test_visibilite(self):
        piece = creer_piece()
        a, b = piece.projeter(0), piece.projeter(0, -.42)
        self.assertGreater(len(a), 70)
        self.assertLess(len(a), len(piece.faces))
        self.assertNotEqual(a, b)
        if piece.moderne:
            classique = Piece(piece.objet, piece.metal, piece.tours, piece.vitesse, piece.mouvement)
            self.assertEqual(piece.sommets, classique.sommets)
            self.assertNotEqual([f[1] for f in a], [f[1] for f in classique.projeter(0)])
        self.assertTrue(all(x[0] <= y[0] for x, y in zip(a, a[1:])))
        # Vérification du sens des faces conservées sur les deux vues.
        for _, _, x, y, bx, by, cx, cy, dx, dy in a + b:
            self.assertGreater((cx-x)*(dy-by) - (cy-y)*(dx-bx), 0)

    def test_limites(self):
        with self.assertRaises(ValueError):
            Piece("vis", "acier", 0, 48, "vissage")
        with self.assertRaises(ValueError):
            Piece("ressort", "cuivre", 10, 0, "compression")


if __name__ == "__main__":
    unittest.main()
