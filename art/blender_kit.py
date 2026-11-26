"""Outils communs aux scripts qui génèrent les bâtiments (`art/<bâtiment>/build_*.py`).

Chaque script : `kit.start(...)`, construit son modèle avec `box` / `cylinder` / …, enregistre
ses deux animations avec `record("Idle", …)` puis `record("Working", …)`, et finit par
`kit.finish(...)` (studio d'aperçu, sauvegarde du .blend, export .glb, aperçus optionnels).

Conventions (voir docs/visual-style.md) : emprise centrée sur l'origine, sol à z = 0,
façade côté sortie vers -Y, une piste NLA `Idle` puis `Working` sur chaque objet animé.
"""

import math
import os

import bmesh
import bpy

FPS = 24
LOOP = 48  # 2 s
OFF = 0.0001  # échelle « éteint » (0 pile donne des normales dégénérées)

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

scene = None
_model = None
_stage = None


def start(collection_name):
    """Repart d'une scène vide."""
    global scene, _model, _stage
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = FPS
    scene.frame_start = 0
    scene.frame_end = LOOP
    scene.unit_settings.system = "METRIC"
    _model = _collection(collection_name)
    _stage = _collection("Studio | aperçu (non exporté)")
    return _model


def _collection(name):
    c = bpy.data.collections.new(name)
    scene.collection.children.link(c)
    return c


# --- Matériaux ---------------------------------------------------------------------------


def srgb(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def material(name, rgb, rough=0.55, metal=0.0, emit=None, strength=0.0, alpha=1.0):
    """Principled BSDF (couleurs en sRGB). Émissions : force 10 à 60, le jeu expose
    « plein soleil » (EV100 13), comme ses voyants × GLOW."""
    m = bpy.data.materials.new(name)
    if m.node_tree is None:
        m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    lin = tuple(srgb(c) for c in rgb) + (1.0,)
    bsdf.inputs["Base Color"].default_value = lin
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metal
    if emit is not None:
        bsdf.inputs["Emission Color"].default_value = tuple(srgb(c) for c in emit) + (1.0,)
        bsdf.inputs["Emission Strength"].default_value = strength
    if alpha < 1.0:
        bsdf.inputs["Alpha"].default_value = alpha
        m.surface_render_method = "BLENDED"
    m.diffuse_color = lin
    return m


# --- Maillages ------------------------------------------------------------------------------


def _finish(bm, name, mat, parent, location, bevel=0.0, segments=2, smooth_angle=35.0):
    if bevel > 0:
        edges = [e for e in bm.edges if e.calc_face_angle(0) > math.radians(30)]
        bmesh.ops.bevel(
            bm, geom=edges, offset=bevel, segments=segments, profile=0.5, affect="EDGES"
        )
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(smooth_angle))
    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    _model.objects.link(obj)
    obj.location = location
    obj.parent = parent
    return obj


def box(name, size, location, mat, parent, bevel=0.0):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=size, verts=bm.verts)
    return _finish(bm, name, mat, parent, location, bevel=min(bevel, min(size) * 0.45))


def cylinder(name, radius, depth, location, mat, parent, segments=32, bevel=0.0, radius2=None):
    """Cylindre (ou tronc de cône avec `radius2`) d'axe Z, centré sur `location`."""
    bm = bmesh.new()
    bmesh.ops.create_cone(
        bm,
        cap_ends=True,
        segments=segments,
        radius1=radius,
        radius2=radius if radius2 is None else radius2,
        depth=depth,
    )
    return _finish(bm, name, mat, parent, location, bevel=bevel)


def sphere(name, radius, location, mat, parent, subdivisions=2):
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=subdivisions, radius=radius)
    return _finish(bm, name, mat, parent, location, smooth_angle=60.0)


def torus(name, major, minor, location, mat, parent, segs=48, ring=12):
    """Tore d'axe Z."""
    bm = bmesh.new()
    verts = []
    for i in range(segs):
        a = 2 * math.pi * i / segs
        row = []
        for j in range(ring):
            b = 2 * math.pi * j / ring
            r = major + minor * math.cos(b)
            row.append(bm.verts.new((r * math.cos(a), r * math.sin(a), minor * math.sin(b))))
        verts.append(row)
    for i in range(segs):
        for j in range(ring):
            bm.faces.new(
                (
                    verts[i][j],
                    verts[(i + 1) % segs][j],
                    verts[(i + 1) % segs][(j + 1) % ring],
                    verts[i][(j + 1) % ring],
                )
            )
    return _finish(bm, name, mat, parent, location, smooth_angle=80.0)


def empty(name, location, parent=None, size=0.3):
    obj = bpy.data.objects.new(name, None)
    obj.empty_display_type = "PLAIN_AXES"
    obj.empty_display_size = size
    _model.objects.link(obj)
    obj.location = location
    obj.parent = parent
    return obj


def shift_origin(obj, dz):
    """Décale le maillage de `dz` sans bouger l'objet (pour pivoter ou s'étirer d'un bout)."""
    for v in obj.data.vertices:
        v.co.z += dz


# --- Animations ------------------------------------------------------------------------------


