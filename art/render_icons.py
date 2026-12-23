"""Rend les icônes studio 3/4 orthographiques transparentes (PNG) pour tous les bâtiments,
familles d'objets et éléments de nature, puis assemble une planche contact par catégorie.

    Blender -b --factory-startup --python art/render_icons.py

Sorties :
- `assets/icons/buildings/<nom>.png` (33 bâtiments)
- `assets/icons/items/<famille>.png` (18 familles d'objets)
- `assets/icons/nature/<nom>.png` (18 modèles de nature)
- `art/previews/contact_buildings.png`, `contact_items.png`, `contact_nature.png`
"""

import glob
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
ICONS_DIR = os.path.join(ROOT, "assets", "icons")
PREVIEWS_DIR = os.path.join(ROOT, "art", "previews")
os.makedirs(PREVIEWS_DIR, exist_ok=True)

ICON_SIZE = 192
SAMPLES = 16

# Couleurs représentatives (sRGB) pour photographier les maillages génériques teintés par Bevy.
ITEM_PREVIEW_RGB = {
    "ore": (0.78, 0.46, 0.20),
    "crystal": (0.72, 0.84, 0.98),
    "crushed_ore": (0.72, 0.40, 0.18),
    "ingot": (0.58, 0.64, 0.72),
    "plate": (0.88, 0.54, 0.34),
    "brick": (0.62, 0.54, 0.48),
    "rod": (0.68, 0.72, 0.78),
    "beam": (0.48, 0.54, 0.62),
    "wire": (0.90, 0.52, 0.25),
    "cable": (0.28, 0.32, 0.36),
    "gear": (0.72, 0.74, 0.78),
    "circuit": (0.20, 0.62, 0.34),
    "processor": (0.24, 0.32, 0.48),
    "motor": (0.30, 0.44, 0.60),
    "battery": (0.24, 0.66, 0.74),
    "canister": (0.22, 0.56, 0.46),
    "quantum": (0.42, 0.85, 0.98),
    "component": (0.66, 0.68, 0.72),
}

NATURE_PREVIEW_RGB = {
    "rock_0": (0.54, 0.50, 0.46),
    "rock_1": (0.46, 0.46, 0.48),
    "rock_2": (0.62, 0.44, 0.32),
    "broadleaf_0": (0.34, 0.54, 0.18),
    "broadleaf_1": (0.44, 0.58, 0.20),
    "broadleaf_2": (0.76, 0.52, 0.18),
    "willow_0": (0.38, 0.52, 0.20),
    "willow_1": (0.44, 0.55, 0.22),
    "conifer_0": (0.18, 0.38, 0.18),
    "conifer_1": (0.22, 0.42, 0.19),
    "conifer_2": (0.74, 0.80, 0.76),
    "trunk": (0.38, 0.26, 0.16),
    "cactus_0": (0.38, 0.52, 0.24),
    "cactus_1": (0.44, 0.55, 0.28),
    "dead_tree_0": (0.50, 0.40, 0.30),
    "dead_tree_1": (0.56, 0.46, 0.35),
    "reeds": (0.64, 0.58, 0.26),
    "nugget": (0.88, 0.54, 0.24),
}


def srgb(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def setup_studio(scene):
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = SAMPLES
    scene.cycles.use_adaptive_sampling = True
    scene.cycles.max_bounces = 4
    scene.cycles.diffuse_bounces = 2
    scene.cycles.glossy_bounces = 2
    scene.cycles.transparent_max_bounces = 4
    scene.render.resolution_x = ICON_SIZE
    scene.render.resolution_y = ICON_SIZE
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "AgX"

    world = bpy.data.worlds.new("Studio")
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.42, 0.48, 0.56, 1.0)
    bg.inputs["Strength"].default_value = 0.75
    scene.world = world

    # Éclairage studio 3 points constant (clé chaude, remplissage froid, contre-jour).
    def add_sun(name, energy, color, rot_deg):
        ld = bpy.data.lights.new(name, "SUN")
        ld.energy = energy
        ld.color = color
        ld.angle = math.radians(12)
        lo = bpy.data.objects.new(name, ld)
        lo.rotation_euler = tuple(math.radians(a) for a in rot_deg)
        scene.collection.objects.link(lo)

    add_sun("Key", 3.2, (1.0, 0.96, 0.90), (48, 0, -32))
    add_sun("Fill", 1.1, (0.80, 0.90, 1.0), (55, 0, 115))
    add_sun("Rim", 1.5, (1.0, 0.98, 0.95), (32, 0, 165))


