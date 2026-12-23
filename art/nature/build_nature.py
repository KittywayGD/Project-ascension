"""Génère les modèles 3D de nature (arbres par espèce, flore et formations géologiques)
en `.glb` dans `assets/models/nature/` ainsi que `art/nature/nature.blend`.

    Blender -b --factory-startup --python art/nature/build_nature.py

Conventions alignées sur `src/world/mod.rs` (Bevy Y-up, export glTF Y-up) :
- `rock_0..2` : centrés en (0,0,0), inscrits dans [-1, +1]^3 (mis à l'échelle par `rock.half_extents()`) ;
- `broadleaf_0..2`, `willow_0..1` : centrés en (0,0,0), rayon ~1 (mis à l'échelle par `(r, crown_h/2, r)`) ;
- `conifer_0..2` : centrés en (0,0,0), hauteur 1 (`[-0.5, +0.5]`), rayon ~1 (`(r, crown_h, r)`) ;
- `trunk` : centré en (0,0,0), hauteur 1 (`[-0.5, +0.5]`), rayon 1 avec empattement racinaire ;
- `cactus_0..1`, `dead_tree_0..1`, `reeds` : posés sur Z = 0, hauteur 1 (`[0, 1]`), rayon ~1 ;
- `nugget` : cristal de gisement centré en (0,0,0), rayon ~1, très distinct des rochers.

Chaque maillage porte des couleurs de sommets `COLOR_0` (dégradé ombre dessous / soleil au sommet),
que Bevy multiplie par la teinte du biome (`PlantMaterials`, `RockMaterials`, `ores`).
"""

import math
import os
import random
import sys

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import blender_kit as kit  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
OUT_DIR = os.path.join(kit.ROOT, "assets", "models", "nature")
os.makedirs(OUT_DIR, exist_ok=True)


def merge_sub(dst, src, tint=(1.0, 1.0, 1.0)):
    col_dst = dst.loops.layers.color.verify()
    vmap = {v: dst.verts.new(v.co) for v in src.verts}
    for f in src.faces:
        nf = dst.faces.new([vmap[v] for v in f.verts])
        for loop in nf.loops:
            loop[col_dst] = (tint[0], tint[1], tint[2], 1.0)
    src.free()


def add_cluster_blob(bm, loc, radius, scale=(1, 1, 1), subdiv=1, jitter=0.14, seed=1, tint=(1, 1, 1)):
    sub = bmesh.new()
    bmesh.ops.create_icosphere(sub, subdivisions=subdiv, radius=radius)
    rng = random.Random(seed)
    for v in sub.verts:
        f = 1.0 + rng.uniform(-jitter, jitter)
        v.co = Vector((v.co.x * scale[0] * f, v.co.y * scale[1] * f, v.co.z * scale[2] * f))
    bmesh.ops.translate(sub, vec=loc, verts=sub.verts)
    merge_sub(bm, sub, tint)


def add_tapered_limb(bm, p1, p2, r1, r2, segs=6, tint=(1, 1, 1)):
    v1, v2 = Vector(p1), Vector(p2)
    diff = v2 - v1
    length = diff.length
    if length < 1e-4:
        return
    sub = bmesh.new()
    bmesh.ops.create_cone(sub, cap_ends=True, segments=segs, radius1=r1, radius2=r2, depth=length)
    quat = Vector((0, 0, 1)).rotation_difference(diff.normalized())
    mat = Matrix.Translation((v1 + v2) * 0.5) @ quat.to_matrix().to_4x4()
    bmesh.ops.transform(sub, matrix=mat, verts=sub.verts)
    merge_sub(bm, sub, tint)


