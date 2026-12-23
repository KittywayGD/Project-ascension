"""Construit la cuve d'électrolyse (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/electrolysis_cell/build_electrolysis_cell.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,2 m ;
- 2 entrées solides (+Y), 1 sortie solide (-Y) à z = 0,6 ;
- 1 entrée fluide (+X) et 1 sortie fluide (-X) à z = 0,7 ;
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
    anim_smoke,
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
    sphere,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
VAT_Y = 0.45

start("CUVE D'ELECTROLYSE | jeu")
P = palette()
root = empty("Cuve_electrolyse", (0, 0, 0), size=1.5)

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
fluid_collar("fluide_in", (1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="+X")
fluid_collar("fluide_out", (-1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="-X")

# Cuve d'électrolyse ouverte (parois indigo isolées, bain électrolytique lumineux) ---------
box("Cuve_paroi_av", (1.84, 0.14, 0.62), (0, VAT_Y - 0.56, DECK_Z + 0.31), P["electro_indigo"], root, bevel=0.018)
box("Cuve_paroi_ar", (1.84, 0.14, 0.62), (0, VAT_Y + 0.56, DECK_Z + 0.31), P["electro_indigo"], root, bevel=0.018)
box("Cuve_paroi_G", (0.14, 1.26, 0.62), (-0.85, VAT_Y, DECK_Z + 0.31), P["electro_indigo"], root, bevel=0.018)
box("Cuve_paroi_D", (0.14, 1.26, 0.62), (0.85, VAT_Y, DECK_Z + 0.31), P["electro_indigo"], root, bevel=0.018)
box("Cuve_fond", (1.60, 1.00, 0.08), (0, VAT_Y, DECK_Z + 0.06), P["dark_steel"], root)
# Bain liquide en verre + lueur d'électrolyse.
box("Bain_verre", (1.56, 0.98, 0.44), (0, VAT_Y, DECK_Z + 0.32), P["glass"], root)
bath_glow = box("Bain_lueur", (1.50, 0.92, 0.06), (0, VAT_Y, DECK_Z + 0.52), P["glow_blue"], root)

# Barres collectrices en cuivre et 3 plaques d'électrodes suspendues (z = 2,18) ------------
for sy in (-0.48, 0.48):
    box(f"Barre_cuivre_{sy:+.2f}", (1.84, 0.09, 0.09), (0, VAT_Y + sy, DECK_Z + 0.98), P["copper"], root, bevel=0.012)
    for sx in (-0.86, 0.86):
        cylinder(f"Isolateur_{sx:+.2f}_{sy:+.2f}", 0.06, 0.32, (sx, VAT_Y + sy, DECK_Z + 0.78), P["ceramic"], root, segments=12)

arc_glows = []
for k, x in enumerate((-0.50, 0.0, 0.50)):
    box(f"Electrode_{k}", (0.10, 0.84, 0.66), (x, VAT_Y, DECK_Z + 0.72), P["chrome"], root, bevel=0.01)
    box(f"Bride_elec_{k}", (0.16, 1.04, 0.07), (x, VAT_Y, DECK_Z + 1.04), P["brass"], root, bevel=0.01)
    arc_glows.append(box(f"Arc_{k}", (0.14, 0.74, 0.04), (x, VAT_Y, DECK_Z + 0.56), P["glow_cyan"], root))

# Bulles lumineuses qui montent du bain en marche ------------------------------------------
bubble_root = empty("Bulles", (0, VAT_Y, DECK_Z + 0.52), root, size=0.2)
bubbles = []
for k, bx in enumerate((-0.25, 0.0, 0.25)):
    b_anc = empty(f"Bulle_col_{k}", (bx, 0, 0), bubble_root, size=0.1)
    bubbles.append(sphere(f"Bulle_{k}", 0.11, (0, 0, 0), P["glow_cyan"], b_anc, subdivisions=2))

# Raccords fluides, support voyant et pupitre ----------------------------------------------
pipe_segment("Tuyau_in", (1.25, 0.0, 0.70), (0.85, VAT_Y, 1.38), 0.045, P["fluid_green"], root)
pipe_segment("Tuyau_out", (-0.85, VAT_Y, 1.38), (-1.25, 0.0, 0.70), 0.045, P["fluid_green"], root)
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([bath_glow, *arc_glows, *bubbles, led], off=[bath_glow, *arc_glows, *bubbles, led])


def working(o):
    if o in bubbles:
        anim_smoke(anim, o, bubbles.index(o), len(bubbles), rise=0.58, drift_x=0.06, drift_y=0.04)
    elif o in arc_glows:
        anim_pulse(anim, o, amp=0.18, beats=4)
    else:
        anim_pulse(anim, o, amp=0.08, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("electrolysis_cell", os.path.join(HERE, "electrolysis_cell.blend"), anim, camera=(-6.2, -7.2, 4.6), target=(0, 0, 1.2))
