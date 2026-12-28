"""Point d’entrée chargé par Unreal dans le seul projet jetable IssouLiaison."""
import os
import time
import runpy
from pathlib import Path
import unreal as ue
base = Path(os.environ["ISSOU_BRIDGE_TEST"]).resolve()
project = Path(ue.Paths.convert_relative_path_to_full(ue.Paths.get_project_file_path())).resolve()
assert project == base / "IssouLiaison.uproject" and base.name=="essai-ue"
folder = Path(__file__).resolve().parent
assert folder.parent==base and folder.name.startswith("Connexion ")
adapter = base.parents[1] / "integrations/unreal/issou_unreal.py"
actors=ue.get_editor_subsystem(ue.EditorActorSubsystem)
lamps=[actors.spawn_actor_from_class(ue.PointLight,ue.Vector(100*i,0,350)) for i in range(3)]
actors.set_selected_level_actors(lamps)
assert len(actors.get_selected_level_actors())==3
previous=os.environ["LOCALAPPDATA"]
try:
    os.environ["LOCALAPPDATA"]=str(folder)
    env=runpy.run_path(str(adapter),run_name="__main__")
finally:
    os.environ["LOCALAPPDATA"]=previous
start=time.monotonic()
def verifier(delta):
    if env["_session_issou"].closed or time.monotonic()-start>65:
        ue.unregister_slate_post_tick_callback(handle)
        valeurs=sorted(env["etat"](o)["energy"] for o in lamps)
        if valeurs==[1300,1400,1500]:
            (folder/"confirme.txt").write_text("OK",encoding="utf-8")
        ue.SystemLibrary.quit_editor()
handle=ue.register_slate_post_tick_callback(verifier)
ue.log("ISSOU_LIAISON_LANCEE")
