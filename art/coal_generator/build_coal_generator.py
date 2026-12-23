"""Construit la centrale à charbon (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/coal_generator/build_coal_generator.py

Repères Blender :
- emprise 4 × 4 m, hauteur ~4,6 m ;
- entrée charbon à l'AVANT (-Y) à z = 0,6 ;
- prise d'eau plongeant à l'ARRIÈRE (+Y) jusqu'à y = +2,9, z = -1,9 ;
- cheminée en (-1,35 ; +1,30) montant à z = 4,6 m ;
- voyant d'état à (+1,45 ; -1,45 ; 0,75).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    anim_smoke,
    anim_spin,
    box,
    chimney_stack,
    control_panel,
    cylinder,
    empty,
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
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("CENTRALE A CHARBON | jeu")
P = palette()
root = empty("Centrale_charbon", (0, 0, 0), size=1.8)

# Grande plateforme 4 × 4 m violet énergie -------------------------------------------------
plinth("Base", 3.88, 3.88, 0.22, P["graphite"], P["steel"], root)
box("Plateforme", (3.72, 3.72, 0.30), (0, 0, 0.22 + 0.15), P["energy"], root, bevel=0.04)
hazard_strip("Secu_av", 2.4, 0.10, 0.015, (0, -1.80, 0.53), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=9)

# Port d'entrée charbon à l'avant (-Y) + convoyeur/trémie d'alimentation visible -----------
port_frame("entree_charbon", (0, -1.86, 0.60), P["steel"], P["graphite"], root, face="-Y")
box("Tremie_charbon", (1.05, 0.56, 0.52), (0, -1.48, 0.78), P["dark_steel"], root, bevel=0.02)
box("Lit_charbon", (0.86, 0.40, 0.10), (0, -1.48, 1.02), P["soot"], root)

# Grande chaudière horizontale en acier argenté (y = +0.60, z = 1.38) ----------------------
for sx in (-0.95, 0.0, 0.95):
    box(f"Berceau_chaudiere_{sx:+.2f}", (0.28, 1.32, 0.62), (sx, 0.60, 0.82), P["energy_dark"], root, bevel=0.02)
lying_cylinder("Chaudiere_corps", 0.74, 2.74, (0, 0.60, 1.38), P["titanium"], root, axis="X", segments=28, bevel=0.04)
for sx in (-1.05, -0.35, 0.35, 1.05):
    r = torus(f"Chaudiere_bague_{sx:+.2f}", 0.755, 0.04, (sx, 0.60, 1.38), P["energy_dark"], root, segs=26, ring=8)
    r.rotation_euler = (0, math.pi / 2, 0)
# Foyer rougeoyant sous la chaudière (visible depuis l'avant et les côtés).
box("Foyer_caisson", (2.10, 0.96, 0.44), (0, 0.60, 0.74), P["graphite"], root, bevel=0.02)
boiler_fire = box("Foyer_lueur", (1.94, 1.00, 0.24), (0, 0.60, 0.76), P["glow_fire"], root)

# Bloc turbine à vapeur à l'avant (y = -0.92) + rotor alternateur animé --------------------
box("Turbine_socle", (2.22, 1.24, 1.10), (0, -0.92, 0.52 + 0.55), P["energy_dark"], root, bevel=0.03)
turbine = empty("Turbine_rotor", (0, -0.92, 1.98), root, size=0.45)
lying_cylinder("Turbine_tambour", 0.48, 2.18, (0, 0, 0), P["energy"], turbine, axis="X", segments=26, bevel=0.025)
for k in range(6):
    a = k * math.pi / 3
    fin = box(f"Turbine_ailette_{k}", (1.90, 0.045, 0.06), (0, 0.49 * math.cos(a), 0.49 * math.sin(a)), P["chrome"], turbine)
    fin.rotation_euler = (a, 0, 0)
coil_glows = []
for sx in (-0.55, 0.55):
    g = torus(f"Turbine_lueur_{sx:+.2f}", 0.50, 0.028, (sx, 0, 0), P["glow_violet"], turbine, segs=24, ring=8)
    g.rotation_euler = (0, math.pi / 2, 0)
    coil_glows.append(g)

wheel = flywheel("Volant_turbine", (-1.22, -0.92, 1.98), 0.46, P["chrome"], P["graphite"], P["energy_light"], root, axis="X")

# Collecteur de vapeur reliant la chaudière à la turbine -----------------------------------
for sx in (-0.55, 0.55):
    pipe_segment(f"Vapeur_tuyau_{sx:+.2f}", (sx, 0.60, 2.10), (sx, -0.92, 2.42), 0.10, P["steel"], root)

# Haute cheminée industrielle (-1,35 ; +1,30) montant à z = 4,58 m + panache de vapeur -----
puffs, _ = chimney_stack(
    "Cheminee",
    (-1.35, 1.30),
    0.52,
    4.06,
    0.34,
    0.26,
    P["energy_dark"],
    P["steel"],
    P["graphite"],
    P["soot"],
    P["steam"],
    root,
    puff_r=0.34,
)

# Conduite d'aspiration d'eau plongeant à l'arrière (y = +2.9, z = -1.9) -------------------
box("Conduite_eau_h", (0.38, 1.36, 0.38), (0, 2.28, 0.70), P["steel"], root, bevel=0.02)
cylinder("Conduite_eau_coude", 0.28, 0.42, (0, 2.90, 0.70), P["dark_steel"], root, segments=18)
cylinder("Conduite_eau_plonge", 0.26, 2.60, (0, 2.90, -0.60), P["steel"], root, segments=18)
torus("Conduite_crepine", 0.28, 0.04, (0, 2.90, -1.80), P["graphite"], root, segs=18, ring=8)

# Pylône d'accroche câble électrique (z = 2.6), socle voyant (+1.45, -1.45, 0.75), pupitre -
cylinder("Pylone_cable", 0.09, 1.05, (1.35, 1.35, 2.08), P["steel"], root, segments=14)
box("Pylone_base", (0.42, 0.42, 1.05), (1.35, 1.35, 1.04), P["energy_dark"], root, bevel=0.02)
for z in (2.40, 2.54):
    torus(f"Isolateur_{z:.2f}", 0.13, 0.026, (1.35, 1.35, z), P["energy_light"], root, segs=16, ring=8)

box("Voyant_pied", (0.28, 0.28, 0.18), (1.45, -1.45, 0.61), P["energy_dark"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.45, -1.45, 0.70), P["steel"], root, radius=0.14, height=0.04)
led = control_panel("Pupitre", (1.15, -1.88, 0.85), P["graphite"], P["dark_glass"], P["glow_violet"], root, face="-Y", scale=1.0)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([turbine, wheel, boiler_fire, *coil_glows, *puffs, led], off=[boiler_fire, *coil_glows, *puffs, led])


def working(o):
    if o in (turbine, wheel):
        anim_spin(anim, o, axis=0, turns=3, direction=1)
    elif o in puffs:
        anim_smoke(anim, o, puffs.index(o), len(puffs), rise=1.8, drift_x=0.40, drift_y=0.14)
    else:
        anim_pulse(anim, o, amp=0.10, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("coal_generator", os.path.join(HERE, "coal_generator.blend"), anim, camera=(-8.4, -9.8, 6.8), target=(0, 0, 2.0))