def apply_vertex_color_material(obj, rgb, metallic=0.25, roughness=0.45):
    """Applique un matériau qui multiplie `Base Color` par l'attribut `COLOR_0` du maillage."""
    mat = bpy.data.materials.new("PreviewVCol")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness

    vcol = nt.nodes.new("ShaderNodeVertexColor")
    mix = nt.nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.blend_type = "MULTIPLY"
    mix.inputs["Factor"].default_value = 1.0
    lin = tuple(srgb(c) for c in rgb) + (1.0,)
    mix.inputs["B"].default_value = lin
    nt.links.new(vcol.outputs["Color"], mix.inputs["A"])
    nt.links.new(mix.outputs["Result"], bsdf.inputs["Base Color"])

    obj.data.materials.clear()
    obj.data.materials.append(mat)


def clamp_emissions_for_studio():
    """Ramène les émissions calibrées EV100 13 (15-60) à un niveau lisible en lumière studio."""
    for mat in bpy.data.materials:
        if not mat.use_nodes or mat.node_tree is None:
            continue
        for node in mat.node_tree.nodes:
            if node.type == "BSDF_PRINCIPLED":
                s = node.inputs["Emission Strength"].default_value
                if s > 4.0:
                    node.inputs["Emission Strength"].default_value = min(4.5, s * 0.12)


def frame_camera_ortho(scene, objs, azim_deg=-138.0, elev_deg=28.0, margin=1.18, clamp_ground=False):
    """Cadre automatiquement les objets en vue orthographique 3/4 avec marge constante."""
    deps = bpy.context.evaluated_depsgraph_get()
    pts = []
    for o in objs:
        if o.type != "MESH":
            continue
        eo = o.evaluated_get(deps)
        if eo.scale.length < 0.01:
            continue
        for corner in eo.bound_box:
            p = eo.matrix_world @ Vector(corner)
            if clamp_ground and p.z < 0.0:
                p = Vector((p.x, p.y, 0.0))
            pts.append(p)
    if not pts:
        return

    lo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    hi = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    center = (lo + hi) * 0.5
    diag = (hi - lo).length

    az = math.radians(azim_deg)
    el = math.radians(elev_deg)
    cam_dir = Vector((math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)))
    dist = max(4.0, diag * 2.5)

    cam_data = bpy.data.cameras.new("IconCam")
    cam_data.type = "ORTHO"
    cam = bpy.data.objects.new("IconCam", cam_data)
    cam.location = center + cam_dir * dist
    direction = (center - cam.location).normalized()
    cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(cam)
    scene.camera = cam

    # Projette les 8 coins de la boîte englobante dans le repère caméra pour calculer ortho_scale exact.
    bpy.context.view_layer.update()
    inv = cam.matrix_world.inverted()
    xs, ys = [], []
    for p in pts:
        q = inv @ p
        xs.append(q.x)
        ys.append(q.y)
    span_x = max(xs) - min(xs)
    span_y = max(ys) - min(ys)
    # Recentre la caméra sur le centre projeté.
    mid_x = 0.5 * (max(xs) + min(xs))
    mid_y = 0.5 * (max(ys) + min(ys))
    world_shift = cam.matrix_world.to_3x3() @ Vector((mid_x, mid_y, 0.0))
    cam.location += world_shift
    cam_data.ortho_scale = max(span_x, span_y, 0.1) * margin
    cam_data.clip_start = 0.01
    cam_data.clip_end = dist * 4.0


