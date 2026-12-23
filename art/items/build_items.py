"""Génère les 18 familles d'objets 3D transportables sur convoyeurs (`assets/models/items/*.glb`)
ainsi que la scène source `art/items/items.blend` les réunissant toutes.

    Blender -b --factory-startup --python art/items/build_items.py

Conventions :
- Chaque famille est exportée en 1 seul maillage (1 primitive glTF) avec couleurs de sommets
  (`COLOR_0`) pour le relief (creux sombres, arêtes lumineuses), ce qui permet à Bevy de
  combiner librement `Mesh3d(famille)` + `MeshMaterial3d(couleur de l'objet)` sur le pool
  d'entités des convoyeurs sans aucun surcoût.
- Origine centrée en X/Y, base posée à Z = 0, encombrement ≤ 0,34 × 0,34 m (tapis = 0,60 m).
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
OUT_DIR = os.path.join(kit.ROOT, "assets", "models", "items")
os.makedirs(OUT_DIR, exist_ok=True)


def add_box(bm, size, loc=(0, 0, 0), rot=(0, 0, 0), shade=1.0, bevel=0.0):
    sub = bmesh.new()
    bmesh.ops.create_cube(sub, size=1.0)
    bmesh.ops.scale(sub, vec=size, verts=sub.verts)
    if bevel > 0:
        bmesh.ops.bevel(sub, geom=sub.edges[:], offset=min(bevel, min(size) * 0.4), segments=1, affect="EDGES")
    mat = Matrix.Translation(loc) @ Euler(rot, "XYZ").to_matrix().to_4x4()
    bmesh.ops.transform(sub, matrix=mat, verts=sub.verts)
    _merge_with_shade(bm, sub, shade)


def add_cyl(bm, r1, depth, loc=(0, 0, 0), rot=(0, 0, 0), segs=16, r2=None, shade=1.0):
    sub = bmesh.new()
    bmesh.ops.create_cone(
        sub,
        cap_ends=True,
        segments=segs,
        radius1=r1,
        radius2=r1 if r2 is None else r2,
        depth=depth,
    )
    mat = Matrix.Translation(loc) @ Euler(rot, "XYZ").to_matrix().to_4x4()
    bmesh.ops.transform(sub, matrix=mat, verts=sub.verts)
    _merge_with_shade(bm, sub, shade)


def add_ico(bm, radius, loc=(0, 0, 0), scale=(1, 1, 1), subdiv=1, jitter=0.0, seed=1, shade=1.0):
    sub = bmesh.new()
    bmesh.ops.create_icosphere(sub, subdivisions=subdiv, radius=radius)
    if jitter > 0:
        rng = random.Random(seed)
        for v in sub.verts:
            f = 1.0 + rng.uniform(-jitter, jitter)
            v.co = Vector((v.co.x * scale[0] * f, v.co.y * scale[1] * f, v.co.z * scale[2] * f))
    else:
        bmesh.ops.scale(sub, vec=scale, verts=sub.verts)
    bmesh.ops.translate(sub, vec=loc, verts=sub.verts)
    _merge_with_shade(bm, sub, shade)


def add_torus(bm, major, minor, loc=(0, 0, 0), rot=(0, 0, 0), segs=20, ring=8, shade=1.0):
    sub = bmesh.new()
    verts = []
    for i in range(segs):
        a = 2 * math.pi * i / segs
        row = []
        for j in range(ring):
            b = 2 * math.pi * j / ring
            r = major + minor * math.cos(b)
            row.append(sub.verts.new((r * math.cos(a), r * math.sin(a), minor * math.sin(b))))
        verts.append(row)
    for i in range(segs):
        for j in range(ring):
            sub.faces.new(
                (
                    verts[i][j],
                    verts[(i + 1) % segs][j],
                    verts[(i + 1) % segs][(j + 1) % ring],
                    verts[i][(j + 1) % ring],
                )
            )
    mat = Matrix.Translation(loc) @ Euler(rot, "XYZ").to_matrix().to_4x4()
    bmesh.ops.transform(sub, matrix=mat, verts=sub.verts)
    _merge_with_shade(bm, sub, shade)


def _merge_with_shade(dst, src, shade):
    col_src = src.loops.layers.color.verify()
    for f in src.faces:
        for loop in f.loops:
            loop[col_src] = (shade, shade, shade, 1.0)
    # Copie géométrie + couleur de boucle dans dst.
    col_dst = dst.loops.layers.color.verify()
    vmap = {v: dst.verts.new(v.co) for v in src.verts}
    for f in src.faces:
        nf = dst.faces.new([vmap[v] for v in f.verts])
        for loop in nf.loops:
            loop[col_dst] = (shade, shade, shade, 1.0)
    src.free()


def finalize_bmesh(bm, flat=False):
    """Recale la base à Z = 0, ajoute un léger gradient vertical sur COLOR_0."""
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    zs = [v.co.z for v in bm.verts]
    z_min, z_max = min(zs), max(zs)
    bmesh.ops.translate(bm, vec=(0.0, 0.0, -z_min), verts=bm.verts)
    span = max(0.05, z_max - z_min)
    col_layer = bm.loops.layers.color.verify()
    for f in bm.faces:
        for loop in f.loops:
            c = loop[col_layer]
            t = max(0.0, min(1.0, loop.vert.co.z / span))
            grad = 0.72 + 0.34 * t
            loop[col_layer] = (
                min(1.0, c[0] * grad),
                min(1.0, c[1] * grad),
                min(1.0, c[2] * grad),
                1.0,
            )
    mesh = bpy.data.meshes.new("ItemMesh")
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = not flat
    if not flat:
        mesh.set_sharp_from_angle(angle=math.radians(38.0))
    return mesh


# --- 18 constructeurs de familles d'objets --------------------------------------------------


def build_ore():
    """Minerais bruts : 3 fragments anguleux irréguliers avec facettes."""
    bm = bmesh.new()
    add_ico(bm, 0.115, (-0.03, -0.02, 0.09), (1.15, 0.95, 0.85), subdiv=1, jitter=0.28, seed=11, shade=1.0)
    add_ico(bm, 0.085, (0.08, 0.04, 0.06), (0.95, 1.15, 0.75), subdiv=1, jitter=0.25, seed=23, shade=0.84)
    add_ico(bm, 0.070, (-0.07, 0.07, 0.05), (1.0, 0.9, 0.85), subdiv=1, jitter=0.26, seed=37, shade=1.08)
    return finalize_bmesh(bm, flat=True)


def build_crystal():
    """Cristaux / quartz : gerbe de prismes hexagonaux pointus."""
    bm = bmesh.new()
    specs = [
        ((0.0, 0.0, 0.12), (0.05, -0.06, 0.0), 0.055, 0.24, 1.08),
        ((-0.07, 0.04, 0.09), (0.28, 0.22, 0.4), 0.042, 0.18, 0.95),
        ((0.07, -0.03, 0.08), (-0.25, 0.30, 1.1), 0.040, 0.16, 1.0),
        ((0.02, 0.07, 0.07), (0.35, -0.18, 2.0), 0.035, 0.14, 0.88),
    ]
    for loc, rot, r, h, sh in specs:
        add_cyl(bm, r, h * 0.72, loc, rot, segs=6, r2=r * 0.88, shade=sh)
        # Pointe pyramidale.
        tip_off = Euler(rot, "XYZ").to_matrix() @ Vector((0, 0, h * 0.50))
        add_cyl(bm, r * 0.88, h * 0.30, tuple(Vector(loc) + tip_off), rot, segs=6, r2=0.002, shade=sh * 1.08)
    add_ico(bm, 0.09, (0, 0, 0.03), (1.3, 1.2, 0.45), subdiv=1, jitter=0.2, seed=7, shade=0.68)
    return finalize_bmesh(bm, flat=True)


def build_crushed_ore():
    """Minerai broyé / poudres : bac ouvert rempli d'un dôme granuleux."""
    bm = bmesh.new()
    # Bac bas sombre (contour).
    add_box(bm, (0.28, 0.24, 0.07), (0, 0, 0.035), shade=0.58, bevel=0.01)
    add_box(bm, (0.30, 0.26, 0.02), (0, 0, 0.072), shade=0.65, bevel=0.005)
    # Tas bombé de grains au-dessus.
    add_ico(bm, 0.11, (0.0, 0.0, 0.09), (1.15, 0.98, 0.58), subdiv=2, jitter=0.14, seed=41, shade=1.04)
    for k, (gx, gy, gz) in enumerate(((-0.07, -0.04, 0.12), (0.06, 0.05, 0.12), (0.02, -0.06, 0.11), (-0.04, 0.06, 0.11))):
        add_ico(bm, 0.032, (gx, gy, gz), (1.1, 0.9, 0.8), subdiv=1, jitter=0.2, seed=50 + k, shade=0.92 + 0.05 * k)
    return finalize_bmesh(bm, flat=True)


