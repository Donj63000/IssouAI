"""J'exerce le canal réellement embarqué par les deux éditeurs, sans ouvrir de scène."""
import tempfile
import time
import unittest

from integrations.commun import canal


class Editeur:
    capabilities = {"move"}
    version = "test"
    objet = "A"
    appels = 0
    panne = False

    def __init__(self, nom):
        self.name = nom

    def project(self):
        return "Projet isolé"

    def snapshot(self):
        return {"selection": [{"name": self.objet}], "count": 1}

    def validate(self, actions):
        pass

    def apply(self, actions, out):
        self.appels += 1
        if self.panne:
            raise RuntimeError("Échec du déplacement")
        return {"objects": [self.objet]}


class TestCanal(unittest.TestCase):
    def echange(self, op, **options):
        s = self.session
        cle = canal.identifiant()
        if op == "apply":
            (s.path / cle).mkdir()
        request = dict(id=cle, session=s.id, protocol=canal.VERSION, token=s.token,
                       expires=int(time.time()) + 30, op=op, **options)
        canal.ecrire(s.path / (cle + ".ask"), request)
        s.tick()
        return canal.lire(s.path / (cle + ".reply"))

    def test_refus_ou_panne_sans_rejeu(self):
        for nom in ("Blender", "Unreal"):
            for cas in ("sélection", "expiration", "panne", "succès"):
                with self.subTest(nom=nom, cas=cas), tempfile.TemporaryDirectory() as dossier:
                    editor = Editeur(nom)
                    self.session = canal.Session(editor, dossier)
                    revision = self.echange("inspect")["data"]["revision"]
                    actions = [dict(kind="move", target=1, values=[1, 0, 0], label="")]
                    ticket = self.echange("preview", revision=revision, actions=actions)["data"]["ticket"]
                    if cas == "expiration":
                        slot = self.session.pending[ticket]
                        self.session.pending[ticket] = (time.monotonic() - 1, *slot[1:])
                    elif cas == "sélection":
                        editor.objet = "B"
                    elif cas == "panne":
                        editor.panne = True
                    reply = self.echange("apply", ticket=ticket, revision=revision)
                    if cas == "succès":
                        self.assertTrue(reply["ok"])
                    else:
                        self.assertFalse(reply["ok"])
                        self.assertEqual(reply.get("phase"), "apply" if cas == "panne" else "before")
                    editor.objet = "A"
                    again = self.echange("apply", ticket=ticket, revision=revision)
                    self.assertFalse(again["ok"])
                    self.assertEqual(editor.appels, int(cas in ("succès", "panne")))
                    self.session.close()
