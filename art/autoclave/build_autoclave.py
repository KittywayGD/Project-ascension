"""Construit l'autoclave haute pression (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/autoclave/build_autoclave.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~3,0 m ;
- 3 entrées solides (+Y), 1 sortie solide (-Y) à z = 0,6 ; 1 entrée fluide (+X) à z = 0,7 ;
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
    anim_pulse,
    anim_smoke,
    anim_sway,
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
    sphere,
    start,
    torus,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DECK_Z = 1.12
VESSEL_Y = 0.45
VESSEL_Z = 2.18

start("AUTOCLAVE | jeu")
P = palette()
root = empty("Autoclave", (0, 0, 0), size=1.5)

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

# Berceaux support et cuve horizontale sous pression (axe X, z = 2,18, rayon 0,66) ---------
for sx in (-0.56, 0.56):
    box(f"Berceau_{sx:+.2f}", (0.28, 1.18, 0.58), (sx, VESSEL_Y, DECK_Z + 0.29), P["autoclave_red"], root, bevel=0.02)
lying_cylinder("Cuve_corps", 0.66, 1.72, (0, VESSEL_Y, VESSEL_Z), P["tank_white"], root, axis="X", segments=28, bevel=0.04)
for sx in (-0.56, 0.0, 0.56):
    r = torus(f"Cuve_cerclage_{sx:+.2f}", 0.675, 0.038, (sx, VESSEL_Y, VESSEL_Z), P["autoclave_red"], root, segs=26, ring=8)
    r.rotation_euler = (0, math.pi / 2, 0)
# Fond bombé (+X) et porte autoclave verrouillée (-X).
lying_cylinder("Cuve_fond", 0.62, 0.20, (0.90, VESSEL_Y, VESSEL_Z), P["dark_steel"], root, axis="X", segments=24, radius2=0.46)
lying_cylinder("Porte_bague", 0.68, 0.14, (-0.88, VESSEL_Y, VESSEL_Z), P["dark_steel"], root, axis="X", segments=24, bevel=0.015)
lying_cylinder("Porte_dome", 0.58, 0.14, (-0.98, VESSEL_Y, VESSEL_Z), P["autoclave_red"], root, axis="X", segments=24, radius2=0.44)

# Volant central de verrouillage de la porte autoclave (oscille sous la pression) ----------
lock_wheel = empty("Volant_porte", (-1.10, VESSEL_Y, VESSEL_Z), root, size=0.25)
lw_rim = torus("Volant_jante", 0.28, 0.032, (0, 0, 0), P["chrome"], lock_wheel, segs=22, ring=8)
lw_rim.rotation_euler = (0, math.pi / 2, 0)
for k in range(3):
    sp = box(f"Volant_br_{k}", (0.04, 0.54, 0.04), (0, 0, 0), P["steel"], lock_wheel)
    sp.rotation_euler = (k * math.pi / 3, 0, 0)

# Bandeau de pression thermique en façade avant de la cuve ---------------------------------
box("Jauge_cadre", (0.72, 0.08, 0.18), (0, VESSEL_Y - 0.65, VESSEL_Z), P["graphite"], root, bevel=0.012)
pressure_glow = box("Jauge_lueur", (0.62, 0.04, 0.10), (0, VESSEL_Y - 0.68, VESSEL_Z), P["glow_amber"], root)

# Soupape de décharge vapeur au sommet (z = 2,96) + bouffées de vapeur blanche -------------
cylinder("Soupape_base", 0.14, 0.22, (0.28, VESSEL_Y, 2.88), P["dark_steel"], root, segments=14)
cylinder("Soupape_buse", 0.08, 0.12, (0.28, VESSEL_Y, 3.00), P["brass"], root, segments=12)
steam_root = empty("Vapeur_autoclave", (0.28, VESSEL_Y, 3.06), root, size=0.2)
puffs = [sphere(f"Vapeur_{k}", 0.19, (0, 0, 0), P["steam"], steam_root, subdivisions=2) for k in range(3)]

# Raccord fluide (+X), support voyant et pupitre -------------------------------------------
pipe_segment("Tuyau_vapeur", (1.25, 0.0, 0.70), (0.90, VESSEL_Y, 1.72), 0.05, P["fluid_green"], root)
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([lock_wheel, pressure_glow, *puffs, led], off=[pressure_glow, *puffs, led])


def working(o):
    if o is lock_wheel:
        anim_sway(anim, o, axis=0, amp=0.55, cycles=2)
    elif o in puffs:
        anim_smoke(anim, o, puffs.index(o), len(puffs), rise=1.05, drift_x=0.20, drift_y=0.08)
    else:
        anim_pulse(anim, o, amp=0.14, beats=3)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("autoclave", os.path.join(HERE, "autoclave.blend"), anim, camera=(-6.6, -7.6, 5.2), target=(0, 0, 1.5))