def build_ingot():
    """Lingot : bloc trapézoïdal biseauté avec creux de coulée."""
    bm = bmesh.new()
    sub = bmesh.new()
    bw, bd = 0.155, 0.095
    tw, td = 0.120, 0.068
    h = 0.105
    vb = [sub.verts.new((-bw, -bd, 0)), sub.verts.new((bw, -bd, 0)), sub.verts.new((bw, bd, 0)), sub.verts.new((-bw, bd, 0))]
    vt = [sub.verts.new((-tw, -td, h)), sub.verts.new((tw, -td, h)), sub.verts.new((tw, td, h)), sub.verts.new((-tw, td, h))]
    sub.faces.new(vb[::-1])
    sub.faces.new(vt)
    for i in range(4):
        j = (i + 1) % 4
        sub.faces.new((vb[i], vb[j], vt[j], vt[i]))
    bmesh.ops.bevel(sub, geom=sub.edges[:], offset=0.012, segments=2, affect="EDGES")
    _merge_with_shade(bm, sub, 1.0)
    # Marque de coulée en relief au sommet.
    add_box(bm, (0.16, 0.05, 0.014), (0, 0, h + 0.005), shade=0.80, bevel=0.003)
    return finalize_bmesh(bm, flat=False)


def build_plate():
    """Plaques : trois feuilles décalées empilées, lisibles sans couleur."""
    bm = bmesh.new()
    layers = [
        ((0.0, 0.0, 0.018), (0, 0, 0.0), 0.84),
        ((0.022, -0.018, 0.056), (0, 0, 0.10), 0.94),
        ((-0.015, 0.020, 0.094), (0, 0, -0.08), 1.06),
    ]
    for loc, rot, sh in layers:
        add_box(bm, (0.28, 0.24, 0.028), loc, rot, shade=sh, bevel=0.006)
    # Rivets / encoches d'angle sur la feuille supérieure.
    for sx in (-0.10, 0.10):
        for sy in (-0.08, 0.08):
            add_cyl(bm, 0.014, 0.010, (sx - 0.015, sy + 0.020, 0.112), segs=10, shade=0.72)
    return finalize_bmesh(bm, flat=False)


