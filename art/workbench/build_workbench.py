"""Construit l'établi manuel (modèle + animations) et l'exporte en glTF.

    Blender -b --factory-startup --python art/workbench/build_workbench.py

Repères Blender :
- emprise 2 × 2 m, hauteur ~1,55 m ;
- établi en bois + structure acier, étau, porte-outils arrière et lampe de travail ambre.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import blender_kit as kit  # noqa: E402
from blender_kit import (  # noqa: E402
    Animation,
    anim_pulse,
    box,
    cylinder,
    empty,
    lying_cylinder,
    palette,
    pipe_segment,
    start,
)

HERE = os.path.dirname(os.path.abspath(__file__))

start("ETABLI | jeu")
P = palette()
root = empty("Etabli", (0, 0, 0), size=1.2)

# Châssis acier tubulaire avec patins caoutchouc et étagère basse --------------------------
for sx in (-0.78, 0.78):
    for sy in (-0.56, 0.56):
        box(f"Patin_{sx:+.2f}_{sy:+.2f}", (0.16, 0.16, 0.05), (sx, sy, 0.025), P["rubber"], root, bevel=0.01)
        box(f"Pied_{sx:+.2f}_{sy:+.2f}", (0.12, 0.12, 0.84), (sx, sy, 0.45), P["dark_steel"], root, bevel=0.012)
# Traverses et étagère basse en bois sombre.
box("Etagere_basse", (1.64, 1.18, 0.06), (0, 0, 0.26), P["wood"], root, bevel=0.01)
# Caisse à outils et pile de plaques de fer sur l'étagère basse.
box("Caisse_outils", (0.46, 0.28, 0.22), (-0.42, 0.0, 0.40), P["brick"], root, bevel=0.015)
box("Caisse_poignee", (0.18, 0.04, 0.05), (-0.42, 0.0, 0.53), P["steel"], root)
for k in range(3):
    box(f"Plaque_stock_{k}", (0.36, 0.30, 0.03), (0.38, -0.05 + k * 0.02, 0.305 + k * 0.032), P["steel"], root, bevel=0.005)

# Épais plateau de travail en bois clair + rebord métallique avant -------------------------
box("Plateau_bois", (1.84, 1.38, 0.12), (0, 0, 0.91), P["crate_wood"], root, bevel=0.018)
box("Bordure_avant", (1.86, 0.04, 0.11), (0, -0.69, 0.91), P["dark_steel"], root, bevel=0.008)
# Tapis de découpe / plan bleu sur le plateau.
box("Plan_travail", (0.68, 0.52, 0.012), (0.28, -0.06, 0.976), P["survey_teal"], root)

# Étau de mécanicien (+X = côté gauche en jeu) + marteau et engrenage posés ----------------
box("Etau_base", (0.34, 0.24, 0.10), (0.52, -0.36, 1.02), P["dark_steel"], root, bevel=0.012)
box("Etau_mors_fixe", (0.26, 0.08, 0.16), (0.52, -0.28, 1.12), P["steel"], root, bevel=0.01)
box("Etau_mors_mob", (0.26, 0.08, 0.16), (0.52, -0.46, 1.12), P["steel"], root, bevel=0.01)
lying_cylinder("Etau_vis", 0.028, 0.24, (0.52, -0.54, 1.07), P["chrome"], root, axis="Y", segments=12)
# Marteau posé sur le plan.
pipe_segment("Marteau_manche", (-0.18, -0.25, 0.99), (-0.42, -0.05, 0.99), 0.02, P["wood"], root)
box("Marteau_tete", (0.14, 0.06, 0.06), (-0.44, -0.04, 1.00), P["steel"], root, bevel=0.008)

# Panneau perforé porte-outils à l'arrière (+Y) et outils suspendus ------------------------
for sx in (-0.82, 0.82):
    box(f"Montant_ar_{sx:+.2f}", (0.08, 0.08, 0.62), (sx, 0.62, 1.24), P["dark_steel"], root, bevel=0.01)
box("Panneau_outils", (1.72, 0.06, 0.48), (0, 0.62, 1.24), P["graphite"], root, bevel=0.012)
# Clés et outils accrochés sur le panneau.
for k, ox in enumerate((-0.55, -0.35, -0.15, 0.20, 0.42)):
    box(f"Outil_{k}", (0.05, 0.03, 0.24 - (k % 2) * 0.06), (ox, 0.57, 1.24), P["titanium"], root, bevel=0.006)
box("Bacs_vis", (0.48, 0.14, 0.12), (0.56, 0.54, 1.04), P["orange"], root, bevel=0.01)

# Lampe d'atelier articulée au sommet (lueur ambre chaude) ---------------------------------
box("Lampe_bras", (0.08, 0.22, 0.06), (0, 0.52, 1.50), P["dark_steel"], root, bevel=0.008)
box("Lampe_abat_jour", (0.68, 0.18, 0.08), (0, 0.42, 1.50), P["dark_steel"], root, bevel=0.012)
lamp = box("Lampe_tube", (0.60, 0.10, 0.04), (0, 0.42, 1.45), P["glow_amber"], root)

# --- Animations ---------------------------------------------------------------------------
# L'établi garde sa lampe chaude visible même au repos (non mise dans `off`).
anim = Animation([lamp], off=[])


def working(o):
    anim_pulse(anim, o, amp=0.08, beats=2)


anim.record_idle()
anim.record("Working", working)
kit.merge_static(anim)
kit.finish("workbench", os.path.join(HERE, "workbench.blend"), anim, camera=(-4.6, -5.4, 3.4), target=(0, 0, 0.85))
