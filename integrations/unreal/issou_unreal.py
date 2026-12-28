"""Connecteur Unreal Editor. Les opérations sont exécutées sur le fil de l’éditeur, sans sauvegarde du niveau."""
import importlib.util
import sys
import time
from pathlib import Path
import unreal as ue

BASE = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("issou_canal", BASE / "commun" / "canal.py")
canal = importlib.util.module_from_spec(spec)
spec.loader.exec_module(canal)

MAILLAGES = {"box": "Cube", "sphere": "Sphere", "cone": "Cone", "cylinder": "Cylinder"}
LAMPES = {"point": ue.PointLight, "spot":ue.SpotLight, "sun":ue.DirectionalLight, "area":ue.RectLight}


def niveau():
    world = ue.get_editor_subsystem(ue.UnrealEditorSubsystem).get_editor_world()
    if not world:
        raise RuntimeError("Ouvrez un niveau modifiable dans Unreal Editor.")
    return world


def acteurs():
    return ue.get_editor_subsystem(ue.EditorActorSubsystem)


def selection():
    return sorted(acteurs().get_selected_level_actors(), key=lambda o: o.get_path_name())


def vecteur(v, factor=1):
    return [round(float(n) * factor, 5) for n in (v.x, v.y, v.z)]


def rotation(rot):
    return [round(n, 4) for n in (rot.roll, rot.pitch, rot.yaw)]


def lampe(obj):
    return obj.get_component_by_class(ue.LightComponent)


def maillage(obj):
    return obj.get_component_by_class(ue.StaticMeshComponent)


def etat(obj):
    item = {
        "name": obj.get_actor_label(), "type":obj.get_class().get_name(),
        "object": obj.get_path_name(), "location": vecteur(obj.get_actor_location(), .01),
        "rotation": rotation(obj.get_actor_rotation()), "scale": vecteur(obj.get_actor_scale3d()),
        "size": vecteur(obj.get_actor_bounds(False)[1], .02)
    }
    light = lampe(obj)
    mesh = maillage(obj)
    if light:
        c = light.get_editor_property("light_color")
        item.update(energy=float(light.get_editor_property("intensity")), color=[c.r/255.,c.g/255.,c.b/255.])
    if mesh:
        item["materials"] = [s.get_path_name() if s else "" for s in mesh.get_materials()]
    return item


def creer_materiau(rgb, dossier):
    # Chaque couleur reçoit une ressource neuve. Je ne réécris pas les matériaux partagés.
    nom = "M_Issou_" + canal.identifiant()[:12]
    mat = ue.AssetToolsHelpers.get_asset_tools().create_asset(nom, dossier, ue.Material, ue.MaterialFactoryNew())
    if not mat:
        raise RuntimeError("Impossible de créer le matériau.")
    edit = ue.MaterialEditingLibrary
    color = edit.create_material_expression(mat, ue.MaterialExpressionConstant3Vector, -300, 0)
    color.set_editor_property("constant", ue.LinearColor(*rgb, 1.))
    if not edit.connect_material_property(color, "", ue.MaterialProperty.MP_BASE_COLOR):
        raise RuntimeError("Connexion de couleur impossible.")
    if "-nullrhi" not in ue.SystemLibrary.get_command_line().lower():
        edit.recompile_material(mat)
    return mat


def couleur(lamp, rgb):
    lamp.set_editor_property("light_color",ue.Color(*[int(round(n*255)) for n in rgb],255))


