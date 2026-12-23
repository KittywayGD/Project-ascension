"""Construit le réservoir tampon de fluides (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/fluid_reservoir/build_fluid_reservoir.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,2 m ;
- 2 prises fluides latérales (-X et +X) à z = 0,60 ;
- grande cuve cylindrique blanche cerclée d'acier, échelle et colonne de niveau vitrée.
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
    fluid_collar,
    palette,
    pipe_segment,
    plinth,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("RESERVOIR TAMPON | jeu")
P = palette()
root = empty("Reservoir_fluide", (0, 0, 0), size=1.5)

# Dalle béton de fondation (3 × 3 m) -------------------------------------------------------
plinth("Base", 2.74, 2.74, 0.28, P["concrete"], P["dark_steel"], root, feet=False)

# Grande cuve cylindrique pressurisée (rayon 1,22 m, z = 0,28 .. 2,98) ---------------------
cylinder("Cuve_socle", 1.26, 0.16, (0, 0, 0.36), P["dark_steel"], root, segments=32, bevel=0.02)
cylinder("Cuve_corps", 1.22, 2.54, (0, 0, 1.71), P["tank_white"], root, segments=32, bevel=0.03)
for z in (0.95, 1.70, 2.45):
    torus(f"Cuve_cerclage_{z:.2f}", 1.24, 0.038, (0, 0, z), P["dark_steel"], root, segs=32, ring=8)
# Dôme supérieur, trappe de visite et garde-corps.
cylinder("Cuve_dome", 1.16, 0.18, (0, 0, 3.04), P["steel"], root, segments=28, radius2=0.88, bevel=0.02)
cylinder("Trappe_haut", 0.34, 0.12, (0, 0, 3.16), P["dark_steel"], root, segments=18, bevel=0.015)
torus("Garde_corps", 0.94, 0.025, (0, 0, 3.24), P["hazard_yellow"], root, segs=24, ring=8)

# Colonne de niveau vitrée en façade (-Y) avec jauge lumineuse verte -----------------------
box("Jauge_cadre", (0.34, 0.14, 1.96), (0, -1.22, 1.70), P["dark_steel"], root, bevel=0.018)
box("Jauge_vitre", (0.20, 0.06, 1.78), (0, -1.27, 1.70), P["glass"], root)
level_glow = box("Jauge_fluide", (0.16, 0.06, 1.54), (0, -1.25, 1.62), P["glow_green"], root)

# Échelle d'inspection latérale (côté arrière-droit) ---------------------------------------
for sx in (-0.18, 0.18):
    pipe_segment(f"Echelle_montant_{sx:+.2f}", (sx, 1.28, 0.30), (sx, 1.28, 3.18), 0.022, P["steel"], root)
for k in range(8):
    z = 0.56 + k * 0.34
    box(f"Echelon_{k}", (0.36, 0.03, 0.03), (0, 1.28, z), P["steel"], root)

# 2 brides fluides opposées (-X et +X) à z = 0,60 -----------------------------------------
fluid_collar("fluide_G", (-1.36, 0.0, 0.60), P["fluid_green"], P["graphite"], root, face="-X")
fluid_collar("fluide_D", (1.36, 0.0, 0.60), P["fluid_green"], P["graphite"], root, face="+X")
pipe_segment("Manchon_G", (-1.18, 0, 0.60), (-1.34, 0, 0.60), 0.16, P["steel"], root)
pipe_segment("Manchon_D", (1.18, 0, 0.60), (1.34, 0, 0.60), 0.16, P["steel"], root)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([level_glow], off=[])


def working(o):
    anim_pulse(anim, o, amp=0.08, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("fluid_reservoir", os.path.join(HERE, "fluid_reservoir.blend"), anim, camera=(-6.6, -7.8, 5.4), target=(0, 0, 1.6))
