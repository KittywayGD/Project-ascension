"""Construit la pompe de captage d'eau (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/water_intake/build_water_intake.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,9 m, accroche câble à z = 1,4 ;
- 1 sortie fluide à l'avant (-Y) à z = 0,70 ;
- tuyau d'aspiration plongeant à l'arrière (+Y) jusqu'à y = +1,85 ;
- voyant d'état à (+0,65 ; -0,65 ; 0,85).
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
    lying_cylinder,
    palette,
    pipe_segment,
    plinth,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("POMPE DE CAPTAGE | jeu")
P = palette()
root = empty("Pompe_eau", (0, 0, 0), size=1.2)

# Socle béton sur la berge + cadre acier ---------------------------------------------------
plinth("Base", 1.84, 1.84, 0.56, P["concrete"], P["dark_steel"], root, feet=False)
box("Grille_drain", (1.20, 1.20, 0.04), (0, 0.05, 0.58), P["graphite"], root)

# Volute de pompe centrifuge et moteur vertical (cuve claire + vert fluide) ----------------
cylinder("Volute", 0.54, 0.34, (0, 0.08, 0.76), P["dark_steel"], root, segments=22, bevel=0.02)
cylinder("Pompe_corps", 0.44, 0.68, (0, 0.08, 1.26), P["tank_white"], root, segments=24, bevel=0.02)
for z in (1.06, 1.44):
    torus(f"Pompe_bague_{z:.2f}", 0.455, 0.028, (0, 0.08, z), P["fluid_green"], root, segs=22, ring=8)
box("Moteur_capot", (0.64, 0.64, 0.28), (0, 0.08, 1.72), P["dark_steel"], root, bevel=0.025)
fan = fan_unit("Ventilo_pompe", (0, 0.08, 1.88), 0.24, P["steel"], P["graphite"], root, axis="Z", blades=5)

# Collerette fluide de sortie (-Y, z = 0,70) et anneau lumineux de débit -------------------
fluid_collar("sortie_eau", (0, -0.86, 0.70), P["fluid_green"], P["graphite"], root, face="-Y")
pipe_segment("Tube_refoulement", (0, -0.42, 0.76), (0, -0.84, 0.70), 0.14, P["steel"], root)
flow_glow = torus("Flux_lueur", 0.46, 0.022, (0, 0.08, 1.26), P["glow_cyan"], root, segs=22, ring=8)

# Tuyau d'aspiration plongeant dans l'eau à l'arrière (+Y) ---------------------------------
lying_cylinder("Aspiration_h", 0.17, 1.38, (0, 1.15, 0.24), P["steel"], root, axis="Y", segments=18)
torus("Aspiration_bride", 0.20, 0.03, (0, 0.92, 0.24), P["dark_steel"], root, segs=16, ring=8).rotation_euler = (1.5708, 0, 0)
cylinder("Aspiration_coude", 0.20, 0.34, (0, 1.84, 0.18), P["dark_steel"], root, segments=16)
cylinder("Aspiration_plonge", 0.17, 1.50, (0, 1.84, -0.64), P["steel"], root, segments=16)
cylinder("Crepine", 0.22, 0.22, (0, 1.84, -1.38), P["graphite"], root, segments=16, bevel=0.015)

# Support voyant (+0,65 ; -0,65 ; 0,85) ---------------------------------------------------
box("Voyant_pied", (0.24, 0.24, 0.24), (0.65, -0.65, 0.68), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (0.65, -0.65, 0.80), P["steel"], root, radius=0.13, height=0.04)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([fan, flow_glow], off=[flow_glow])


def working(o):
    if o is fan:
        anim_spin(anim, o, axis=2, turns=5, direction=1)
    else:
        anim_pulse(anim, o, amp=0.10, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("water_intake", os.path.join(HERE, "water_intake.blend"), anim, camera=(-4.8, -5.8, 3.8), target=(0, 0.2, 0.9))