def render_glb_icon(glb_path, out_png, tint_rgb=None, metallic=0.25, roughness=0.45, azim_deg=-138.0, elev_deg=28.0):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    setup_studio(scene)
    bpy.ops.import_scene.gltf(filepath=glb_path)
    meshes = [o for o in scene.objects if o.type == "MESH"]
    # Pour les bâtiments animés, afficher la pose de repos propre (frame 0 de la piste Idle si présente).
    for o in scene.objects:
        if o.animation_data and o.animation_data.action:
            o.animation_data.action = None
    if tint_rgb is not None:
        for o in meshes:
            apply_vertex_color_material(o, tint_rgb, metallic=metallic, roughness=roughness)
    else:
        clamp_emissions_for_studio()
    frame_camera_ortho(scene, meshes, azim_deg=azim_deg, elev_deg=elev_deg, clamp_ground=(tint_rgb is None))
    scene.render.filepath = out_png
    bpy.ops.render.render(write_still=True)


def render_category(glb_paths, out_subdir, tint_map=None, metallic=0.25, roughness=0.45, azim_deg=-138.0, elev_deg=28.0):
    out_dir = os.path.join(ICONS_DIR, out_subdir)
    os.makedirs(out_dir, exist_ok=True)
    rendered = []
    for glb in sorted(glb_paths):
        name = os.path.splitext(os.path.basename(glb))[0]
        if name == "stargate":
            continue
        out_png = os.path.join(out_dir, f"{name}.png")
        tint = tint_map.get(name) if tint_map else None
        m = 0.65 if name in ("plate", "ingot", "rod", "beam", "gear", "wire", "motor") else metallic
        render_glb_icon(glb, out_png, tint_rgb=tint, metallic=m, roughness=roughness, azim_deg=azim_deg, elev_deg=elev_deg)
        rendered.append((name, out_png))
        print(f"ICON OK {out_subdir}/{name}.png")
    return rendered