def placer(a, dossier, nouveaux):
    nom, kind, v = a["label"], a["kind"], a["values"]
    coord = ue.Vector(*[x*100 for x in v[:3]])
    angles = v[9:12] if kind in MAILLAGES else v[7:10]
    angle = ue.Rotator(*angles) if angles else ue.Rotator()
    if kind in MAILLAGES:
        static = ue.load_asset("/Engine/BasicShapes/" + MAILLAGES[kind])
        if not static:
            raise RuntimeError("Forme de base indisponible.")
        actor = acteurs().spawn_actor_from_class(ue.StaticMeshActor, coord, angle)
    else:
        actor = acteurs().spawn_actor_from_class(LAMPES[kind], coord, angle)
    if not actor:
        raise RuntimeError("Création d’acteur refusée par le niveau.")
    nouveaux.append(actor)
    actor.set_actor_label(nom or "Issou")
    actor.set_folder_path("IssouAI")
    if kind in MAILLAGES:
        maillage(actor).set_editor_property("static_mesh", static)
        actor.set_actor_scale3d(ue.Vector(*v[3:6]))
        maillage(actor).set_material(0, creer_materiau(v[6:9], dossier))
    else:
        light = lampe(actor)
        light.set_editor_property("intensity", float(v[3]))
        couleur(light,v[4:7])
    return actor


def modifier(actor, action, dossier):
    kind,v=action["kind"],action["values"]
    actor.modify()
    if kind == "move":
        p = actor.get_actor_location()
        if not actor.set_actor_location(ue.Vector(p.x+100*v[0],p.y+100*v[1],p.z+100*v[2]),False,True):
            raise RuntimeError("La position de l’acteur est verrouillée.")
    elif kind == "rotate":
        r = actor.get_actor_rotation()
        if not actor.set_actor_rotation(ue.Rotator(r.roll+v[0],r.pitch+v[1],r.yaw+v[2]),True):
            raise RuntimeError("La rotation de l’acteur est verrouillée.")
    elif kind == "scale":
        values = vecteur(actor.get_actor_scale3d())
        actor.set_actor_scale3d(ue.Vector(*[values[i]*n for i,n in enumerate(v)]))
    elif kind == "material":
        mesh = maillage(actor)
        mesh.modify()
        mesh.set_material(0,creer_materiau(v, dossier))
    elif kind in ("tint","energy"):
        light=lampe(actor)
        light.modify()
        if kind=="energy":
            light.set_editor_property("intensity",float(v[0]))
        else:
            couleur(light,v)



def importer(path, dossier, nouveaux):
    # Interchange conserve la hiérarchie, les transformations et les matériaux du glTF.
    manager = ue.InterchangeManager.get_interchange_manager_scripted()
    data = manager.create_source_data(str(path))
    params = ue.ImportAssetParameters()
    params.set_editor_property("is_automated", True)
    params.set_editor_property("replace_existing", False)
    params.set_editor_property("force_show_dialog", False)
    avant = {a.get_path_name() for a in acteurs().get_all_level_actors()}
    try:
        reussi = manager.import_scene(dossier, data, params)
    finally:
        nouveaux.extend(o for o in acteurs().get_all_level_actors() if o.get_path_name() not in avant)
    if not reussi or not nouveaux:
        raise RuntimeError("Interchange n’a créé aucun acteur dans le niveau ouvert.")
    for o in nouveaux:
        o.set_folder_path("IssouAI")


def exporter(path, objets):
    if not objets:
        raise ValueError("Sélectionnez les acteurs à exporter.")
    options = ue.GLTFExportOptions()
    options.set_editor_property("include_copyright_notice", False)
    if hasattr(ue, "GLTFMaterialBakeMode"):
        options.set_editor_property("bake_material_inputs",ue.GLTFMaterialBakeMode.DISABLED)
    result = ue.GLTFExporter.export_to_gltf(niveau(), str(path), options, set(objets))
    if result is None or not path.is_file() or path.stat().st_size < 24:
        raise RuntimeError("L’export de la sélection n’a pas réussi.")


