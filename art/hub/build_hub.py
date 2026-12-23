"""Construit le Hub de livraison (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/hub/build_hub.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,4 m, accroche câble à z = 2,0 ;
- famille livraison : blanc et or ;
- 1 entrée convoyeur (+Y) à z = 0,60 ;
- voyant/balise du jeu au sommet en (0 ; 0 ; 3,15) — laisser cet emplacement libre.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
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

start("HUB DE LIVRAISON | jeu")
P = palette()
root = empty("Hub", (0, 0, 0), size=1.5)

# Plateforme octogonale / carrée blanche et or ---------------------------------------------
plinth("Base", 2.90, 2.90, 0.18, P["graphite"], P["hub_gold"], root)
box("Socle_blanc", (2.74, 2.74, 0.44), (0, 0, 0.18 + 0.22), P["hub_white"], root, bevel=0.06)
box("Plateau_or", (2.48, 2.48, 0.08), (0, 0, 0.64), P["hub_gold"], root, bevel=0.02)

# Port d'entrée arrière (+Y) pour les livraisons de recherche ------------------------------
port_frame("entree", (0, 1.38, 0.60), P["hub_gold"], P["graphite"], root, face="+Y")
# Couloir vitré d'acheminement vers la colonne centrale.
box("Sas_livraison", (0.94, 0.65, 0.66), (0, 1.02, 0.96), P["hub_white"], root, bevel=0.02)
box("Sas_vitre", (0.72, 0.48, 0.28), (0, 1.02, 1.02), P["glass"], root)

# Colonne centrale élancée (z = 0,68 .. 2,96, laisse z = 3,15 libre pour la balise) --------
cylinder("Colonne_base", 0.68, 0.34, (0, 0, 0.85), P["hub_white"], root, segments=24, radius2=0.52, bevel=0.02)
cylinder("Colonne_fut", 0.46, 1.94, (0, 0, 1.96), P["hub_white"], root, segments=24, radius2=0.36)
for z in (1.28, 1.88, 2.52):
    torus(f"Colonne_bague_{z:.2f}", 0.48 - 0.03 * (z - 1.0), 0.03, (0, 0, z), P["hub_gold"], root, segs=24, ring=8)
cylinder("Colonne_couronne", 0.42, 0.14, (0, 0, 2.92), P["hub_gold"], root, segments=24, radius2=0.30, bevel=0.015)

# 4 ailettes architecturales blanches et or autour de la colonne ---------------------------
chevron_glows = []
for k in range(4):
    a = math.pi / 4 + k * math.pi / 2
    cx, cy = 0.72 * math.cos(a), 0.72 * math.sin(a)
    fin = box(f"Ailette_{k}", (0.16, 0.54, 1.56), (cx, cy, 1.46), P["hub_white"], root, bevel=0.02)
    fin.rotation_euler = (0, 0, a + math.pi / 2)
    trim = box(f"Ailette_or_{k}", (0.18, 0.08, 1.44), (0.98 * math.cos(a), 0.98 * math.sin(a), 1.46), P["hub_gold"], root)
    trim.rotation_euler = (0, 0, a + math.pi / 2)
    gl = box(f"Ailette_lueur_{k}", (0.06, 0.10, 1.10), (0.50 * math.cos(a), 0.50 * math.sin(a), 1.62), P["glow_gold"], root)
    gl.rotation_euler = (0, 0, a + math.pi / 2)
    chevron_glows.append(gl)

# Grand anneau orbital doré rotatif (z = 2,52) avec 4 ergots lumineux ----------------------
ring = empty("Anneau_orbital", (0, 0, 2.52), root, size=0.5)
torus("Anneau_or", 0.78, 0.085, (0, 0, 0), P["hub_gold"], ring, segs=36, ring=12)
torus("Anneau_int", 0.66, 0.035, (0, 0, 0), P["hub_white"], ring, segs=32, ring=8)
ring_glow = torus("Anneau_lueur", 0.78, 0.028, (0, 0, 0.075), P["glow_gold"], ring, segs=32, ring=8)
for k in range(4):
    a = k * math.pi / 2
    lug = box(f"Anneau_ergot_{k}", (0.14, 0.18, 0.18), (0.80 * math.cos(a), 0.80 * math.sin(a), 0), P["hub_white"], ring, bevel=0.015)
    lug.rotation_euler = (0, 0, a)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([ring, ring_glow, *chevron_glows], off=[ring_glow, *chevron_glows])


def working(o):
    if o is ring:
        anim_spin(anim, o, axis=2, turns=1, direction=1)
    else:
        anim_pulse(anim, o, amp=0.14, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("hub", os.path.join(HERE, "hub.blend"), anim, camera=(-6.6, -7.8, 5.4), target=(0, 0, 1.7))