def render_tool_icons():
    """Construit et rend les 5 icônes d'outils sans .glb (convoyeur, conduite, fondation, modules)."""
    import bmesh
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import blender_kit as kit

    out_dir = os.path.join(ICONS_DIR, "tools")
    os.makedirs(out_dir, exist_ok=True)
    rendered = []

    def build_conveyor(P, root):
        kit.box("Tapis", (0.64, 1.50, 0.09), (0, 0, 0.16), P["rubber"], root, bevel=0.01)
        for sx in (-0.34, 0.34):
            kit.box(f"Rail_{sx:+.2f}", (0.07, 1.54, 0.15), (sx, 0, 0.18), P["steel"], root, bevel=0.01)
        for sy in (-0.52, 0.52):
            kit.box(f"Pied_{sy:+.2f}", (0.72, 0.10, 0.14), (0, sy, 0.07), P["dark_steel"], root, bevel=0.01)
        # 3 chevrons jaunes directionnels sur le tapis.
        for sy in (-0.42, 0.0, 0.42):
            for s in (-1, 1):
                arm = kit.box(f"Chev_{sy:+.2f}_{s:+d}", (0.24, 0.06, 0.02), (s * 0.08, sy + 0.04, 0.215), P["hazard_yellow"], root)
                arm.rotation_euler = (0, 0, s * math.radians(38))

    def build_pipe(P, root):
        kit.lying_cylinder("Tube", 0.18, 1.44, (0, 0, 0.28), P["tank_white"], root, axis="Y", segments=24)
        for sy in (-0.64, 0.0, 0.64):
            r = kit.torus(f"Bride_{sy:+.2f}", 0.22, 0.035, (0, sy, 0.28), P["fluid_green"], root, segs=24, ring=10)
            r.rotation_euler = (math.pi / 2, 0, 0)
        for sy in (-0.42, 0.42):
            kit.box(f"Support_{sy:+.2f}", (0.42, 0.12, 0.20), (0, sy, 0.10), P["dark_steel"], root, bevel=0.012)

    def build_foundation(P, root):
        kit.box("Dalle", (2.0, 2.0, 0.28), (0, 0, 0.14), P["concrete"], root, bevel=0.03)
        kit.box("Cadre_av", (2.04, 0.08, 0.30), (0, -0.98, 0.15), P["dark_steel"], root, bevel=0.01)
        kit.box("Cadre_ar", (2.04, 0.08, 0.30), (0, 0.98, 0.15), P["dark_steel"], root, bevel=0.01)
        kit.box("Cadre_G", (0.08, 2.04, 0.30), (-0.98, 0, 0.15), P["dark_steel"], root, bevel=0.01)
        kit.box("Cadre_D", (0.08, 2.04, 0.30), (0.98, 0, 0.15), P["dark_steel"], root, bevel=0.01)
        kit.box("Joint_x", (1.92, 0.04, 0.02), (0, 0, 0.285), P["concrete_dark"], root)
        kit.box("Joint_y", (0.04, 1.92, 0.02), (0, 0, 0.285), P["concrete_dark"], root)

    def build_module(P, root, accent_key, glow_key):
        kit.box("Socle", (0.72, 0.72, 0.10), (0, 0, 0.05), P["graphite"], root, bevel=0.015)
        kit.box("Corps", (0.66, 0.66, 0.32), (0, 0, 0.24), P[accent_key], root, bevel=0.03)
        kit.box("Capot", (0.58, 0.58, 0.08), (0, 0, 0.42), P["dark_steel"], root, bevel=0.015)
        kit.cylinder("Pastille", 0.16, 0.05, (0, 0, 0.47), P[glow_key], root, segments=20)
        for sx in (-0.28, 0.28):
            kit.box(f"Ailette_{sx:+.2f}", (0.06, 0.54, 0.24), (sx * 1.15, 0, 0.24), P["steel"], root, bevel=0.008)

    tools = [
        ("conveyor", build_conveyor),
        ("pipe", build_pipe),
        ("foundation", build_foundation),
        ("module_speed", lambda P, r: build_module(P, r, "survey_teal", "glow_cyan")),
        ("module_efficiency", lambda P, r: build_module(P, r, "fluid_green", "glow_green")),
    ]
    for name, fn in tools:
        kit.start(f"TOOL_{name}")
        scene = bpy.context.scene
        setup_studio(scene)
        P = kit.palette()
        root = kit.empty(name, (0, 0, 0))
        fn(P, root)
        clamp_emissions_for_studio()
        meshes = [o for o in scene.objects if o.type == "MESH"]
        frame_camera_ortho(scene, meshes, azim_deg=-132.0, elev_deg=30.0)
        out_png = os.path.join(out_dir, f"{name}.png")
        scene.render.filepath = out_png
        bpy.ops.render.render(write_still=True)
        rendered.append((name, out_png))
        print(f"ICON OK tools/{name}.png")
    return rendered


