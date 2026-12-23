"""Construit l'assembleur (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/assembler/build_assembler.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,6 m ;
- 3 entrées (+Y) en x = -0,9 / 0 / +0,9 à z = 0,6 ; 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,40 en (±0,7 ; -0,7) ;
- voyant d'état à (+0,95 ; +0,45 ; 2,55).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    LOOP,
    Animation,
    anim_oscillate,
    anim_pulse,
    anim_spin,
    anim_stroke,
    anim_sway,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
    hazard_strip,
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    port_frame,
    start,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.40
GANTRY_Y = 0.45

start("ASSEMBLEUR | jeu")
P = palette()
root = empty("Assembleur", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau d'établi (avant y < 0 dégagé pour les modules) ------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 1.07), (0, 0, 0.18 + 0.535), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 1.12), (sx * 1.25, sy * 1.25, 0.72), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.15), (0, 0, DECK_Z - 0.075), P["dark_steel"], root, bevel=0.02)
# Table d'assemblage sous le portique.
box("Table_assemblage", (1.35, 0.72, 0.06), (0, GANTRY_Y, DECK_Z + 0.03), P["steel"], root, bevel=0.01)
box("Gabarit_centre", (0.55, 0.42, 0.05), (0, GANTRY_Y, DECK_Z + 0.08), P["graphite"], root, bevel=0.008)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# 3 entrées arrière (+Y) et 1 sortie avant (-Y) --------------------------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Portique d'acier (y = +0.45) -------------------------------------------------------------
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    x = side * 0.96
    box(f"Pilier_{tag}", (0.24, 0.30, 1.06), (x, GANTRY_Y, DECK_Z + 0.53), P["dark_steel"], root, bevel=0.02)
    box(f"Pilier_renfort_{tag}", (0.14, 0.44, 0.36), (x, GANTRY_Y, DECK_Z + 0.18), P["steel"], root, bevel=0.015)
box("Poutre_portique", (2.22, 0.34, 0.22), (0, GANTRY_Y, 2.46), P["steel"], root, bevel=0.02)
box("Rail_portique", (1.68, 0.10, 0.08), (0, GANTRY_Y - 0.16, 2.42), P["chrome"], root)
light_pedestal("Voyant_socle", (0.95, GANTRY_Y, 2.57), P["steel"], root, radius=0.14, height=0.04)

# Chariot mobile et deux bras articulés sur l'établi ---------------------------------------
carriage = empty("Chariot", (0, GANTRY_Y, 2.26), root, size=0.3)
box("Chariot_bloc", (0.64, 0.44, 0.24), (0, 0, 0.02), P["titanium"], carriage, bevel=0.02)
box("Chariot_bande", (0.66, 0.46, 0.06), (0, 0, 0.08), P["brick"], carriage)
# Tête de presse / outil central qui descend sur la pièce.
head = empty("Tete_outil", (0, 0, -0.18), carriage, size=0.25)
cylinder("Verin_tete", 0.11, 0.28, (0, 0, 0.06), P["chrome"], head, segments=16)
box("Porte_outil", (0.34, 0.28, 0.16), (0, 0, -0.12), P["graphite"], head, bevel=0.015)
cylinder("Buse_outil", 0.055, 0.14, (0, 0, -0.25), P["brass"], head, segments=14)
spark = box("Etincelle", (0.14, 0.14, 0.10), (0, 0, -0.34), P["glow_cyan"], head)

# Deux petits bras latéraux qui pivotent vers le centre de l'établi.
arms = []
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    arm = empty(f"Bras_{tag}", (side * 0.72, GANTRY_Y - 0.08, DECK_Z + 0.12), root, size=0.2)
    cylinder(f"Bras_pivot_{tag}", 0.08, 0.14, (0, 0, 0.06), P["graphite"], arm, segments=14)
    pipe_segment(f"Bras_seg1_{tag}", (0, 0, 0.10), (-side * 0.26, 0.05, 0.34), 0.04, P["orange"], arm)
    pipe_segment(f"Bras_seg2_{tag}", (-side * 0.26, 0.05, 0.34), (-side * 0.46, 0.08, 0.14), 0.032, P["titanium"], arm)
    box(f"Bras_pince_{tag}", (0.09, 0.07, 0.07), (-side * 0.48, 0.08, 0.10), P["graphite"], arm)
    arms.append(arm)

# Flancs : coffrets, ventilation, ventilateur et pupitre -----------------------------------
vent_grille("Grille_G", 0.90, 0.56, 6, (-1.31, 0.0, 0.72), P["dark_steel"], P["graphite"], root, face="-X")
vent_grille("Grille_D", 0.90, 0.56, 6, (1.31, 0.0, 0.72), P["dark_steel"], P["graphite"], root, face="+X")
fan = fan_unit("Ventilo_ar", (0.0, 1.32, 1.12), 0.16, P["steel"], P["graphite"], root, axis="Y", blades=4)
led = control_panel("Pupitre", (-0.86, -1.31, 0.78), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.9)
pipe_segment("Gaine_elec", (0.96, GANTRY_Y + 0.16, 1.40), (0.96, GANTRY_Y + 0.16, 2.38), 0.04, P["rubber"], root)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([carriage, head, spark, arms[0], arms[1], fan, led], off=[spark, led])


def working(o):
    if o is carriage:
        anim_oscillate(anim, o, axis=0, amp=0.36, cycles=1)
    elif o is head:
        anim_stroke(anim, o, axis=2, travel=-0.28, t_start=4, t_hit=16, t_hold=24, t_back=38)
    elif o is spark:
        # L'arc s'allume quand la tête est en position basse.
        for f in range(0, LOOP + 1, 4):
            on = 14 <= f <= 26
            s = (1.15, 1.15, 1.15) if (on and f % 8 == 0) else ((0.9, 0.9, 0.9) if on else (kit.OFF, kit.OFF, kit.OFF))
            anim.key(o, "scale", f, s, linear=True)
    elif o is arms[0]:
        anim_sway(anim, o, axis=2, amp=0.35, cycles=2)
    elif o is arms[1]:
        anim_sway(anim, o, axis=2, amp=-0.35, cycles=2)
    elif o is fan:
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("assembler", os.path.join(HERE, "assembler.blend"), anim, camera=(-6.2, -7.4, 4.8), target=(0, 0, 1.3))
