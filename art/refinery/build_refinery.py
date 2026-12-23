"""Construit la colonne de fractionnement (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/refinery/build_refinery.py

Repères Blender :
- emprise 3 × 3 m, hauteur ~4,6 m (colonne de distillation élancée) ;
- 1 entrée solide (+Y) à z = 0,6, pas de sortie solide ;
- 1 entrée fluide (+X) et 1 sortie fluide (-X) à z = 0,7 ;
- modules sur le plateau avant plat à z = 1,12 en (±0,7 ; -0,75) ;
- voyant d'état à (+1,0 ; +0,45 ; 1,45).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_chase,
    anim_pulse,
    anim_smoke,
    anim_spin,
    box,
    control_panel,
    cylinder,
    empty,
    fan_unit,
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
COL_Y = 0.45

start("COLONNE DE FRACTIONNEMENT | jeu")
P = palette()
root = empty("Colonne_fractionnement", (0, 0, 0), size=1.5)

# Socle, corps brique et plateau avant dégagé pour les modules -----------------------------
plinth("Base", 2.86, 2.86, 0.18, P["graphite"], P["steel"], root)
box("Corps", (2.60, 2.60, 0.82), (0, 0, 0.18 + 0.41), P["brick"], root, bevel=0.05)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.16, 0.16, 0.86), (sx * 1.25, sy * 1.25, 0.60), P["graphite"], root, bevel=0.018)
box("Plateau", (2.48, 2.48, 0.12), (0, 0, DECK_Z - 0.06), P["dark_steel"], root, bevel=0.02)
hazard_strip("Secu_av", 1.8, 0.08, 0.015, (0, -1.16, DECK_Z + 0.008), P["hazard_yellow"], P["graphite"], root, axis="X", stripes=7)

# Ports : 1 entrée solide (+Y), 1 entrée fluide (+X), 1 sortie fluide (-X) -----------------
port_frame("entree", (0, 1.31, 0.6), P["steel"], P["graphite"], root, face="+Y")
fluid_collar("fluide_in", (1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="+X")
fluid_collar("fluide_out", (-1.31, 0.0, 0.70), P["fluid_green"], P["graphite"], root, face="-X")

# Reboulleur horizontal de base (y = +0.45) + colonne élancée montant à z = 4,55 m ---------
box("Base_colonne", (1.76, 1.18, 0.72), (0, COL_Y, DECK_Z + 0.36), P["refinery_ochre"], root, bevel=0.03)
lying_cylinder("Rebouilleur", 0.28, 1.48, (0, COL_Y - 0.25, DECK_Z + 0.55), P["dark_steel"], root, axis="X", segments=18)

# Tour de distillation verticale avec plateaux et passerelles.
cylinder("Tour_corps", 0.46, 2.52, (0, COL_Y, DECK_Z + 1.98), P["tank_white"], root, segments=24, bevel=0.02)
cylinder("Tour_sommet", 0.44, 0.24, (0, COL_Y, 4.46), P["refinery_ochre"], root, segments=22, radius2=0.22, bevel=0.02)
cylinder("Tour_vent", 0.12, 0.14, (0, COL_Y, 4.60), P["dark_steel"], root, segments=14)
# Plateaux de distillation (cerclages + voyants étagés qui montent en chenillard).
stage_leds = []
for k, z in enumerate((2.15, 2.70, 3.25, 3.80)):
    torus(f"Plateau_bague_{k}", 0.49, 0.035, (0, COL_Y, z), P["refinery_ochre"], root, segs=24, ring=8)
    box(f"Passerelle_{k}", (1.16, 0.16, 0.04), (0, COL_Y - 0.48, z), P["dark_steel"], root)
    stage_leds.append(box(f"Niveau_led_{k}", (0.26, 0.05, 0.06), (0, COL_Y - 0.50, z + 0.14), P["glow_amber"], root))

# Condenseur latéral (-X) + ventilateur d'aéroréfrigérant + bouffées de vapeur -------------
pipe_segment("Col_vapeur", (0.0, COL_Y, 4.44), (-0.72, COL_Y, 3.95), 0.06, P["steel"], root)
pipe_segment("Descente_cond", (-0.72, COL_Y, 3.95), (-0.72, COL_Y, 1.75), 0.06, P["steel"], root)
cylinder("Ballon_reflux", 0.22, 0.72, (-0.72, COL_Y, 2.10), P["dark_steel"], root, segments=16, bevel=0.015)
fan = fan_unit("Ventilo_cond", (0.64, COL_Y, DECK_Z + 0.76), 0.24, P["steel"], P["graphite"], root, axis="Z", blades=4)

# Vapeur légère en tête de colonne.
steam_root = empty("Vapeur_sommet", (0, COL_Y, 4.65), root, size=0.2)
puffs = [sphere(f"Vapeur_{k}", 0.18, (0, 0, 0), P["steam"], steam_root, subdivisions=2) for k in range(3)]

# Raccords fluides et pupitre --------------------------------------------------------------
pipe_segment("Tuyau_in", (1.25, 0.0, 0.70), (0.65, COL_Y, 1.50), 0.05, P["fluid_green"], root)
pipe_segment("Tuyau_out", (-0.72, COL_Y, 1.75), (-1.25, 0.0, 0.70), 0.05, P["fluid_green"], root)
box("Support_voyant", (0.24, 0.30, 0.26), (1.00, 0.45, DECK_Z + 0.13), P["dark_steel"], root, bevel=0.015)
light_pedestal("Voyant_socle", (1.00, 0.45, DECK_Z + 0.26), P["steel"], root, radius=0.13, height=0.05)
led = control_panel("Pupitre", (-0.86, -1.31, 0.64), P["graphite"], P["dark_glass"], P["glow_amber"], root, face="-Y", scale=0.88)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([fan, *stage_leds, *puffs, led], off=[*stage_leds, *puffs, led])


def working(o):
    if o is fan:
        anim_spin(anim, o, axis=2, turns=4, direction=1)
    elif o in stage_leds:
        anim_chase(anim, o, stage_leds.index(o), len(stage_leds))
    elif o in puffs:
        anim_smoke(anim, o, puffs.index(o), len(puffs), rise=1.1, drift_x=0.22, drift_y=0.08)
    else:
        anim_pulse(anim, o, amp=0.10, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("refinery", os.path.join(HERE, "refinery.blend"), anim, camera=(-7.6, -9.0, 6.4), target=(0, 0, 2.2))