def finalize_nature(bm, name, sunlit_range=None, flat=True, shade_low=(0.62, 0.60, 0.62), shade_high=(1.20, 1.14, 0.94)):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    zs = [v.co.z for v in bm.verts]
    lo, hi = (min(zs), max(zs)) if sunlit_range is None else sunlit_range
    span = max(1e-3, hi - lo)
    col = bm.loops.layers.color.verify()
    for f in bm.faces:
        for loop in f.loops:
            c = loop[col]
            t = max(0.0, min(1.0, (loop.vert.co.z - lo) / span))
            r = shade_low[0] + (shade_high[0] - shade_low[0]) * t
            g = shade_low[1] + (shade_high[1] - shade_low[1]) * t
            b = shade_low[2] + (shade_high[2] - shade_low[2]) * t
            loop[col] = (min(1.0, c[0] * r), min(1.0, c[1] * g), min(1.0, c[2] * b), 1.0)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = not flat
    if not flat:
        mesh.set_sharp_from_angle(angle=math.radians(40.0))
    return mesh


# --- Rochers et formations géologiques (centrés en 0, inscrits dans [-1, +1]^3) ------------


def build_rock_stratified():
    """Rocher stratifié à bancs sédimentaires horizontaux."""
    bm = bmesh.new()
    rng = random.Random(101)
    # 3 strates empilées décalées avec bords taillés.
    tiers = [
        (0.0, -0.45, 0.98, 0.56, 0.92),
        (0.08, 0.05, 0.88, 0.52, 0.98),
        (-0.06, 0.52, 0.68, 0.44, 1.05),
    ]
    for dx, z, rad, h, tint in tiers:
        sub = bmesh.new()
        bmesh.ops.create_cone(sub, cap_ends=True, segments=9, radius1=rad, radius2=rad * 0.86, depth=h)
        for v in sub.verts:
            ang = math.atan2(v.co.y, v.co.x)
            n = 1.0 + 0.16 * math.sin(ang * 3 + z * 4) + rng.uniform(-0.08, 0.08)
            v.co.x *= n
            v.co.y *= n * 0.92
        bmesh.ops.translate(sub, vec=(dx, rng.uniform(-0.08, 0.08), z), verts=sub.verts)
        merge_sub(bm, sub, (tint, tint, tint))
    return finalize_nature(bm, "rock_0", flat=True, shade_low=(0.68, 0.66, 0.65), shade_high=(1.12, 1.10, 1.04))


def build_rock_crag():
    """Bloc granitique anguleux à plans de fracture nets."""
    bm = bmesh.new()
    add_cluster_blob(bm, (0, 0, 0.0), 0.96, (1.02, 0.92, 0.98), subdiv=2, jitter=0.22, seed=202, tint=(1.0, 1.0, 1.0))
    # Épaulement latéral.
    add_cluster_blob(bm, (0.48, -0.25, -0.32), 0.56, (0.95, 1.05, 0.72), subdiv=1, jitter=0.20, seed=209, tint=(0.88, 0.88, 0.88))
    return finalize_nature(bm, "rock_1", flat=True, shade_low=(0.66, 0.65, 0.66), shade_high=(1.14, 1.12, 1.08))


def build_rock_outcrop():
    """Affleurement tabulaire partiellement enterré avec éboulis satellites."""
    bm = bmesh.new()
    add_cluster_blob(bm, (-0.10, 0.0, -0.08), 0.92, (1.05, 0.96, 0.82), subdiv=1, jitter=0.18, seed=303, tint=(1.0, 1.0, 1.0))
    add_cluster_blob(bm, (0.58, 0.34, -0.42), 0.44, (1.0, 0.88, 0.68), subdiv=1, jitter=0.22, seed=311, tint=(0.86, 0.86, 0.84))
    add_cluster_blob(bm, (-0.55, -0.38, -0.48), 0.38, (0.92, 1.05, 0.62), subdiv=1, jitter=0.20, seed=319, tint=(0.82, 0.82, 0.80))
    return finalize_nature(bm, "rock_2", flat=True, shade_low=(0.66, 0.65, 0.64), shade_high=(1.10, 1.08, 1.04))


# --- Feuillus (3 variantes, centrées en 0, rayon ~1) --------------------------------------


