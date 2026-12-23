"""Construit le poteau électrique (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/pole/build_pole.py

Repères Blender :
- emprise 0,6 × 0,6 m, hauteur ~4,2 m, accroche câble à z = 4,0 ;
- laisse l'espace libre en (0 ; 0 ; 3,65) pour le globe `PoleLamp` dessiné par le jeu ;
- isolateur violet en tête (famille énergie).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    box,
    cylinder,
    empty,
    palette,
    pipe_segment,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("POTEAU ELECTRIQUE | jeu")
P = palette()
root = empty("Poteau", (0, 0, 0), size=1.0)

# Embase béton + sabot acier boulonné ------------------------------------------------------
cylinder("Embase_beton", 0.28, 0.24, (0, 0, 0.12), P["concrete"], root, segments=12, bevel=0.02, radius2=0.22)
cylinder("Sabot_acier", 0.18, 0.34, (0, 0, 0.38), P["dark_steel"], root, segments=14, bevel=0.015)

# Mât principal fuselé (bois traité + bagues d'acier) --------------------------------------
cylinder("Mat_bois", 0.13, 3.60, (0, 0, 2.16), P["wood"], root, segments=14, radius2=0.095)
for z in (1.10, 2.20, 3.25):
    torus(f"Bague_{z:.2f}", 0.125 - 0.008 * z, 0.016, (0, 0, z), P["dark_steel"], root, segs=16, ring=8)
# Boîtier de dérivation à hauteur d'homme.
box("Boitier_jonction", (0.16, 0.14, 0.28), (0, -0.14, 1.45), P["graphite"], root, bevel=0.012)

# Traverse haute (z = 3,86) + contrefiches + 3 isolateurs violets --------------------------
box("Traverse", (1.02, 0.11, 0.11), (0, 0, 3.86), P["wood"], root, bevel=0.012)
for sx in (-1, 1):
    pipe_segment(f"Contrefiche_{sx:+d}", (0, 0, 3.38), (sx * 0.38, 0, 3.84), 0.022, P["steel"], root)
    # Isolateurs latéraux en céramique violette.
    cylinder(f"Isol_lat_{sx:+d}", 0.055, 0.18, (sx * 0.42, 0, 3.98), P["energy"], root, segments=12)
    torus(f"Isol_lat_bague_{sx:+d}", 0.068, 0.016, (sx * 0.42, 0, 4.02), P["energy_light"], root, segs=14, ring=8)

# Isolateur central de tête (z = 4,08, accroche câble à z = 4,0).
cylinder("Isol_tete", 0.08, 0.24, (0, 0, 4.06), P["energy"], root, segments=14)
for z in (4.00, 4.10):
    torus(f"Isol_tete_bague_{z:.2f}", 0.10, 0.02, (0, 0, z), P["energy_light"], root, segs=16, ring=8)

# Abat-jour métallique au-dessus du globe `PoleLamp` (z = 3,65 laissé libre par le jeu) ----
cylinder("Abat_jour", 0.24, 0.07, (0, 0, 3.78), P["dark_steel"], root, segments=18, radius2=0.11, bevel=0.01)
status_ring = torus("Bague_tension", 0.105, 0.016, (0, 0, 3.96), P["glow_violet"], root, segs=16, ring=8)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([status_ring], off=[status_ring])


def working(o):
    anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("pole", os.path.join(HERE, "pole.blend"), anim, camera=(-5.0, -5.8, 4.2), target=(0, 0, 2.2))
