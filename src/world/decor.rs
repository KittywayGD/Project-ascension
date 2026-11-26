//! Petit décor au sol des biomes : fleurs, fougères, champignons, feuilles mortes,
//! cailloux, quenouilles, nénuphars. **Purement visuel**, comme l'herbe : on le traverse,
//! il ne se récolte pas et ne fait pas partie de la génération.
//!
//! Il est ajouté au maillage de la case d'herbe qui le porte : aucune entité de plus.

use bevy::prelude::*;

use super::biome::Biome;
use super::generation::HeightField;
use super::grass::CELL_M;
use super::noise::{Perlin, SplitMix64};
use super::terrain::snow_cover;

/// Écart entre deux emplacements candidats, en mètres.
const SPACING_M: f32 = 1.0;
const DECOR_SALT: u64 = 0xF10E_0000_0000_0001;
/// Taille des massifs de fleurs, en mètres.
const PATCH_SCALE_M: f64 = 17.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DecorKind {
    Flower,
    Fern,
    Mushroom,
    /// Feuille morte posée au sol.
    Leaf,
    Pebble,
    /// Quenouille : tige haute et épi brun.
    Cattail,
    /// Nénuphar, parfois fleuri, posé sur l'eau.
    LilyPad,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decor {
    pub kind: DecorKind,
    pub at: Vec3,
    pub yaw: f32,
    /// Taille relative (autour de 1).
    pub scale: f32,
    /// Couleur principale (sRGB) : pétales, chapeau, feuille…
    pub color: Vec3,
}

const fn rgb(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b)
}

/// Choisit dans une palette avec un tirage dans [0, 1).
fn choose(palette: &[Vec3], roll: f32) -> Vec3 {
    palette[((roll * palette.len() as f32) as usize).min(palette.len() - 1)]
}

/// Fleurs d'un biome.
fn petals(biome: Biome) -> &'static [Vec3] {
    match biome {
        Biome::Meadow => {
            const {
                &[
                    rgb(0.98, 0.78, 0.20),
                    rgb(0.90, 0.25, 0.18),
                    rgb(0.97, 0.94, 0.86),
                    rgb(0.95, 0.55, 0.70),
                ]
            }
        }
        Biome::Forest => const { &[rgb(0.72, 0.60, 0.92), rgb(0.96, 0.93, 0.84)] },
        Biome::Badlands => const { &[rgb(0.95, 0.45, 0.50), rgb(0.98, 0.70, 0.25)] },
        Biome::Marsh => const { &[rgb(0.96, 0.82, 0.30), rgb(0.75, 0.50, 0.85)] },
        Biome::Mountains => {
            const {
                &[
                    rgb(0.55, 0.50, 0.92),
                    rgb(0.97, 0.95, 0.90),
                    rgb(0.95, 0.60, 0.72),
                ]
            }
        }
    }
}

const AUTUMN: [Vec3; 4] = [
    rgb(0.80, 0.42, 0.14),
    rgb(0.88, 0.62, 0.20),
    rgb(0.66, 0.30, 0.15),
    rgb(0.55, 0.42, 0.20),
];

/// Décor d'un emplacement au sec : `patch` (bruit dans [-1, 1]) fait les massifs, `roll`
/// et `pick` sont des tirages dans [0, 1).
fn ground_decor(biome: Biome, patch: f32, roll: f32, pick: f32) -> Option<DecorKind> {
    let bloom = ((patch + 0.10) / 0.40).clamp(0.0, 1.0);
    let table: &[(f32, DecorKind)] = match biome {
        Biome::Meadow => &[
            (0.05 + 0.45 * bloom, DecorKind::Flower),
            (0.004, DecorKind::Pebble),
        ],
        Biome::Forest => &[
            (0.16, DecorKind::Leaf),
            (0.05 + 0.18 * bloom, DecorKind::Fern),
            (0.014, DecorKind::Mushroom),
            (0.02 * bloom, DecorKind::Flower),
        ],
        Biome::Badlands => &[
            (0.045, DecorKind::Pebble),
            (0.10 * bloom * bloom, DecorKind::Flower),
        ],
        Biome::Marsh => &[
            (0.02 + 0.10 * bloom, DecorKind::Cattail),
            (0.05 * bloom, DecorKind::Flower),
            (0.03, DecorKind::Fern),
            (0.008, DecorKind::Mushroom),
        ],
        Biome::Mountains => &[
            (0.01 + 0.22 * bloom, DecorKind::Flower),
            (0.03, DecorKind::Pebble),
        ],
    };
    let total: f32 = table.iter().map(|t| t.0).sum();
    if roll >= total {
        return None;
    }
    let mut left = pick * total;
    for &(share, kind) in table {
        if left < share {
            return Some(kind);
        }
        left -= share;
    }
    None
}

