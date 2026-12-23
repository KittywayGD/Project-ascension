"""Construit le fusionneur (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/merger/build_merger.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,1 m ;
- famille logistique : bois et acier sombre ;
- 3 entrées (+Y, -X, +X) et 1 sortie (-Y) à z = 0,50.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_spin,
    box,
    empty,
    lying_cylinder,
    palette,
    plinth,
    port_frame,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("FUSIONNEUR | jeu")
P = palette()
root = empty("Fusionneur", (0, 0, 0), size=1.1)

# Socle et caisson bois + acier sombre -----------------------------------------------------
plinth("Base", 1.74, 1.74, 0.12, P["graphite"], P["dark_steel"], root, feet=False)
box("Caisson", (1.60, 1.60, 0.76), (0, 0, 0.12 + 0.38), P["crate_wood"], root, bevel=0.03)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.14, 0.14, 0.80), (sx * 0.76, sy * 0.76, 0.52), P["dark_steel"], root, bevel=0.012)
box("Capot", (1.70, 1.70, 0.10), (0, 0, 0.93), P["wood"], root, bevel=0.02)

# Chevrons de convergence 3 → 1 en relief pointant vers la sortie (-Y) ---------------------
box("Fleche_centre", (0.22, 1.06, 0.05), (0, -0.02, 1.005), P["steel"], root, bevel=0.008)
for sx in (-1, 1):
    branch = box(f"Branche_{sx:+d}", (0.58, 0.18, 0.05), (sx * 0.34, 0.16, 1.005), P["steel"], root, bevel=0.008)
    branch.rotation_euler = (0, 0, sx * math.radians(35))
tip = box("Pointe_sortie", (0.28, 0.28, 0.055), (0, -0.58, 1.01), P["hazard_yellow"], root, bevel=0.006)
tip.rotation_euler = (0, 0, math.pi / 4)

# Rouleau d'entraînement visible sur le capot (tourne vers -Y) -----------------------------
roller = empty("Rouleau_flux", (0, -0.22, 1.04), root, size=0.2)
lying_cylinder("Rouleau_corps", 0.07, 0.42, (0, 0, 0), P["chrome"], roller, axis="X", segments=14)
box("Rouleau_strie", (0.40, 0.03, 0.16), (0, 0, 0), P["dark_steel"], roller)

# 4 cadres de ports (3 entrées +Y, -X, +X ; 1 sortie -Y) -----------------------------------
port_frame("sortie", (0, -0.81, 0.50), P["steel"], P["graphite"], root, face="-Y", w=0.70, h=0.70)
port_frame("entree_ar", (0, 0.81, 0.50), P["steel"], P["graphite"], root, face="+Y", w=0.70, h=0.70)
port_frame("entree_G", (-0.81, 0, 0.50), P["steel"], P["graphite"], root, face="-X", w=0.70, h=0.70)
port_frame("entree_D", (0.81, 0, 0.50), P["steel"], P["graphite"], root, face="+X", w=0.70, h=0.70)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([roller], off=[])


def working(o):
    anim_spin(anim, o, axis=0, turns=3, direction=-1)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("merger", os.path.join(HERE, "merger.blend"), anim, camera=(-4.4, -5.0, 3.6), target=(0, 0, 0.55))
