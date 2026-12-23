"""Construit le brûleur à biomasse (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/biomass_burner/build_biomass_burner.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~2,7 m ;
- 1 entrée biomasse (+Y) à z = 0,5 ;
- famille énergie : violet + foyer en façade (-Y) + cheminée (-0,45 ; +0,40) ;
- voyant d'état à (+0,50 ; -0,50 ; 1,50).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    LOOP,
    Animation,
    anim_pulse,
    anim_smoke,
    anim_spin,
    box,
    chimney_stack,
    cylinder,
    empty,
    flywheel,
    light_pedestal,
    palette,
    plinth,
    port_frame,
    shift_origin,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("BRULEUR BIOMASSE | jeu")
P = palette()
root = empty("Bruleur_biomasse", (0, 0, 0), size=1.2)

# Socle et caisson compact violet (2 × 2 m) ------------------------------------------------
plinth("Base", 1.88, 1.88, 0.14, P["graphite"], P["steel"], root)
box("Corps", (1.68, 1.68, 1.06), (0, 0, 0.14 + 0.53), P["energy"], root, bevel=0.05)
box("Couronne", (1.78, 1.78, 0.10), (0, 0, 1.25), P["energy_dark"], root, bevel=0.02)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Corniere_{sx:+d}{sy:+d}", (0.12, 0.12, 1.12), (sx * 0.80, sy * 0.80, 0.70), P["graphite"], root, bevel=0.012)

# Port d'entrée biomasse à l'arrière (+Y) --------------------------------------------------
port_frame("entree", (0, 0.85, 0.50), P["steel"], P["graphite"], root, face="+Y", w=0.72, h=0.72)

# Gueule de foyer à grille sur la face avant (-Y) ------------------------------------------
box("Foyer_cadre", (0.86, 0.08, 0.64), (0, -0.86, 0.56), P["energy_dark"], root, bevel=0.02)
box("Foyer_fond", (0.68, 0.03, 0.48), (0, -0.89, 0.56), P["soot"], root)
fire = box("Foyer_braise", (0.64, 0.03, 0.44), (0, -0.905, 0.56), P["glow_fire"], root)
flames = []
for k, fx in enumerate((-0.18, 0.0, 0.18)):
    fl = cylinder(f"Flamme_{k}", 0.08, 0.28, (fx, -0.89, 0.36), P["glow_flame"], root, segments=8, radius2=0.0)
    shift_origin(fl, 0.14)
    flames.append(fl)
for k, fx in enumerate((-0.24, -0.08, 0.08, 0.24)):
    box(f"Grille_v_{k}", (0.03, 0.03, 0.50), (fx, -0.93, 0.56), P["graphite"], root)
box("Grille_h", (0.68, 0.03, 0.03), (0, -0.93, 0.50), P["graphite"], root)

# Dynamo latérale (+X) avec petit volant d'inertie -----------------------------------------
box("Dynamo_corps", (0.20, 0.62, 0.46), (-0.90, 0.0, 0.58), P["dark_steel"], root, bevel=0.02)
wheel = flywheel("Volant_dynamo", (-1.04, 0.0, 0.58), 0.28, P["chrome"], P["graphite"], P["energy_dark"], root, axis="X")

# Cheminée (-0,45 ; +0,40) montant jusqu'à z = 2,68 m + bouffées de fumée ------------------
puffs, _ = chimney_stack(
    "Cheminee",
    (-0.45, 0.40),
    1.30,
    1.38,
    0.19,
    0.15,
    P["energy_dark"],
    P["steel"],
    P["graphite"],
    P["soot"],
    P["smoke"],
    root,
    puff_r=0.18,
)

# Socle voyant (+0,50 ; -0,50 ; 1,50) et borne électrique ----------------------------------
box("Voyant_pied", (0.24, 0.24, 0.18), (0.50, -0.50, 1.39), P["energy_dark"], root, bevel=0.012)
light_pedestal("Voyant_socle", (0.50, -0.50, 1.48), P["steel"], root, radius=0.12, height=0.03)
cylinder("Borne_elec", 0.06, 0.28, (0.55, 0.55, 1.44), P["energy_light"], root, segments=12)

# --- Animations ---------------------------------------------------------------------------
anim = Animation([fire, *flames, wheel, *puffs], off=[fire, *flames, *puffs])
FLICKER = (1.0, 0.84, 1.18, 0.92, 1.24, 0.86, 1.10, 0.80, 1.20, 0.94, 1.14, 0.85)


def working(o):
    if o is wheel:
        anim_spin(anim, o, axis=0, turns=3, direction=1)
    elif o is fire:
        anim_pulse(anim, o, amp=0.08, beats=4)
    elif o in flames:
        k = flames.index(o)
        for i, f in enumerate(range(0, LOOP + 1, 4)):
            h = 1.0 if f in (0, LOOP) else FLICKER[(i + 4 * k) % 12]
            w = 1.0 if f in (0, LOOP) else 1.0 - 0.28 * (h - 1.0)
            anim.key(o, "scale", f, (w, w, h))
    elif o in puffs:
        anim_smoke(anim, o, puffs.index(o), len(puffs), rise=1.15, drift_x=0.22, drift_y=0.08)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("biomass_burner", os.path.join(HERE, "biomass_burner.blend"), anim, camera=(-5.2, -6.0, 4.0), target=(0, 0, 1.2))
