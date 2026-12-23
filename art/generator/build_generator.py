"""Construit le générateur (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/generator/build_generator.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,4 m, accroche câble à z = 2,25 ;
- famille énergie : violet + tambour argenté couché ;
- voyant d'état à (+0,95 ; -0,95 ; 1,75).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
    light_pedestal,
    lying_cylinder,
    palette,
    plinth,
    start,
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("GENERATEUR | jeu")
P = palette()
root = empty("Generateur", (0, 0, 0), size=1.5)

# Socle et caisson violet (famille énergie) ------------------------------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.56, 2.56, 1.30), (0, 0, 0.18 + 0.65), P["energy"], root, bevel=0.06)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 1.34), (sx * 1.24, sy * 1.24, 0.85), P["energy_dark"], root, bevel=0.018)
box("Berceau_dessus", (2.14, 1.48, 0.14), (0, 0, 1.55), P["energy_dark"], root, bevel=0.02)

# Berceaux support de la turbine alternateur -----------------------------------------------
for sx in (-0.64, 0.64):
    box(f"Support_tambour_{sx:+.2f}", (0.18, 1.12, 0.42), (sx, 0, 1.78), P["energy_dark"], root, bevel=0.018)

# Tambour alternateur argenté couché le long de X (tourne en marche) -----------------------
rotor = empty("Tambour_turbine", (0, 0, 1.98), root, size=0.4)
lying_cylinder("Tambour_corps", 0.41, 1.88, (0, 0, 0), P["chrome"], rotor, axis="X", segments=28, bevel=0.02)
for sx in (-0.64, 0.0, 0.64):
    r = torus(f"Tambour_bague_{sx:+.2f}", 0.43, 0.038, (sx, 0, 0), P["energy_dark"], rotor, segs=26, ring=8)
    r.rotation_euler = (0, math.pi / 2, 0)
# 6 ailettes longitudinales sur le tambour pour lire la rotation de loin.
for k in range(6):
    a = k * math.pi / 3
    fin = box(f"Tambour_ailette_{k}", (1.66, 0.04, 0.055), (0, 0.42 * math.cos(a), 0.42 * math.sin(a)), P["steel"], rotor)
    fin.rotation_euler = (a, 0, 0)
# Anneaux d'induction violets lumineux.
coil_glows = []
for sx in (-0.32, 0.32):
    g = torus(f"Bobine_lueur_{sx:+.2f}", 0.425, 0.024, (sx, 0, 0), P["glow_violet"], rotor, segs=24, ring=8)
    g.rotation_euler = (0, math.pi / 2, 0)
    coil_glows.append(g)

# Mât d'accroche câble électrique (-0.95, +0.95, z = 2.25) + isolateurs --------------------
cylinder("Pylone_cable", 0.09, 0.72, (-0.95, 0.95, 1.84), P["steel"], root, segments=14)
for z in (2.02, 2.14, 2.24):
    torus(f"Isolateur_{z:.2f}", 0.12, 0.025, (-0.95, 0.95, z), P["energy_light"], root, segs=16, ring=8)

# Socle du voyant d'état (+0.95, -0.95, 1.75), grilles de refroidissement et pupitre -------
box("Socle_voyant_pied", (0.28, 0.28, 0.22), (0.95, -0.95, 1.59), P["energy_dark"], root, bevel=0.015)
light_pedestal("Voyant_socle", (0.95, -0.95, 1.70), P["steel"], root, radius=0.14, height=0.04)

vent_grille("Grille_av", 1.10, 0.62, 6, (0, -1.29, 0.84), P["energy_dark"], P["graphite"], root, face="-Y")
vent_grille("Grille_ar", 1.10, 0.62, 6, (0, 1.29, 0.84), P["energy_dark"], P["graphite"], root, face="+Y")
fan_L = fan_unit("Ventilo_G", (-1.30, 0, 0.84), 0.30, P["steel"], P["graphite"], root, axis="X", blades=5)
fan_R = fan_unit("Ventilo_D", (1.30, 0, 0.84), 0.30, P["steel"], P["graphite"], root, axis="X", blades=5)
led = control_panel("Pupitre", (0.86, -1.29, 0.82), P["graphite"], P["dark_glass"], P["glow_violet"], root, face="-Y", scale=0.9)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([rotor, *coil_glows, fan_L, fan_R, led], off=[*coil_glows, led])


def working(o):
    if o is rotor:
        anim_spin(anim, o, axis=0, turns=3, direction=1)
    elif o in (fan_L, fan_R):
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("generator", os.path.join(HERE, "generator.blend"), anim, camera=(-6.2, -7.2, 4.6), target=(0, 0, 1.3))