class Unreal:
    name = "Unreal"
    version = ue.SystemLibrary.get_engine_version().split("+")[0]
    capabilities = canal.ACTIONS.copy()
    if not hasattr(ue, "GLTFExporter"):
        capabilities.discard("export_glb")
    if not hasattr(ue, "InterchangeManager"):
        capabilities.discard("import_glb")

    def project(self):
        try:
            return ue.Paths.get_base_filename(ue.Paths.get_project_file_path()) + " · " + niveau().get_name()
        except Exception:
            return "Aucun niveau"

    def snapshot(self):
        world = niveau()
        objs = selection()
        if len(objs) > 96:
            raise ValueError("Sélectionnez 96 acteurs au maximum.")
        scene = sorted(a.get_path_name() for a in acteurs().get_all_level_actors())
        return {"project": self.project(), "level": world.get_path_name(), "count": len(scene),
                "scene": canal.empreinte(scene), "selection": [etat(o) for o in objs]}

    def validate(self, actions):
        niveau()
        objs = selection()
        for a in actions:
            if a["kind"] not in self.capabilities:
                raise ValueError("Opération absente de cette version d’Unreal.")
            if not a["target"]:
                continue
            o = objs[a["target"] - 1]
            if a["kind"] in ("energy","tint") and not lampe(o):
                raise ValueError("La cible n’est pas une lumière.")
            if a["kind"] == "material" and not maillage(o):
                raise ValueError("La cible doit posséder un maillage statique.")

    def apply(self, actions, out):
        self.validate(actions)
        objs = selection()
        if actions[0]["kind"] == "export_glb":
            exporter(out / "scene.glb", objs)
            return {"objects": [o.get_actor_label() for o in objs], "files": ["scene.glb"]}
        dossier = "/Game/IssouAI/Lot_" + canal.identifiant()
        nouveaux = []
        touches = []
        sauvegarde = {}
        for a in actions:
            if a["target"]:
                o = objs[a["target"] - 1]
                if o not in sauvegarde:
                    light = lampe(o)
                    mesh = maillage(o)
                    sauvegarde[o] = (o.get_actor_transform(), list(mesh.get_editor_property("override_materials")) if mesh else None,
                            (light.get_editor_property("light_color"), light.get_editor_property("intensity")) if light else None)
        with ue.ScopedEditorTransaction("Issou.AI • Modification approuvée") as tx:
            try:
                for a in actions:
                    if a["kind"] == "import_glb":
                        importer(out / "source.glb", dossier, nouveaux)
                    elif a["target"] == 0:
                        placer(a, dossier, nouveaux)
                    else:
                        o = objs[a["target"] - 1]
                        modifier(o, a, dossier)
                        touches.append(o)
            except Exception:
                for o in reversed(nouveaux):
                    if ue.SystemLibrary.is_valid(o):
                        acteurs().destroy_actor(o)
                for o, (transform, mats, source) in sauvegarde.items():
                    o.set_actor_transform(transform, False, True)
                    if source is not None:
                        lampe(o).set_editor_property("light_color", source[0])
                        lampe(o).set_editor_property("intensity", source[1])
                    if mats is not None:
                        maillage(o).set_editor_property("override_materials", mats)
                acteurs().set_selected_level_actors(objs)
                tx.cancel()
                # Ne jamais supprimer des ressources existantes du projet.
                raise
        if nouveaux:
            acteurs().set_selected_level_actors(nouveaux)
        return {"objects": list(dict.fromkeys(o.get_actor_label() for o in touches + nouveaux)),
                "assets": dossier, "files": []}


def connecter():
    if int(Unreal.version.split(".")[0]) != 5:
        raise RuntimeError("Ce connecteur nécessite Unreal Editor 5.")
    precedent = getattr(ue, "_issou_session", None)
    if precedent is not None:
        precedent.close()
    session = canal.Session(Unreal())
    ue._issou_session = session
    prochain = time.monotonic()

    def tic(delta):
        nonlocal prochain
        if time.monotonic() >= prochain:
            attente = session.tick()
            if attente is None:
                ue.unregister_slate_post_tick_callback(handle)
            else:
                prochain = time.monotonic() + attente
    handle = ue.register_slate_post_tick_callback(tic)
    ue.log("Issou.AI | Connecté à " + session.editor.project())
    return session


if __name__ == "__main__":
    _session_issou = connecter()
