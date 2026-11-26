"""Construit l'extracteur laser (modèle + animations) et l'exporte en glTF pour le jeu.

    Blender -b --factory-startup --python art/extractor/build_extractor.py

Produit `art/extractor/extractor.blend` (source à retoucher à la main) et
`assets/models/extractor.glb` (chargé par le jeu). Repart d'une scène vide à chaque fois :
une fois le .blend retouché à la main, ré-exporter depuis Blender plutôt que relancer ce script.

Repères (Blender, Z vers le haut) :
- emprise 3 × 3 m centrée sur l'origine, sol à z = 0 (la fondation est dessinée par le jeu) ;
- façade (sortie, bloc jaune du jeu) vers -Y ; le jeu tourne la scène pour la mettre vers -Z ;
- toit plat à z = 1,40 sur l'arrière (y > 0) : les deux modules s'y posent en x = ±0,75, y = 0,6 ;
- tour laser à l'avant en (0, -0,45), voyant d'état du jeu posé sur le capot (z ≈ 2,8).

Deux animations (pistes NLA, exportées une par une) :
- `Idle` : pose fixe, laser et lueurs éteints (machine arrêtée, sans courant ou en attente) ;
- `Working` : boucle de 2 s, faisceau qui pulse, halo et ventilateurs qui tournent.
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

from blender_kit import (  # noqa: E402
    LOOP,
    Animation,
    box,
    cylinder,
    empty,
    material,
    shift_origin,
    start,
    torus,
)
import blender_kit as kit  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
TOWER_Y = -0.45
ROOF_Z = 1.40

MODEL = start("EXTRACTEUR LASER | jeu")

# Famille extraction = orange (docs/visual-style.md) ; le cyan est réservé au laser.
ORANGE = material("01 | Orange extraction", (0.88, 0.47, 0.13), rough=0.5)
GRAPHITE = material("02 | Graphite machinerie", (0.17, 0.17, 0.19), rough=0.6, metal=0.3)
TITANIUM = material("03 | Titane brossé", (0.74, 0.75, 0.78), rough=0.3, metal=0.9)
CERAMIC = material("04 | Céramique pâle", (0.86, 0.87, 0.84), rough=0.45)
GLASS = material("05 | Verre éteint", (0.05, 0.16, 0.19), rough=0.15, metal=0.2)
# Émissions fortes : le jeu expose « plein soleil » (EV100 13), comme ses voyants × GLOW.
PLASMA = material(
    "06 | Plasma cyan", (0.55, 0.95, 1.0), rough=0.2, emit=(0.35, 0.9, 1.0), strength=60.0
)
GLOW = material(
    "07 | Lueur cyan", (0.45, 0.85, 0.95), rough=0.3, emit=(0.3, 0.85, 1.0), strength=18.0
)


root = empty("Extracteur", (0, 0, 0), size=1.5)

# Socle et corps ---------------------------------------------------------------------------
box("Socle", (2.92, 2.92, 0.18), (0, 0, 0.09), GRAPHITE, root, bevel=0.04)
box("Socle_liseré", (2.98, 2.98, 0.05), (0, 0, 0.155), TITANIUM, root, bevel=0.015)
box("Corps", (2.4, 2.4, 1.19), (0, 0, 0.18 + 1.19 / 2), ORANGE, root, bevel=0.07)
box("Toit_blindé", (2.5, 2.5, 0.05), (0, 0, ROOF_Z - 0.025), CERAMIC, root, bevel=0.02)
# Joints de panneaux sur les flancs (rythme vertical, lisible de loin).
for side in (-1, 1):
    for y in (-0.6, 0.0, 0.6):
        box(f"Joint_{'G' if side < 0 else 'D'}{y:+.1f}", (0.03, 0.05, 1.0),
            (side * 1.205, y, 0.75), GRAPHITE, root)

# Façade : bandeau graphite au-dessus de la sortie, fentes et hublots.
box("Façade", (2.0, 0.05, 0.34), (0, -1.215, 1.1), GRAPHITE, root, bevel=0.015)
for x in (-0.55, 0.55):
    box(f"Fente_{x:+.2f}", (0.5, 0.02, 0.07), (x, -1.24, 1.14), GLASS, root)
    box(f"Fente_lueur_{x:+.2f}", (0.48, 0.02, 0.05), (x, -1.245, 1.14), GLOW, root)
for x in (-0.95, 0.95):
    box(f"Hublot_{x:+.2f}", (0.22, 0.02, 0.16), (x, -1.24, 1.08), GLASS, root, bevel=0.01)
# Cadre de la sortie (le bloc jaune du jeu vient s'y loger, 0,8 × 0,8 centré à z = 0,6).
box("Cadre_sortie", (1.0, 0.04, 1.0), (0, -1.205, 0.6), TITANIUM, root, bevel=0.02)
box("Gorge_sortie", (0.84, 0.03, 0.84), (0, -1.22, 0.6), GRAPHITE, root)

# Annexes latérales (alimentation) et leurs ventilateurs.
fans = []
for side in (-1, 1):
    tag = "G" if side < 0 else "D"
    box(f"Annexe_{tag}", (0.26, 1.3, 0.92), (side * 1.32, 0.15, 0.18 + 0.46), GRAPHITE, root,
        bevel=0.03)
    box(f"Annexe_bande_{tag}", (0.27, 1.32, 0.06), (side * 1.32, 0.15, 0.95), ORANGE, root)
    cylinder(f"Ventilo_carter_{tag}", 0.2, 0.05, (side * 1.32, 0.15, 1.125), TITANIUM, root,
             bevel=0.01)
    fan = empty(f"Ventilo_{tag}", (side * 1.32, 0.15, 1.16), root)
    cylinder(f"Ventilo_moyeu_{tag}", 0.05, 0.04, (0, 0, 0), GRAPHITE, fan, segments=16)
    for k in range(4):
        blade = box(f"Ventilo_pale_{tag}{k}", (0.15, 0.045, 0.012), (0, 0, 0), GRAPHITE, fan)
        a = k * math.pi / 2
        blade.location = (0.09 * math.cos(a), 0.09 * math.sin(a), 0)
        blade.rotation_euler = (math.radians(25), 0, a)
    fans.append(fan)

# Tour laser -----------------------------------------------------------------------------
tower = empty("Tour_laser", (0, TOWER_Y, ROOF_Z), root)
cylinder("Collier", 0.5, 0.12, (0, 0, 0.06), TITANIUM, tower, bevel=0.02)
cylinder("Collier_gorge", 0.34, 0.02, (0, 0, 0.125), GRAPHITE, tower)
guide = torus("Anneau_guide", 0.41, 0.03, (0, 0, 0.13), GRAPHITE, tower)
guide_glow = torus("Anneau_guide_lueur", 0.41, 0.033, (0, 0, 0.13), GLOW, tower)
# Cage : 4 montants autour du faisceau.
for k in range(4):
    a = math.pi / 4 + k * math.pi / 2
    cylinder(f"Montant_{k}", 0.04, 0.86, (0.3 * math.cos(a), 0.3 * math.sin(a), 0.55),
             TITANIUM, tower, segments=12)
# Halo à lévitation magnétique, avec ses 8 ergots (tourne en marche).
halo = empty("Halo", (0, 0, 0.6), tower)
torus("Halo_anneau", 0.56, 0.045, (0, 0, 0), TITANIUM, halo)
torus("Halo_lueur", 0.56, 0.02, (0, 0, 0.036), GLOW, halo, ring=8)
for k in range(8):
    a = k * math.pi / 4
    lug = box(f"Halo_ergot_{k}", (0.1, 0.1, 0.13), (0.56 * math.cos(a), 0.56 * math.sin(a), 0),
              ORANGE, halo, bevel=0.015)
    lug.rotation_euler = (0, 0, a)
# Tête émettrice, orientée vers le bas.
head = empty("Tete", (0, 0, 0.98), tower)
cylinder("Palier", 0.46, 0.07, (0, 0, 0.0), GRAPHITE, head, bevel=0.015)
box("Tete_corps", (0.84, 0.84, 0.3), (0, 0, 0.17), ORANGE, head, bevel=0.05)
box("Tete_capot", (0.64, 0.64, 0.06), (0, 0, 0.34), CERAMIC, head, bevel=0.02)
cylinder("Ouverture", 0.16, 0.03, (0, 0, -0.045), PLASMA, head)
# Faisceau : origine en haut (sous l'ouverture) pour pulser sans quitter la tête.
# Cœur plein très lumineux et gaine translucide plus large autour.
BEAM_TOP = 0.93
BEAM_LEN = BEAM_TOP - 0.08


def beam_part(name, radius, mat):
    obj = cylinder(name, radius, BEAM_LEN, (0, 0, BEAM_TOP), mat, tower, segments=20)
    shift_origin(obj, -BEAM_LEN / 2)
    return obj


SHEATH = material(
    "08 | Gaine plasma",
    (0.4, 0.9, 1.0),
    rough=0.1,
    emit=(0.3, 0.85, 1.0),
    strength=10.0,
    alpha=0.35,
)
beam = beam_part("Faisceau", 0.075, PLASMA)
sheath = beam_part("Faisceau_gaine", 0.15, SHEATH)

# Pièces de lueur : visibles seulement en marche (échelle animée).
glows = [o for o in MODEL.objects if o.active_material in (GLOW, PLASMA) and o is not beam]
glows = [o for o in glows if o is not sheath]
glows = [o for o in glows if o.name != "Ouverture"]


# --- Animations ---------------------------------------------------------------------------

anim = Animation([beam, sheath, halo, head, *fans, *glows], off=[beam, sheath, *glows])
key = anim.key


def working(o):
    loc, rot, scl = anim.rest[o.name]
    if o in (beam, sheath):
        # Pulse rapide (4 battements par boucle) ; légère respiration en longueur.
        for i, f in enumerate(range(0, LOOP + 1, 6)):
            w = (1.0, 1.45, 0.85, 1.25)[i % 4]
            key(o, "scale", f, (w, w, 1.0 if i % 2 == 0 else 1.04))
    elif o is halo:
        key(o, "rotation_euler", 0, (0, 0, 0), linear=True)
        key(o, "rotation_euler", LOOP, (0, 0, 2 * math.pi), linear=True)
        for i, f in enumerate(range(0, LOOP + 1, 12)):
            key(o, "location", f, (loc[0], loc[1], loc[2] + (0.025 if i % 2 else -0.025)))
    elif o is head:
        # Vibration de la tête : petit recul à chaque battement du faisceau.
        for i, f in enumerate(range(0, LOOP + 1, 6)):
            key(o, "location", f, (loc[0], loc[1], loc[2] + (0.012 if i % 2 else 0.0)))
    elif o in fans:
        key(o, "rotation_euler", 0, rot, linear=True)
        key(o, "rotation_euler", LOOP, (rot[0], rot[1], rot[2] + 4 * math.pi), linear=True)
    else:  # lueurs : allumées, légère respiration
        for i, f in enumerate(range(0, LOOP + 1, 12)):
            s = 1.0 if i % 2 == 0 else 1.03
            key(o, "scale", f, (scl[0] * s, scl[1] * s, scl[2] * s))


anim.record_idle()
anim.record("Working", working)

kit.finish("extractor", os.path.join(HERE, "extractor.blend"), anim)
