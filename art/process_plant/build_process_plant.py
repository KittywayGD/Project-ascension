"""Construit le réacteur de procédé (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/process_plant/build_process_plant.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,0 m ;
- 2 entrées solides (+Y), 1 sortie solide (-Y) à z = 0,6 ;
- 2 entrées fluides (+X en y = ±0,6), 1 sortie fluide (-X en y = 0) à z = 0,7 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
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
    control_panel,
    cylinder,
    empty,
    fluid_collar,
    hazard_strip,
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    port_frame,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
BAY_Y = 0.45

start("REACTEUR DE PROCEDE | jeu")
P = palette()
root = empty("Reacteur_procede", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports solides et brides fluides ----------------------------------------------------------
for x in (-0.6, 0.6):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.84, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")
for y in (-0.6, 0.6):
    fluid_collar(f"fluide_in_{y:+.1f}", (1.31, y, 0.70), P["fluid_green"], P["graphite"], root, face="+X")
fluid_collar("fluide_out", (-1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="-X")

# Bloc échangeur / pompes à droite (+X) et grande cuve de réaction à gauche (-X) -----------
box("Bloc_pompes", (0.84, 1.12, 1.06), (0.48, BAY_Y, DECK_Z + 0.53), P["chem_teal"], root, bevel=0.03)
for z in (1.42, 1.82):
    box(f"Bloc_nerv_{z:.2f}", (0.88, 1.16, 0.06), (0.48, BAY_Y, z), P["dark_steel"], root)

# Grande cuve cylindrique de réaction (x = -0,34, monte jusqu'à z = 3,0) -------------------
CX = -0.34
cylinder("Cuve_socle", 0.56, 0.20, (CX, BAY_Y, DECK_Z + 0.10), P["dark_steel"], root, segments=22, bevel=0.02)
cylinder("Cuve_corps", 0.52, 1.32, (CX, BAY_Y, DECK_Z + 0.86), P["tank_white"], root, segments=24, bevel=0.03)
for z in (DECK_Z + 0.42, DECK_Z + 0.88, DECK_Z + 1.34):
    torus(f"Cuve_bague_{z:.2f}", 0.53, 0.03, (CX, BAY_Y, z), P["chem_teal"], root, segs=24, ring=8)
cylinder("Cuve_dome", 0.50, 0.24, (CX, BAY_Y, DECK_Z + 1.62), P["chem_teal"], root, segments=22, radius2=0.26, bevel=0.02)

# Hublot vertical sur la face avant de la cuve + liquide lumineux + agitateur interne ------
box("Hublot_cadre", (0.30, 0.06, 0.78), (CX, BAY_Y - 0.51, DECK_Z + 0.86), P["graphite"], root, bevel=0.015)
box("Hublot_verre", (0.22, 0.03, 0.68), (CX, BAY_Y - 0.535, DECK_Z + 0.86), P["glass"], root)
react_glow = box("Liquide_reaction", (0.20, 0.04, 0.62), (CX, BAY_Y - 0.50, DECK_Z + 0.86), P["glow_green"], root)

# Moteur d'agitateur au sommet (z = 2,98) avec roue d'entraînement visible -----------------
cylinder("Agit_moteur", 0.18, 0.26, (CX, BAY_Y, 2.94), P["dark_steel"], root, segments=16, bevel=0.015)
agitator = empty("Agitateur", (CX, BAY_Y, 2.74), root, size=0.24)
cylinder("Agit_arbre", 0.04, 0.22, (0, 0, 0.0), P["chrome"], agitator, segments=12)
for k in range(3):
    a = k * 2.094
    bar = box(f"Agit_bras_{k}", (0.36, 0.04, 0.04), (0, 0, 0.04), P["steel"], agitator)
    bar.rotation_euler = (0, 0, a)
# Indicateur lumineux sur l'agitateur.
agit_glow = torus("Agit_anneau", 0.20, 0.02, (CX, BAY_Y, 2.81), P["glow_cyan"], root, segs=20, ring=8)

# Tuyauterie reliant les brides fluides au réacteur ----------------------------------------
pipe_segment("Tuyau_in1", (1.25, -0.60, 0.70), (0.85, BAY_Y - 0.30, 1.75), 0.045, P["fluid_green"], root)
pipe_segment("Tuyau_in2", (1.25, 0.60, 0.70), (0.85, BAY_Y + 0.30, 1.95), 0.045, P["fluid_green"], root)
pipe_segment("Tuyau_pont", (0.48, BAY_Y, 2.26), (CX, BAY_Y, 2.55), 0.055, P["steel"], root)
pipe_segment("Tuyau_out", (CX - 0.48, BAY_Y, 1.55), (-1.25, 0.0, 0.70), 0.05, P["fluid_green"], root)

# Support voyant (+1.0, +0.45, 1.45) et pupitre --------------------------------------------
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_green"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([agitator, react_glow, agit_glow, led], off=[react_glow, agit_glow, led])


def working(o):
    if o is agitator:
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    elif o is react_glow:
        anim_pulse(anim, o, amp=0.08, beats=3)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("process_plant", os.path.join(HERE, "process_plant.blend"), anim, camera=(-6.6, -7.6, 5.2), target=(0, 0, 1.5))