def build_broadleaf(variant):
    bm = bmesh.new()
    if variant == 0:
        # Chêne étalé à 6 houppiers étagés.
        blobs = [
            ((0.0, 0.0, 0.38), 0.62, (1.05, 1.05, 0.82)),
            ((0.46, 0.22, -0.10), 0.54, (1.0, 0.95, 0.78)),
            ((-0.44, 0.24, -0.06), 0.52, (0.98, 1.0, 0.80)),
            ((0.18, -0.46, -0.14), 0.50, (1.02, 0.95, 0.76)),
            ((-0.36, -0.34, -0.20), 0.48, (0.96, 0.98, 0.78)),
            ((0.0, 0.0, -0.34), 0.56, (1.08, 1.08, 0.68)),
        ]
    elif variant == 1:
        # Houppier élancé asymétrique (type bouleau / frêne).
        blobs = [
            ((0.06, 0.02, 0.54), 0.48, (0.92, 0.92, 0.96)),
            ((-0.26, 0.24, 0.14), 0.54, (0.95, 0.95, 0.88)),
            ((0.34, -0.18, 0.04), 0.52, (0.94, 0.96, 0.86)),
            ((-0.22, -0.32, -0.26), 0.50, (0.98, 0.94, 0.82)),
            ((0.20, 0.32, -0.30), 0.48, (0.95, 0.98, 0.80)),
        ]
    else:
        # Couronne ample à 7 lobes bouffants.
        blobs = [
            ((0.0, 0.0, 0.34), 0.58, (1.12, 1.05, 0.78)),
            ((0.52, 0.0, -0.12), 0.48, (1.0, 1.0, 0.76)),
            ((-0.50, 0.08, -0.08), 0.50, (1.0, 0.96, 0.78)),
            ((0.06, 0.50, -0.10), 0.48, (0.98, 1.0, 0.78)),
            ((-0.08, -0.50, -0.16), 0.48, (1.02, 0.96, 0.76)),
            ((0.32, -0.34, 0.18), 0.44, (0.95, 0.95, 0.82)),
            ((-0.28, 0.34, 0.16), 0.44, (0.95, 0.95, 0.82)),
        ]
    for idx, (loc, rad, scl) in enumerate(blobs):
        add_cluster_blob(bm, loc, rad, scl, subdiv=1, jitter=0.14, seed=400 + variant * 30 + idx)
    return finalize_nature(bm, f"broadleaf_{variant}", flat=True)


# --- Saules pleureurs (2 variantes, rideaux pendants près de l'eau) -----------------------


def build_willow(variant):
    bm = bmesh.new()
    # Coupole ample en étages feuillus.
    add_cluster_blob(bm, (0, 0, 0.44), 0.68, (1.18, 1.18, 0.64), subdiv=1, jitter=0.14, seed=500 + variant * 20)
    add_cluster_blob(bm, (0.28, -0.22, 0.24), 0.56, (1.10, 1.05, 0.62), subdiv=1, jitter=0.14, seed=505 + variant * 20)
    add_cluster_blob(bm, (-0.26, 0.24, 0.22), 0.56, (1.05, 1.10, 0.62), subdiv=1, jitter=0.14, seed=509 + variant * 20)
    # Rideaux pendants effilés vers le bas (plus gracieux et naturels).
    n = 10 if variant == 0 else 12
    for k in range(n):
        a = k * 2 * math.pi / n + variant * 0.28
        r_off = 0.66 + 0.10 * math.sin(k * 1.9)
        length = 0.88 + 0.28 * ((k + variant) % 3) / 2.0
        sub = bmesh.new()
        bmesh.ops.create_cone(sub, cap_ends=True, segments=6, radius1=0.04, radius2=0.22, depth=length)
        bmesh.ops.translate(sub, vec=(r_off * math.cos(a), r_off * math.sin(a), 0.26 - length * 0.5), verts=sub.verts)
        merge_sub(bm, sub, (0.94, 0.98, 0.92))
    return finalize_nature(bm, f"willow_{variant}", flat=True)


# --- Conifères (3 variantes, hauteur 1 centrée [-0.5, +0.5], rayon ~1) --------------------


