"""Construit le laminoir (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/mill/build_mill.py

Repères Blender (Z vers le haut, sortie vers -Y, jeu tourne de 180° donc x_jeu = -x) :
- emprise 3 × 3 m, hauteur ~2,3 m ;
- entrée (+Y) et sortie (-Y) à z = 0,6 ;
- modules sur le capot arrière plat à z = 1,02 en (±0,7 ; +0,75) ;
- voyant d'état à (-1,0 ; -0,35 ; 2,04) (sommet du montant droit en jeu).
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
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
    flywheel,
    hazard_strip,
    light_pedestal,
    lying_cylinder,
    palette,
    pipe_segment,
    plinth,
    port_frame,
    start,
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.02
ROLL_Y = -0.35

start("LAMINOIR | jeu")
P = palette()
root = empty("Laminoir", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau supérieur (libre à l'arrière y > 0.2 pour les 2 modules) ---
plinth("Base", 2.86, 2.86, 0.16, P["graphite"], P["steel"], root)
box("Corps", (2.56, 2.56, 0.74), (0, 0, 0.16 + 0.37), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.14, 0.14, 0.78), (sx * 1.24, sy * 1.24, 0.55), P["graphite"], root, bevel=0.015)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
# Marquage discret de sécurité à l'avant du plateau.
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports d'entrée (+Y) et sortie (-Y) -------------------------------------------------------
port_frame("entree", (0, 1.29, 0.6), P["steel"], P["graphite"], root, face="+Y")
port_frame("sortie", (0, -1.29, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Cage de laminage : deux montants lourds, vis de pression, traverse haute ------------------
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    x = side * 1.02
    box(f"Montant_{tag}", (0.30, 0.56, 0.96), (x, ROLL_Y, DECK_Z + 0.48), P["dark_steel"], root, bevel=0.025)
    box(f"Montant_panneau_{tag}", (0.32, 0.38, 0.55), (x, ROLL_Y, DECK_Z + 0.48), P["brick_dark"], root, bevel=0.015)
    # Vis de réglage au sommet de chaque montant (sauf côté voyant où on garde le socle).
    if side > 0:
        cylinder(f"Vis_pression_{tag}", 0.07, 0.22, (x, ROLL_Y, DECK_Z + 1.07), P["chrome"], root, segments=14)
        torus(f"Volant_vis_{tag}", 0.14, 0.025, (x, ROLL_Y, DECK_Z + 1.18), P["steel"], root, segs=18, ring=8)
    else:
        light_pedestal("Voyant_socle", (x, ROLL_Y, DECK_Z + 0.96), P["steel"], root, radius=0.14, height=0.05)

# Traverse reliant les deux montants au-dessus des cylindres.
box("Traverse_haute", (1.76, 0.20, 0.12), (0, ROLL_Y, DECK_Z + 0.92), P["steel"], root, bevel=0.015)

# Deux cylindres lamineurs contre-rotatifs (détails de stries pour lire la rotation) --------
rolls = []
for name, z in (("Rouleau_bas", 1.25), ("Rouleau_haut", 1.63)):
    r_empty = empty(name, (0, ROLL_Y, z), root, size=0.3)
    lying_cylinder(f"{name}_corps", 0.17, 1.76, (0, 0, 0), P["chrome"], r_empty, axis="X", segments=24)
    lying_cylinder(f"{name}_axe", 0.07, 2.26, (0, 0, 0), P["dark_steel"], r_empty, axis="X", segments=14)
    # 4 nervures longitudinales sur le cylindre : rend la rotation lisible de loin.
    for k in range(4):
        a = k * math.pi / 2
        rib = box(f"{name}_strie_{k}", (1.68, 0.026, 0.026), (0, 0.165 * math.cos(a), 0.165 * math.sin(a)), P["steel"], r_empty)
        rib.rotation_euler = (a, 0, 0)
    for sx in (-0.75, 0.0, 0.75):
        ring = torus(f"{name}_bague_{sx:+.1f}", 0.172, 0.015, (sx, 0, 0), P["brass"], r_empty, segs=20, ring=8)
        ring.rotation_euler = (0, math.pi / 2, 0)
    rolls.append(r_empty)

# Tables de guidage entrée/sortie et tôle engagée dans le laminoir --------------------------
box("Guide_entree", (1.42, 0.36, 0.05), (0, ROLL_Y + 0.44, 1.18), P["steel"], root, bevel=0.01)
box("Guide_sortie", (1.42, 0.46, 0.05), (0, ROLL_Y - 0.50, 1.18), P["steel"], root, bevel=0.01)
for sx in (-0.68, 0.68):
    box(f"Rail_guide_{sx:+.1f}", (0.05, 1.15, 0.09), (sx, ROLL_Y - 0.04, 1.23), P["graphite"], root)
# Bande métallique chaude / brillante passant entre les rouleaux (visible en marche).
sheet_glow = box("Tole_travail", (1.15, 0.85, 0.025), (0, ROLL_Y - 0.06, 1.44), P["copper"], root)
strip_light = box("Lueur_laminage", (1.20, 0.08, 0.04), (0, ROLL_Y, 1.44), P["glow_amber"], root)

# Moteur latéral (-X), volant d'inertie, grille d'aération (+X) et pupitre ------------------
box("Moteur_carter", (0.28, 0.90, 0.56), (-1.34, 0.15, 0.56), P["graphite"], root, bevel=0.03)
lying_cylinder("Moteur_cyl", 0.22, 0.48, (-1.36, -0.35, 0.62), P["dark_steel"], root, axis="Y", segments=18)
wheel = flywheel("Volant", (-1.38, 0.35, 0.60), 0.28, P["steel"], P["graphite"], P["brick_dark"], root, axis="X")
fan = fan_unit("Ventilo_cote", (1.32, 0.25, 0.62), 0.20, P["steel"], P["graphite"], root, axis="X", blades=4)
vent_grille("Grille_D", 0.65, 0.42, 5, (1.29, -0.45, 0.62), P["dark_steel"], P["graphite"], root, face="+X")
led = control_panel("Pupitre", (0.85, -1.29, 0.68), P["graphite"], P["dark_glass"], P["glow_green"], root, face="-Y", scale=0.85)
pipe_segment("Tuyau_lub", (-1.15, 0.10, 0.85), (-1.02, ROLL_Y, 1.45), 0.035, P["copper"], root)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([rolls[0], rolls[1], wheel, fan, strip_light, led], off=[strip_light, led])


def working(o):
    if o is rolls[0]:
        anim_spin(anim, o, axis=0, turns=2, direction=1)
    elif o is rolls[1]:
        anim_spin(anim, o, axis=0, turns=2, direction=-1)
    elif o is wheel:
        anim_spin(anim, o, axis=0, turns=2, direction=1)
    elif o is fan:
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("mill", os.path.join(HERE, "mill.blend"), anim, camera=(-6.2, -7.2, 4.4), target=(0, 0, 1.1))
