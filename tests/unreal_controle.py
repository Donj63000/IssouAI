"""Parcours réel dans un projet Unreal strictement réservé aux essais, sans enregistrer le niveau."""
import importlib.util
import json
from pathlib import Path
import tempfile
import time
import shutil
import os
import unreal as ue

ROOT = Path(__file__).resolve().parents[1]
projet = Path(ue.Paths.convert_relative_path_to_full(ue.Paths.get_project_file_path())).resolve()
assert projet == (ROOT / "target/essai-ue/IssouEssai.uproject").resolve(), projet
spec = importlib.util.spec_from_file_location("issou_unreal", ROOT / "integrations/unreal/issou_unreal.py")
u = importlib.util.module_from_spec(spec)
spec.loader.exec_module(u)
canal = u.canal
base = Path(tempfile.mkdtemp(dir=projet.parent))
session = canal.Session(u.Unreal(), base)
ue.log("ISSOU_UE_API " + str([x for x in dir(ue.InterchangeManager) if "manager" in x or "source" in x]))
if hasattr(ue,"GLTFMaterialBakeMode"):
    ue.log("ISSOU_GLTF_API " + str([x for x in dir(ue.GLTFMaterialBakeMode) if x.isupper()]))


def requete(op, **infos):
    key = canal.identifiant()
    transfer = session.path / key
    if op == "apply":
        transfer.mkdir()
        if "source" in infos:
            chemin = Path(os.environ["ISSOU_TEST_TOUR"]) / "scene.glb"
            shutil.copyfile(chemin, transfer / "source.glb")
            infos["file_sha"] = canal.hashlib.sha256(chemin.read_bytes()).hexdigest()
    resultat = session.handle(dict(id=key,session=session.id,token=session.token,
        expires=time.time()+40,protocol=1,op=op,**infos))
    if op == "apply":
        resultat["dossier"] = transfer
    return resultat


def approuver(actions):
    rev = requete("inspect")["revision"]
    extra = {}
    if actions[0]["kind"] == "import_glb":
        extra["file_sha"] = canal.hashlib.sha256((Path(os.environ["ISSOU_TEST_TOUR"]) / "scene.glb").read_bytes()).hexdigest()
    return dict(revision=rev,ticket=requete("preview",revision=rev,actions=actions,**extra)["ticket"])


def action(kind, v=None, n=0, label=""):
    return dict(kind=kind, target=n, label=label, values=v or [])


acteurs = u.acteurs()
lampes = [acteurs.spawn_actor_from_class(ue.PointLight,ue.Vector(100*i,0,300)) for i in range(3)]
acteurs.set_selected_level_actors(lampes)
assert all(lampes) and all(o in acteurs.get_all_level_actors() for o in lampes), lampes
if not u.selection() and "-run=pythonscript" in ue.SystemLibrary.get_command_line().lower():
    # Le mode sans interface n’a pas de sélection graphique. Je ne remplace que cet état de l’interface.
    ue.log("ISSOU_SELECTION_SANS_INTERFACE")
    class SansInterface:
        def __init__(self):
            self.choix = lampes
        def get_selected_level_actors(self):
            return self.choix
        def set_selected_level_actors(self, choix):
            self.choix = choix
        def __getattr__(self, attr):
            return getattr(acteurs_reels, attr)
    acteurs_reels = acteurs
    acteurs = SansInterface()
    u.acteurs = lambda: acteurs
assert len(u.selection()) == 3, u.selection()
actions = [action("energy", [1700 + 100*i], i+1) for i in range(3)]
actions.extend(action("tint", [1,.75,.45], i+1) for i in range(3))
avant = requete("inspect")
ticket = approuver(actions)
assert avant == requete("inspect")
acteurs.set_selected_level_actors(lampes[:2])
try:
    requete("apply",**ticket)
    raise AssertionError("Sélection différente acceptée")
except ValueError:
    pass
acteurs.set_selected_level_actors(lampes)
assert avant == requete("inspect")
requete("cancel",ticket=ticket["ticket"])
try:
    requete("apply",**ticket)
    raise AssertionError("Ticket annulé accepté")
except PermissionError:
    pass
res = requete("apply",**approuver(actions))
assert len(res["objects"]) == 3
apres = requete("inspect")
assert [x["energy"] for x in apres["selection"]] == [1700,1800,1900]
assert all(abs(x["color"][1]-.75)<.01 for x in apres["selection"])
ue.log("ISSOU_LUMIERES_OK")
r = requete("apply",**approuver([action("box",[1,2,3,.4,.5,.7,.5,.6,.7],label="Cube de contrôle")]))
assert len(r["objects"])==1
cube = u.selection()[0]
matiere = u.maillage(cube).get_material(0)
requete("apply",**approuver([action("move",[.2,.3,.4],1),action("material",[1.,0.,.03],1),
                             action("rotate",[0.,0.,20.],1),action("scale",[2.,1.,1.],1)]))
cube_info = requete("inspect")["selection"][0]
ue.log("ISSOU_CUBE " + str(cube_info))
assert cube_info["location"] == [1.2,2.3,3.4] and cube_info["scale"] == [.8,.5,.7]
assert u.maillage(cube).get_material(0) != matiere
assert abs(cube_info["rotation"][2]-20)<.01
export = requete("apply",**approuver([action("export_glb")]))
assert (export["dossier"] / "scene.glb").read_bytes()[:4] == b"glTF"
ue.log("ISSOU_EXPORT_OK")
importation = requete("apply",source=True,**approuver([action("import_glb")]))
tour = requete("inspect")
(projet.parent / "tour.json").write_text(json.dumps(tour,ensure_ascii=False,indent=2),encoding="utf-8")
objets = tour["selection"]
ue.log("ISSOU_TOUR " + str(len(objets)) + str([x["name"] for x in objets])[:380])
assert cube_info == u.etat(cube)
assert len(objets) >= 25
faitage = next(x for x in objets if x["name"].startswith("Faitage"))
assert abs(faitage["location"][2]-5.55)<.01, faitage
assert abs(faitage["size"][2]-.16)<.02, faitage
assert any(abs(n-3.3)<.03 for n in faitage["size"][:2]), faitage
assert len({m for x in objets for m in x.get("materials",[]) if m and m.startswith("/Game/IssouAI/")})>=3
assert all(abs(x["location"][2]-5.1)<.01 for x in objets if x["name"].startswith("Toiture"))
assert abs(max(x["location"][2] for x in objets if x["name"].startswith("Pilier"))-1.52)<.02
par_nom = {o["name"]:o for o in objets}
assert abs(par_nom["Toiture1"]["rotation"][1]+29)<.05
assert abs(par_nom["Toiture-1"]["rotation"][1]-29)<.05
assert par_nom["Pilier0"]["location"] == [-1.,1.,1.52]
assert par_nom["Pilier3"]["location"] == [1.,-1.,1.52]
session.close()
ue.log("ISSOU_UNREAL_OK")
