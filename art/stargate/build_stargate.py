"""Construit la porte des étoiles (modèle + séquence d'ouverture) et l'exporte pour le jeu.

    Blender -b --factory-startup --python art/stargate/build_stargate.py

Produit `art/stargate/stargate.blend` et `assets/models/stargate.glb`, chargé par
`src/stargate.rs`. `MODEL_PREVIEW_DIR=<dossier>` rend en plus quatre aperçus de la séquence.

Style « hybride » : un anneau ancien en pierre, remis en service par l'usine (verrous,
cerclages et étais d'acier, deux pylônes d'énergie reliés à l'anneau par des câbles).

Repères (Blender, Z vers le haut) :
- origine au centre du dessus de la dalle (le socle et la dalle sont dessinés par le jeu) ;
- l'anneau est dans le plan XZ, centré à z = RING_Z ; la face avant (vers la plateforme)
  regarde -Y, qui devient le +Z local du jeu ;
- les pylônes sont aux coins arrière, dans l'emprise de la dalle (14,6 × 8 m).

Une seule animation, `Sequence`, non bouclée, que le jeu cale sur son horloge (`GateClock`) :
le temps 0 est la porte au repos, la fin (SEQUENCE_S) la porte ouverte et stable. Les
instants ci-dessous doivent rester ceux de `src/stargate.rs` (un test du jeu vérifie la
durée du clip) :
- 0 à FIRST_S : les pylônes s'allument de bas en haut, l'énergie court le long des câbles,
  l'anneau intérieur fait un demi-tour pour amener son repère en bas ;
- verrou i à FIRST_S + i × STEP_S : l'anneau intérieur avance de 40° (repère face au
  verrou), le verrou s'enclenche avec un choc puis s'allume ;
- LOCK_S : tous les verrous verrouillés, éclat général ; l'horizon (dessiné par le jeu)
  s'ouvre à OPEN_S.
"""

import math
import os
import sys

import bmesh
from mathutils import Vector

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

from blender_kit import (  # noqa: E402
    FPS,
    OFF,
    Animation,
    box,
    cylinder,
    empty,
    from_bmesh,
    material,
    sphere,
    start,
    torus,
)
import blender_kit as kit  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))

# --- Temps de la séquence (secondes), identiques à src/stargate.rs ---------------------------
FIRST_S = 2.5
STEP_S = 1.5
SEGMENTS = 9
LOCK_S = FIRST_S + STEP_S * SEGMENTS
OPEN_S = LOCK_S + 1.0
SEQUENCE_S = OPEN_S + 2.0
END = round(SEQUENCE_S * FPS)

# --- Dimensions (mètres), identiques à src/stargate.rs pour celles qu'il utilise -----------
RING_Z = 5.95  # centre de l'anneau au-dessus de la dalle (RING_CENTER_M)
R_STONE_IN, R_STONE_OUT, STONE_HALF = 4.55, 5.85, 0.65
R_INNER_IN, R_INNER_OUT, INNER_HALF = 4.15, 4.55, 0.45  # R_INNER_IN = horizon + 0.03
LOCK_REST_R, LOCK_ENGAGED_R = 5.38, 5.0
PYLON_X, PYLON_Y, PYLON_TOP = 6.35, 2.9, 8.0

start("PORTE DES ÉTOILES | jeu")
kit.scene.frame_end = END

STONE = material("01 | Pierre ancienne", (0.50, 0.46, 0.40), rough=0.92)
STONE_DARK = material("02 | Pierre sombre", (0.32, 0.30, 0.27), rough=0.95)
# Teintes des blocs : chacun a vieilli à sa façon.
STONE_TINTS = (
    STONE,
    material("01b | Pierre grise", (0.45, 0.44, 0.41), rough=0.92),
    material("01c | Pierre ocre", (0.53, 0.46, 0.36), rough=0.92),
)
BRONZE = material("03 | Bronze ancien", (0.45, 0.34, 0.22), rough=0.42, metal=0.85)
STEEL = material("04 | Acier", (0.62, 0.63, 0.66), rough=0.35, metal=0.9)
GRAPHITE = material("05 | Graphite machinerie", (0.17, 0.17, 0.19), rough=0.6, metal=0.3)
CONCRETE = material("06 | Béton de réparation", (0.66, 0.66, 0.63), rough=0.9)
COPPER = material("07 | Cuivre", (0.72, 0.42, 0.26), rough=0.4, metal=0.9)
CABLE = material("08 | Gaine de câble", (0.08, 0.08, 0.09), rough=0.7)
INSULATOR = material("09 | Isolateur (famille énergie)", (0.52, 0.32, 0.78), rough=0.3)
CRYSTAL = material("10 | Cristal éteint", (0.20, 0.16, 0.28), rough=0.15, metal=0.2)
AMBER = material("11 | Verrou allumé", (1.0, 0.62, 0.2), emit=(1.0, 0.55, 0.12), strength=45.0)
ENERGY = material("12 | Énergie", (0.75, 0.55, 1.0), emit=(0.68, 0.45, 1.0), strength=40.0)
MARK = material("13 | Repère", (0.7, 0.92, 1.0), emit=(0.45, 0.8, 1.0), strength=50.0)