def build_brick():
    """Briques / tuiles : pile croisée de 3 blocs chanfreinés."""
    bm = bmesh.new()
    add_box(bm, (0.28, 0.12, 0.075), (0, -0.07, 0.038), shade=0.88, bevel=0.008)
    add_box(bm, (0.28, 0.12, 0.075), (0, 0.07, 0.038), shade=0.94, bevel=0.008)
    add_box(bm, (0.28, 0.12, 0.075), (0.01, 0.0, 0.115), (0, 0, 0.18), shade=1.06, bevel=0.008)
    return finalize_bmesh(bm, flat=False)


def build_rod():
    """Tiges / barres : faisceau de 3 tiges cylindriques liées par 2 colliers."""
    bm = bmesh.new()
    rx = (0, math.pi / 2, 0)
    for loc, sh in (((0, -0.055, 0.045), 0.92), ((0, 0.055, 0.045), 0.96), ((0, 0.0, 0.128), 1.06)):
        add_cyl(bm, 0.044, 0.32, loc, rx, segs=14, shade=sh)
    # 2 sangles de maintien.
    for sx in (-0.09, 0.09):
        add_box(bm, (0.028, 0.20, 0.165), (sx, 0, 0.088), shade=0.58, bevel=0.006)
    return finalize_bmesh(bm, flat=False)


