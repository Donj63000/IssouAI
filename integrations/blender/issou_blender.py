"""Passerelle Blender. Chaque modification appartient à une demande bornée et validée dans Issou.AI."""
import importlib.util
import math
from pathlib import Path
import sys

import bpy
import bmesh
from mathutils import Vector, Euler

BASE = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("issou_canal", BASE / "commun" / "canal.py")
canal = importlib.util.module_from_spec(spec)
spec.loader.exec_module(canal)


def nombres(vec):
    return [round(float(n), 6) for n in vec]


def selection():
    return sorted(bpy.context.selected_objects, key=lambda o: o.name_full)


def etat(o):
    item = {
        "name": o.name_full,
        "type": o.type,
        "location": nombres(o.matrix_world.translation),
        "rotation": nombres(math.degrees(x) for x in o.matrix_world.to_euler()),
        "size": nombres(o.dimensions),
        "scale": nombres(o.scale),
        "materials": [s.material.name_full if s.material else "" for s in o.material_slots],
    }
    if o.type == "LIGHT":
        item.update(energy=round(o.data.energy, 4), color=nombres(o.data.color), light=o.data.type)
    if o.type == "MESH":
        item["geometry"] = [len(o.data.vertices), len(o.data.polygons)]
        item["color"] = nombres(o.active_material.diffuse_color[:3]) if o.active_material else [0.63] * 3
    return item


def matiere(name, rgb):
    mat = bpy.data.materials.new(name=name)
    mat.diffuse_color = (*rgb, 1)
    if hasattr(mat, "use_nodes") and not mat.use_nodes:
        mat.use_nodes = True
    node = next((x for x in mat.node_tree.nodes if x.type == "BSDF_PRINCIPLED"), None)
    if node:
        node.inputs["Base Color"].default_value = (*rgb, 1)
        node.inputs["Roughness"].default_value = 0.53
    return mat


def creer(a, collection):
    kind, name, pos = a["kind"], a["label"] or "Issou", a["values"]
    if kind in canal.FORMES:
        mesh = bpy.data.meshes.new(name)
        bm = bmesh.new()
        try:
            if kind == "box":
                bmesh.ops.create_cube(bm, size=1)
            elif kind == "sphere":
                bmesh.ops.create_uvsphere(bm, u_segments=32, v_segments=16, radius=0.5)
            else:
                bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=32,
                                      radius1=0.5, radius2=0.5 if kind == "cylinder" else 0, depth=1)
            for vertex in bm.verts:
                vertex.co.x *= pos[3]
                vertex.co.y *= pos[4]
                vertex.co.z *= pos[5]
            bm.to_mesh(mesh)
        finally:
            bm.free()
        mesh.update()
        obj = bpy.data.objects.new(name, mesh)
        mesh.materials.append(matiere(name + " · Issou", pos[6:9]))
        if kind == "box" and min(pos[3:6]) > 0.03:
            bevel = obj.modifiers.new("Arêtes", "BEVEL")
            bevel.width = min(0.018, min(pos[3:6]) * 0.04)
            bevel.segments = 2
        rotation = pos[9:12]
    else:
        lamp = bpy.data.lights.new(name, {"point": "POINT", "sun": "SUN", "spot": "SPOT", "area": "AREA"}[kind])
        lamp.energy = pos[3]
        lamp.color = pos[4:7]
        if kind == "area":
            lamp.size = 3
        obj = bpy.data.objects.new(name, lamp)
        rotation = pos[7:10]
    collection.objects.link(obj)
    obj.location = pos[:3]
    if rotation:
        obj.rotation_euler = tuple(math.radians(x) for x in rotation)
    return obj


def changer(obj, a):
    kind, v = a["kind"], a["values"]
    if kind == "move":
        obj.location = Vector(obj.location) + Vector(v)
    elif kind == "rotate":
        obj.rotation_euler = Euler([obj.rotation_euler[i] + math.radians(n) for i, n in enumerate(v)])
    elif kind == "scale":
        obj.scale = [obj.scale[i] * n for i, n in enumerate(v)]
    elif kind == "material":
        # Je copie les données de maillage pour préserver tous les autres objets liés.
        if obj.data.users > 1:
            obj.data = obj.data.copy()
        mat = matiere(obj.name + " · Issou", v)
        if obj.material_slots:
            obj.material_slots[obj.active_material_index].material = mat
        else:
            obj.data.materials.append(mat)
    elif kind in ("energy", "tint"):
        if obj.data.users > 1:
            obj.data = obj.data.copy()
        if kind == "energy":
            obj.data.energy = v[0]
        else:
            obj.data.color = v


