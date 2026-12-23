"""Construit le broyeur (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/crusher/build_crusher.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,7 m ;
- entrée (+Y) et sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,22 en (±0,7 ; -0,75) ;
- voyant d'état à (+0,75 ; +1,05 ; 2,45) ;
- volant d'inertie sur le flanc -X (droit en jeu).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import bmesh  # noqa: E402
import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    anim_spin,
    box,
    control_panel,
    empty,
    flywheel,
    from_bmesh,
    hazard_strip,
    light_pedestal,
    lying_cylinder,
    palette,
    plinth,
    port_frame,
    start,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.22
HOP_Y = 0.55

start("BROYEUR | jeu")
P = palette()
root = empty("Broyeur", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant (libre y < -0.25 pour les modules) ------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.92), (0, 0, 0.18 + 0.46), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.96), (sx * 1.25, sy * 1.25, 0.64), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports entrée (+Y) / sortie (-Y) ----------------------------------------------------------
port_frame("entree", (0, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y")
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Trémie d'alimentation évasée à l'arrière (y = +0.55) -------------------------------------
box("Tremie_gorge", (1.22, 0.96, 0.54), (0, HOP_Y, DECK_Z + 0.27), P["dark_steel"], root, bevel=0.02)

# Entonnoir trapézoïdal (4 parois évasées) construit en bmesh.
bm = bmesh.new()
z0, z1 = 0.0, 0.64
bx0, by0 = 0.62, 0.48
bx1, by1 = 0.94, 0.72
v_bot = [bm.verts.new((-bx0, -by0, z0)), bm.verts.new((bx0, -by0, z0)), bm.verts.new((bx0, by0, z0)), bm.verts.new((-bx0, by0, z0))]
v_top = [bm.verts.new((-bx1, -by1, z1)), bm.verts.new((bx1, -by1, z1)), bm.verts.new((bx1, by1, z1)), bm.verts.new((-bx1, by1, z1))]
for i in range(4):
    j = (i + 1) % 4
    bm.faces.new((v_bot[i], v_bot[j], v_top[j], v_top[i]))
bmesh.ops.solidify(bm, geom=bm.faces[:], thickness=0.07)
from_bmesh("Tremie_entonnoir", bm, (0, HOP_Y, DECK_Z + 0.52), P["steel"], root, bevel=0.01)

# Rebord supérieur de la trémie et fond sombre.
box("Tremie_bord_av", (1.96, 0.09, 0.08), (0, HOP_Y - 0.72, 2.38), P["graphite"], root, bevel=0.012)
box("Tremie_bord_ar", (1.96, 0.09, 0.08), (0, HOP_Y + 0.72, 2.38), P["graphite"], root, bevel=0.012)
box("Tremie_bord_G", (0.09, 1.52, 0.08), (-0.94, HOP_Y, 2.38), P["graphite"], root, bevel=0.012)
box("Tremie_bord_D", (0.09, 1.52, 0.08), (0.94, HOP_Y, 2.38), P["graphite"], root, bevel=0.012)
box("Tremie_fond", (1.16, 0.88, 0.04), (0, HOP_Y, 1.72), P["soot"], root)
# Nervures extérieures de renfort de la trémie.
for sx in (-0.5, 0.0, 0.5):
    box(f"Tremie_nerv_av_{sx:+.1f}", (0.07, 0.10, 0.62), (sx, HOP_Y - 0.60, 2.02), P["brick_dark"], root)
    box(f"Tremie_nerv_ar_{sx:+.1f}", (0.07, 0.10, 0.62), (sx, HOP_Y + 0.60, 2.02), P["brick_dark"], root)
light_pedestal("Voyant_socle", (0.75, 1.05, 2.40), P["steel"], root, radius=0.14, height=0.04)

# Deux cylindres broyeurs dentés contre-rotatifs dans la trémie ----------------------------
jaws = []
for k, dy in enumerate((-0.24, 0.24)):
    jaw = empty(f"Cylindre_broyeur_{k}", (0, HOP_Y + dy, 2.02), root, size=0.25)
    lying_cylinder(f"Cyl_{k}_corps", 0.17, 1.38, (0, 0, 0), P["dark_steel"], jaw, axis="X", segments=16)
    # 6 rangées de dents décalées.
    for row in range(6):
        a = row * math.pi / 3 + (0.25 if k else 0.0)
        for ix in (-0.52, -0.26, 0.0, 0.26, 0.52):
            tooth = box(f"Dent_{k}_{row}_{ix:+.2f}", (0.12, 0.06, 0.07), (ix, 0.20 * math.cos(a), 0.20 * math.sin(a)), P["titanium"], jaw, bevel=0.008)
            tooth.rotation_euler = (a, 0, 0)
    jaws.append(jaw)

# Volant d'inertie lourd (-X = flanc droit en jeu), carter courroie et grilles -------------
box("Volant_palier", (0.14, 0.34, 0.34), (-1.30, 0.30, 0.72), P["graphite"], root, bevel=0.02)
wheel = flywheel("Volant", (-1.40, 0.30, 0.72), 0.44, P["titanium"], P["graphite"], P["brick_dark"], root, axis="X")
box("Carter_courroie", (0.14, 0.88, 0.44), (-1.30, -0.25, 0.68), P["dark_steel"], root, bevel=0.02)
vent_grille("Grille_D", 0.90, 0.54, 6, (1.31, 0.10, 0.68), P["dark_steel"], P["graphite"], root, face="+X")
led = control_panel("Pupitre", (0.86, -1.31, 0.68), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)
work_glow = box("Lueur_broyage", (1.10, 0.14, 0.04), (0, HOP_Y, 1.84), P["glow_amber"], root)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([jaws[0], jaws[1], wheel, work_glow, led], off=[work_glow, led])


def working(o):
    if o is jaws[0]:
        anim_spin(anim, o, axis=0, turns=2, direction=1)
    elif o is jaws[1]:
        anim_spin(anim, o, axis=0, turns=2, direction=-1)
    elif o is wheel:
        anim_spin(anim, o, axis=0, turns=3, direction=1)
    else:
        anim_pulse(anim, o, amp=0.14, beats=4)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("crusher", os.path.join(HERE, "crusher.blend"), anim, camera=(-6.4, -7.2, 5.0), target=(0, 0, 1.3))
