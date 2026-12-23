"""Construit la presse hydraulique (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/press/build_press.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,2 m ;
- 2 entrées (+Y) en x = ±0,6 à z = 0,6 ; 1 sortie (-Y) à z = 0,6 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    LOOP,
    Animation,
    anim_pulse,
    anim_stroke,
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
    torus,
    vent_grille,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
FRAME_Y = 0.45

start("PRESSE | jeu")
P = palette()
root = empty("Presse", (0, 0, 0), size=1.5)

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

# Bâti en H de la presse hydraulique (y = +0.45) -------------------------------------------
# Enclume massive au centre.
box("Enclume", (1.10, 0.86, 0.24), (0, FRAME_Y, DECK_Z + 0.12), P["graphite"], root, bevel=0.02)
box("Matrice_basse", (0.76, 0.62, 0.10), (0, FRAME_Y, DECK_Z + 0.29), P["steel"], root, bevel=0.012)

for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    x = side * 0.78
    box(f"Montant_{tag}", (0.28, 0.86, 1.36), (x, FRAME_Y, DECK_Z + 0.68), P["press_blue"], root, bevel=0.025)
    box(f"Glissiere_{tag}", (0.06, 0.24, 1.10), (side * 0.62, FRAME_Y, DECK_Z + 0.68), P["chrome"], root)
box("Sommet_bati", (1.92, 0.94, 0.34), (0, FRAME_Y, DECK_Z + 1.38), P["press_blue"], root, bevel=0.03)
box("Sommet_plaque", (1.98, 1.00, 0.08), (0, FRAME_Y, DECK_Z + 1.56), P["dark_steel"], root, bevel=0.015)

# Vérin hydraulique principal au sommet (monte jusqu'à z = 3,18) ---------------------------
cylinder("Verin_corps", 0.28, 0.62, (0, FRAME_Y, 2.90), P["dark_steel"], root, segments=22, bevel=0.02)
torus("Verin_bride", 0.31, 0.035, (0, FRAME_Y, 2.66), P["steel"], root, segs=22, ring=8)
cylinder("Verin_chapeau", 0.32, 0.08, (0, FRAME_Y, 3.20), P["press_blue"], root, segments=22, bevel=0.012)

# Accumulateur hydraulique et durites sur le flanc -X --------------------------------------
cylinder("Accu_hyd", 0.17, 0.90, (-1.04, FRAME_Y + 0.20, DECK_Z + 0.50), P["steel"], root, segments=18, bevel=0.02)
pipe_segment("Durite_1", (-1.04, FRAME_Y + 0.20, DECK_Z + 0.95), (-0.28, FRAME_Y, 2.95), 0.038, P["copper"], root)
pipe_segment("Durite_2", (-1.04, FRAME_Y + 0.20, DECK_Z + 0.18), (-0.90, FRAME_Y, DECK_Z + 0.18), 0.038, P["graphite"], root)

# Voyant d'état à (+1.0 ; +0.45 ; 1.45) sur petit support latéral --------------------------
box("Support_voyant", (0.24, 0.34, 0.26), (1.00, FRAME_Y, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, FRAME_Y, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)

# Coulisseau mobile (piston + porte-matrice + lueur de compression) ------------------------
ram = empty("Coulisseau", (0, FRAME_Y, DECK_Z + 0.92), root, size=0.3)
cylinder("Tige_piston", 0.15, 0.72, (0, 0, 0.42), P["chrome"], ram, segments=20)
box("Tete_presse", (1.16, 0.74, 0.24), (0, 0, 0.0), P["dark_steel"], ram, bevel=0.02)
hazard_strip("Secu_presse", 1.12, 0.03, 0.09, (0, -0.375, 0.0), P["hazard_yellow"], P["graphite"], ram, axis="X", stripes=7)
box("Matrice_haute", (0.72, 0.58, 0.12), (0, 0, -0.18), P["titanium"], ram, bevel=0.012)

press_glow = box("Lueur_compression", (0.78, 0.64, 0.03), (0, FRAME_Y, DECK_Z + 0.36), P["glow_amber"], root)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.05, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (0.86, -1.31, 0.62), P["graphite"], P["dark_glass"], P["glow_cyan"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([ram, press_glow, led], off=[press_glow, led])


def working(o):
    if o is ram:
        # Descente franche, maintien en compression, remontée fluide.
        anim_stroke(anim, o, axis=2, travel=-0.42, t_start=6, t_hit=18, t_hold=28, t_back=42)
    elif o is press_glow:
        for f in range(0, LOOP + 1, 2):
            on = 17 <= f <= 29
            s = (1.05, 1.05, 1.05) if on else (kit.OFF, kit.OFF, kit.OFF)
            anim.key(o, "scale", f, s, linear=True)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("press", os.path.join(HERE, "press.blend"), anim, camera=(-6.6, -7.6, 5.2), target=(0, 0, 1.5))
