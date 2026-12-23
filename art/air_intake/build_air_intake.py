"""Construit le compresseur d'admission d'air (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/air_intake/build_air_intake.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~2,2 m, accroche câble à z = 1,4 ;
- 1 sortie fluide à l'avant (-Y) à z = 0,70 ;
- large turbine d'aspiration rotative au sommet ;
- voyant d'état à (+0,60 ; -0,60 ; 1,55).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    anim_spin,
    box,
    cylinder,
    empty,
    fan_unit,
    fluid_collar,
    light_pedestal,
    palette,
    plinth,
    start,
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("COMPRESSEUR D'ADMISSION | jeu")
P = palette()
root = empty("Compresseur_air", (0, 0, 0), size=1.2)

# Socle et caisson compresseur d'acier sombre à ailettes de refroidissement ----------------
plinth("Base", 1.84, 1.84, 0.16, P["graphite"], P["steel"], root)
box("Corps", (1.68, 1.68, 1.18), (0, 0, 0.16 + 0.59), P["dark_steel"], root, bevel=0.04)
box("Plateau", (1.76, 1.76, 0.08), (0, 0, 1.38), P["steel"], root, bevel=0.018)

# Grilles d'échange thermique sur les flancs et à l'arrière.
vent_grille("Grille_G", 0.96, 0.68, 6, (-0.85, 0.0, 0.78), P["graphite"], P["steel"], root, face="-X")
vent_grille("Grille_D", 0.96, 0.68, 6, (0.85, 0.0, 0.78), P["graphite"], P["steel"], root, face="+X")
vent_grille("Grille_ar", 0.96, 0.68, 6, (0.0, 0.85, 0.78), P["graphite"], P["steel"], root, face="+Y")

# Bride fluide de sortie (-Y, z = 0,70) ----------------------------------------------------
fluid_collar("sortie_air", (0, -0.86, 0.70), P["fluid_green"], P["graphite"], root, face="-Y")
box("Collecteur_av", (0.64, 0.16, 0.44), (0, -0.82, 0.70), P["tank_white"], root, bevel=0.02)

# Large carénage cylindrique d'admission d'air + turbine 6 pales au sommet -----------------
INTAKE_Y = 0.16
cylinder("Carenage_base", 0.58, 0.24, (0, INTAKE_Y, 1.54), P["dark_steel"], root, segments=26, bevel=0.02)
cylinder("Carenage_fut", 0.56, 0.52, (0, INTAKE_Y, 1.90), P["tank_white"], root, segments=26, bevel=0.02)
torus("Carenage_levre", 0.57, 0.045, (0, INTAKE_Y, 2.16), P["fluid_green"], root, segs=26, ring=10)
cylinder("Carenage_fond", 0.50, 0.04, (0, INTAKE_Y, 1.88), P["soot"], root, segments=22)

turbine = fan_unit("Turbine_air", (0, INTAKE_Y, 2.02), 0.44, P["dark_steel"], P["chrome"], root, axis="Z", blades=6)
air_glow = torus("Air_lueur", 0.51, 0.022, (0, INTAKE_Y, 2.12), P["glow_cyan"], root, segs=24, ring=8)

# Socle voyant (+0,60 ; -0,60 ; 1,55) -----------------------------------------------------
box("Voyant_pied", (0.24, 0.24, 0.12), (0.60, -0.60, 1.46), P["dark_steel"], root, bevel=0.012)
light_pedestal("Voyant_socle", (0.60, -0.60, 1.52), P["steel"], root, radius=0.12, height=0.03)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([turbine, air_glow], off=[air_glow])


def working(o):
    if o is turbine:
        anim_spin(anim, o, axis=2, turns=6, direction=1)
    else:
        anim_pulse(anim, o, amp=0.10, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("air_intake", os.path.join(HERE, "air_intake.blend"), anim, camera=(-4.8, -5.8, 4.2), target=(0, 0, 1.1))