def build_conifer(variant):
    bm = bmesh.new()
    rng = random.Random(600 + variant * 40)
    if variant == 0:
        # Épicéa classique 4 étages.
        tiers = [(-0.50, 1.00, 0.38), (-0.24, 0.80, 0.36), (0.02, 0.58, 0.34), (0.26, 0.34, 0.26)]
    elif variant == 1:
        # Pin élancé 5 étages serrés.
        tiers = [(-0.50, 0.92, 0.30), (-0.28, 0.78, 0.28), (-0.06, 0.62, 0.26), (0.14, 0.44, 0.24), (0.30, 0.26, 0.22)]
    else:
        # Sapin robuste 4 étages larges et irréguliers.
        tiers = [(-0.50, 1.05, 0.42), (-0.22, 0.84, 0.38), (0.06, 0.56, 0.32), (0.28, 0.30, 0.24)]

    for k, (z_bot, rad, h) in enumerate(tiers):
        sub = bmesh.new()
        segs = 9
        bmesh.ops.create_cone(sub, cap_ends=True, segments=segs, radius1=rad, radius2=0.02, depth=h)
        # Ondule légèrement le bord inférieur pour évoquer des branches distinctes.
        for v in sub.verts:
            if v.co.z < 0:
                ang = math.atan2(v.co.y, v.co.x)
                r_mod = 1.0 + 0.14 * math.sin(ang * 4.0 + k * 1.3) + rng.uniform(-0.05, 0.05)
                v.co.x *= r_mod
                v.co.y *= r_mod
                v.co.z -= 0.03 * (r_mod - 1.0)
        rot = Euler((0, 0, k * 0.7 + variant * 0.4), "XYZ").to_matrix().to_4x4()
        mat = Matrix.Translation((0, 0, z_bot + h * 0.5)) @ rot
        bmesh.ops.transform(sub, matrix=mat, verts=sub.verts)
        merge_sub(bm, sub)
    return finalize_nature(bm, f"conifer_{variant}", sunlit_range=(-0.5, 0.5), flat=True)


# --- Tronc organique avec empattement racinaire (centré [-0.5, +0.5], rayon ~1) -----------


def build_trunk():
    bm = bmesh.new()
    # Fût principal légèrement évasé vers la base.
    add_tapered_limb(bm, (0, 0, -0.50), (0.04, 0.02, 0.50), 1.15, 0.72, segs=8, tint=(1.0, 1.0, 1.0))
    # 4 contreforts racinaires à la base.
    for k in range(4):
        a = k * math.pi / 2 + 0.35
        add_tapered_limb(
            bm,
            (1.55 * math.cos(a), 1.55 * math.sin(a), -0.50),
            (0.45 * math.cos(a), 0.45 * math.sin(a), -0.14),
            0.55,
            0.38,
            segs=5,
            tint=(0.82, 0.80, 0.78),
        )
    # 2 départs de branches maîtresses au sommet.
    for k, a in enumerate((0.6, 3.6)):
        add_tapered_limb(
            bm,
            (0, 0, 0.24),
            (0.95 * math.cos(a), 0.95 * math.sin(a), 0.50),
            0.46,
            0.24,
            segs=5,
            tint=(0.94, 0.92, 0.90),
        )
    return finalize_nature(bm, "trunk", sunlit_range=(-0.5, 0.5), flat=True, shade_low=(0.70, 0.68, 0.66), shade_high=(1.10, 1.06, 1.00))


# --- Cactus candélabres (2 variantes, posés sur Z = 0, hauteur 1) -------------------------


