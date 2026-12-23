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
from mathutils import Vector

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


def from_bmesh(name, bm, location, mat, parent, bevel=0.0, smooth_angle=35.0):
    """Objet à partir d'un `bmesh` construit par le script (formes propres à un modèle)."""
    return _finish(bm, name, mat, parent, location, bevel=bevel, smooth_angle=smooth_angle)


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

    def record(self, name, build, cyclic=True):
        action = bpy.data.actions.new(name)
        action.use_cyclic = cyclic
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


def merge_static(animation):
    """Fusionne les pièces fixes par matériau, sous chaque objet animé (ou la racine) : un
    modèle de centaines de pièces devient quelques dizaines de maillages (autant d'appels de
    dessin en moins dans le jeu). Les objets animés restent séparés."""
    animated = set(animation.objects)

    def mover(o):
        p = o.parent
        while p is not None and p not in animated:
            p = p.parent
        return p

    groups = {}
    for o in list(_model.objects):
        if o.type == "MESH" and o not in animated and not o.children:
            groups.setdefault((mover(o), o.data.materials[0]), []).append(o)
    for (owner, mat), objs in groups.items():
        if len(objs) < 2:
            continue
        target = objs[0]
        with bpy.context.temp_override(
            active_object=target, selected_editable_objects=objs, object=target
        ):
            bpy.ops.object.join()
        target.name = f"{owner.name if owner else 'Fixe'} | {mat.name}"
    # Repères vides devenus inutiles.
    for o in list(_model.objects):
        if o.type == "EMPTY" and not o.children and o not in animated:
            bpy.data.objects.remove(o)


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


def finish(
    name,
    blend_path,
    animation,
    camera=(-6.2, -7.4, 4.6),
    target=(0, 0, 1.2),
    previews=(("Idle", 0, "idle"), ("Working", 9, "working")),
):
    """Studio d'aperçu, sauvegarde du .blend, export de `assets/models/<name>.glb`.
    Avec la variable d'environnement MODEL_PREVIEW_DIR, rend aussi les aperçus `previews` :
    (piste NLA, frame, suffixe du fichier)."""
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
        for track_name, frame, suffix in previews:
            for o in animation.objects:
                for t in o.animation_data.nla_tracks:
                    t.mute = t.name != track_name
            scene.frame_set(frame)
            scene.render.filepath = os.path.join(preview_dir, f"{name}_{suffix}.png")
            bpy.ops.render.render(write_still=True)
        for o in animation.objects:
            for t in o.animation_data.nla_tracks:
                t.mute = False
        print("PREVIEW OK", preview_dir)


# --- Boîte à outils industrielle partagée (Genesis) ------------------------------------------