def build_beam():
    """Poutre / profilé en I industriel."""
    bm = bmesh.new()
    add_box(bm, (0.33, 0.19, 0.032), (0, 0, 0.016), shade=0.88, bevel=0.005)
    add_box(bm, (0.33, 0.19, 0.032), (0, 0, 0.156), shade=1.06, bevel=0.005)
    add_box(bm, (0.32, 0.038, 0.125), (0, 0, 0.086), shade=0.76)
    # Raidisseurs verticaux dans l'âme.
    for sx in (-0.10, 0.0, 0.10):
        add_box(bm, (0.022, 0.15, 0.115), (sx, 0, 0.086), shade=0.84)
    return finalize_bmesh(bm, flat=False)


def build_wire():
    """Fil : bobine à flasques avec enroulement rainuré."""
    bm = bmesh.new()
    # Bobine posée verticalement pour une silhouette immédiate sur tapis et en icône.
    add_cyl(bm, 0.135, 0.024, (0, 0, 0.012), segs=22, shade=0.62)
    add_cyl(bm, 0.135, 0.024, (0, 0, 0.196), segs=22, shade=0.72)
    add_cyl(bm, 0.098, 0.165, (0, 0, 0.104), segs=22, shade=1.02)
    # Spires de fil en relief.
    for z in (0.048, 0.076, 0.104, 0.132, 0.160):
        add_torus(bm, 0.098, 0.015, (0, 0, z), segs=20, ring=8, shade=1.08)
    # Moyeu central creux (anneau supérieur).
    add_cyl(bm, 0.042, 0.028, (0, 0, 0.205), segs=14, shade=0.50)
    return finalize_bmesh(bm, flat=False)


def build_cable():
    """Câble / anneau : couronne épaisse avec 4 attaches."""
    bm = bmesh.new()
    add_torus(bm, 0.108, 0.042, (0, 0, 0.046), segs=24, ring=10, shade=1.0)
    add_torus(bm, 0.096, 0.032, (0, 0, 0.098), segs=24, ring=10, shade=1.06)
    for k in range(4):
        a = k * math.pi / 2 + math.pi / 4
        add_box(bm, (0.032, 0.095, 0.12), (0.105 * math.cos(a), 0.105 * math.sin(a), 0.072), (0, 0, a), shade=0.60, bevel=0.005)
    return finalize_bmesh(bm, flat=False)


def build_gear():
    """Engrenage : roue dentée ajourée à 10 dents et moyeu."""
    bm = bmesh.new()
    add_torus(bm, 0.108, 0.028, (0, 0, 0.042), segs=24, ring=8, shade=0.98)
    add_cyl(bm, 0.052, 0.088, (0, 0, 0.046), segs=16, shade=0.84)
    # 4 rayons.
    for k in range(4):
        a = k * math.pi / 2
        add_box(bm, (0.19, 0.028, 0.042), (0, 0, 0.042), (0, 0, a), shade=0.88)
    # 10 dents périphériques bien nettes.
    for k in range(10):
        a = k * 2 * math.pi / 10
        add_box(bm, (0.044, 0.036, 0.056), (0.138 * math.cos(a), 0.138 * math.sin(a), 0.042), (0, 0, a), shade=1.08, bevel=0.004)
    return finalize_bmesh(bm, flat=False)


def build_circuit():
    """Circuit : carte électronique peuplée avec composants et connecteur."""
    bm = bmesh.new()
    # Carte principale.
    add_box(bm, (0.28, 0.23, 0.024), (0, 0, 0.012), shade=0.86, bevel=0.004)
    # Connecteur de bord (peigne).
    add_box(bm, (0.16, 0.036, 0.028), (0, -0.125, 0.014), shade=1.10)
    # Puce centrale + 2 petits CI + 3 condensateurs cylindriques.
    add_box(bm, (0.095, 0.095, 0.038), (-0.02, 0.01, 0.042), shade=0.52, bevel=0.005)
    add_box(bm, (0.052, 0.042, 0.028), (0.085, 0.05, 0.038), shade=0.55, bevel=0.004)
    for k, (cx, cy) in enumerate(((0.085, -0.04), (-0.095, -0.05), (-0.095, 0.05))):
        add_cyl(bm, 0.022, 0.056, (cx, cy, 0.052), segs=12, shade=1.08 if k == 0 else 0.95)
    # Pistes en relief.
    add_box(bm, (0.18, 0.014, 0.008), (0.0, -0.075, 0.026), shade=1.10)
    add_box(bm, (0.014, 0.14, 0.008), (0.045, 0.0, 0.026), shade=1.10)
    return finalize_bmesh(bm, flat=False)


