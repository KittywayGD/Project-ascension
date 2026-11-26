"""Construit le four (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/furnace/build_furnace.py

Produit `art/furnace/furnace.blend` (source à retoucher à la main) et
`assets/models/furnace.glb` (chargé par le jeu). Repart d'une scène vide à chaque fois :
une fois le .blend retouché à la main, ré-exporter depuis Blender plutôt que relancer ce script.

Repères (Blender, Z vers le haut ; le jeu tourne la scène de 180°, donc x_jeu = -x) :
- emprise 3 × 3 m centrée sur l'origine, sol à z = 0 (la fondation est dessinée par le jeu) ;
- sortie (bloc jaune) vers -Y, entrée (bloc bleu) vers +Y, centrées à z = 0,7 ;
- gueule sur le flanc +X (le flanc gauche dans le jeu), volant d'inertie sur le flanc -X ;
- toit plat à z = 2,0 : modules en (0,55 ; 0,55) et (-0,5 ; -0,5), cheminée en (-0,7 ; 0,7),
  voyant d'état du jeu en (0,8 ; -0,8 ; 2,15).

Deux animations (pistes NLA, exportées une par une) :
- `Idle` : four froid, gueule noire, pas de fumée ;
- `Working` : boucle de 2 s, feu et flammes dans la gueule, braises en façade, fumée qui
  monte de la cheminée, volant qui tourne.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

from blender_kit import (  # noqa: E402
    LOOP,
    OFF,
    Animation,
    box,
    cylinder,
    empty,
    material,
    shift_origin,
    sphere,
    start,
    torus,
)
import blender_kit as kit  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOF_Z = 2.0
PORT_Z = 0.7
CHIMNEY = (-0.7, 0.7)
LIGHT = (0.8, -0.8)

start("FOUR | jeu")

# Famille transformation = brique (docs/visual-style.md).
BRICK = material("01 | Brique", (0.60, 0.29, 0.20), rough=0.85)
BRICK_DARK = material("02 | Brique sombre", (0.40, 0.18, 0.12), rough=0.85)
MORTAR = material("03 | Joint", (0.30, 0.26, 0.23), rough=0.95)
GRAPHITE = material("04 | Graphite machinerie", (0.17, 0.17, 0.19), rough=0.6, metal=0.3)
STEEL = material("05 | Acier", (0.62, 0.63, 0.66), rough=0.35, metal=0.9)
SOOT = material("06 | Suie", (0.05, 0.04, 0.04), rough=0.95)
FIRE = material("07 | Feu", (1.0, 0.45, 0.1), rough=0.6, emit=(1.0, 0.42, 0.08), strength=40.0)
FLAME = material(
    "08 | Flamme", (1.0, 0.75, 0.3), rough=0.6, emit=(1.0, 0.72, 0.25), strength=60.0
)
EMBER = material("09 | Braise", (1.0, 0.4, 0.1), rough=0.6, emit=(1.0, 0.35, 0.05), strength=18.0)
SMOKE = material("10 | Fumée", (0.48, 0.47, 0.47), rough=1.0, alpha=0.8)

root = empty("Four", (0, 0, 0), size=1.5)

# Socle et corps ---------------------------------------------------------------------------
box("Socle", (2.92, 2.92, 0.18), (0, 0, 0.09), GRAPHITE, root, bevel=0.04)
box("Socle_liseré", (2.98, 2.98, 0.05), (0, 0, 0.155), STEEL, root, bevel=0.015)
BODY_H = 1.74
box("Corps", (2.4, 2.4, BODY_H), (0, 0, 0.18 + BODY_H / 2), BRICK, root, bevel=0.05)
# Joints horizontaux : suggèrent les rangs de briques sans texture.
for k, z in enumerate((0.45, 0.75, 1.05, 1.35, 1.65)):
    box(f"Joint_{k}", (2.43, 2.43, 0.025), (0, 0, z), MORTAR, root)
# Couronne sombre : son dessus est le toit (z = 2,0) où se posent les modules.
box("Couronne", (2.5, 2.5, 0.1), (0, 0, ROOF_Z - 0.05), BRICK_DARK, root, bevel=0.02)
for sx in (-1, 1):
    for sy in (-1, 1):
        box(f"Cornière_{'G' if sx < 0 else 'D'}{'Av' if sy < 0 else 'Ar'}",
            (0.16, 0.16, 1.78), (sx * 1.17, sy * 1.17, 0.18 + 0.89), GRAPHITE, root, bevel=0.02)

# Entrée (arrière) et sortie (avant) : les blocs bleu et jaune du jeu s'y logent.
for name, y in (("sortie", -1), ("entree", 1)):
    box(f"Cadre_{name}", (1.0, 0.04, 1.0), (0, y * 1.205, PORT_Z), STEEL, root, bevel=0.02)
    box(f"Gorge_{name}", (0.84, 0.03, 0.84), (0, y * 1.22, PORT_Z), GRAPHITE, root)
# Regards de braise au-dessus de la sortie.
embers = []
for x in (-0.55, 0.55):
    box(f"Regard_{x:+.2f}", (0.5, 0.03, 0.12), (x, -1.215, 1.5), SOOT, root, bevel=0.01)
    embers.append(box(f"Regard_braise_{x:+.2f}", (0.46, 0.02, 0.08), (x, -1.235, 1.5), EMBER, root))

# Gueule (flanc +X) ---------------------------------------------------------------------------
MOUTH_X = 1.34
box("Gueule_cadre", (0.14, 1.24, 1.12), (1.27, 0, 0.18 + 0.56), BRICK_DARK, root, bevel=0.03)
box("Gueule_linteau", (0.2, 1.34, 0.1), (1.29, 0, 1.33), STEEL, root, bevel=0.02)
box("Gueule_fond", (0.02, 0.9, 0.66), (MOUTH_X + 0.005, 0, 0.68), SOOT, root)
fire = box("Gueule_feu", (0.02, 0.86, 0.62), (MOUTH_X + 0.012, 0, 0.68), FIRE, root)
flames = []
for k, y in enumerate((-0.25, 0.0, 0.25)):
    flame = cylinder(f"Flamme_{k}", 0.11, 0.36, (MOUTH_X - 0.02, y, 0.38), FLAME, root,
                     segments=8, radius2=0.0)
    shift_origin(flame, 0.18)  # origine à la base : la flamme grandit vers le haut
    flames.append(flame)
for k, y in enumerate((-0.33, -0.11, 0.11, 0.33)):
    box(f"Grille_{k}", (0.035, 0.035, 0.68), (MOUTH_X + 0.06, y, 0.68), GRAPHITE, root)
box("Grille_traverse", (0.035, 0.9, 0.035), (MOUTH_X + 0.06, 0, 0.52), GRAPHITE, root)

# Volant d'inertie (flanc -X), tourne autour de X -------------------------------------------
box("Volant_palier", (0.12, 0.22, 0.22), (-1.26, 0.25, 0.85), GRAPHITE, root, bevel=0.02)
wheel = empty("Volant", (-1.37, 0.25, 0.85), root)
AXIS_X = (0, math.pi / 2, 0)
rim = torus("Volant_jante", 0.34, 0.04, (0, 0, 0), STEEL, wheel)
rim.rotation_euler = AXIS_X
hub = cylinder("Volant_moyeu", 0.07, 0.1, (0, 0, 0), GRAPHITE, wheel, segments=16)
hub.rotation_euler = AXIS_X
for k in range(3):
    spoke = box(f"Volant_rayon_{k}", (0.03, 0.66, 0.04), (0, 0, 0), STEEL, wheel)
    spoke.rotation_euler = (k * math.pi / 3, 0, 0)
counterweight = box("Volant_masse", (0.06, 0.14, 0.1), (0, 0, 0.29), BRICK_DARK, wheel)

# Cheminée -----------------------------------------------------------------------------------
cx, cy = CHIMNEY
box("Cheminée_base", (0.72, 0.72, 0.25), (cx, cy, ROOF_Z + 0.125), BRICK_DARK, root, bevel=0.03)
STACK_H = 0.85
cylinder("Cheminée_fût", 0.26, STACK_H, (cx, cy, ROOF_Z + 0.25 + STACK_H / 2), STEEL, root,
         radius2=0.22)
for k, z in enumerate((2.5, 2.85)):
    r = 0.26 - 0.04 * (z - 2.25) / STACK_H
    torus(f"Cheminée_cerclage_{k}", r, 0.025, (cx, cy, z), GRAPHITE, root, ring=8)
cylinder("Cheminée_chapeau", 0.29, 0.1, (cx, cy, 3.15), GRAPHITE, root, bevel=0.015)
cylinder("Cheminée_bouche", 0.19, 0.01, (cx, cy, 3.2), SOOT, root)
smoke_root = empty("Fumée", (cx, cy, 3.2), root)
puffs = [
    sphere(f"Fumée_{k}", 0.28, (0, 0, 0), SMOKE, smoke_root, subdivisions=3) for k in range(3)
]

# Socle du voyant d'état (le voyant lui-même est dessiné par le jeu).
cylinder("Voyant_socle", 0.2, 0.06, (*LIGHT, ROOF_Z + 0.03), STEEL, root, bevel=0.01)

# --- Animations ---------------------------------------------------------------------------

anim = Animation(
    [fire, *flames, *embers, *puffs, wheel], off=[fire, *flames, *embers, *puffs]
)
key = anim.key

# Suite pseudo-aléatoire fixe : vacillement du feu, différent pour chaque flamme.
FLICKER = (1.0, 0.82, 1.18, 0.9, 1.25, 0.86, 1.08, 0.78, 1.2, 0.95, 1.12, 0.84)
SMOKE_RISE = 1.4
SMOKE_DRIFT = 0.3


def smoke_pose(p):
    """Bouffée à la phase p (0 → 1) : monte, dérive, gonfle puis se dissipe."""
    if p < 0.05 or p >= 1.0:
        s = OFF
    else:
        s = math.sin(math.pi * p) ** 0.6 * (0.45 + 0.8 * p)
    return (SMOKE_DRIFT * p, 0.1 * p, SMOKE_RISE * p), (s, s, s)


def working(o):
    loc, rot, scl = anim.rest[o.name]
    if o is fire:
        for i, f in enumerate(range(0, LOOP + 1, 4)):
            w = 1.0 if f in (0, LOOP) else 0.94 + 0.08 * (FLICKER[i % 12] - 0.8) / 0.45
            key(o, "scale", f, (1.0, w, w))
    elif o in flames:
        k = flames.index(o)
        for i, f in enumerate(range(0, LOOP + 1, 4)):
            h = 1.0 if f in (0, LOOP) else FLICKER[(i + 4 * k) % 12]
            w = 1.0 if f in (0, LOOP) else 1.0 - 0.3 * (h - 1.0)
            key(o, "scale", f, (w, w, h))
    elif o in embers:
        for i, f in enumerate(range(0, LOOP + 1, 12)):
            s = 1.0 if i % 2 == 0 else 1.04
            key(o, "scale", f, (s, s, s))
    elif o in puffs:
        # Trois bouffées décalées d'un tiers de boucle. Au point de bouclage, la bouffée
        # repasse du haut au bas en une fraction d'image, invisible (échelle ~0).
        k = puffs.index(o)
        for f in range(0, LOOP + 1, 2):
            p = f / LOOP + k / 3
            if math.isclose(p, 1.0) and f < LOOP:
                top, s = smoke_pose(1.0)
                key(o, "location", f, top, linear=True)
                key(o, "scale", f, s, linear=True)
                bottom, s = smoke_pose(0.0)
                key(o, "location", f + 0.01, bottom, linear=True)
                key(o, "scale", f + 0.01, s, linear=True)
                continue
            p = p if f == LOOP and k == 0 else p % 1.0
            location, s = smoke_pose(p)
            key(o, "location", f, location, linear=True)
            key(o, "scale", f, s, linear=True)
    elif o is wheel:
        key(o, "rotation_euler", 0, rot, linear=True)
        key(o, "rotation_euler", LOOP, (rot[0] + 2 * math.pi, rot[1], rot[2]), linear=True)


anim.record_idle()
anim.record("Working", working)

kit.finish(
    "furnace",
    os.path.join(HERE, "furnace.blend"),
    anim,
    camera=(6.8, -7.6, 5.4),
    target=(0, 0, 1.5),
)