def palette():
    """Matériaux PBR communs à tous les bâtiments (docs/visual-style.md & genesis.md)."""
    return {
        # Métaux et neutres
        "graphite": material("01 | Graphite", (0.17, 0.17, 0.19), rough=0.60, metal=0.30),
        "dark_steel": material("02 | Acier sombre", (0.28, 0.29, 0.32), rough=0.48, metal=0.72),
        "steel": material("03 | Acier", (0.58, 0.60, 0.64), rough=0.36, metal=0.88),
        "titanium": material("04 | Titane brossé", (0.74, 0.76, 0.80), rough=0.28, metal=0.92),
        "chrome": material("05 | Chrome usiné", (0.86, 0.88, 0.90), rough=0.18, metal=0.96),
        "copper": material("06 | Cuivre", (0.80, 0.44, 0.24), rough=0.32, metal=0.90),
        "brass": material("07 | Laiton", (0.78, 0.62, 0.28), rough=0.34, metal=0.88),
        "rubber": material("08 | Caoutchouc", (0.10, 0.10, 0.11), rough=0.90, metal=0.0),
        "concrete": material("09 | Béton", (0.64, 0.64, 0.61), rough=0.88, metal=0.0),
        "concrete_dark": material("10 | Béton sombre", (0.42, 0.42, 0.40), rough=0.90, metal=0.0),
        "ceramic": material("11 | Céramique pâle", (0.86, 0.87, 0.84), rough=0.42, metal=0.05),
        "glass": material("12 | Verre", (0.14, 0.26, 0.30), rough=0.12, metal=0.15, alpha=0.45),
        "dark_glass": material("13 | Verre teinté", (0.06, 0.14, 0.18), rough=0.14, metal=0.20),
        "soot": material("14 | Suie", (0.05, 0.04, 0.04), rough=0.95, metal=0.0),
        # Familles (couleurs réservées)
        "orange": material("20 | Orange extraction", (0.88, 0.47, 0.13), rough=0.50),
        "orange_dark": material("21 | Orange sombre", (0.62, 0.30, 0.08), rough=0.55),
        "brick": material("22 | Brique transformation", (0.60, 0.29, 0.20), rough=0.72),
        "brick_dark": material("23 | Brique sombre", (0.40, 0.18, 0.12), rough=0.78),
        "mortar": material("24 | Joint brique", (0.30, 0.26, 0.23), rough=0.92),
        "energy": material("25 | Violet énergie", (0.38, 0.30, 0.66), rough=0.48),
        "energy_dark": material("26 | Violet sombre", (0.22, 0.18, 0.40), rough=0.58),
        "energy_light": material("27 | Violet clair", (0.54, 0.44, 0.82), rough=0.42),
        "wood": material("28 | Bois sombre", (0.42, 0.29, 0.18), rough=0.82),
        "crate_wood": material("29 | Bois caisse", (0.66, 0.50, 0.29), rough=0.78),
        "hub_white": material("30 | Blanc hub", (0.91, 0.90, 0.87), rough=0.38),
        "hub_gold": material("31 | Or hub", (0.92, 0.72, 0.26), rough=0.26, metal=0.92),
        "tank_white": material("32 | Cuve claire", (0.82, 0.86, 0.88), rough=0.34, metal=0.65),
        "fluid_green": material("33 | Fluide vert", (0.16, 0.74, 0.48), rough=0.42, metal=0.25),
        "helium_teal": material("34 | Turquoise hélium", (0.24, 0.76, 0.74), rough=0.38, metal=0.30),
        "survey_teal": material("35 | Bleu prospection", (0.18, 0.58, 0.76), rough=0.44, metal=0.20),
        # Accents d'ateliers (panneaux secondaires sur base brique)
        "press_blue": material("36 | Bleu presse", (0.26, 0.40, 0.56), rough=0.46, metal=0.20),
        "lathe_teal": material("37 | Vert tour", (0.22, 0.48, 0.44), rough=0.46, metal=0.20),
        "foundry_rust": material("38 | Rouille fonderie", (0.76, 0.30, 0.14), rough=0.65, metal=0.15),
        "kiln_sand": material("39 | Réfractaire sable", (0.82, 0.74, 0.56), rough=0.78),
        "chem_teal": material("40 | Vert procédé", (0.18, 0.56, 0.52), rough=0.44, metal=0.25),
        "refinery_ochre": material("41 | Ocre raffinerie", (0.56, 0.49, 0.35), rough=0.52, metal=0.25),
        "electro_indigo": material("42 | Indigo électrolyse", (0.32, 0.38, 0.72), rough=0.45, metal=0.25),
        "autoclave_red": material("43 | Rouge autoclave", (0.62, 0.26, 0.24), rough=0.46, metal=0.25),
        "clean_white": material("44 | Blanc salle blanche", (0.90, 0.92, 0.95), rough=0.30, metal=0.15),
        "hangar_navy": material("45 | Bleu hangar", (0.20, 0.29, 0.44), rough=0.48, metal=0.25),
        "hazard_yellow": material("46 | Jaune sécurité", (0.90, 0.70, 0.10), rough=0.50),
        # Émissions (fortes pour l'exposition EV100 13)
        "glow_cyan": material("50 | Lueur cyan", (0.45, 0.90, 1.0), rough=0.25, emit=(0.30, 0.85, 1.0), strength=24.0),
        "glow_amber": material("51 | Lueur ambre", (1.0, 0.72, 0.22), rough=0.30, emit=(1.0, 0.65, 0.16), strength=22.0),
        "glow_fire": material("52 | Feu", (1.0, 0.45, 0.10), rough=0.55, emit=(1.0, 0.40, 0.08), strength=42.0),
        "glow_flame": material("53 | Flamme", (1.0, 0.78, 0.32), rough=0.50, emit=(1.0, 0.72, 0.22), strength=58.0),
        "glow_green": material("54 | Lueur verte", (0.25, 0.95, 0.45), rough=0.25, emit=(0.20, 0.90, 0.40), strength=22.0),
        "glow_violet": material("55 | Lueur violette", (0.72, 0.45, 1.0), rough=0.25, emit=(0.68, 0.38, 1.0), strength=28.0),
        "glow_blue": material("56 | Lueur bleue", (0.30, 0.62, 1.0), rough=0.25, emit=(0.22, 0.55, 1.0), strength=24.0),
        "glow_white": material("57 | Lueur blanche", (0.95, 0.97, 1.0), rough=0.20, emit=(0.90, 0.95, 1.0), strength=26.0),
        "glow_gold": material("58 | Lueur or", (1.0, 0.84, 0.35), rough=0.25, emit=(1.0, 0.78, 0.25), strength=32.0),
        "smoke": material("59 | Fumée", (0.46, 0.46, 0.47), rough=1.0, alpha=0.78),
        "steam": material("60 | Vapeur", (0.86, 0.89, 0.92), rough=0.95, alpha=0.70),
    }


