"""Construit la bobineuse (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/winder/build_winder.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~2,4 m ;
- 3 entrées (+Y), 1 sortie (-Y) à z = 0,6 ; 1 entrée fluide (+X) à z = 0,7 ;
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
    fluid_collar,
    hazard_strip,
    light_pedestal,
    lying_cylinder,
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
SPOOL_Y = 0.50
SPOOL_Z = 1.76

start("BOBINEUSE | jeu")
P = palette()
root = empty("Bobineuse", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports : 3 entrées (+Y), 1 sortie (-Y), 1 entrée fluide (+X) ------------------------------
for x in (-0.9, 0.0, 0.9):
    port_frame(f"entree_{x:+.1f}", (x, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y", w=0.76, h=0.88)
port_frame("sortie", (0, -1.31, 0.6), P["steel"], P["graphite"], root, face="-Y")
fluid_collar("fluide_in", (1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="+X")

# Deux chevalets porte-bobine (x = ±0,76) + moteur d'entraînement --------------------------
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    x = side * 0.78
    box(f"Chevalet_{tag}", (0.22, 0.74, 0.84), (x, SPOOL_Y, DECK_Z + 0.42), P["dark_steel"], root, bevel=0.02)
    box(f"Chevalet_accent_{tag}", (0.24, 0.44, 0.48), (x, SPOOL_Y, DECK_Z + 0.42), P["copper"], root, bevel=0.015)
    lying_cylinder(f"Palier_{tag}", 0.14, 0.28, (x, SPOOL_Y, SPOOL_Z), P["steel"], root, axis="X", segments=16)

# Moteur à gauche (-X) et socle voyant à droite (+1.0, +0.45, 1.45).
lying_cylinder("Moteur_bobine", 0.20, 0.34, (-1.02, SPOOL_Y, SPOOL_Z), P["graphite"], root, axis="X", segments=16)
box("Support_voyant", (0.22, 0.28, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)

# Grande bobine rotative de fil de cuivre --------------------------------------------------
spool = empty("Bobine", (0, SPOOL_Y, SPOOL_Z), root, size=0.35)
lying_cylinder("Bobine_axe", 0.07, 1.80, (0, 0, 0), P["chrome"], spool, axis="X", segments=14)
for sx in (-0.58, 0.58):
    lying_cylinder(f"Flasque_{sx:+.2f}", 0.44, 0.06, (sx, 0, 0), P["titanium"], spool, axis="X", segments=24, bevel=0.01)
    # Rayons sur les flasques pour rendre la rotation très lisible.
    for k in range(3):
        a = k * math.pi / 3
        bar = box(f"Flasque_barre_{sx:+.1f}_{k}", (0.08, 0.78, 0.05), (sx, 0, 0), P["dark_steel"], spool)
        bar.rotation_euler = (a, 0, 0)
lying_cylinder("Enroulement_cuivre", 0.33, 1.08, (0, 0, 0), P["copper"], spool, axis="X", segments=24)
# Spires de fil en relief.
for ix in (-0.42, -0.28, -0.14, 0.0, 0.14, 0.28, 0.42):
    r = torus(f"Spire_{ix:+.2f}", 0.335, 0.016, (ix, 0, 0), P["brass"], spool, segs=22, ring=8)
    r.rotation_euler = (0, math.pi / 2, 0)

# Vis sans fin et chariot guide-fil mobile latéralement ------------------------------------
GUIDE_Y = SPOOL_Y - 0.52
lying_cylinder("Vis_guide", 0.035, 1.50, (0, GUIDE_Y, DECK_Z + 0.40), P["chrome"], root, axis="X", segments=12)
for sx in (-0.76, 0.76):
    box(f"Support_vis_{sx:+.1f}", (0.08, 0.14, 0.44), (sx, GUIDE_Y, DECK_Z + 0.22), P["graphite"], root)

guide = empty("Guide_fil", (0, GUIDE_Y, DECK_Z + 0.42), root, size=0.18)
box("Guide_chariot", (0.16, 0.16, 0.16), (0, 0, 0), P["steel"], guide, bevel=0.012)
cylinder("Guide_galet", 0.07, 0.05, (0, 0.08, 0.16), P["brass"], guide, segments=14)
wire_glow = box("Guide_lueur", (0.06, 0.22, 0.04), (0, 0.16, 0.20), P["glow_amber"], guide)

# Tendeur arrière + raccord fluide (+X) + pupitre ------------------------------------------
pipe_segment("Tuyau_fluide", (1.25, 0.0, 0.70), (1.10, SPOOL_Y + 0.35, 1.38), 0.035, P["fluid_green"], root)
vent_grille("Grille_G", 0.85, 0.48, 5, (-1.31, -0.10, 0.60), P["dark_steel"], P["graphite"], root, face="-X")
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([spool, guide, wire_glow, led], off=[wire_glow, led])


def working(o):
    if o is spool:
        anim_spin(anim, o, axis=0, turns=4, direction=1)
    elif o is guide:
        anim_oscillate(anim, o, axis=0, amp=0.46, cycles=1)
    else:
        anim_pulse(anim, o, amp=0.12, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("winder", os.path.join(HERE, "winder.blend"), anim, camera=(-6.2, -7.2, 4.6), target=(0, 0, 1.3))
