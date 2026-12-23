"""Construit le banc d'alignement / fraiseuse de précision (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/bench/build_bench.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,2 m ;
- 3 entrées (+Y), 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_oscillate,
    anim_pulse,
    anim_spin,
    anim_stroke,
    box,
    control_panel,
    cylinder,
    empty,
    hazard_strip,
    light_pedestal,
    palette,
    plinth,
    port_frame,
    start,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
BED_Y = 0.46

start("BANC D'ALIGNEMENT | jeu")
P = palette()
root = empty("Banc_alignement", (0, 0, 0), size=1.5)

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

# Marbre d'alignement (table granit/acier sur vérins antivibratoires) ----------------------
box("Socle_marbre", (1.76, 1.06, 0.24), (0, BED_Y, DECK_Z + 0.12), P["dark_steel"], root, bevel=0.02)
box("Marbre", (1.68, 0.98, 0.12), (0, BED_Y, DECK_Z + 0.30), P["titanium"], root, bevel=0.015)
for ix in (-0.5, 0.0, 0.5):
    box(f"Rainure_x_{ix:+.1f}", (0.02, 0.90, 0.01), (ix, BED_Y, DECK_Z + 0.365), P["graphite"], root)
for iy in (-0.24, 0.24):
    box(f"Rainure_y_{iy:+.2f}", (1.56, 0.02, 0.01), (0, BED_Y + iy, DECK_Z + 0.365), P["graphite"], root)

# Portique de fraisage / métrologie 3 axes -------------------------------------------------
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    box(f"Colonne_{tag}", (0.18, 0.34, 0.80), (side * 0.80, BED_Y + 0.28, DECK_Z + 0.66), P["dark_steel"], root, bevel=0.015)
box("Pont_X", (1.84, 0.26, 0.18), (0, BED_Y + 0.28, DECK_Z + 1.02), P["steel"], root, bevel=0.018)
box("Rail_X", (1.52, 0.06, 0.06), (0, BED_Y + 0.13, DECK_Z + 1.02), P["chrome"], root)

# Lunette optique / collimateur sur le côté -X (x_jeu = +0,55) -----------------------------
cylinder("Collim_mat", 0.08, 0.44, (-0.56, BED_Y - 0.26, DECK_Z + 0.58), P["dark_steel"], root, segments=16)
cylinder("Collim_tube", 0.11, 0.24, (-0.56, BED_Y - 0.26, DECK_Z + 0.84), P["steel"], root, segments=16, bevel=0.01)
cylinder("Collim_lentille", 0.07, 0.03, (-0.56, BED_Y - 0.14, DECK_Z + 0.84), P["glass"], root, segments=14)

# Chariot mobile X + broche mobile Z + faisceau laser de mesure ----------------------------
carriage = empty("Chariot_X", (0, BED_Y, DECK_Z + 0.96), root, size=0.22)
box("Chariot_bloc", (0.34, 0.42, 0.22), (0, 0.12, 0.04), P["titanium"], carriage, bevel=0.015)
head = empty("Tete_Z", (0, -0.06, -0.14), carriage, size=0.18)
cylinder("Broche_corps", 0.09, 0.24, (0, 0, 0.02), P["dark_steel"], head, segments=16)
spindle = empty("Fraise", (0, 0, -0.14), head, size=0.12)
cylinder("Fraise_mandrin", 0.055, 0.09, (0, 0, 0.02), P["chrome"], spindle, segments=12)
cylinder("Fraise_meche", 0.028, 0.12, (0, 0, -0.07), P["brass"], spindle, segments=10, radius2=0.012)
laser = cylinder("Faisceau_align", 0.018, 0.30, (0, 0, -0.22), P["glow_cyan"], head, segments=10)

# Support voyant (+1.0, +0.45, 1.45), grille et pupitre ------------------------------------
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([carriage, head, spindle, laser, led], off=[laser, led])


def working(o):
    if o is carriage:
        anim_oscillate(anim, o, axis=0, amp=0.45, cycles=1)
    elif o is head:
        anim_stroke(anim, o, axis=2, travel=-0.16, t_start=4, t_hit=14, t_hold=32, t_back=42)
    elif o is spindle:
        anim_spin(anim, o, axis=2, turns=8, direction=1)
    else:
        anim_pulse(anim, o, amp=0.12, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("bench", os.path.join(HERE, "bench.blend"), anim, camera=(-6.2, -7.2, 4.5), target=(0, 0, 1.2))
