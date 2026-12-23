"""Construit la fonderie (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/foundry/build_foundry.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,4 m ;
- 3 entrées (+Y), 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    LOOP,
    Animation,
    anim_pulse,
    anim_smoke,
    box,
    chimney_stack,
    control_panel,
    cylinder,
    empty,
    hazard_strip,
    light_pedestal,
    palette,
    plinth,
    port_frame,
    start,
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
BAY_Y = 0.45

start("FONDERIE | jeu")
P = palette()
root = empty("Fonderie", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports : 3 entrées (+Y), 1 sortie (-Y) ----------------------------------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Cuve de fusion / creuset réfractaire à l'arrière (y = +0.45) -----------------------------
box("Massif_fonderie", (1.84, 1.24, 1.10), (0, BAY_Y, DECK_Z + 0.55), P["foundry_rust"], root, bevel=0.04)
for z in (1.42, 1.82):
    box(f"Cerclage_{z:.2f}", (1.90, 1.30, 0.07), (0, BAY_Y, z), P["dark_steel"], root, bevel=0.012)
# Creuset ouvert avec bain de métal en fusion au sommet.
cylinder("Creuset_paroi", 0.54, 0.42, (0.12, BAY_Y - 0.05, DECK_Z + 1.24), P["graphite"], root, segments=22, bevel=0.02)
cylinder("Creuset_fond", 0.44, 0.04, (0.12, BAY_Y - 0.05, DECK_Z + 1.43), P["soot"], root, segments=20)
bath = cylinder("Bain_fusion", 0.43, 0.05, (0.12, BAY_Y - 0.05, DECK_Z + 1.445), P["glow_fire"], root, segments=20)
# Rigole de coulée et lingotière sur le devant du massif.
box("Lingotiere", (0.76, 0.36, 0.24), (0.12, BAY_Y - 0.52, DECK_Z + 0.12), P["graphite"], root, bevel=0.015)
mold_glow = box("Lingot_incandescent", (0.58, 0.20, 0.06), (0.12, BAY_Y - 0.52, DECK_Z + 0.24), P["glow_flame"], root)

# Poche de coulée basculante (pivote autour de X pour verser le métal) ---------------------
ladle_pivot = empty("Poche_pivot", (0.12, BAY_Y - 0.30, DECK_Z + 1.42), root, size=0.22)
cylinder("Poche_cuve", 0.24, 0.34, (0, 0.10, 0.12), P["dark_steel"], ladle_pivot, segments=16, bevel=0.015)
torus("Poche_collier", 0.25, 0.025, (0, 0.10, 0.18), P["steel"], ladle_pivot, segs=18, ring=8)
box("Poche_bec", (0.12, 0.22, 0.08), (0, -0.14, 0.24), P["graphite"], ladle_pivot)
ladle_molten = cylinder("Poche_metal", 0.19, 0.04, (0, 0.10, 0.27), P["glow_flame"], ladle_pivot, segments=14)
# Jet de métal en fusion (visible pendant le basculement).
pour_stream = cylinder("Jet_coulee", 0.05, 0.96, (0.12, BAY_Y - 0.52, DECK_Z + 0.78), P["glow_flame"], root, segments=12)

# Cheminée haute à (-0.45, +0.60) montant jusqu'à z = 3,4 m --------------------------------
puffs, _ = chimney_stack(
    "Cheminee",
    (-0.48, 0.62),
    DECK_Z + 1.10,
    1.18,
    0.26,
    0.21,
    P["graphite"],
    P["steel"],
    P["dark_steel"],
    P["soot"],
    P["smoke"],
    root,
    puff_r=0.24,
)

# Support voyant (+1.0, +0.45, 1.45), grille et pupitre ------------------------------------
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation(
    [ladle_pivot, bath, ladle_molten, pour_stream, mold_glow, *puffs, led],
    off=[bath, ladle_molten, pour_stream, mold_glow, *puffs, led],
)


def working(o):
    if o is ladle_pivot:
        # Baisse pour couler entre frame 10 et 30, puis remonte.
        _, rot, _ = anim.rest[o.name]
        tilted = (rot[0] - math.radians(48), rot[1], rot[2])
        for f, r in ((0, rot), (8, rot), (16, tilted), (28, tilted), (38, rot), (LOOP, rot)):
            anim.key(o, "rotation_euler", f, r)
    elif o is pour_stream:
        for f in range(0, LOOP + 1, 2):
            on = 15 <= f <= 29
            s = (1.0, 1.0, 1.0) if on else (kit.OFF, kit.OFF, kit.OFF)
            anim.key(o, "scale", f, s, linear=True)
    elif o in puffs:
        anim_smoke(anim, o, puffs.index(o), len(puffs), rise=1.35, drift_x=0.28, drift_y=0.10)
    elif o is mold_glow:
        anim_pulse(anim, o, amp=0.12, beats=2)
    else:
        anim_pulse(anim, o, amp=0.07, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("foundry", os.path.join(HERE, "foundry.blend"), anim, camera=(-6.6, -7.8, 5.4), target=(0, 0, 1.6))
