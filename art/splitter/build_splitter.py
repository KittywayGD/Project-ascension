"""Construit le répartiteur (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/splitter/build_splitter.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,1 m ;
- famille logistique : bois et acier sombre ;
- 1 entrée (+Y) et 3 sorties (-Y, -X, +X) à z = 0,50.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_sway,
    box,
    cylinder,
    empty,
    palette,
    plinth,
    port_frame,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("REPARTITEUR | jeu")
P = palette()
root = empty("Repartiteur", (0, 0, 0), size=1.1)

# Socle et caisson bois + acier sombre -----------------------------------------------------
plinth("Base", 1.74, 1.74, 0.12, P["graphite"], P["dark_steel"], root, feet=False)
box("Caisson", (1.60, 1.60, 0.76), (0, 0, 0.12 + 0.38), P["crate_wood"], root, bevel=0.03)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.14, 0.14, 0.80), (sx * 0.76, sy * 0.76, 0.52), P["dark_steel"], root, bevel=0.012)
box("Capot", (1.70, 1.70, 0.10), (0, 0, 0.93), P["wood"], root, bevel=0.02)

# Flèches de répartition 1 → 3 en relief sur le capot (entrée +Y, sorties -Y et ±X) --------
box("Fleche_tronc", (0.20, 0.96, 0.05), (0, 0.0, 1.005), P["steel"], root, bevel=0.008)
box("Fleche_croix", (1.10, 0.20, 0.05), (0, -0.06, 1.005), P["steel"], root, bevel=0.008)
# Pointes vers -Y, -X et +X.
for name, pos, rot_z in (
    ("Pointe_av", (0, -0.56, 1.01), math.pi / 4),
    ("Pointe_G", (-0.60, -0.06, 1.01), math.pi / 4),
    ("Pointe_D", (0.60, -0.06, 1.01), math.pi / 4),
):
    tip = box(name, (0.24, 0.24, 0.05), pos, P["hazard_yellow"], root, bevel=0.006)
    tip.rotation_euler = (0, 0, rot_z)

# Aiguilleur central rotatif visible sur le dessus -----------------------------------------
diverter = empty("Aiguilleur", (0, -0.06, 1.04), root, size=0.2)
cylinder("Aiguilleur_axe", 0.11, 0.08, (0, 0, 0), P["dark_steel"], diverter, segments=14)
box("Aiguilleur_pale", (0.08, 0.34, 0.05), (0, -0.14, 0.02), P["chrome"], diverter, bevel=0.006)

# 4 cadres de ports (1 entrée +Y, 3 sorties -Y, -X, +X) ------------------------------------
port_frame("entree", (0, 0.81, 0.50), P["steel"], P["graphite"], root, face="+Y", w=0.70, h=0.70)
port_frame("sortie_av", (0, -0.81, 0.50), P["steel"], P["graphite"], root, face="-Y", w=0.70, h=0.70)
port_frame("sortie_G", (-0.81, 0, 0.50), P["steel"], P["graphite"], root, face="-X", w=0.70, h=0.70)
port_frame("sortie_D", (0.81, 0, 0.50), P["steel"], P["graphite"], root, face="+X", w=0.70, h=0.70)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([diverter], off=[])


def working(o):
    anim_sway(anim, o, axis=2, amp=0.95, cycles=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("splitter", os.path.join(HERE, "splitter.blend"), anim, camera=(-4.4, -5.0, 3.6), target=(0, 0, 0.55))
