"""Construit le tour d'usinage (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/lathe/build_lathe.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,4 m ;
- 3 entrées (+Y) en x = -0,9 / 0 / +0,9 à z = 0,6 ; 1 sortie (-Y) à z = 0,6 ;
- 1 entrée fluide (+X = gauche en jeu) en (+1,32 ; 0 ; 0,7) ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_oscillate,
    anim_pulse,
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fluid_collar,
    hazard_strip,
    light_pedestal,
    lying_cylinder,
    palette,
    pipe_segment,
    plinth,
    port_frame,
    start,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
AXIS_Y = 0.48
SPINDLE_Z = 1.72

start("TOUR | jeu")
P = palette()
root = empty("Tour", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports solides (3 entrées +Y, 1 sortie -Y) et prise fluide (+X) ---------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")
fluid_collar("fluide_in", (1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="+X")

# Banc du tour, poupée fixe (-X), contre-poupée (+X) et carter anti-copeaux ----------------
box("Banc_glissiere", (2.10, 0.72, 0.24), (0, AXIS_Y, DECK_Z + 0.12), P["dark_steel"], root, bevel=0.02)
for dy in (-0.22, 0.22):
    box(f"Rail_banc_{dy:+.2f}", (1.95, 0.07, 0.05), (0, AXIS_Y + dy, DECK_Z + 0.26), P["chrome"], root)

# Poupée fixe (boîte de vitesses vert tour à -X).
box("Poupee_fixe", (0.58, 0.74, 0.92), (-0.78, AXIS_Y, DECK_Z + 0.68), P["lathe_teal"], root, bevel=0.03)
box("Poupee_capot", (0.62, 0.78, 0.08), (-0.78, AXIS_Y, DECK_Z + 1.15), P["dark_steel"], root, bevel=0.015)
for k, dz in enumerate((-0.14, 0.14)):
    cylinder(f"Cadran_{k}", 0.07, 0.04, (-0.78 + k * 0.16, AXIS_Y - 0.38, DECK_Z + 0.76 + dz), P["chrome"], root, segments=14).rotation_euler = (math.pi / 2, 0, 0)

# Contre-poupée (+X) avec volant de serrage et socle voyant.
box("Contre_poupee", (0.36, 0.56, 0.62), (0.80, AXIS_Y, DECK_Z + 0.54), P["lathe_teal"], root, bevel=0.02)
lying_cylinder("Pointe", 0.06, 0.28, (0.58, AXIS_Y, SPINDLE_Z), P["chrome"], root, axis="X", segments=14, radius2=0.02)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.24), P["steel"], root, radius=0.13, height=0.05)

# Écran arrière pare-copeaux.
box("Carter_arriere", (2.06, 0.08, 0.98), (0, AXIS_Y + 0.40, DECK_Z + 0.64), P["lathe_teal"], root, bevel=0.015)
box("Vitre_arriere", (1.30, 0.04, 0.44), (0.08, AXIS_Y + 0.38, DECK_Z + 0.80), P["glass"], root)

# Mandrin + pièce usinée (tourne rapidement autour de X) -----------------------------------
spindle = empty("Broche", (-0.42, AXIS_Y, SPINDLE_Z), root, size=0.25)
lying_cylinder("Mandrin", 0.20, 0.18, (0.04, 0, 0), P["dark_steel"], spindle, axis="X", segments=20)
for k in range(3):
    a = k * 2 * math.pi / 3
    jaw = box(f"Mors_{k}", (0.10, 0.06, 0.11), (0.14, 0.16 * math.cos(a), 0.16 * math.sin(a)), P["chrome"], spindle)
    jaw.rotation_euler = (a, 0, 0)
# Pièce cylindrique à épaulements en cours d'usinage.
lying_cylinder("Piece_corps", 0.12, 0.88, (0.54, 0, 0), P["titanium"], spindle, axis="X", segments=20)
lying_cylinder("Piece_collet", 0.15, 0.24, (0.36, 0, 0), P["brass"], spindle, axis="X", segments=20)
box("Piece_repere", (0.76, 0.03, 0.03), (0.54, 0.125, 0), P["graphite"], spindle)

# Chariot porte-outil qui coulisse le long de X --------------------------------------------
carriage = empty("Chariot_outil", (0.10, AXIS_Y - 0.24, DECK_Z + 0.42), root, size=0.22)
box("Trainard", (0.34, 0.34, 0.18), (0, 0, -0.06), P["dark_steel"], carriage, bevel=0.015)
box("Tourelle", (0.20, 0.20, 0.22), (0, 0.06, 0.12), P["steel"], carriage, bevel=0.015)
box("Outil_coupe", (0.05, 0.18, 0.05), (0, 0.18, 0.17), P["chrome"], carriage)
spark = box("Etincelle_coupe", (0.09, 0.09, 0.09), (0, 0.25, 0.18), P["glow_amber"], carriage)

# Circuit d'arrosage depuis la prise fluide (+X) et pupitre --------------------------------
pipe_segment("Tuyau_lub_1", (1.25, 0.0, 0.70), (1.25, AXIS_Y + 0.30, 1.30), 0.035, P["fluid_green"], root)
pipe_segment("Tuyau_lub_2", (1.25, AXIS_Y + 0.30, 1.30), (0.35, AXIS_Y + 0.30, 2.02), 0.035, P["steel"], root)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_green"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([spindle, carriage, spark, led], off=[spark, led])


def working(o):
    if o is spindle:
        anim_spin(anim, o, axis=0, turns=6, direction=1)
    elif o is carriage:
        anim_oscillate(anim, o, axis=0, amp=0.30, cycles=1)
    elif o is spark:
        anim_pulse(anim, o, amp=0.35, beats=6)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("lathe", os.path.join(HERE, "lathe.blend"), anim, camera=(-6.2, -7.2, 4.6), target=(0, 0, 1.2))
