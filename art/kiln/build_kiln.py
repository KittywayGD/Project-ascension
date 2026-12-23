"""Construit le four de verrerie (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/kiln/build_kiln.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,8 m ;
- 2 entrées (+Y) en x = ±0,6, 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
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
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
    hazard_strip,
    light_pedestal,
    palette,
    plinth,
    port_frame,
    start,
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
KILN_Y = 0.48

start("FOUR DE VERRERIE | jeu")
P = palette()
root = empty("Four_verrerie", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports : 2 entrées (+Y), 1 sortie (-Y) ----------------------------------------------------
for x in (-0.6, 0.6):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.84, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")

# Chambre chaude réfractaire (sable clair) + dôme + cerclages d'acier ----------------------
box("Chambre_base", (1.76, 1.28, 1.06), (0, KILN_Y, DECK_Z + 0.53), P["kiln_sand"], root, bevel=0.06)
for z in (1.36, 1.72, 2.04):
    box(f"Bandeau_{z:.2f}", (1.82, 1.34, 0.06), (0, KILN_Y, z), P["dark_steel"], root, bevel=0.01)
# Coupole / dôme thermique au sommet (z = 2,18 .. 2,75).
cylinder("Dome_col", 0.70, 0.34, (0, KILN_Y, DECK_Z + 1.22), P["kiln_sand"], root, segments=22, radius2=0.52, bevel=0.02)
torus("Dome_bague", 0.70, 0.035, (0, KILN_Y, DECK_Z + 1.08), P["steel"], root, segs=22, ring=8)
cylinder("Dome_hotte", 0.50, 0.20, (0, KILN_Y, DECK_Z + 1.48), P["dark_steel"], root, segments=20, radius2=0.38, bevel=0.015)
fan = fan_unit("Extracteur_chaleur", (0, KILN_Y, DECK_Z + 1.62), 0.32, P["steel"], P["graphite"], root, axis="Z", blades=5)

# Bouche avant de la chambre chaude (vue sur le foyer et plaque de verre sortante) ---------
FRONT_Y = KILN_Y - 0.64
box("Bouche_cadre", (0.96, 0.10, 0.62), (0, FRONT_Y, DECK_Z + 0.44), P["graphite"], root, bevel=0.02)
box("Bouche_fond", (0.76, 0.04, 0.44), (0, FRONT_Y + 0.01, DECK_Z + 0.44), P["soot"], root)
hearth_glow = box("Foyer_verre", (0.72, 0.04, 0.40), (0, FRONT_Y - 0.015, DECK_Z + 0.44), P["glow_fire"], root)
# Hublots latéraux incandescents.
side_glows = []
for side in (-1, 1):
    box(f"Hublot_cadre_{side:+d}", (0.06, 0.56, 0.24), (side * 0.89, KILN_Y, DECK_Z + 0.68), P["graphite"], root, bevel=0.01)
    side_glows.append(box(f"Hublot_lueur_{side:+d}", (0.03, 0.48, 0.16), (side * 0.91, KILN_Y, DECK_Z + 0.68), P["glow_amber"], root))

# Pièce de verre chaude qui avance vers la table de refroidissement (avant) ----------------
glass_tray = empty("Piece_verre", (0, FRONT_Y - 0.14, DECK_Z + 0.22), root, size=0.2)
box("Plaque_verre", (0.52, 0.36, 0.04), (0, 0, 0), P["glass"], glass_tray)
box("Plaque_lueur", (0.46, 0.30, 0.02), (0, 0, 0.015), P["glow_amber"], glass_tray)

# Support voyant (+1.0, +0.45, 1.45), grille et pupitre ------------------------------------
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([fan, hearth_glow, *side_glows, glass_tray, led], off=[hearth_glow, *side_glows, glass_tray, led])


def working(o):
    if o is fan:
        anim_spin(anim, o, axis=2, turns=3, direction=1)
    elif o is glass_tray:
        anim_oscillate(anim, o, axis=1, amp=-0.16, cycles=1)
    else:
        anim_pulse(anim, o, amp=0.08, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("kiln", os.path.join(HERE, "kiln.blend"), anim, camera=(-6.4, -7.4, 5.0), target=(0, 0, 1.4))