def make_contact_sheet(entries, out_path, cols=6, pad=12, tint_map=None):
    """Assemble une planche contact PNG depuis la liste [(nom, chemin_png)]."""
    if not entries:
        return
    rows = (len(entries) + cols - 1) // cols
    cell = ICON_SIZE
    W = cols * cell + pad * (cols + 1)
    H = rows * cell + pad * (rows + 1)
    # Fond anthracite (format Blender bottom-up RGBA float32).
    canvas = np.empty((H, W, 4), dtype=np.float32)
    canvas[:, :, 0:3] = (0.12, 0.13, 0.15)
    canvas[:, :, 3] = 1.0

    for idx, (name, png_path) in enumerate(entries):
        r, c = divmod(idx, cols)
        x0 = pad + c * (cell + pad)
        # Ligne 0 en haut de l'image (y élevé en repère bottom-up Blender).
        y0 = H - (r + 1) * (cell + pad)
        # Fond de case légèrement plus clair.
        canvas[y0 : y0 + cell, x0 : x0 + cell, 0:3] = (0.20, 0.22, 0.25)
        img = bpy.data.images.load(png_path, check_existing=False)
        px = np.array(img.pixels[:], dtype=np.float32).reshape((img.size[1], img.size[0], 4))
        bpy.data.images.remove(img)
        h, w = min(cell, px.shape[0]), min(cell, px.shape[1])
        rgb = px[:h, :w, 0:3]
        if tint_map and name in tint_map:
            t = np.array(tint_map[name], dtype=np.float32)
            rgb = np.clip(rgb * t[None, None, :], 0.0, 1.0)
        a = px[:h, :w, 3:4]
        bg = canvas[y0 : y0 + h, x0 : x0 + w, 0:3]
        canvas[y0 : y0 + h, x0 : x0 + w, 0:3] = rgb * a + bg * (1.0 - a)

    out_img = bpy.data.images.new("Sheet", width=W, height=H, alpha=False)
    out_img.pixels.foreach_set(canvas.ravel())
    out_img.filepath_raw = out_path
    out_img.file_format = "PNG"
    out_img.save()
    bpy.data.images.remove(out_img)
    print("SHEET OK", out_path, f"({len(entries)} vignettes)")


def main():
    only_sheets = "--sheets-only" in sys.argv
    only_items_tools = "--items-tools" in sys.argv
    if only_sheets:
        buildings = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "buildings", "*.png")))]
        tools = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "tools", "*.png")))]
        items = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "items", "*.png")))]
        nature = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "nature", "*.png")))]
    elif only_items_tools:
        buildings = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "buildings", "*.png")))]
        tools = render_tool_icons()
        neutral_items = {k: (0.95, 0.95, 0.95) for k in ITEM_PREVIEW_RGB}
        items = render_category(glob.glob(os.path.join(ROOT, "assets", "models", "items", "*.glb")), "items", tint_map=neutral_items, metallic=0.18, roughness=0.40, azim_deg=-135.0, elev_deg=32.0)
        nature = [(os.path.splitext(os.path.basename(p))[0], p) for p in sorted(glob.glob(os.path.join(ICONS_DIR, "nature", "*.png")))]
    else:
        buildings = render_category(glob.glob(os.path.join(ROOT, "assets", "models", "*.glb")), "buildings", azim_deg=-132.0, elev_deg=28.0)
        tools = render_tool_icons()
        neutral_items = {k: (0.95, 0.95, 0.95) for k in ITEM_PREVIEW_RGB}
        items = render_category(glob.glob(os.path.join(ROOT, "assets", "models", "items", "*.glb")), "items", tint_map=neutral_items, metallic=0.18, roughness=0.40, azim_deg=-135.0, elev_deg=32.0)
        nature = render_category(glob.glob(os.path.join(ROOT, "assets", "models", "nature", "*.glb")), "nature", tint_map=NATURE_PREVIEW_RGB, metallic=0.0, roughness=0.90, azim_deg=-135.0, elev_deg=22.0)
    make_contact_sheet(buildings + tools, os.path.join(PREVIEWS_DIR, "contact_buildings.png"), cols=7)
    make_contact_sheet(items, os.path.join(PREVIEWS_DIR, "contact_items.png"), cols=6, tint_map=ITEM_PREVIEW_RGB)
    make_contact_sheet(nature, os.path.join(PREVIEWS_DIR, "contact_nature.png"), cols=6)
    print(f"ALL ICONS OK: {len(buildings)} buildings, {len(tools)} tools, {len(items)} items, {len(nature)} nature")


if __name__ == "__main__":
    main()