def lying_cylinder(name, radius, depth, location, mat, parent, axis="X", segments=24, bevel=0.0, radius2=None):
    """Cylindre couché le long de X ou Y, centré sur `location`."""
    obj = cylinder(name, radius, depth, location, mat, parent, segments=segments, bevel=bevel, radius2=radius2)
    if axis == "X":
        obj.rotation_euler = (0.0, math.pi / 2, 0.0)
    elif axis == "Y":
        obj.rotation_euler = (math.pi / 2, 0.0, 0.0)
    return obj


def pipe_segment(name, p1, p2, radius, mat, parent, segments=12):
    """Cylindre reliant exactement deux points 3D `p1` et `p2`."""
    v1, v2 = Vector(p1), Vector(p2)
    diff = v2 - v1
    length = diff.length
    if length < 1e-4:
        return None
    mid = (v1 + v2) * 0.5
    obj = cylinder(name, radius, length, tuple(mid), mat, parent, segments=segments)
    quat = Vector((0.0, 0.0, 1.0)).rotation_difference(diff.normalized())
    obj.rotation_euler = quat.to_euler()
    return obj


def plinth(name, w, d, h, mat_body, mat_trim, parent, feet=True):
    """Châssis / socle industriel posé à z = 0, avec pieds amortis et liseré métallique."""
    foot_h = 0.06 if feet else 0.0
    if feet:
        fx, fy = w * 0.5 - 0.14, d * 0.5 - 0.14
        for sx in (-1, 1):
            for sy in (-1, 1):
                box(f"{name}_pied_{sx:+d}{sy:+d}", (0.24, 0.24, foot_h), (sx * fx, sy * fy, foot_h / 2), mat_body, parent, bevel=0.015)
    body_h = max(0.06, h - foot_h)
    box(f"{name}_socle", (w, d, body_h), (0, 0, foot_h + body_h / 2), mat_body, parent, bevel=0.03)
    box(f"{name}_liseré", (w + 0.05, d + 0.05, 0.045), (0, 0, h - 0.025), mat_trim, parent, bevel=0.012)


def port_frame(name, location, mat_frame, mat_recess, parent, face="-Y", w=0.96, h=0.96):
    """Cadre d'entrée/sortie solide sur la face demandée ('-Y', '+Y', '-X', '+X')."""
    x, y, z = location
    if face in ("-Y", "+Y"):
        s = -1.0 if face == "-Y" else 1.0
        box(f"Cadre_{name}", (w, 0.05, h), (x, y, z), mat_frame, parent, bevel=0.018)
        box(f"Gorge_{name}", (w - 0.14, 0.03, h - 0.14), (x, y + s * 0.02, z), mat_recess, parent)
    else:
        s = -1.0 if face == "-X" else 1.0
        box(f"Cadre_{name}", (0.05, w, h), (x, y, z), mat_frame, parent, bevel=0.018)
        box(f"Gorge_{name}", (0.03, w - 0.14, h - 0.14), (x + s * 0.02, y, z), mat_recess, parent)


