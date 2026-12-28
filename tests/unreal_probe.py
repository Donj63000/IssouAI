"""Contrôle des capacités de l’éditeur installé sur un projet vierge."""
import unreal
import json
from pathlib import Path
assert unreal.Paths.get_project_file_path().endswith("IssouEssai.uproject")
infos={}
for name in ["EditorActorSubsystem","InterchangeManager","ImportAssetParameters","InterchangeGenericAssetsPipeline","GLTFExporter","GLTFExportOptions","EditorLevelLibrary","MaterialEditingLibrary","PointLightComponent","ScopedEditorTransaction","EditorAssetSubsystem"]:
    cl=getattr(unreal,name,None)
    if cl is None:
        infos[name]=None
        continue
    infos[name]=[m for m in dir(cl) if any(s in m for s in ("import","export","actor","material","light","intensity","world","cancel"))]
    for key in ["export_to_gltf","scripted_import_scene","import_scene","scripted_import_scene_async","set_light_color","get_actor_bounds","get_editor_world"]:
        if hasattr(cl,key):
            infos[name+"."+key]=getattr(cl,key).__doc__
for cls in ["ImportAssetParameters","InterchangeGenericAssetsPipeline","GLTFExportOptions"]:
    if hasattr(unreal,cls):
        infos[cls+"Doc"]=getattr(unreal,cls).__doc__
try:
    e=unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    world=unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).get_editor_world()
    infos["world"]=str(world)
    infos["actors"]=len(e.get_all_level_actors())
except Exception as exc:
    infos["err"]=str(exc)
path=Path(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_dir())) / "capacites.json"
path.write_text(json.dumps(infos,indent=2),encoding="utf-8")
unreal.log("ISSOU_UE_PROBE_OK")
