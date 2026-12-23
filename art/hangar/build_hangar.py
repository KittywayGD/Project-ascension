"""Construit le hall d'intégration spatiale (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/hangar/build_hangar.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,8 m ;
- 3 entrées (+Y), 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_oscillate,
    anim_pulse,
    box,
    control_panel,
    cylinder,
    empty,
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
DECK_Z = 1.12
BAY_Y = 0.45

start("HANGAR | jeu")
P = palette()
root = empty("Hangar", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports : 3 entrées (+Y), 1 sortie (-Y) ----------------------------------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Hall d'intégration ouvert sur l'avant (parois latérales et fond bleu hangar) -------------
box("Hall_fond", (1.92, 0.18, 1.56), (0, BAY_Y + 0.56, DECK_Z + 0.78), P["hangar_navy"], root, bevel=0.02)
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    x = side * 0.88
    box(f"Hall_paroi_{tag}", (0.18, 1.26, 1.56), (x, BAY_Y, DECK_Z + 0.78), P["hangar_navy"], root, bevel=0.02)
    # Poteaux du pont roulant montant jusqu'à z = 3,65 m.
    box(f"Poteau_pont_{tag}", (0.20, 0.28, 2.52), (side * 0.84, BAY_Y, DECK_Z + 1.26), P["dark_steel"], root, bevel=0.018)
    # Contrefiches en croix sur les côtés.
    pipe_segment(f"Croix1_{tag}", (side * 0.84, BAY_Y - 0.52, DECK_Z + 0.2), (side * 0.84, BAY_Y + 0.52, DECK_Z + 1.45), 0.032, P["steel"], root)
    pipe_segment(f"Croix2_{tag}", (side * 0.84, BAY_Y + 0.52, DECK_Z + 0.2), (side * 0.84, BAY_Y - 0.52, DECK_Z + 1.45), 0.032, P["steel"], root)

# Berceau d'assemblage aérospatial dans la baie.
box("Berceau_base", (1.28, 0.86, 0.14), (0, BAY_Y, DECK_Z + 0.07), P["steel"], root, bevel=0.012)
for sx in (-0.42, 0.42):
    box(f"Berceau_appui_{sx:+.2f}", (0.14, 0.66, 0.22), (sx, BAY_Y, DECK_Z + 0.24), P["graphite"], root)

# Poutre supérieure du pont roulant (z = 3,65) avec bandes jaune sécurité ------------------
box("Poutre_pont", (2.12, 0.34, 0.26), (0, BAY_Y, 3.65), P["steel"], root, bevel=0.02)
hazard_strip("Secu_pont", 1.80, 0.03, 0.12, (0, BAY_Y - 0.175, 3.65), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=9)
beacons = []
for side in (-1, 1):
    beacons.append(cylinder(f"Balise_{side:+d}", 0.07, 0.12, (side * 0.90, BAY_Y, 3.82), P["glow_amber"], root, segments=12))

# Chariot de pont roulant + palan + sous-ensemble spatial suspendu -------------------------
trolley = empty("Chariot_pont", (0, BAY_Y, 3.44), root, size=0.25)
box("Chariot_caisson", (0.52, 0.44, 0.24), (0, 0, 0.0), P["hangar_navy"], trolley, bevel=0.02)
hoist = empty("Palan", (0, 0, -0.58), trolley, size=0.25)
for sx in (-0.12, 0.12):
    cylinder(f"Cable_palan_{sx:+.2f}", 0.016, 0.54, (sx, 0, 0.28), P["graphite"], hoist, segments=8)
box("Traverse_levage", (0.44, 0.12, 0.10), (0, 0, 0.0), P["hazard_yellow"], hoist, bevel=0.01)
# Sous-ensemble spatial (corps blanc/or d'un étage de fusée / satellite).
cylinder("Module_spatial", 0.20, 0.62, (0, 0, -0.44), P["hub_white"], hoist, segments=18, bevel=0.015)
cylinder("Module_bague", 0.22, 0.10, (0, 0, -0.30), P["hub_gold"], hoist, segments=18)
cylinder("Module_tuyere", 0.14, 0.16, (0, 0, -0.82), P["dark_steel"], hoist, segments=16, radius2=0.08)

# Projecteurs intérieurs de la baie, voyant et pupitre -------------------------------------
bay_lights = []
for sx in (-0.45, 0.45):
    bay_lights.append(box(f"Projecteur_{sx:+.2f}", (0.28, 0.12, 0.05), (sx, BAY_Y - 0.10, DECK_Z + 1.52), P["glow_white"], root))
box("Support_voyant", (0.22, 0.28, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([trolley, hoist, *beacons, *bay_lights, led], off=[*beacons, *bay_lights, led])


def working(o):
    if o is trolley:
        anim_oscillate(anim, o, axis=0, amp=0.40, cycles=1)
    elif o is hoist:
        anim_oscillate(anim, o, axis=2, amp=0.22, cycles=1)
    elif o in beacons:
        anim_pulse(anim, o, amp=0.25, beats=4)
    else:
        anim_pulse(anim, o, amp=0.08, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("hangar", os.path.join(HERE, "hangar.blend"), anim, camera=(-7.0, -8.2, 5.8), target=(0, 0, 1.8))