/// Décor de la case d'herbe (cx, cz) ; rien dans un monde sans biomes.
pub fn decor_in_cell(
    field: &HeightField,
    cx: i32,
    cz: i32,
    blocked: impl Fn(f32, f32) -> bool,
) -> Vec<Decor> {
    let (x0, z0) = (cx as f32 * CELL_M, cz as f32 * CELL_M);
    let Some(weights) = field.biome_weights(x0 + CELL_M / 2.0, z0 + CELL_M / 2.0) else {
        return Vec::new();
    };
    let seed = field.seed().0;
    let patches = Perlin::new(seed ^ DECOR_SALT);
    let mut rng = SplitMix64::new(
        seed ^ DECOR_SALT
            ^ (cx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (cz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    let steps = (CELL_M / SPACING_M) as i32;
    let mut decor = Vec::new();
    for j in 0..steps {
        for i in 0..steps {
            // Tirages toujours consommés, comme pour l'herbe.
            let [u, v, roll, pick, mixing, yaw, size, hue]: [f32; 8] =
                std::array::from_fn(|_| rng.next_f64() as f32);
            let x = x0 + (i as f32 + u) * SPACING_M;
            let z = z0 + (j as f32 + v) * SPACING_M;
            let biome = weights.pick(mixing);
            let h = field.height_at(x, z);
            let noise = |scale: f64, shift: f64| {
                patches.sample(f64::from(x) / scale + shift, f64::from(z) / scale - shift) as f32
            };
            let patch = noise(PATCH_SCALE_M, 0.0);
            let kind = if h < 0.0 {
                // Dans les mares : nénuphars par plaques, quenouilles au bord.
                match biome {
                    Biome::Marsh if h > -0.28 && roll < 0.10 => Some(DecorKind::Cattail),
                    Biome::Marsh if (-0.95..-0.15).contains(&h) && patch > 0.0 && roll < 0.16 => {
                        Some(DecorKind::LilyPad)
                    }
                    _ => None,
                }
            } else {
                let dx = field.height_at(x + 0.5, z) - field.height_at(x - 0.5, z);
                let dz = field.height_at(x, z + 0.5) - field.height_at(x, z - 0.5);
                let up = 1.0 / (1.0 + dx * dx + dz * dz).sqrt();
                let bare = up < 0.82
                    || h < if biome == Biome::Marsh { 0.05 } else { 0.7 }
                    || (biome == Biome::Mountains && (h > 92.0 || snow_cover(h, up, 1.0) > 0.0));
                (!bare)
                    .then(|| ground_decor(biome, patch, roll, pick))
                    .flatten()
            };
            let Some(kind) = kind else { continue };
            if blocked(x, z) {
                continue;
            }
            let color = match kind {
                // Un massif a surtout une couleur, choisie par un bruit plus large.
                DecorKind::Flower => {
                    let main = (noise(41.0, 7.3) * 1.4 + 0.5).clamp(0.0, 0.999);
                    choose(
                        petals(biome),
                        if hue < 0.75 { main } else { hue * 4.0 - 3.0 },
                    )
                }
                DecorKind::Fern if biome == Biome::Forest => rgb(0.30, 0.48, 0.18),
                DecorKind::Fern => rgb(0.36, 0.46, 0.18),
                DecorKind::Mushroom => choose(
                    &[
                        rgb(0.82, 0.22, 0.14),
                        rgb(0.78, 0.50, 0.24),
                        rgb(0.90, 0.80, 0.62),
                    ],
                    hue,
                ),
                DecorKind::Leaf => choose(&AUTUMN, hue),
                DecorKind::Pebble => match biome {
                    Biome::Badlands => rgb(0.62, 0.36, 0.24),
                    _ => rgb(0.56, 0.54, 0.50),
                },
                DecorKind::Cattail => rgb(0.42, 0.26, 0.13),
                DecorKind::LilyPad => rgb(0.27, 0.46, 0.20),
            };
            decor.push(Decor {
                kind,
                at: Vec3::new(x, if h < 0.0 { h.max(-0.3) } else { h }, z),
                yaw: yaw * std::f32::consts::TAU,
                scale: 0.75 + 0.5 * size,
                color,
            });
        }
    }
    decor
}

/// Accumulateur de triangles colorés.
pub struct Triangles<'a> {
    pub positions: &'a mut Vec<[f32; 3]>,
    pub colors: &'a mut Vec<[f32; 4]>,
}

impl Triangles<'_> {
    fn push(&mut self, points: [Vec3; 3], colors: [Vec4; 3]) {
        self.positions.extend(points.map(|p| p.to_array()));
        self.colors.extend(colors.map(|c| c.to_array()));
    }

    /// Cône ou disque en éventail : `sides` triangles autour de `tip`.
    fn fan(&mut self, tip: Vec3, rim: impl Fn(f32) -> Vec3, sides: usize, top: Vec4, edge: Vec4) {
        let step = std::f32::consts::TAU / sides as f32;
        for k in 0..sides {
            let (a, b) = (k as f32 * step, (k + 1) as f32 * step);
            self.push([tip, rim(a), rim(b)], [top, edge, edge]);
        }
    }

    /// Tige : deux triangles croisés.
    fn stem(&mut self, foot: Vec3, height: f32, width: f32, color: Vec4) {
        for across in [Vec3::X, Vec3::Z] {
            let w = across * width;
            let top = foot + Vec3::Y * height;
            self.push([foot - w, foot + w, top], [color * 0.7, color * 0.7, color]);
        }
    }
}

/// Ajoute un élément de décor au maillage de sa case, en coordonnées locales.
pub fn add_to_mesh(out: &mut Triangles, decor: &Decor, corner: Vec2) {
    let linear = |c: Vec3| Color::srgb(c.x, c.y, c.z).to_linear().to_vec4();
    let at = decor.at - Vec3::new(corner.x, 0.0, corner.y);
    let s = decor.scale;
    let color = linear(decor.color);
    let around = |angle: f32| {
        let (sin, cos) = (angle + decor.yaw).sin_cos();
        Vec3::new(cos, 0.0, sin)
    };
    match decor.kind {
        DecorKind::Flower => {
            let height = 0.42 * s;
            out.stem(at, height, 0.012, linear(rgb(0.30, 0.46, 0.16)));
            let head = at + Vec3::Y * height;
            // Cinq pétales, un peu relevés, et un cœur.
            for k in 0..5 {
                let a = k as f32 * std::f32::consts::TAU / 5.0;
                let tip = |da: f32| head + around(a + da) * 0.11 * s + Vec3::Y * 0.10 * s;
                out.push([head, tip(-0.5), tip(0.5)], [color * 0.75, color, color]);
            }
            let heart = linear(rgb(0.96, 0.76, 0.22));
            let center = head + Vec3::Y * 0.05 * s;
            out.fan(
                center,
                |a| head + around(a) * 0.036 * s + Vec3::Y * 0.035 * s,
                4,
                heart,
                heart,
            );
        }
        DecorKind::Fern => {
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::TAU / 6.0;
                let dir = around(a);
                let side = around(a + std::f32::consts::FRAC_PI_2) * 0.06 * s;
                let mid = at + dir * 0.22 * s + Vec3::Y * 0.30 * s;
                let tip = at + dir * 0.48 * s + Vec3::Y * 0.20 * s;
                out.push([at, mid - side, mid + side], [color * 0.5, color, color]);
                out.push([mid - side, tip, mid + side], [color, color * 1.25, color]);
            }
        }
        DecorKind::Mushroom => {
            let height = 0.12 * s;
            out.stem(at, height * 1.4, 0.03, linear(rgb(0.93, 0.87, 0.74)));
            let tip = at + Vec3::Y * (height + 0.07 * s);
            out.fan(
                tip,
                |a| at + around(a) * 0.085 * s + Vec3::Y * height,
                6,
                color * 1.15,
                color * 0.8,
            );
        }
        DecorKind::Leaf => {
            let at = at + Vec3::Y * 0.025;
            let (dir, side) = (around(0.0) * 0.10 * s, around(1.57) * 0.05 * s);
            let curl = Vec3::Y * 0.02;
            out.push(
                [at - dir, at + side + curl, at + dir],
                [color * 0.8, color, color],
            );
            out.push(
                [at - dir, at + dir, at - side + curl],
                [color * 0.8, color, color],
            );
        }
        DecorKind::Pebble => {
            let tip = at + Vec3::Y * 0.09 * s;
            out.fan(
                tip,
                |a| at + around(a) * 0.12 * s * (1.0 + 0.25 * (a * 2.0).sin()) - Vec3::Y * 0.02,
                5,
                color * 1.15,
                color * 0.75,
            );
        }
        DecorKind::Cattail => {
            let height = 1.25 * s;
            let green = linear(rgb(0.46, 0.50, 0.20));
            out.stem(at, height, 0.028, green);
            // Deux longues feuilles.
            for a in [0.0, 2.6] {
                let side = around(a + 1.57) * 0.03;
                let tip = at + around(a) * 0.28 * s + Vec3::Y * 0.95 * s;
                out.push(
                    [at - side, at + side, tip],
                    [green * 0.6, green * 0.6, green],
                );
            }
            let (low, high) = (height * 0.78, height * 1.0);
            let ring = |y: f32, r: f32| move |a: f32| around(a) * r + Vec3::Y * y;
            let (bottom, top) = (ring(low, 0.035), ring(high, 0.035));
            let step = std::f32::consts::TAU / 4.0;
            for k in 0..4 {
                let (a, b) = (k as f32 * step, (k + 1) as f32 * step);
                let quad = [at + bottom(a), at + bottom(b), at + top(a), at + top(b)];
                out.push([quad[0], quad[1], quad[2]], [color; 3]);
                out.push([quad[1], quad[3], quad[2]], [color; 3]);
            }
        }
        DecorKind::LilyPad => {
            let center = Vec3::new(at.x, 0.03, at.z);
            let r = 0.26 * s;
            // Disque entaillé : six secteurs sur sept.
            let step = std::f32::consts::TAU / 7.0;
            for k in 0..6 {
                let (a, b) = (k as f32 * step, (k + 1) as f32 * step);
                let rim = |a: f32| center + around(a) * r;
                out.push([center, rim(a), rim(b)], [color * 1.2, color, color]);
            }
            // Un nénuphar sur quatre est fleuri.
            if (decor.yaw * 13.0).fract() < 0.25 {
                let petal = linear(rgb(0.98, 0.72, 0.80));
                for k in 0..7 {
                    let a = k as f32 * step;
                    let tip = |da: f32| center + around(a + da) * 0.10 * s + Vec3::Y * 0.07;
                    let foot = center + Vec3::Y * 0.015;
                    out.push(
                        [foot, tip(-0.35), tip(0.35)],
                        [linear(rgb(0.98, 0.86, 0.45)), petal, petal],
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::{WorldGenConfig, WorldSeed};

    #[test]
    fn worlds_without_biomes_have_no_decor() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::default());
        assert!(decor_in_cell(&field, 0, 0, |_, _| false).is_empty());
    }

    #[test]
    fn decor_is_stable_and_respects_obstacles() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::biome_island(2048));
        let mut total = 0;
        for cx in -4..4 {
            let all = decor_in_cell(&field, cx, 0, |_, _| false);
            assert_eq!(all, decor_in_cell(&field, cx, 0, |_, _| false));
            let some = decor_in_cell(&field, cx, 0, |x, _| x < cx as f32 * CELL_M + 8.0);
            assert!(some.iter().all(|d| all.contains(d)));
            total += all.len();
        }
        assert!(total > 20, "{total} éléments autour du départ");
    }

    /// Chaque sorte de décor produit des triangles complets et finis.
    #[test]
    fn every_kind_builds_whole_triangles() {
        for kind in [
            DecorKind::Flower,
            DecorKind::Fern,
            DecorKind::Mushroom,
            DecorKind::Leaf,
            DecorKind::Pebble,
            DecorKind::Cattail,
            DecorKind::LilyPad,
        ] {
            let (mut positions, mut colors) = (Vec::new(), Vec::new());
            let decor = Decor {
                kind,
                at: Vec3::new(3.0, 1.0, 4.0),
                yaw: 0.7,
                scale: 1.0,
                color: Vec3::splat(0.5),
            };
            let mut out = Triangles {
                positions: &mut positions,
                colors: &mut colors,
            };
            add_to_mesh(&mut out, &decor, Vec2::ZERO);
            assert!(!positions.is_empty() && positions.len().is_multiple_of(3));
            assert_eq!(positions.len(), colors.len());
            assert!(positions.iter().flatten().all(|v| v.is_finite()));
        }
    }
}