def fluid_collar(name, location, mat_collar, mat_recess, parent, face="+X", radius=0.34):
    """Bride cylindrique de raccordement fluide sur la face demandée."""
    axis = "X" if face in ("+X", "-X") else "Y"
    s = 1.0 if face[0] == "+" else -1.0
    x, y, z = location
    lying_cylinder(f"Bride_{name}", radius, 0.09, (x, y, z), mat_collar, parent, axis=axis, segments=16, bevel=0.01)
    dx = s * 0.05 if axis == "X" else 0.0
    dy = s * 0.05 if axis == "Y" else 0.0
    lying_cylinder(f"Bride_int_{name}", radius * 0.65, 0.04, (x + dx, y + dy, z), mat_recess, parent, axis=axis, segments=14)


def light_pedestal(name, location, mat, parent, radius=0.18, height=0.06):
    """Socle cylindrique sous le voyant d'état dessiné par Bevy."""
    x, y, z = location
    return cylinder(name, radius, height, (x, y, z + height / 2), mat, parent, segments=16, bevel=0.01)


def fan_unit(name, location, radius, mat_housing, mat_blade, parent, axis="Z", blades=4):
    """Ventilateur caréné. Retourne l'empty animé des pales."""
    if axis == "Z":
        cylinder(f"{name}_carter", radius + 0.04, 0.07, location, mat_housing, parent, segments=18, bevel=0.01)
        torus(f"{name}_bague", radius + 0.02, 0.02, (location[0], location[1], location[2] + 0.03), mat_housing, parent, segs=20, ring=8)
    else:
        lying_cylinder(f"{name}_carter", radius + 0.04, 0.07, location, mat_housing, parent, axis=axis, segments=18, bevel=0.01)
    fan = empty(name, location, parent, size=radius)
    if axis == "X":
        fan.rotation_euler = (0.0, math.pi / 2, 0.0)
    elif axis == "Y":
        fan.rotation_euler = (math.pi / 2, 0.0, 0.0)
    cylinder(f"{name}_moyeu", radius * 0.24, 0.05, (0, 0, 0), mat_blade, fan, segments=12)
    for k in range(blades):
        a = k * 2 * math.pi / blades
        blade = box(f"{name}_pale_{k}", (radius * 0.72, radius * 0.22, 0.014), (0, 0, 0), mat_blade, fan)
        blade.location = (radius * 0.48 * math.cos(a), radius * 0.48 * math.sin(a), 0.01)
        blade.rotation_euler = (math.radians(24), 0.0, a)
    return fan


def flywheel(name, location, radius, mat_rim, mat_hub, mat_accent, parent, axis="X"):
    """Volant d'inertie à 3 rayons et contrepoids. Retourne l'empty animé."""
    wheel = empty(name, location, parent, size=radius)
    rot_axis = (0.0, math.pi / 2, 0.0) if axis == "X" else (math.pi / 2, 0.0, 0.0)
    rim = torus(f"{name}_jante", radius, radius * 0.12, (0, 0, 0), mat_rim, wheel, segs=28, ring=10)
    rim.rotation_euler = rot_axis
    hub = cylinder(f"{name}_moyeu", radius * 0.22, radius * 0.28, (0, 0, 0), mat_hub, wheel, segments=14)
    hub.rotation_euler = rot_axis
    for k in range(3):
        if axis == "X":
            spoke = box(f"{name}_rayon_{k}", (radius * 0.09, radius * 1.9, radius * 0.11), (0, 0, 0), mat_rim, wheel)
            spoke.rotation_euler = (k * math.pi / 3, 0.0, 0.0)
        else:
            spoke = box(f"{name}_rayon_{k}", (radius * 1.9, radius * 0.09, radius * 0.11), (0, 0, 0), mat_rim, wheel)
            spoke.rotation_euler = (0.0, k * math.pi / 3, 0.0)
    box(f"{name}_masse", (radius * 0.18, radius * 0.34, radius * 0.24), (0, 0, radius * 0.84), mat_accent, wheel)
    return wheel


def vent_grille(name, w, h, slats, location, mat_frame, mat_slat, parent, face="+X"):
    """Grille d'aération à lamelles inclinées sur une face."""
    x, y, z = location
    if face in ("+X", "-X"):
        box(f"{name}_cadre", (0.05, w, h), (x, y, z), mat_frame, parent, bevel=0.01)
        for i in range(slats):
            tz = z - h * 0.4 + h * 0.8 * (i / max(1, slats - 1))
            s = box(f"{name}_lame_{i}", (0.06, w - 0.08, 0.025), (x, y, tz), mat_slat, parent)
            s.rotation_euler = (0.0, math.radians(25 if face == "+X" else -25), 0.0)
    else:
        box(f"{name}_cadre", (w, 0.05, h), (x, y, z), mat_frame, parent, bevel=0.01)
        for i in range(slats):
            tz = z - h * 0.4 + h * 0.8 * (i / max(1, slats - 1))
            s = box(f"{name}_lame_{i}", (w - 0.08, 0.06, 0.025), (x, y, tz), mat_slat, parent)
            s.rotation_euler = (math.radians(-25 if face == "-Y" else 25), 0.0, 0.0)