def build_cactus(variant):
    bm = bmesh.new()
    # Colonne centrale côtelée + dôme arrondi.
    add_tapered_limb(bm, (0, 0, 0.0), (0, 0, 0.94), 0.28, 0.24, segs=8)
    add_cluster_blob(bm, (0, 0, 0.94), 0.22, (1, 1, 0.55), subdiv=1, jitter=0.04, seed=700)
    arms = [(0.68, 0.36, 0.76, 0.18), (-0.65, 0.48, 0.88, 0.17)] if variant == 0 else [
        (0.62, 0.32, 0.82, 0.18),
        (-0.58, 0.42, 0.72, 0.16),
        (0.0, 0.54, 0.84, 0.15),
    ]
    for idx, (ax, z0, z1, r) in enumerate(arms):
        if idx == 2:
            # 3e bras vers +Y.
            add_tapered_limb(bm, (0, 0, z0), (0, 0.55, z0 + 0.04), r * 0.95, r * 0.88, segs=6)
            add_tapered_limb(bm, (0, 0.55, z0 + 0.02), (0, 0.55, z1), r, r * 0.88, segs=7)
            add_cluster_blob(bm, (0, 0.55, z1), r * 0.88, (1, 1, 0.55), subdiv=1, jitter=0.03, seed=710 + idx)
        else:
            add_tapered_limb(bm, (0, 0, z0), (ax, 0, z0 + 0.04), r * 0.95, r * 0.88, segs=6)
            add_tapered_limb(bm, (ax, 0, z0 + 0.02), (ax, 0, z1), r, r * 0.88, segs=7)
            add_cluster_blob(bm, (ax, 0, z1), r * 0.88, (1, 1, 0.55), subdiv=1, jitter=0.03, seed=710 + idx)
    return finalize_nature(bm, f"cactus_{variant}", sunlit_range=(0.0, 1.0), flat=True)


# --- Arbres morts (2 variantes, posés sur Z = 0, hauteur 1) -------------------------------


def build_dead_tree(variant):
    bm = bmesh.new()
    lean = 0.08 if variant == 0 else -0.10
    add_tapered_limb(bm, (0, 0, 0.0), (lean, 0.03, 0.56), 0.18, 0.10, segs=7)
    add_tapered_limb(bm, (lean, 0.03, 0.54), (lean * 1.4, -0.04, 0.96), 0.10, 0.03, segs=6)
    # Racines noueuses.
    for k in range(3):
        a = k * 2.1 + variant
        add_tapered_limb(bm, (0.34 * math.cos(a), 0.34 * math.sin(a), 0.0), (0, 0, 0.14), 0.07, 0.05, segs=5)
    # Branches principales + fourches.
    branches = [
        ((lean * 0.8, 0.02, 0.42), (0.64, 0.24, 0.72), 0.07, 0.025),
        ((0.40, 0.15, 0.58), (0.76, -0.12, 0.86), 0.04, 0.015),
        ((lean, 0.03, 0.52), (-0.58, -0.28, 0.80), 0.065, 0.022),
        ((-0.34, -0.16, 0.68), (-0.68, 0.18, 0.92), 0.038, 0.015),
        ((lean * 1.2, 0.0, 0.70), (0.14, 0.56, 0.94), 0.048, 0.016),
    ]
    for p1, p2, r1, r2 in branches:
        if variant == 1:
            p1 = (-p1[0], p1[1], p1[2])
            p2 = (-p2[0], p2[1], p2[2])
        add_tapered_limb(bm, p1, p2, r1, r2, segs=5)
    return finalize_nature(bm, f"dead_tree_{variant}", sunlit_range=(0.0, 1.0), flat=True)


# --- Roseaux et quenouilles (posés sur Z = 0, hauteur 1) ----------------------------------


def build_reeds():
    bm = bmesh.new()
    for k in range(11):
        angle = k * 2.39996
        d = math.sqrt((k + 0.5) / 11.0) * 0.72
        h = 0.68 + 0.32 * ((k * 0.37) % 1.0)
        bx, by = d * math.cos(angle), d * math.sin(angle)
        tx, ty = (d + 0.18 * d) * math.cos(angle), (d + 0.18 * d) * math.sin(angle)
        add_tapered_limb(bm, (bx, by, 0.0), (tx, ty, h), 0.045, 0.014, segs=4, tint=(1.0, 1.0, 0.96))
        # Quenouille brun sombre sur 1 tige sur 3.
        if k % 3 == 0:
            add_tapered_limb(
                bm,
                (bx + (tx - bx) * 0.74, by + (ty - by) * 0.74, h * 0.74),
                (bx + (tx - bx) * 0.92, by + (ty - by) * 0.92, h * 0.92),
                0.055,
                0.052,
                segs=6,
                tint=(0.45, 0.32, 0.22),
            )
    return finalize_nature(bm, "reeds", sunlit_range=(0.0, 1.0), flat=True)


