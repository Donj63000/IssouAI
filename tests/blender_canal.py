"""Vérification du canal depuis Rust dans une vraie session Blender hors écran."""
import importlib.util
import sys
import time
from pathlib import Path
import bpy

ROOT = Path(__file__).resolve().parents[1]
DOSSIER = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
assert bpy.app.background and DOSSIER.parent == (ROOT / "target/test-scene").resolve()
spec = importlib.util.spec_from_file_location("issou_blender", ROOT / "integrations/blender/issou_blender.py")
outil = importlib.util.module_from_spec(spec)
spec.loader.exec_module(outil)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=1,location=(1,2,3))
cube=bpy.context.active_object
cube.name="Cube étalon"
session=outil.canal.Session(outil.Blender(),DOSSIER / "Passerelles")
fin=time.monotonic()+80
while not session.closed and time.monotonic()<fin:
    session.tick()
    time.sleep(.04)
assert session.closed and len(bpy.context.scene.objects)==2
assert cube.location[:]==(1.,2.,3.)
print("ISSOU_ECHANGE_OK")