def control_panel(name, location, mat_box, mat_screen, mat_led, parent, face="-Y", scale=1.0):
    """Boîtier de commande compact avec écran et voyant."""
    x, y, z = location
    w, d, h = 0.46 * scale, 0.14 * scale, 0.36 * scale
    if face in ("-Y", "+Y"):
        s = -1.0 if face == "-Y" else 1.0
        box(f"{name}_boitier", (w, d, h), (x, y, z), mat_box, parent, bevel=0.015)
        box(f"{name}_ecran", (w * 0.72, 0.02, h * 0.48), (x, y + s * (d * 0.5 + 0.005), z + h * 0.12), mat_screen, parent)
        led = box(f"{name}_led", (w * 0.18, 0.02, h * 0.12), (x + w * 0.22, y + s * (d * 0.5 + 0.008), z - h * 0.24), mat_led, parent)
    else:
        s = -1.0 if face == "-X" else 1.0
        box(f"{name}_boitier", (d, w, h), (x, y, z), mat_box, parent, bevel=0.015)
        box(f"{name}_ecran", (0.02, w * 0.72, h * 0.48), (x + s * (d * 0.5 + 0.005), y, z + h * 0.12), mat_screen, parent)
        led = box(f"{name}_led", (0.02, w * 0.18, h * 0.12), (x + s * (d * 0.5 + 0.008), y + w * 0.22, z - h * 0.24), mat_led, parent)
    return led


def hazard_strip(name, length, width, thickness, location, mat_y, mat_d, parent, axis="X", stripes=5):
    """Bande de marquage de sécurité jaune/graphite."""
    x, y, z = location
    step = length / stripes
    for i in range(stripes):
        offset = -length * 0.5 + step * (i + 0.5)
        mat = mat_y if i % 2 == 0 else mat_d
        if axis == "X":
            box(f"{name}_{i}", (step * 0.98, width, thickness), (x + offset, y, z), mat, parent)
        else:
            box(f"{name}_{i}", (width, step * 0.98, thickness), (x, y + offset, z), mat, parent)


def chimney_stack(name, xy, base_z, height, r_bot, r_top, mat_base, mat_stack, mat_ring, mat_soot, mat_smoke, parent, puff_r=0.22):
    """Cheminée industrielle complète avec 3 bouffées prêtes à animer. Retourne `(puffs, top_z)`."""
    cx, cy = xy
    base_h = min(0.22, height * 0.2)
    shaft_h = height - base_h - 0.08
    box(f"{name}_base", (r_bot * 2.5, r_bot * 2.5, base_h), (cx, cy, base_z + base_h / 2), mat_base, parent, bevel=0.025)
    cylinder(f"{name}_fut", r_bot, shaft_h, (cx, cy, base_z + base_h + shaft_h / 2), mat_stack, parent, segments=20, radius2=r_top)
    for k, frac in enumerate((0.35, 0.72)):
        z = base_z + base_h + shaft_h * frac
        r = r_bot + (r_top - r_bot) * frac
        torus(f"{name}_bague_{k}", r, 0.022, (cx, cy, z), mat_ring, parent, segs=20, ring=8)
    top_z = base_z + height
    cylinder(f"{name}_chapeau", r_top * 1.18, 0.08, (cx, cy, top_z - 0.04), mat_ring, parent, segments=20, bevel=0.012)
    cylinder(f"{name}_bouche", r_top * 0.78, 0.01, (cx, cy, top_z), mat_soot, parent, segments=16)
    smoke_root = empty(f"{name}_fumee", (cx, cy, top_z + 0.02), parent, size=0.2)
    puffs = [sphere(f"{name}_bouffee_{k}", puff_r, (0, 0, 0), mat_smoke, smoke_root, subdivisions=2) for k in range(3)]
    return puffs, top_z


