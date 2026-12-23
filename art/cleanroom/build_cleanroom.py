"""Construit la ligne de microfabrication / salle blanche (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/cleanroom/build_cleanroom.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,2 m ;
- 3 entrées solides (+Y), 1 sortie solide (-Y) à z = 0,6 ; 2 entrées fluides (+X, y = ±0,6) à z = 0,7 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_chase,
    anim_oscillate,
    anim_pulse,
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
    fluid_collar,
    hazard_strip,
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    port_frame,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
LAB_Y = 0.45

start("SALLE BLANCHE | jeu")
P = palette()
root = empty("Salle_blanche", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports solides et 2 entrées fluides (+X) --------------------------------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")
for y in (-0.6, 0.6):
    fluid_collar(f"fluide_in_{y:+.1f}", (1.31, y, 0.70), P["fluid_green"], P["graphite"], root, face="+X")

# Enceinte stérile blanche (y = +0.45) avec large vitrine panoramique avant ----------------
box("Enceinte_sol", (1.88, 1.28, 0.16), (0, LAB_Y, DECK_Z + 0.08), P["clean_white"], root, bevel=0.02)
box("Enceinte_fond", (1.88, 0.18, 1.48), (0, LAB_Y + 0.55, DECK_Z + 0.74), P["clean_white"], root, bevel=0.02)
box("Enceinte_toit", (1.92, 1.32, 0.18), (0, LAB_Y, DECK_Z + 1.48), P["clean_white"], root, bevel=0.025)
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    box(f"Enceinte_flanc_{tag}", (0.18, 1.28, 1.48), (side * 0.85, LAB_Y, DECK_Z + 0.74), P["clean_white"], root, bevel=0.02)
    box(f"Bande_sterile_{tag}", (0.20, 0.92, 0.08), (side * 0.85, LAB_Y, DECK_Z + 1.22), P["survey_teal"], root)
# Vitrine avant transparente.
box("Vitrine_avant", (1.52, 0.04, 1.12), (0, LAB_Y - 0.58, DECK_Z + 0.74), P["glass"], root)

# Plateau wafer doré + tête de lithographie UV mobile à l'intérieur ------------------------
cylinder("Socle_wafer", 0.34, 0.14, (0, LAB_Y, DECK_Z + 0.24), P["dark_steel"], root, segments=22)
cylinder("Wafer_or", 0.28, 0.03, (0, LAB_Y, DECK_Z + 0.33), P["hub_gold"], root, segments=22)

scanner = empty("Tete_litho", (0, LAB_Y, DECK_Z + 1.16), root, size=0.25)
box("Tete_bloc", (0.42, 0.42, 0.28), (0, 0, 0.08), P["titanium"], scanner, bevel=0.015)
cylinder("Optique_UV", 0.12, 0.22, (0, 0, -0.14), P["dark_steel"], scanner, segments=16)
uv_beam = cylinder("Faisceau_UV", 0.09, 0.54, (0, 0, -0.52), P["glow_violet"], scanner, segments=14, radius2=0.03)

# Hotte à flux laminaire HEPA au sommet (z = 2,68 .. 3,18) + 2 ventilateurs ----------------
box("Hotte_HEPA", (1.56, 1.06, 0.46), (0, LAB_Y, 2.92), P["dark_steel"], root, bevel=0.025)
fans = [
    fan_unit("HEPA_fan_G", (-0.38, LAB_Y, 3.16), 0.24, P["steel"], P["graphite"], root, axis="Z", blades=5),
    fan_unit("HEPA_fan_D", (0.38, LAB_Y, 3.16), 0.24, P["steel"], P["graphite"], root, axis="Z", blades=5),
]
# 3 barrettes lumineuses de surpression en façade de la hotte.
hepa_leds = [
    box(f"HEPA_led_{k}", (0.30, 0.04, 0.07), (x, LAB_Y - 0.54, 2.94), P["glow_cyan"], root)
    for k, x in enumerate((-0.44, 0.0, 0.44))
]

# Tuyauterie gaz purs (+X), support voyant et pupitre --------------------------------------
pipe_segment("Tuyau_gaz1", (1.25, -0.60, 0.70), (0.94, LAB_Y - 0.25, 1.85), 0.04, P["fluid_green"], root)
pipe_segment("Tuyau_gaz2", (1.25, 0.60, 0.70), (0.94, LAB_Y + 0.25, 2.15), 0.04, P["fluid_green"], root)
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_violet"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([scanner, uv_beam, *fans, *hepa_leds, led], off=[uv_beam, *hepa_leds, led])


def working(o):
    if o is scanner:
        anim_oscillate(anim, o, axis=0, amp=0.38, cycles=2)
    elif o in fans:
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    elif o in hepa_leds:
        anim_chase(anim, o, hepa_leds.index(o), len(hepa_leds))
    else:
        anim_pulse(anim, o, amp=0.14, beats=4)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("cleanroom", os.path.join(HERE, "cleanroom.blend"), anim, camera=(-6.6, -7.8, 5.2), target=(0, 0, 1.6))
