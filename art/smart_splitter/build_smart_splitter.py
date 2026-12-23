"""Construit le répartiteur intelligent (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/smart_splitter/build_smart_splitter.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,15 m ;
- châssis acier sombre + bandeau optique cyan (se distingue immédiatement du répartiteur bois) ;
- 1 entrée (+Y) et 3 sorties (-Y, -X, +X) à z = 0,50.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_chase,
    anim_spin,
    box,
    cylinder,
    empty,
    palette,
    plinth,
    port_frame,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("REPARTITEUR INTELLIGENT | jeu")
P = palette()
root = empty("Repartiteur_intelligent", (0, 0, 0), size=1.1)

# Socle et boîtier blindé acier sombre + capot titane --------------------------------------
plinth("Base", 1.74, 1.74, 0.12, P["graphite"], P["steel"], root, feet=False)
box("Caisson", (1.60, 1.60, 0.76), (0, 0, 0.12 + 0.38), P["dark_steel"], root, bevel=0.035)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.14, 0.14, 0.80), (sx * 0.76, sy * 0.76, 0.52), P["graphite"], root, bevel=0.012)
box("Capot", (1.70, 1.70, 0.10), (0, 0, 0.93), P["titanium"], root, bevel=0.02)

# Bandeau lumineux cyan permanent (identité visuelle) + 3 indicateurs de voie animés -------
box("Bandeau_cyan", (1.52, 0.18, 0.05), (0, 0.0, 1.005), P["glow_cyan"], root)
lane_leds = []
for name, pos in (
    ("Voie_av", (0.0, -0.52, 1.015)),
    ("Voie_G", (-0.56, 0.0, 1.015)),
    ("Voie_D", (0.56, 0.0, 1.015)),
):
    tip = box(name, (0.24, 0.24, 0.05), pos, P["glow_cyan"], root)
    tip.rotation_euler = (0, 0, math.pi / 4)
    lane_leds.append(tip)

# Tourelle scanner optique au centre du capot ----------------------------------------------
scanner = empty("Scanner_optique", (0, 0, 1.04), root, size=0.22)
cylinder("Scanner_base", 0.16, 0.09, (0, 0, 0.02), P["graphite"], scanner, segments=18)
torus("Scanner_bague", 0.17, 0.02, (0, 0, 0.06), P["glow_cyan"], scanner, segs=18, ring=8)
box("Scanner_oeil", (0.08, 0.18, 0.06), (0, -0.06, 0.08), P["chrome"], scanner)

# 4 cadres de ports (1 entrée +Y, 3 sorties -Y, -X, +X) ------------------------------------
port_frame("entree", (0, 0.81, 0.50), P["titanium"], P["graphite"], root, face="+Y", w=0.70, h=0.70)
port_frame("sortie_av", (0, -0.81, 0.50), P["titanium"], P["graphite"], root, face="-Y", w=0.70, h=0.70)
port_frame("sortie_G", (-0.81, 0, 0.50), P["titanium"], P["graphite"], root, face="-X", w=0.70, h=0.70)
port_frame("sortie_D", (0.81, 0, 0.50), P["titanium"], P["graphite"], root, face="+X", w=0.70, h=0.70)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([scanner, *lane_leds], off=[])


def working(o):
    if o is scanner:
        anim_spin(anim, o, axis=2, turns=2, direction=1)
    else:
        anim_chase(anim, o, lane_leds.index(o), len(lane_leds))


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("smart_splitter", os.path.join(HERE, "smart_splitter.blend"), anim, camera=(-4.4, -5.0, 3.6), target=(0, 0, 0.55))