# --- Helpers d'animation (boucle de LOOP = 48 frames = 2 s) ----------------------------------


def anim_spin(anim, o, axis=2, turns=1, direction=1):
    """Rotation continue sur `turns` tours complets autour de l'axe (0=X, 1=Y, 2=Z)."""
    _, rot, _ = anim.rest[o.name]
    end = list(rot)
    end[axis] = rot[axis] + direction * turns * 2 * math.pi
    anim.key(o, "rotation_euler", 0, rot, linear=True)
    anim.key(o, "rotation_euler", LOOP, tuple(end), linear=True)


def anim_pulse(anim, o, amp=0.08, beats=2):
    """Respiration d'échelle sur `beats` battements par boucle."""
    _, _, scl = anim.rest[o.name]
    step = max(2, LOOP // (beats * 2))
    for i, f in enumerate(range(0, LOOP + 1, step)):
        s = 1.0 if i % 2 == 0 else 1.0 + amp
        anim.key(o, "scale", f, (scl[0] * s, scl[1] * s, scl[2] * s))


def anim_oscillate(anim, o, axis=0, amp=0.3, cycles=1):
    """Aller-retour sinusoïdal lisse sur un axe de position (0=X, 1=Y, 2=Z)."""
    loc, _, _ = anim.rest[o.name]
    step = max(2, LOOP // (cycles * 4))
    for f in range(0, LOOP + 1, step):
        p = list(loc)
        p[axis] = loc[axis] + amp * math.sin(2 * math.pi * cycles * f / LOOP)
        anim.key(o, "location", f, tuple(p))


def anim_sway(anim, o, axis=2, amp=0.35, cycles=1):
    """Oscillation angulaire lisse (balayage d'antenne, bras articulé)."""
    _, rot, _ = anim.rest[o.name]
    step = max(2, LOOP // (cycles * 4))
    for f in range(0, LOOP + 1, step):
        r = list(rot)
        r[axis] = rot[axis] + amp * math.sin(2 * math.pi * cycles * f / LOOP)
        anim.key(o, "rotation_euler", f, tuple(r))


def anim_stroke(anim, o, axis=2, travel=-0.35, t_start=4, t_hit=20, t_hold=28, t_back=42):
    """Mouvement de presse / vérin : repos → descente → maintien → remontée."""
    loc, _, _ = anim.rest[o.name]
    down = list(loc)
    down[axis] = loc[axis] + travel
    down = tuple(down)
    for f, v in ((0, loc), (t_start, loc), (t_hit, down), (t_hold, down), (t_back, loc), (LOOP, loc)):
        anim.key(o, "location", f, v)


def anim_smoke(anim, o, index, total=3, rise=1.3, drift_x=0.25, drift_y=0.10):
    """Animation d'une bouffée de fumée/vapeur décalée de `index / total`."""
    def pose(p):
        if p < 0.05 or p >= 1.0:
            s = OFF
        else:
            s = (math.sin(math.pi * p) ** 0.6) * (0.45 + 0.75 * p)
        return (drift_x * p, drift_y * p, rise * p), (s, s, s)

    for f in range(0, LOOP + 1, 2):
        p = f / LOOP + index / total
        if math.isclose(p, 1.0) and f < LOOP:
            top, s = pose(1.0)
            anim.key(o, "location", f, top, linear=True)
            anim.key(o, "scale", f, s, linear=True)
            bot, s = pose(0.0)
            anim.key(o, "location", f + 0.01, bot, linear=True)
            anim.key(o, "scale", f + 0.01, s, linear=True)
            continue
        p = p if f == LOOP and index == 0 else p % 1.0
        loc, s = pose(p)
        anim.key(o, "location", f, loc, linear=True)
        anim.key(o, "scale", f, s, linear=True)


def anim_chase(anim, o, index, total):
    """Allumage séquentiel (chenillard) sur un groupe de `total` voyants."""
    _, _, scl = anim.rest[o.name]
    slot = LOOP / total
    t0 = index * slot
    t1 = t0 + slot * 0.7
    for f in range(0, LOOP + 1, 4):
        on = t0 <= f <= t1 or (f == LOOP and index == 0)
        s = scl if on else (scl[0] * 0.25, scl[1] * 0.25, scl[2] * 0.25)
        anim.key(o, "scale", f, s, linear=True)
