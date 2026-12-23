"""Construit le puits de gaz hélié (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/helium_well/build_helium_well.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,2 m, accroche câble à z = 1,8 ;
- 1 sortie fluide à l'avant (-Y) à z = 0,70 ;
- chevalet de captage, bague turquoise hélium et piston cryogénique ;
- voyant d'état à (+0,95 ; -0,95 ; 0,75).
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_oscillate,
    anim_pulse,
    box,
    cylinder,
    empty,
    fluid_collar,
    light_pedestal,
    palette,
    pipe_segment,
    plinth,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("PUITS DE GAZ HELIE | jeu")
P = palette()
root = empty("Puits_helium", (0, 0, 0), size=1.5)

# Dalle béton de tête de puits (3 × 3 m) ---------------------------------------------------
plinth("Base", 2.74, 2.74, 0.36, P["concrete"], P["dark_steel"], root, feet=False)

# Tête de puits blindée + bague turquoise signature hélium ---------------------------------
cylinder("Tete_puits", 0.90, 0.96, (0, 0, 0.36 + 0.48), P["dark_steel"], root, segments=26, bevel=0.03)
cylinder("Bague_helium", 0.96, 0.24, (0, 0, 1.44), P["helium_teal"], root, segments=26, bevel=0.02)
helium_glow = torus("Helium_lueur", 0.97, 0.028, (0, 0, 1.44), P["glow_cyan"], root, segs=26, ring=8)

# Colonne de captage cryogénique centrale (z = 1,56 .. 3,18) -------------------------------
cylinder("Colonne_captage", 0.40, 1.56, (0, 0, 2.34), P["tank_white"], root, segments=24, bevel=0.02)
box("Chapiteau", (1.24, 1.24, 0.14), (0, 0, 3.12), P["titanium"], root, bevel=0.02)
cylinder("Cloche_sommet", 0.32, 0.14, (0, 0, 3.24), P["helium_teal"], root, segments=20, radius2=0.18)

# Chevalet à 4 montants obliques autour de la colonne --------------------------------------
for k in range(4):
    a = math.pi / 4 + k * math.pi / 2
    pipe_segment(
        f"Montant_{k}",
        (1.06 * math.cos(a), 1.06 * math.sin(a), 0.36),
        (0.56 * math.cos(a), 0.56 * math.sin(a), 3.06),
        0.055,
        P["steel"],
        root,
    )

# Anneau compresseur cryogénique qui coulisse le long de la colonne en marche --------------
compressor = empty("Compresseur_anneau", (0, 0, 2.28), root, size=0.4)
torus("Comp_bague", 0.50, 0.07, (0, 0, 0), P["helium_teal"], compressor, segs=24, ring=10)
comp_glow = torus("Comp_lueur", 0.53, 0.024, (0, 0, 0), P["glow_cyan"], compressor, segs=24, ring=8)

# Conduite de sortie vers la bride fluide avant (-Y, z = 0,70) -----------------------------
fluid_collar("sortie_helium", (0, -1.36, 0.70), P["fluid_green"], P["graphite"], root, face="-Y")
pipe_segment("Tuyau_gaz_1", (0, -0.40, 2.15), (0, -1.06, 1.15), 0.08, P["helium_teal"], root)
pipe_segment("Tuyau_gaz_2", (0, -1.06, 1.15), (0, -1.32, 0.70), 0.09, P["steel"], root)

# Support voyant (+0,95 ; -0,95 ; 0,75) ---------------------------------------------------
box("Voyant_pied", (0.28, 0.28, 0.34), (0.95, -0.95, 0.53), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (0.95, -0.95, 0.70), P["steel"], root, radius=0.14, height=0.04)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([compressor, comp_glow, helium_glow], off=[comp_glow, helium_glow])


def working(o):
    if o is compressor:
        anim_oscillate(anim, o, axis=2, amp=0.42, cycles=2)
    else:
        anim_pulse(anim, o, amp=0.12, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("helium_well", os.path.join(HERE, "helium_well.blend"), anim, camera=(-6.6, -7.8, 5.4), target=(0, 0, 1.6))