def build_processor():
    """Processeur : boîtier carré à capot métallique et broches périphériques."""
    bm = bmesh.new()
    add_box(bm, (0.25, 0.25, 0.036), (0, 0, 0.022), shade=0.72, bevel=0.006)
    add_box(bm, (0.175, 0.175, 0.042), (0, 0, 0.058), shade=1.10, bevel=0.008)
    # Encoche d'orientation dorée dans un coin.
    add_box(bm, (0.045, 0.045, 0.016), (-0.07, -0.07, 0.082), (0, 0, math.pi / 4), shade=0.60)
    # Broches sur les 4 côtés.
    for s in (-1, 1):
        for off in (-0.08, -0.04, 0.0, 0.04, 0.08):
            add_box(bm, (0.016, 0.036, 0.014), (off, s * 0.136, 0.012), shade=1.08)
            add_box(bm, (0.036, 0.016, 0.014), (s * 0.136, off, 0.012), shade=1.08)
    return finalize_bmesh(bm, flat=False)


def build_motor():
    """Moteur électrique : cylindre à ailettes de refroidissement, pieds et arbre."""
    bm = bmesh.new()
    rx = (0, math.pi / 2, 0)
    # Pieds de montage.
    for sy in (-0.075, 0.075):
        add_box(bm, (0.18, 0.045, 0.030), (-0.02, sy, 0.015), shade=0.62, bevel=0.005)
    # Corps principal cylindrique + 5 ailettes radiaires.
    add_cyl(bm, 0.088, 0.20, (-0.02, 0, 0.105), rx, segs=18, shade=0.96)
    for sx in (-0.09, -0.055, -0.02, 0.015, 0.05):
        add_cyl(bm, 0.102, 0.012, (sx, 0, 0.105), rx, segs=18, shade=1.06)
    # Boîte à bornes sur le dessus.
    add_box(bm, (0.085, 0.075, 0.048), (-0.02, 0, 0.202), shade=0.72, bevel=0.006)
    # Flasque avant et arbre d'entraînement saillant.
    add_cyl(bm, 0.068, 0.035, (0.09, 0, 0.105), rx, segs=16, shade=0.82)
    add_cyl(bm, 0.024, 0.085, (0.135, 0, 0.105), rx, segs=12, shade=1.10)
    return finalize_bmesh(bm, flat=False)


def build_battery():
    """Batterie / cellule énergétique : pack double cellule avec bornes supérieures."""
    bm = bmesh.new()
    add_box(bm, (0.26, 0.18, 0.165), (0, 0, 0.085), shade=0.92, bevel=0.014)
    # Ceintures blindées.
    add_box(bm, (0.275, 0.195, 0.028), (0, 0, 0.032), shade=0.62, bevel=0.005)
    add_box(bm, (0.275, 0.195, 0.028), (0, 0, 0.145), shade=0.68, bevel=0.005)
    # 2 bornes cylindriques au sommet.
    for sx in (-0.072, 0.072):
        add_cyl(bm, 0.030, 0.044, (sx, 0, 0.186), segs=14, shade=1.10)
    # Barre d'état en relief sur la face avant.
    add_box(bm, (0.14, 0.018, 0.042), (0, -0.095, 0.090), shade=1.10, bevel=0.003)
    return finalize_bmesh(bm, flat=False)


def build_canister():
    """Fluide conditionné / baril / réservoir : bidon cylindrique cerclé avec goulot."""
    bm = bmesh.new()
    add_cyl(bm, 0.108, 0.215, (0, 0, 0.108), segs=20, shade=0.96)
    for z in (0.045, 0.108, 0.170):
        add_torus(bm, 0.110, 0.012, (0, 0, z), segs=20, ring=8, shade=0.72)
    # Goulot, bouchon et anse.
    add_cyl(bm, 0.046, 0.042, (0.03, 0, 0.232), segs=14, shade=1.08)
    add_box(bm, (0.06, 0.11, 0.026), (-0.045, 0, 0.228), shade=0.68, bevel=0.005)
    return finalize_bmesh(bm, flat=False)