root = empty("Porte des étoiles", (0, 0, 0), size=2.0)
ring = empty("Anneau", (0, 0, RING_Z), root, size=1.0)


# --- Formes --------------------------------------------------------------------------------


def polar(r, a, y=0.0):
    """Point du plan de l'anneau (XZ), angle `a` compté de +X vers +Z, vu de face."""
    return (r * math.cos(a), y, r * math.sin(a))


def facing(a):
    """Rotation qui couche le X local sur le rayon d'angle `a` (Z local : tangente)."""
    return (0.0, -a, 0.0)


def segment_angle(i):
    """Milieu du segment `i` : le 0 en bas, puis dans le sens trigonométrique vu de face."""
    return -math.pi / 2 + 2 * math.pi * i / SEGMENTS


def sector(name, r_in, r_out, half_y, a0, a1, mat, parent, steps=6, bevel=0.0, closed=False):
    """Secteur d'anneau extrudé sur Y ; anneau complet si `closed`."""
    bm = bmesh.new()
    count = steps if closed else steps + 1
    rows = []
    for k in range(count):
        a = a0 + (a1 - a0) * k / steps
        rows.append(
            [
                bm.verts.new(polar(r, a, y))
                for r, y in ((r_in, -half_y), (r_out, -half_y), (r_out, half_y), (r_in, half_y))
            ]
        )
    for k in range(steps if closed else steps):
        nxt = rows[(k + 1) % count]
        for j in range(4):
            bm.faces.new((rows[k][j], nxt[j], nxt[(j + 1) % 4], rows[k][(j + 1) % 4]))
    if not closed:
        bm.faces.new(rows[0][::-1])
        bm.faces.new(rows[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return from_bmesh(name, bm, (0, 0, 0), mat, parent, bevel=bevel)


def beam(name, p0, p1, thickness, mat, parent, depth=None):
    """Poutre de section `thickness` × `depth` entre deux points (repère du parent)."""
    p0, p1 = Vector(p0), Vector(p1)
    d = p1 - p0
    obj = box(name, (thickness, depth or thickness, d.length), tuple((p0 + p1) / 2), mat, parent)
    obj.rotation_euler = d.to_track_quat("Z", "Y").to_euler()
    return obj


def tube(name, points, radius, mat, parent, sides=6):
    """Tube le long d'une polyligne (câbles)."""
    bm = bmesh.new()
    pts = [Vector(p) for p in points]
    rings = []
    for k, p in enumerate(pts):
        t = (pts[min(k + 1, len(pts) - 1)] - pts[max(k - 1, 0)]).normalized()
        side = t.cross(Vector((0, 0, 1)))
        if side.length < 1e-3:
            side = Vector((1, 0, 0))
        side.normalize()
        up = side.cross(t)
        rings.append(
            [
                bm.verts.new(
                    p
                    + radius * math.cos(2 * math.pi * j / sides) * side
                    + radius * math.sin(2 * math.pi * j / sides) * up
                )
                for j in range(sides)
            ]
        )
    for a, b in zip(rings, rings[1:]):
        for j in range(sides):
            bm.faces.new((a[j], b[j], b[(j + 1) % sides], a[(j + 1) % sides]))
    bm.faces.new(rings[0][::-1])
    bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return from_bmesh(name, bm, (0, 0, 0), mat, parent, smooth_angle=70.0)


def bolt(name, location, parent, radius=0.045):
    """Tête de boulon tournée vers ±Y."""
    b = cylinder(name, radius, 0.05, location, COPPER, parent, segments=6)
    b.rotation_euler = (math.pi / 2, 0, 0)
    return b


# --- Anneau de pierre -------------------------------------------------------------------------

HALF_SEG = math.pi / SEGMENTS
GAP = 0.012
# Les siècles ont un peu déplacé les blocs : petits décalages fixes, différents par segment.
SAG = (0.0, 0.012, -0.018, 0.0, 0.01, -0.008, 0.016, 0.0, -0.012)
for i in range(SEGMENTS):
    a = segment_angle(i)
    s = sector(
        f"Pierre_{i + 1}",
        R_STONE_IN,
        R_STONE_OUT - 0.2,
        STONE_HALF,
        a - HALF_SEG + GAP,
        a + HALF_SEG - GAP,
        STONE_TINTS[(i * 2) % 3],
        ring,
        bevel=0.05,
    )
    s.location = polar(SAG[i], a)
    # Couronne extérieure plus sombre, plus épaisse : un cadre en relief.
    sector(
        f"Pierre_bord_{i + 1}",
        R_STONE_OUT - 0.22,
        R_STONE_OUT,
        STONE_HALF + 0.08,
        a - HALF_SEG + GAP,
        a + HALF_SEG - GAP,
        STONE_DARK,
        ring,
        bevel=0.04,
    ).location = polar(SAG[i], a)
    # Lèvre intérieure : la pierre déborde un peu sur l'anneau mobile.
    sector(
        f"Pierre_lèvre_{i + 1}",
        R_STONE_IN - 0.06,
        R_STONE_IN + 0.12,
        STONE_HALF - 0.08,
        a - HALF_SEG + GAP,
        a + HALF_SEG - GAP,
        STONE_DARK,
        ring,
        bevel=0.03,
    ).location = polar(SAG[i], a)

# Réparations de l'usine : cerclages d'acier boulonnés sur trois joints fendus, un bloc
# rebouché au béton.
for k, joint in enumerate((1, 3, 6)):
    a = segment_angle(joint) + HALF_SEG
    strap = empty(f"Cerclage_{k + 1}", polar(0, 0), ring)
    strap.rotation_euler = facing(a)
    r_mid = (R_STONE_IN + R_STONE_OUT) / 2
    span = R_STONE_OUT - R_STONE_IN + 0.08
    for side in (-1, 1):
        box(f"Cerclage_{k + 1}_plaque_{side:+d}", (span, 0.06, 0.42),
            (r_mid, side * (STONE_HALF + 0.11), 0), STEEL, strap, bevel=0.015)
        for j, r in enumerate((R_STONE_IN + 0.25, r_mid, R_STONE_OUT - 0.3)):
            for t in (-0.12, 0.12):
                bolt(f"Cerclage_{k + 1}_boulon_{side:+d}_{j}_{t:+.2f}",
                     (r, side * (STONE_HALF + 0.15), t), strap)
    box(f"Cerclage_{k + 1}_dos", (0.06, 2 * STONE_HALF + 0.28, 0.42),
        (R_STONE_OUT + 0.03, 0, 0), STEEL, strap, bevel=0.015)

patch = empty("Rebouchage", polar(0, 0), ring)
patch.rotation_euler = facing(segment_angle(7) + 0.12)
box("Rebouchage_béton", (0.7, 0.08, 0.55), (5.0, -(STONE_HALF + 0.02), 0), CONCRETE, patch,
    bevel=0.02)

# --- Anneau intérieur (bronze), qui tourne autour de Y -----------------------------------------

inner = empty("Anneau_intérieur", (0, 0, 0), ring, size=0.8)
sector("Anneau_intérieur_corps", R_INNER_IN, R_INNER_OUT - 0.02, INNER_HALF, 0, 2 * math.pi,
       BRONZE, inner, steps=72, closed=True)
# Dents de deux tailles (36 par tour) et neuf plots : la rotation se voit de loin.
for k in range(36):
    a = 2 * math.pi * k / 36
    big = k % 4 == 0
    tooth = empty(f"Dent_{k}", (0, 0, 0), inner)
    tooth.rotation_euler = facing(a)
    for side in (-1, 1):
        box(f"Dent_{k}_{side:+d}",
            (0.28 if big else 0.16, 0.08, 0.1 if big else 0.06),
            (R_INNER_IN + (0.2 if big else 0.16), side * (INNER_HALF + 0.035), 0),
            GRAPHITE if big else STONE_DARK, tooth, bevel=0.01)
# Repère lumineux (en haut au repos) : c'est lui qui vient se placer face à chaque verrou.
mark_arm = empty("Repère", (0, 0, 0), inner)
mark_arm.rotation_euler = facing(math.pi / 2)
marks = []
for side in (-1, 1):
    box(f"Repère_socle_{side:+d}", (0.34, 0.06, 0.2), (R_INNER_IN + 0.2, side * (INNER_HALF + 0.03), 0),
        GRAPHITE, mark_arm, bevel=0.01)
    marks.append(
        box(f"Repère_lueur_{side:+d}", (0.3, 0.04, 0.14),
            (R_INNER_IN + 0.2, side * (INNER_HALF + 0.075), 0), MARK, mark_arm)
    )

# --- Verrous (un par segment, sur les deux faces) ----------------------------------------------

locks, lock_glows = [], []
for i in range(SEGMENTS):
    a = segment_angle(i)
    # Glissières fixes, boulonnées sur la pierre.
    rails = empty(f"Glissière_{i + 1}", (0, 0, 0), ring)
    rails.rotation_euler = facing(a)
    for side in (-1, 1):
        y = side * (STONE_HALF + 0.05)
        for t in (-0.36, 0.36):
            box(f"Glissière_{i + 1}_{side:+d}_{t:+.2f}", (0.8, 0.1, 0.08), (5.15, y, t),
                STEEL, rails, bevel=0.015)
    lock = empty(f"Verrou_{i + 1}", polar(LOCK_REST_R, a), ring, size=0.5)
    lock.rotation_euler = facing(a)
    locks.append(lock)
    glows = []
    for side in (-1, 1):
        y = side * (STONE_HALF + 0.16)
        box(f"Verrou_{i + 1}_corps_{side:+d}", (0.78, 0.22, 0.6), (0.12, y, 0), GRAPHITE, lock,
            bevel=0.04)
        # Mâchoire en biseau tournée vers l'anneau intérieur.
        jaw = cylinder(f"Verrou_{i + 1}_mâchoire_{side:+d}", 0.3, 0.2, (-0.36, y, 0), STEEL,
                       lock, segments=3, bevel=0.02)
        jaw.rotation_euler = (math.pi / 2, 0, math.pi)
        box(f"Verrou_{i + 1}_vérin_{side:+d}", (0.32, 0.12, 0.12), (0.6, y, 0), STEEL, lock,
            bevel=0.02)
        for t in (-0.22, 0.22):
            bolt(f"Verrou_{i + 1}_boulon_{side:+d}_{t:+.2f}", (0.38, y + side * 0.12, t), lock,
                 radius=0.035)
        glows.append(
            box(f"Verrou_{i + 1}_lueur_{side:+d}", (0.34, 0.05, 0.3),
                (0.0, y + side * 0.12, 0), AMBER, lock)
        )
    lock_glows.append(glows)

# --- Berceau ------------------------------------------------------------------------------------

for sx in (-1, 1):
    box(f"Berceau_marche_{sx:+d}", (2.1, 2.4, 0.25), (sx * 2.45, 0, 0.125), STONE_DARK, root,
        bevel=0.04)
    box(f"Berceau_pierre_{sx:+d}", (1.5, 1.9, 1.05), (sx * 2.45, 0, 0.25 + 0.5), STONE, root,
        bevel=0.06)
    # Étais d'acier ajoutés par l'usine : de la dalle au flanc de l'anneau.
    flank = polar(R_STONE_OUT - 0.05, math.radians(-35 if sx > 0 else -145))
    for sy in (-1, 1):
        top = (flank[0], sy * 0.55, RING_Z + flank[2])
        foot = (sx * 5.6, sy * 0.95, 0.12)
        beam(f"Étai_{sx:+d}_{sy:+d}", foot, top, 0.18, STEEL, root, depth=0.12)
        box(f"Étai_pied_{sx:+d}_{sy:+d}", (0.5, 0.4, 0.1), (foot[0], foot[1], 0.05), GRAPHITE,
            root, bevel=0.02)
    box(f"Étai_collier_{sx:+d}", (0.5, 1.5, 0.3), (flank[0], 0, RING_Z + flank[2]), GRAPHITE,
        root, bevel=0.03).rotation_euler = facing(math.radians(-35 if sx > 0 else -145))
box("Berceau_semelle", (7.2, 2.0, 0.1), (0, 0, 0.05), GRAPHITE, root, bevel=0.02)

# --- Pylônes d'énergie et câbles --------------------------------------------------------------

pylon_rings, crystals, beads = [], [], []
SECTIONS = 4


def pylon_half(z):
    return 0.55 - 0.3 * z / PYLON_TOP


for px in (-1, 1):
    name = "G" if px < 0 else "D"
    base = Vector((px * PYLON_X, PYLON_Y, 0))
    pylon = empty(f"Pylône_{name}", tuple(base), root, size=1.0)
    box(f"Pylône_{name}_socle", (1.5, 1.5, 0.4), (0, 0, 0.2), CONCRETE, pylon, bevel=0.04)
    z0 = 0.4
    corners = [(sx, sy) for sx in (-1, 1) for sy in (-1, 1)]
    for sx, sy in corners:
        beam(f"Pylône_{name}_pied_{sx:+d}{sy:+d}",
             (sx * pylon_half(z0), sy * pylon_half(z0), z0),
             (sx * pylon_half(PYLON_TOP), sy * pylon_half(PYLON_TOP), PYLON_TOP),
             0.12, STEEL, pylon)
    heights = [z0 + (PYLON_TOP - z0) * k / SECTIONS for k in range(SECTIONS + 1)]
    faces = [((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((1, 1), (-1, 1)), ((-1, 1), (-1, -1))]
    for k in range(SECTIONS):
        za, zb = heights[k], heights[k + 1]
        ha, hb = pylon_half(za), pylon_half(zb)
        for f, ((ax, ay), (bx, by)) in enumerate(faces):
            beam(f"Pylône_{name}_croix_{k}_{f}_a", (ax * ha, ay * ha, za), (bx * hb, by * hb, zb),
                 0.05, GRAPHITE, pylon)
            beam(f"Pylône_{name}_croix_{k}_{f}_b", (bx * ha, by * ha, za), (ax * hb, ay * hb, zb),
                 0.05, GRAPHITE, pylon)
        # Ceinture à chaque étage : sombre, et sa lueur qui s'allume de bas en haut.
        h = pylon_half(zb)
        torus(f"Pylône_{name}_ceinture_{k}", h * math.sqrt(2) + 0.02, 0.05, (0, 0, zb), GRAPHITE,
              pylon, segs=4, ring=6).rotation_euler = (0, 0, math.pi / 4)
        glow = torus(f"Pylône_{name}_lueur_{k}", h * math.sqrt(2) + 0.02, 0.065, (0, 0, zb),
                     ENERGY, pylon, segs=4, ring=6)
        glow.rotation_euler = (0, 0, math.pi / 4)
        pylon_rings.append((k, glow))
    # Sommet : isolateurs violets (famille énergie) et cristal.
    for k in range(3):
        cylinder(f"Pylône_{name}_isolateur_{k}", 0.3 - 0.04 * k, 0.12,
                 (0, 0, PYLON_TOP + 0.1 + 0.2 * k), INSULATOR, pylon, segments=16, bevel=0.02)
    shell = sphere(f"Pylône_{name}_cristal", 0.42, (0, 0, PYLON_TOP + 1.05), CRYSTAL, pylon,
                   subdivisions=1)
    shell.scale = (0.8, 0.8, 1.3)
    core = sphere(f"Pylône_{name}_cristal_lueur", 0.45, (0, 0, PYLON_TOP + 1.05), ENERGY, pylon,
                  subdivisions=1)
    core.scale = (0.85, 0.85, 1.35)  # un peu plus grand que la coque : la recouvre allumé
    crystals.append(core)

    # Câble : du sommet du pylône au dos de l'anneau, avec une petite flèche.
    attach_a = math.radians(28 if px > 0 else 152)
    end = Vector(polar(R_STONE_OUT + 0.05, attach_a, STONE_HALF + 0.15)) + Vector((0, 0, RING_Z))
    begin = base + Vector((-px * 0.25, -0.2, PYLON_TOP + 0.55))
    points = []
    for k in range(17):
        u = k / 16
        p = begin.lerp(end, u)
        p.z -= 0.55 * 4 * u * (1 - u)
        points.append(p)
    tube(f"Câble_{name}", points, 0.07, CABLE, root)
    box(f"Câble_{name}_attache", (0.4, 0.3, 0.4), tuple(end), GRAPHITE, root, bevel=0.03)
    cable_beads = []
    for k in range(1, 6):
        u = k / 6
        p = begin.lerp(end, u)
        p.z -= 0.55 * 4 * u * (1 - u)
        cable_beads.append(sphere(f"Câble_{name}_impulsion_{k}", 0.13, tuple(p), ENERGY, root,
                                  subdivisions=1))
    beads.append(cable_beads)

# --- Séquence -------------------------------------------------------------------------------

all_lock_glows = [g for pair in lock_glows for g in pair]
all_beads = [b for side in beads for b in side]
glows = all_lock_glows + marks + [g for _, g in pylon_rings] + crystals + all_beads
anim = Animation([inner, *locks, *glows], off=glows)
key = anim.key


def f(t):
    return t * FPS


def lock_time(i):
    return FIRST_S + STEP_S * i


# Angle de l'anneau intérieur (rotation autour de Y : un angle positif tourne dans le sens
# horaire vu de face). Le repère est en haut (90°) ; pour le placer à l'angle a, l'anneau
# tourne de (90° - a), plus des tours entiers.
def inner_keys():
    """(instant, angle de rotation Y) : demi-tour d'entrée, puis 40° par verrou."""
    keys = [(0.0, 0.0), (1.4, 0.0)]
    angle = 0.0
    for i in range(SEGMENTS):
        target = math.pi / 2 - segment_angle(i)
        # Toujours dans le même sens (horaire vu de face), au moins un peu de chemin.
        while target < angle + 0.1:
            target += 2 * math.pi
        start_t = 1.4 if i == 0 else lock_time(i - 1) + 0.25
        stop_t = lock_time(i) - 0.35
        keys.append((start_t, angle))
        # Petit dépassement puis retour : l'anneau « tombe » dans son cran.
        keys.append((stop_t, target + math.radians(1.5)))
        keys.append((stop_t + 0.12, target))
        angle = target
    keys.append((SEQUENCE_S, angle))
    return keys


INNER_KEYS = inner_keys()


def build(o):
    loc, rot, scl = anim.rest[o.name]

    def hold(frame_t, path, value, linear=True):
        key(o, path, f(frame_t), value, linear=linear)

    if o is inner:
        for t, angle in INNER_KEYS:
            hold(t, "rotation_euler", (0.0, angle, 0.0), linear=False)
        return
    if o in locks:
        i = locks.index(o)
        a = segment_angle(i)
        t = lock_time(i)
        rest = polar(LOCK_REST_R, a)
        engaged = polar(LOCK_ENGAGED_R, a)
        bounce = polar(LOCK_ENGAGED_R + 0.05, a)
        hold(0.0, "location", rest)
        hold(t - 0.25, "location", rest)
        hold(t - 0.04, "location", engaged)  # accélère jusqu'au choc
        hold(t + 0.06, "location", bounce)
        hold(t + 0.2, "location", engaged)
        hold(SEQUENCE_S, "location", engaged)
        return

    # Lueurs : éteintes (échelle ~0), puis allumées à un instant donné.
    def light(on_t, peak=1.35, flashes=()):
        hold(0.0, "scale", (OFF,) * 3)
        hold(on_t - 1 / FPS, "scale", (OFF,) * 3)
        hold(on_t, "scale", tuple(s * peak for s in scl))
        hold(on_t + 0.25, "scale", scl)
        for flash_t, size in flashes:
            hold(flash_t, "scale", scl)
            hold(flash_t + 0.08, "scale", tuple(s * size for s in scl))
            hold(flash_t + 0.6, "scale", scl)
        hold(SEQUENCE_S, "scale", scl)

    everything = ((LOCK_S, 1.35), (OPEN_S, 1.2))
    if o in all_lock_glows:
        i = next(k for k, pair in enumerate(lock_glows) if o in pair)
        light(lock_time(i), peak=1.6, flashes=everything)
    elif o in marks:
        light(1.3, flashes=everything)
    elif o in crystals:
        light(1.05, peak=1.5, flashes=everything)
    elif o in all_beads:
        k = next(j for j, side in enumerate(beads) if o in side)
        order = beads[k].index(o)
        light(1.2 + 0.12 * order)
    else:
        level = next(k for k, g in pylon_rings if g is o)
        light(0.25 + 0.2 * level)


anim.record("Sequence", build, cyclic=False)
kit.merge_static(anim)

kit.finish(
    "stargate",
    os.path.join(HERE, "stargate.blend"),
    anim,
    camera=(-11.0, -27.0, 7.5),
    target=(0, 0, 5.6),
    previews=(
        ("Sequence", 0, "repos"),
        ("Sequence", round(f(1.7)), "allumage"),
        ("Sequence", round(f(lock_time(4) + 0.1)), "verrous"),
        ("Sequence", round(f(LOCK_S + 0.1)), "verrouillee"),
    ),
)
