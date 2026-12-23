"""Construit la station de prospection radar (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/survey_station/build_survey_station.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~3,4 m ;
- antenne parabolique en balayage continu (`Working`), figée à l'arrêt (`Idle`) ;
- voyant d'état à (+0,55 ; -0,30 ; 1,48).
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
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("STATION DE PROSPECTION | jeu")
P = palette()
root = empty("Station_prospection", (0, 0, 0), size=1.3)

# Socle béton renforcé + piquets sismiques aux 4 coins -------------------------------------
plinth("Base", 1.84, 1.84, 0.28, P["concrete"], P["dark_steel"], root)
for sx in (-1, 1):
    for sy in (-1, 1):
        cylinder(f"Sonde_{sx:+d}{sy:+d}", 0.055, 0.34, (sx * 0.80, sy * 0.80, 0.26), P["brass"], root, segments=10, radius2=0.03)

# Armoire de télémétrie et calcul (bleu prospection) ---------------------------------------
box("Armoire", (1.26, 1.06, 1.04), (0, 0.14, 0.28 + 0.52), P["dark_steel"], root, bevel=0.03)
box("Armoire_bandeau", (1.30, 1.10, 0.24), (0, 0.14, 1.08), P["survey_teal"], root, bevel=0.015)
box("Armoire_toit", (1.34, 1.14, 0.08), (0, 0.14, 1.36), P["steel"], root, bevel=0.015)
led = control_panel("Pupitre", (0.0, -0.42, 0.84), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.95)

# Socle voyant (+0,55 ; -0,30 ; 1,48) ------------------------------------------------------
light_pedestal("Voyant_socle", (0.55, -0.30, 1.40), P["steel"], root, radius=0.13, height=0.06)

# Mât télescopique + contrefiches ----------------------------------------------------------
cylinder("Mat_base", 0.16, 0.32, (0, 0.14, 1.56), P["dark_steel"], root, segments=16)
cylinder("Mat_tube", 0.095, 1.12, (0, 0.14, 2.24), P["titanium"], root, segments=16)
for sx in (-1, 1):
    pipe_segment(f"Hauban_{sx:+d}", (sx * 0.52, 0.14, 1.38), (sx * 0.09, 0.14, 2.40), 0.025, P["steel"], root)

# Tourelle + parabole radar en rotation complète autour de Z -------------------------------
turret = empty("Tourelle_radar", (0, 0.14, 2.74), root, size=0.35)
cylinder("Tourelle_moteur", 0.18, 0.24, (0, 0, 0.0), P["survey_teal"], turret, segments=18, bevel=0.015)
box("Tourelle_berceau", (0.20, 0.26, 0.26), (0, 0, 0.20), P["dark_steel"], turret, bevel=0.015)

# Parabole inclinée vers l'avant (-Y) de 38°.
dish = empty("Parabole", (0, -0.06, 0.30), turret, size=0.3)
dish.rotation_euler = (math.radians(52), 0, 0)
cylinder("Parabole_dos", 0.68, 0.10, (0, 0, -0.04), P["survey_teal"], dish, segments=26, radius2=0.32, bevel=0.015)
cylinder("Parabole_face", 0.66, 0.06, (0, 0, 0.03), P["tank_white"], dish, segments=26, radius2=0.68)
torus("Parabole_bord", 0.67, 0.035, (0, 0, 0.05), P["steel"], dish, segs=26, ring=8)
# Trépied et cornet émetteur au foyer de la parabole.
for k in range(3):
    a = k * 2 * math.pi / 3
    pipe_segment(f"Tige_foyer_{k}", (0.52 * math.cos(a), 0.52 * math.sin(a), 0.04), (0, 0, 0.52), 0.018, P["graphite"], dish)
cylinder("Cornet", 0.07, 0.16, (0, 0, 0.52), P["survey_teal"], dish, segments=14, radius2=0.04)
radar_glow = torus("Onde_radar", 0.24, 0.022, (0, 0, 0.60), P["glow_cyan"], dish, segs=20, ring=8)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([turret, radar_glow, led], off=[radar_glow, led])


def working(o):
    if o is turret:
        anim_spin(anim, o, axis=2, turns=1, direction=1)
    elif o is radar_glow:
        anim_pulse(anim, o, amp=0.35, beats=4)
    else:
        anim_pulse(anim, o, amp=0.12, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("survey_station", os.path.join(HERE, "survey_station.blend"), anim, camera=(-5.6, -6.6, 4.6), target=(0, 0, 1.7))
