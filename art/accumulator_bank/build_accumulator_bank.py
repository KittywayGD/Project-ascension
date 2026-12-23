"""Construit le banc d'accumulateurs (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/accumulator_bank/build_accumulator_bank.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,5 m, accroche câble à z = 2,0 ;
- 3 cellules cylindriques violettes/cuivre avec anneaux de charge lumineux ;
- voyant d'état à (+0,95 ; -0,85 ; 2,20).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_chase,
    anim_pulse,
    box,
    control_panel,
    cylinder,
    empty,
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("BANC D'ACCUMULATEURS | jeu")
P = palette()
root = empty("Banc_accumulateurs", (0, 0, 0), size=1.5)

# Dalle béton, châssis acier et bornier inférieur ------------------------------------------
plinth("Base", 2.74, 2.74, 0.28, P["concrete"], P["dark_steel"], root)
box("Chassis_cellules", (2.34, 1.94, 0.24), (0, 0, 0.40), P["dark_steel"], root, bevel=0.025)
for sx in (-1, 1):
    for sy in (-1, 1):
        pipe_segment(f"Arceau_{sx:+d}{sy:+d}", (sx * 1.08, sy * 0.86, 0.50), (sx * 1.08, sy * 0.86, 2.34), 0.045, P["steel"], root)
for sy in (-0.86, 0.86):
    box(f"Lisse_{sy:+.2f}", (2.22, 0.06, 0.06), (0, sy, 2.34), P["steel"], root)

# 3 grandes cellules cylindriques d'accumulateur (x = -0,72 / 0 / +0,72) -------------------
ring_levels = [[] for _ in range(4)]
for cx in (-0.72, 0.0, 0.72):
    cylinder(f"Cellule_socle_{cx:+.2f}", 0.34, 0.14, (cx, 0, 0.59), P["graphite"], root, segments=22, bevel=0.015)
    cylinder(f"Cellule_corps_{cx:+.2f}", 0.30, 1.66, (cx, 0, 1.48), P["energy"], root, segments=24, bevel=0.02)
    # Ceintures cuivre de conduction.
    for z in (0.86, 1.48, 2.08):
        cylinder(f"Cellule_cuivre_{cx:+.2f}_{z:.2f}", 0.32, 0.11, (cx, 0, z), P["copper"], root, segments=24)
    # 4 niveaux d'anneaux lumineux de charge.
    for lvl, z in enumerate((1.06, 1.32, 1.68, 1.92)):
        g = torus(f"Charge_{cx:+.2f}_{lvl}", 0.315, 0.022, (cx, 0, z), P["glow_cyan"], root, segs=22, ring=8)
        ring_levels[lvl].append(g)
    # Borne haute de raccordement à la barre collectrice.
    cylinder(f"Borne_haute_{cx:+.2f}", 0.12, 0.14, (cx, 0, 2.36), P["brass"], root, segments=16)

# Barre collectrice supérieure (z = 2,42) + isolateurs haute tension -----------------------
box("Barre_collectrice", (2.28, 0.36, 0.16), (0, 0, 2.42), P["titanium"], root, bevel=0.02)
box("Barre_cuivre", (2.14, 0.14, 0.06), (0, 0, 2.52), P["copper"], root)
for sx in (-0.95, 0.95):
    cylinder(f"Isol_haut_{sx:+.2f}", 0.09, 0.18, (sx, 0, 2.58), P["energy_light"], root, segments=14)

# Colonne de support voyant (+0,95 ; -0,85 ; 2,20) et pupitre avant ------------------------
box("Voyant_colonne", (0.18, 0.18, 1.64), (0.95, -0.85, 1.34), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (0.95, -0.85, 2.16), P["steel"], root, radius=0.14, height=0.04)
led = control_panel("Pupitre", (-0.75, -0.98, 0.90), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.92)
box("Pupitre_pied", (0.36, 0.18, 0.42), (-0.75, -0.94, 0.62), P["dark_steel"], root)

# --- Animations ---------------------------------------------------------------------------
all_rings = [g for lvl in ring_levels for g in lvl]
anim = Animation([*all_rings, led], off=[*all_rings, led])


def working(o):
    if o is led:
        anim_pulse(anim, o, amp=0.12, beats=2)
        return
    for lvl, group in enumerate(ring_levels):
        if o in group:
            anim_chase(anim, o, lvl, len(ring_levels))
            return


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("accumulator_bank", os.path.join(HERE, "accumulator_bank.blend"), anim, camera=(-6.2, -7.2, 4.8), target=(0, 0, 1.3))