def exporter(out, objets):
    if (out / "scene.glb").exists():
        raise ValueError("Un export porte déjà ce nom.")
    old = selection()
    active = bpy.context.view_layer.objects.active
    try:
        for obj in old:
            obj.select_set(False)
        for obj in objets:
            obj.select_set(True)
        if {o.name_full for o in selection()} != {o.name_full for o in objets}:
            raise RuntimeError("La sélection ne peut pas être isolée pour l’export.")
        status = bpy.ops.export_scene.gltf(
            filepath=str(out / "scene.glb"), use_selection=True, export_format="GLB",
            export_lights=True, export_apply=True, export_animations=False, export_yup=True
        )
        if "FINISHED" not in status or not (out / "scene.glb").is_file():
            raise RuntimeError("Export glTF non terminé.")
    finally:
        for obj in selection():
            obj.select_set(False)
        for obj in old:
            obj.select_set(True)
        bpy.context.view_layer.objects.active = active


class Blender:
    name = "Blender"
    version = bpy.app.version_string
    capabilities = canal.ACTIONS

    @staticmethod
    def project():
        return (Path(bpy.data.filepath).name if bpy.data.filepath else "Scène sans titre") + " • " + bpy.context.scene.name

    @staticmethod
    def snapshot():
        bpy.context.view_layer.update()
        chosen = selection()
        if len(chosen) > 48:
            raise ValueError("Limitez la sélection à 48 objets.")
        scene = bpy.context.scene
        return {
            "file": bpy.data.filepath, "scene": scene.name_full, "frame": scene.frame_current,
            "session": scene.as_pointer(), "mode": bpy.context.mode, "count": len(scene.objects),
            "objects": canal.empreinte([(o.name_full, o.as_pointer(), [nombres(row) for row in o.matrix_world]) for o in scene.objects]),
            "selection": [etat(o) for o in chosen],
            "active": getattr(bpy.context.view_layer.objects.active, "name_full", ""),
            "slots": [(o.active_material_index, getattr(o.data, "users", 0), getattr(o.data, "name_full", "")) for o in chosen],
        }

    @staticmethod
    def validate(actions):
        chosen = selection()
        if bpy.context.mode != "OBJECT":
            raise ValueError("Quittez le mode Édition avant de modifier la scène.")
        for a in actions:
            kind = a["kind"]
            if kind not in canal.TRANSFORMATIONS:
                continue
            obj = chosen[a["target"] - 1]
            if obj.library or getattr(obj.data, "library", None):
                raise ValueError("Objet lié à une bibliothèque externe.")
            if kind == "material" and obj.type != "MESH":
                raise ValueError("Sélectionnez un maillage pour changer la matière.")
            if kind in ("energy", "tint") and obj.type != "LIGHT":
                raise ValueError("Sélectionnez une lumière.")
            if kind == "rotate" and obj.rotation_mode in ("QUATERNION", "AXIS_ANGLE"):
                raise ValueError("Cette rotation nécessite un objet en angles d’Euler.")
            if kind in ("move", "rotate", "scale") and (obj.constraints or obj.parent):
                raise ValueError("Objet contraint ou parenté. Choisissez un objet libre.")

    def apply(self, actions, out):
        chosen = selection()
        canal.verifier(actions, chosen)
        self.validate(actions)
        if actions[0]["kind"] == "export_glb":
            exporter(out, chosen)
            return {"objects": [o.name_full for o in chosen], "files": ["scene.glb"]}
        names = []
        collection = None
        before = {o.as_pointer() for o in bpy.data.objects}
        old = {}
        for a in actions:
            if a["kind"] in canal.TRANSFORMATIONS:
                obj = chosen[a["target"] - 1]
                old[obj] = (obj.matrix_world.copy(), obj.data, [s.material for s in obj.material_slots],
                            obj.data.copy() if obj.type == "LIGHT" else None)
        if not bpy.app.background and bpy.ops.ed.undo_push.poll():
            bpy.ops.ed.undo_push(message="Avant les changements Issou.AI")
        try:
            for a in actions:
                kind = a["kind"]
                if kind in canal.FORMES | canal.LUMIERES:
                    if collection is None:
                        collection = bpy.data.collections.new("Issou.AI")
                        bpy.context.scene.collection.children.link(collection)
                    names.append(creer(a, collection).name_full)
                elif kind == "import_glb":
                    run = bpy.ops.import_scene.gltf(filepath=str(out / "source.glb"))
                    if "FINISHED" not in run:
                        raise ValueError("Import interrompu.")
                    names.extend(o.name_full for o in bpy.data.objects if o.as_pointer() not in before)
                else:
                    obj = chosen[a["target"] - 1]
                    changer(obj, a)
                    names.append(obj.name_full)
            bpy.context.view_layer.update()
            if not names:
                raise RuntimeError("Aucun changement confirmé.")
            if not bpy.app.background and bpy.ops.ed.undo_push.poll():
                bpy.ops.ed.undo_push(message="Issou.AI")
            return {"objects": list(dict.fromkeys(names)), "files": []}
        except Exception:
            for obj in list(bpy.data.objects):
                if obj.as_pointer() not in before:
                    bpy.data.objects.remove(obj, do_unlink=True)
            if collection:
                bpy.data.collections.remove(collection)
            for obj, (matrix, mesh, slots, lamp) in old.items():
                obj.matrix_world = matrix
                if obj.type == "LIGHT":
                    if mesh.users <= 1:
                        mesh.energy, mesh.color = lamp.energy, lamp.color
                    obj.data = mesh
                elif obj.type == "MESH":
                    obj.data = mesh
                    while len(obj.material_slots) > len(slots):
                        obj.data.materials.pop(index=len(obj.material_slots) - 1)
                    for i, m in enumerate(slots):
                        obj.material_slots[i].material = m
            raise
        finally:
            for _obj, (_, _, _, backup) in old.items():
                if backup and backup.users == 0:
                    bpy.data.lights.remove(backup)