class Animation:
    """Enregistre les pistes NLA `Idle` / `Working` d'une liste d'objets.

    La pose de repos (celle du fichier et des nœuds glTF) est celle des objets à la création ;
    `off` liste les objets éteints au repos (lueurs, flammes, fumée : échelle ~0).
    """

    def __init__(self, objects, off=()):
        self.objects = list(objects)
        self.off = set(off)
        self.rest = {
            o.name: (tuple(o.location), tuple(o.rotation_euler), tuple(o.scale))
            for o in self.objects
        }

    def reset(self, o):
        o.location, o.rotation_euler, o.scale = self.rest[o.name]

    @staticmethod
    def key(obj, path, frame, value, linear=False):
        prefs = bpy.context.preferences.edit
        prefs.keyframe_new_interpolation_type = "LINEAR" if linear else "BEZIER"
        setattr(obj, path, value)
        obj.keyframe_insert(data_path=path, frame=frame)
        prefs.keyframe_new_interpolation_type = "BEZIER"

    def record(self, name, build):
        action = bpy.data.actions.new(name)
        action.use_cyclic = True
        for o in self.objects:
            o.animation_data_create()
            o.animation_data.action = action
            self.reset(o)
            build(o)
        for o in self.objects:
            ad = o.animation_data
            track = ad.nla_tracks.new()
            track.name = name
            strip = track.strips.new(name, int(action.frame_range[0]), action)
            strip.action_slot = ad.action_slot
            ad.action = None
            self.reset(o)

    def record_idle(self):
        """Pose fixe : tout au repos, objets `off` éteints."""

        def idle(o):
            loc, rot, scl = self.rest[o.name]
            scale = (OFF, OFF, OFF) if o in self.off else scl
            for f in (0, 1):
                self.key(o, "location", f, loc)
                self.key(o, "rotation_euler", f, rot)
                self.key(o, "scale", f, scale)

        self.record("Idle", idle)

    def rest_off(self):
        """Pose du fichier = éteint (c'est aussi la pose par défaut des nœuds glTF)."""
        for o in self.off:
            o.scale = (OFF, OFF, OFF)


# --- Studio, sauvegarde, export ---------------------------------------------------------------


def _studio(camera, target):
    ground_mesh = bpy.data.meshes.new("Sol")
    bm = bmesh.new()
    bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=8)
    bm.to_mesh(ground_mesh)
    ground = bpy.data.objects.new("Sol", ground_mesh)
    ground.data.materials.append(material("Sol", (0.35, 0.42, 0.3), rough=0.9))
    _stage.objects.link(ground)
    sun_data = bpy.data.lights.new("Soleil", "SUN")
    sun_data.energy = 4.0
    sun = bpy.data.objects.new("Soleil", sun_data)
    sun.rotation_euler = (math.radians(50), 0, math.radians(35))
    _stage.objects.link(sun)
    cam_data = bpy.data.cameras.new("Caméra")
    cam_data.lens = 50
    cam = bpy.data.objects.new("Caméra", cam_data)
    cam.location = camera
    _stage.objects.link(cam)
    aim = bpy.data.objects.new("Visée_caméra", None)
    aim.location = target
    _stage.objects.link(aim)
    track = cam.constraints.new("TRACK_TO")
    track.target = aim
    scene.camera = cam
    world = bpy.data.worlds.new("Ciel")
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.55, 0.7, 0.9, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.8
    scene.world = world


def finish(name, blend_path, animation, camera=(-6.2, -7.4, 4.6), target=(0, 0, 1.2)):
    """Studio d'aperçu, sauvegarde du .blend, export de `assets/models/<name>.glb`.
    Avec la variable d'environnement MODEL_PREVIEW_DIR, rend aussi un aperçu par animation."""
    animation.rest_off()
    _studio(camera, target)
    glb_path = os.path.join(ROOT, "assets", "models", f"{name}.glb")
    os.makedirs(os.path.dirname(glb_path), exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=blend_path)

    for o in _stage.objects:
        o.hide_set(True)
    bpy.ops.export_scene.gltf(
        filepath=glb_path,
        export_format="GLB",
        use_visible=True,
        export_apply=True,
        export_yup=True,
        export_cameras=False,
        export_lights=False,
        export_animations=True,
        export_animation_mode="NLA_TRACKS",
        export_frame_range=False,
        export_force_sampling=True,
        # `Idle` est constante : sans ces deux options, l'exporteur la supprimerait.
        export_optimize_animation_size=False,
        export_optimize_animation_keep_anim_object=True,
    )
    for o in _stage.objects:
        o.hide_set(False)
    print("EXPORT OK", glb_path)

    preview_dir = os.environ.get("MODEL_PREVIEW_DIR")
    if preview_dir:
        os.makedirs(preview_dir, exist_ok=True)
        scene.render.engine = "BLENDER_EEVEE"
        scene.render.resolution_x = 900
        scene.render.resolution_y = 700
        for track_name, frame in (("Idle", 0), ("Working", 9)):
            for o in animation.objects:
                for t in o.animation_data.nla_tracks:
                    t.mute = t.name != track_name
            scene.frame_set(frame)
            scene.render.filepath = os.path.join(
                preview_dir, f"{name}_{track_name.lower()}.png"
            )
            bpy.ops.render.render(write_still=True)
        for o in animation.objects:
            for t in o.animation_data.nla_tracks:
                t.mute = False
        print("PREVIEW OK", preview_dir)
