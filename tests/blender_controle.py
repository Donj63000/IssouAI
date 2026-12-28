"""Vérification en arrière-plan sur une scène vierge, jamais dans une session existante."""
import sys
import importlib.util
from pathlib import Path
import tempfile
import time
import bpy

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT / "tests"))
from scene_essai import tour

assert bpy.app.background and bpy.data.filepath == ""
spec = importlib.util.spec_from_file_location("issou_blender", ROOT / "integrations/blender/issou_blender.py")
outil = importlib.util.module_from_spec(spec)
spec.loader.exec_module(outil)
canal = outil.canal
base = ROOT / "target" / "test-scene"
base.mkdir(parents=True,exist_ok=True)
sortie = Path(tempfile.mkdtemp(dir=base))
print("Sortie", sortie)
canal.ecrire(sortie / "commande.json", {"actions":tour()})
outil.atelier(sortie / "commande.json")
glb=(sortie / "scene.glb").read_bytes()
assert glb[:4] == b"glTF" and len(glb)==int.from_bytes(glb[8:12],"little")
assert (sortie/"scene.blend").stat().st_size>50000
assert (sortie/"apercu.png").stat().st_size>20000
bpy.ops.wm.read_factory_settings(use_empty=True)
adapter=outil.Blender()
adapter.apply(tour(),sortie)
obj=bpy.data.objects["Pilier0"]
ref=bpy.data.objects["Pilier1"]
ref.data=obj.data
old=ref.active_material
obj.select_set(True)
session=canal.Session(adapter,sortie)
def demande(op,**extra):
    i=canal.identifiant()
    data={"id":i,"op":op,"session":session.id,"token":session.token,"protocol":1,"expires":int(time.time())+15,**extra}
    if op=="apply":(session.path/i).mkdir()
    canal.ecrire(session.path/(i+".ask"),data)
    session.tick()
    return canal.lire(session.path/(i+".reply"))
s=demande("inspect")["data"]
assert s["selection"][0]["name"]=="Pilier0" and len(s["selection"])==1
ops=[dict(kind="material",label="bleu",target=1,values=[.1,.2,.7])]
def apercu():
    return demande("preview",revision=s["revision"],actions=ops)["data"]["ticket"]
t=apercu()
assert obj.active_material==old
assert demande("cancel",ticket=t)["ok"]
assert not demande("apply",ticket=t,revision=s["revision"])["ok"]
t=apercu()
ref.select_set(True)
assert not demande("apply",ticket=t,revision=s["revision"])["ok"]
ref.select_set(False)
assert obj.active_material==old
t=apercu()
r=demande("apply",ticket=t,revision=s["revision"])
assert r["ok"],r
assert obj.active_material!=old and ref.active_material==old
assert not demande("apply",ticket=t,revision=s["revision"])["ok"]
assert not demande("inspect",token="0"*64)["ok"]
assert not demande("exec")["ok"]
session.close()
assert not (session.path/"session.json").exists()
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(sortie/"scene.glb"))
assert bpy.data.objects.get("Pilier0") and len(bpy.data.objects)>=len(tour())-1
assert abs(bpy.data.objects["Faitage"].location.z-5.55)<.02
assert bpy.data.objects["Terrasse"].active_material
print("ISSOU_BLENDER_OK",len(bpy.data.objects),len(glb),sortie)