def viser(obj, centre):
    obj.rotation_euler = (centre - obj.location).to_track_quat("-Z", "Y").to_euler()


def atelier(path):
    if not bpy.app.background:
        raise RuntimeError("La fabrication autonome exige une nouvelle session hors écran.")
    request = canal.lire(path)
    actions = request["actions"]
    canal.verifier(actions, [])
    if not all(a["kind"] in canal.FORMES | canal.LUMIERES for a in actions):
        raise ValueError("Seules les créations sont permises ici.")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    result = Blender().apply(actions, path.parent)
    models = list(scene.objects)
    # Une lampe placée dans un globe opaque éclaire sa surface dans l’atelier.
    # Les matériaux des projets déjà ouverts ne passent jamais par ce code.
    for obj in models:
        if obj.type != "MESH" or not obj.active_material:
            continue
        for light in models:
            if (light.type != "LIGHT" or light.data.type != "POINT" or light.data.energy <= 0
                    or (obj.location - light.location).length > .001):
                continue
            node = next((n for n in obj.active_material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
            if node and "Emission Color" in node.inputs:
                node.inputs["Emission Color"].default_value = (*obj.active_material.diffuse_color[:3], 1)
                node.inputs["Emission Strength"].default_value = min(3.0, light.data.energy / 80.0)
    points = [obj.matrix_world @ Vector(v) for obj in models if obj.type == "MESH" for v in obj.bound_box]
    if not points:
        raise ValueError("Ajoutez au moins une forme à la scène indépendante.")
    low = Vector([min(p[k] for p in points) for k in range(3)])
    high = Vector([max(p[k] for p in points) for k in range(3)])
    centre = (low + high) / 2
    distance = max((high - low).length, 0.1)
    if not request.get("preview_only", False):
        exporter(path.parent, models)
        result["files"].append("scene.glb")
    camera_data = bpy.data.cameras.new("Caméra de présentation")
    camera_data.type = "ORTHO"
    camera_data.ortho_scale = distance * 1.65
    camera = bpy.data.objects.new(camera_data.name, camera_data)
    scene.collection.objects.link(camera)
    camera.location = centre + distance * Vector((1.3, -1.65, 1.05))
    viser(camera, centre)
    scene.camera = camera
    scene.world = bpy.data.worlds.new("Ciel d’atelier")
    scene.world.color = (0.17, 0.19, 0.25)
    for i, (direction, energy, color) in enumerate((
        ((-0.8, -1.0, 1.65), 72, (1.0, .79, .55)),
        ((1.7, .8, 1.2), 54, (.54, .74, 1.0)),
    )):
        data = bpy.data.lights.new("Studio " + str(i + 1), type="AREA")
        data.size = distance
        data.energy = energy * distance * distance
        data.color = color
        lamp = bpy.data.objects.new(data.name, data)
        scene.collection.objects.link(lamp)
        lamp.location = centre + distance * Vector(direction)
        viser(lamp, centre)
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 8
    scene.cycles.max_bounces = 3
    scene.cycles.device = "CPU"
    scene.cycles.use_denoising = True
    scene.render.resolution_x = 864
    scene.render.resolution_y = 600
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    if not request.get("preview_only", False):
        # Je sauvegarde une vraie scène avant d'ajouter le sol de présentation éphémère.
        scene.render.filepath = "//Rendu.png"
        bpy.ops.wm.save_as_mainfile(filepath=str(path.parent / "scene.blend"), compress=True, check_existing=False)
        result["files"].append("scene.blend")
    bpy.ops.mesh.primitive_plane_add(size=distance*20, location=(centre.x, centre.y, low.z - .003))
    bpy.context.object.data.materials.append(matiere("Sol studio", (.048, .052, .08)))
    scene.render.filepath = str(path.parent / "apercu.png")
    bpy.ops.render.render(write_still=True)
    result["files"].append("apercu.png")
    result["bounds"] = [nombres(low), nombres(high)]
    canal.ecrire(path.parent / "resultat.json", result)


def connecter():
    if bpy.app.version < (4, 2, 0):
        raise RuntimeError("Blender 4.2 ou ultérieur est requis.")
    session = canal.Session(Blender())
    bpy.app.timers.register(session.tick, first_interval=0.25, persistent=True)
    print("Issou.AI | Session prête", session.id)
    return session


if __name__ == "__main__":
    if bpy.app.background and "--" in sys.argv:
        atelier(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
    else:
        _session_issou = connecter()