# --- Affleurement cristallin de gisement (très distinct d'un rocher décoratif) ------------


def build_nugget():
    """Grappe de cristaux / filons anguleux jaillissant du gisement."""
    bm = bmesh.new()
    prisms = [
        ((0.0, 0.0, -0.30), (0.08, -0.05, 0.95), 0.42, 0.12),
        ((0.35, 0.20, -0.35), (0.72, 0.42, 0.58), 0.30, 0.08),
        ((-0.38, 0.16, -0.35), (-0.75, 0.35, 0.52), 0.28, 0.08),
        ((0.10, -0.38, -0.35), (0.24, -0.78, 0.44), 0.26, 0.07),
        ((-0.24, -0.30, -0.35), (-0.52, -0.62, 0.34), 0.24, 0.06),
    ]
    for p1, p2, r1, r2 in prisms:
        add_tapered_limb(bm, p1, p2, r1, r2, segs=6, tint=(1.04, 1.04, 1.04))
    add_cluster_blob(bm, (0, 0, -0.32), 0.68, (1.15, 1.10, 0.55), subdiv=1, jitter=0.22, seed=808, tint=(0.76, 0.76, 0.76))
    return finalize_nature(bm, "nugget", flat=True, shade_low=(0.72, 0.72, 0.72), shade_high=(1.22, 1.22, 1.22))


ASSETS = [
    ("rock_0", build_rock_stratified),
    ("rock_1", build_rock_crag),
    ("rock_2", build_rock_outcrop),
    ("broadleaf_0", lambda: build_broadleaf(0)),
    ("broadleaf_1", lambda: build_broadleaf(1)),
    ("broadleaf_2", lambda: build_broadleaf(2)),
    ("willow_0", lambda: build_willow(0)),
    ("willow_1", lambda: build_willow(1)),
    ("conifer_0", lambda: build_conifer(0)),
    ("conifer_1", lambda: build_conifer(1)),
    ("conifer_2", lambda: build_conifer(2)),
    ("trunk", build_trunk),
    ("cactus_0", lambda: build_cactus(0)),
    ("cactus_1", lambda: build_cactus(1)),
    ("dead_tree_0", lambda: build_dead_tree(0)),
    ("dead_tree_1", lambda: build_dead_tree(1)),
    ("reeds", build_reeds),
    ("nugget", build_nugget),
]


def export_all():
    for name, builder in ASSETS:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        scene = bpy.context.scene
        scene.unit_settings.system = "METRIC"
        mat = kit.material(f"Nature_{name}", (0.85, 0.85, 0.85), rough=0.92)
        mesh = builder()
        mesh.name = name
        mesh.materials.append(mat)
        obj = bpy.data.objects.new(name, mesh)
        scene.collection.objects.link(obj)
        glb_path = os.path.join(OUT_DIR, f"{name}.glb")
        bpy.ops.export_scene.gltf(
            filepath=glb_path,
            export_format="GLB",
            export_yup=True,
            export_cameras=False,
            export_lights=False,
            export_animations=False,
        )
        print("NATURE OK", name, f"verts={len(mesh.vertices)} faces={len(mesh.polygons)}")

    # Scène source récapitulative `art/nature/nature.blend`.
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    mat = kit.material("Nature_preview", (0.45, 0.62, 0.35), rough=0.9)
    cols = 6
    for idx, (name, builder) in enumerate(ASSETS):
        mesh = builder()
        mesh.name = name
        mesh.materials.append(mat)
        obj = bpy.data.objects.new(name, mesh)
        obj.location = ((idx % cols) * 3.0, -(idx // cols) * 3.0, 0.0)
        scene.collection.objects.link(obj)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "nature.blend"))
    print("NATURE BLEND OK", os.path.join(HERE, "nature.blend"))


if __name__ == "__main__":
    export_all()
