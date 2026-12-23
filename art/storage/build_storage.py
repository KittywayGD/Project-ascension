"""Construit le coffre de stockage (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/storage/build_storage.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,4 m ;
- famille logistique : bois de caisse et châssis acier sombre ;
- 1 entrée (+Y) et 1 sortie (-Y) à z = 0,50.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    box,
    empty,
    palette,
    port_frame,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("COFFRE DE STOCKAGE | jeu")
P = palette()
root = empty("Coffre", (0, 0, 0), size=1.2)

# Patins de palette et base acier sombre ---------------------------------------------------
for sx in (-0.68, 0.0, 0.68):
    box(f"Patin_{sx:+.2f}", (0.20, 1.82, 0.12), (sx, 0, 0.06), P["dark_steel"], root, bevel=0.015)
box("Socle", (1.84, 1.84, 0.08), (0, 0, 0.16), P["graphite"], root, bevel=0.012)

# Caisson principal en bois renforcé par cornières d'acier ---------------------------------
box("Caisson_bois", (1.72, 1.72, 0.96), (0, 0, 0.20 + 0.48), P["crate_wood"], root, bevel=0.03)
# Planches en relief sur les 4 faces.
for z in (0.42, 0.68, 0.94):
    box(f"Planche_x_{z:.2f}", (1.76, 1.54, 0.04), (0, 0, z), P["wood"], root)
    box(f"Planche_y_{z:.2f}", (1.54, 1.76, 0.04), (0, 0, z), P["wood"], root)
# Cornières d'angle en acier sombre.
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 1.02), (sx * 0.82, sy * 0.82, 0.68), P["dark_steel"], root, bevel=0.015)

# Couvercle renforcé (z = 1,16 .. 1,36) avec fermoirs et poignées --------------------------
box("Couvercle_bois", (1.84, 1.84, 0.14), (0, 0, 1.23), P["wood"], root, bevel=0.025)
box("Couvercle_cadre", (1.90, 1.90, 0.07), (0, 0, 1.20), P["dark_steel"], root, bevel=0.012)
for sx in (-0.52, 0.52):
    box(f"Bande_couvercle_{sx:+.2f}", (0.12, 1.86, 0.16), (sx, 0, 1.24), P["steel"], root, bevel=0.01)
    box(f"Fermoir_{sx:+.2f}", (0.12, 0.08, 0.20), (sx, -0.90, 1.10), P["brass"], root, bevel=0.008)

# Jauge de niveau latérale (lisible de l'extérieur) ----------------------------------------
for side in (-1, 1):
    box(f"Jauge_cadre_{side:+d}", (0.06, 0.22, 0.68), (side * 0.88, 0.0, 0.68), P["graphite"], root, bevel=0.01)
    box(f"Jauge_verre_{side:+d}", (0.04, 0.12, 0.56), (side * 0.90, 0.0, 0.68), P["dark_glass"], root)
level_glow = box("Jauge_lueur", (1.82, 0.10, 0.44), (0, 0, 0.64), P["glow_amber"], root)

# Ports entrée (+Y) et sortie (-Y) à z = 0,50 ----------------------------------------------
port_frame("entree", (0, 0.87, 0.50), P["steel"], P["graphite"], root, face="+Y", w=0.84, h=0.80)
port_frame("sortie", (0, -0.87, 0.50), P["steel"], P["graphite"], root, face="-Y", w=0.84, h=0.80)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([level_glow], off=[level_glow])


def working(o):
    anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("storage", os.path.join(HERE, "storage.blend"), anim, camera=(-4.8, -5.6, 3.6), target=(0, 0, 0.75))