def build_quantum():
    """Composant quantique / cœur nucléaire : capsule centrale entourée de 2 anneaux croisés."""
    bm = bmesh.new()
    # Socle et coiffe de confinement.
    add_cyl(bm, 0.095, 0.032, (0, 0, 0.016), segs=18, shade=0.64)
    add_cyl(bm, 0.085, 0.028, (0, 0, 0.232), segs=18, shade=0.74)
    # Cœur sphérique facetté au centre.
    add_ico(bm, 0.068, (0, 0, 0.125), subdiv=2, shade=1.12)
    # 2 anneaux de confinement inclinés.
    add_torus(bm, 0.118, 0.015, (0, 0, 0.125), (math.radians(38), 0, 0), segs=24, ring=8, shade=0.95)
    add_torus(bm, 0.118, 0.015, (0, 0, 0.125), (math.radians(-38), math.radians(32), 0), segs=24, ring=8, shade=1.04)
    # 3 colonnettes d'assemblage.
    for k in range(3):
        a = k * 2 * math.pi / 3
        add_cyl(bm, 0.013, 0.20, (0.082 * math.cos(a), 0.082 * math.sin(a), 0.125), segs=8, shade=0.68)
    return finalize_bmesh(bm, flat=False)


def build_component():
    """Composant mécanique complexe : boîtier usiné à brides et boulons."""
    bm = bmesh.new()
    add_box(bm, (0.26, 0.22, 0.11), (0, 0, 0.055), shade=0.88, bevel=0.014)
    add_box(bm, (0.17, 0.14, 0.065), (0, 0, 0.132), shade=1.04, bevel=0.010)
    add_cyl(bm, 0.048, 0.055, (0, 0, 0.180), segs=14, shade=0.72)
    for sx in (-0.10, 0.10):
        for sy in (-0.08, 0.08):
            add_cyl(bm, 0.018, 0.024, (sx, sy, 0.116), segs=8, shade=1.08)
    return finalize_bmesh(bm, flat=False)


FAMILIES = [
    ("ore", build_ore),
    ("crystal", build_crystal),
    ("crushed_ore", build_crushed_ore),
    ("ingot", build_ingot),
    ("plate", build_plate),
    ("brick", build_brick),
    ("rod", build_rod),
    ("beam", build_beam),
    ("wire", build_wire),
    ("cable", build_cable),
    ("gear", build_gear),
    ("circuit", build_circuit),
    ("processor", build_processor),
    ("motor", build_motor),
    ("battery", build_battery),
    ("canister", build_canister),
    ("quantum", build_quantum),
    ("component", build_component),
]


def export_all():
    # 1. Exporte chaque famille en .glb individuel (centré sur l'origine).
    neutral_mat = None
    for name, builder in FAMILIES:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        scene = bpy.context.scene
        scene.unit_settings.system = "METRIC"
        mat = kit.material(f"Item_{name}", (0.85, 0.85, 0.85), rough=0.45, metal=0.25)
        mesh = builder()
        mesh.name = f"item_{name}"
        mesh.materials.append(mat)
        obj = bpy.data.objects.new(f"item_{name}", mesh)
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
        print("ITEM OK", name, f"verts={len(mesh.vertices)} faces={len(mesh.polygons)}")

    # 2. Construit une scène récapitulative `art/items/items.blend` avec toutes les familles.
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    mat = kit.material("Item_preview", (0.78, 0.62, 0.42), rough=0.42, metal=0.35)
    cols = 6
    for idx, (name, builder) in enumerate(FAMILIES):
        mesh = builder()
        mesh.name = f"item_{name}"
        mesh.materials.append(mat)
        obj = bpy.data.objects.new(f"item_{name}", mesh)
        obj.location = ((idx % cols) * 0.55, -(idx // cols) * 0.55, 0.0)
        scene.collection.objects.link(obj)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "items.blend"))
    print("ITEMS BLEND OK", os.path.join(HERE, "items.blend"))


if __name__ == "__main__":
    export_all()
