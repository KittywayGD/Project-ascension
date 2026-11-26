//! Herbe : touffes low-poly affichées autour du joueur. **Purement visuel** : elles ne
//! gênent rien, ne se récoltent pas et ne font pas partie de la génération du monde
//! (elles peuvent changer sans toucher à `WORLDGEN_VERSION` ni aux sauvegardes).
//!
//! La carte est découpée en cases de [`CELL_M`] ; chaque case visible est **un seul
//! maillage** qui regroupe toutes ses touffes (quelques dizaines d'entités en tout).
//! Le placement d'une case ne dépend que de la seed, de la case et des obstacles :
//! revenir au même endroit redonne exactement la même herbe.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::biome::Biome;
use super::decor::{self, Decor};
use super::generation::HeightField;
use super::noise::{Perlin, SplitMix64};
use super::terrain::snow_cover;
use super::{Deposits, Rocks, Terrain};
use crate::building::Buildings;
use crate::player::Player;

/// Côté d'une case d'herbe, en mètres.
pub const CELL_M: f32 = 16.0;
/// L'herbe est affichée jusqu'à cette distance du joueur…
const RADIUS_M: f32 = 72.0;
/// … et retirée au-delà de celle-ci (marge anti-clignotement).
const UNLOAD_M: f32 = RADIUS_M + CELL_M;
/// Écart entre deux emplacements candidats (grille perturbée), en mètres.
const SPACING_M: f32 = 0.5;
/// Cases construites au plus par image (sauf au premier affichage).
const CELLS_PER_FRAME: usize = 4;
/// Brins par touffe.
const BLADES: usize = 5;

/// Sel du bruit des taches d'herbe (indépendant de la génération).
const PATCH_SALT: u64 = 0x6A55_0000_0000_0001;
/// Taille des taches denses ou clairsemées, en mètres.
const PATCH_SCALE_M: f64 = 11.0;

/// Une touffe : position au sol, orientation, taille et teinte (0 = vert gras, 1 = sec).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuft {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub height: f32,
    pub shade: f32,
    /// Biome dont elle prend les couleurs ; `None` dans un monde sans biomes.
    pub biome: Option<Biome>,
}

/// Herbe d'un biome : densité, hauteur relative, altitude où elle commence.
fn biome_grass(biome: Biome) -> (f32, f32, f32) {
    match biome {
        Biome::Meadow => (1.0, 1.0, 0.4),
        Biome::Forest => (0.45, 0.8, 0.4),
        Biome::Badlands => (0.09, 0.9, 1.2),
        Biome::Marsh => (0.8, 1.5, 0.05),
        Biome::Mountains => (0.5, 0.65, 0.6),
    }
}

/// Densité dans un monde à biomes (mêmes paramètres que [`density`]).
fn biome_density(biome: Biome, height: f32, up: f32) -> f32 {
    let (amount, _, start) = biome_grass(biome);
    let shore = smoothstep((height - start) / 0.7);
    let flat = smoothstep((up - 0.80) / 0.10);
    let alpine = if biome == Biome::Mountains {
        (1.0 - smoothstep((height - 60.0) / 35.0)) * (1.0 - snow_cover(height, up, 1.0))
    } else {
        1.0
    };
    amount * shore * flat * alpine
}

/// Couleurs d'une touffe : pied gras et sec, pointe grasse et sèche (sRGB).
fn blade_colors(biome: Option<Biome>) -> [(f32, f32, f32); 4] {
    match biome {
        None => [
            (0.15, 0.31, 0.10),
            (0.27, 0.36, 0.13),
            (0.34, 0.56, 0.19),
            (0.50, 0.58, 0.25),
        ],
        Some(Biome::Meadow) => [
            (0.17, 0.34, 0.09),
            (0.30, 0.38, 0.12),
            (0.38, 0.60, 0.18),
            (0.60, 0.64, 0.25),
        ],
        Some(Biome::Forest) => [
            (0.10, 0.22, 0.07),
            (0.16, 0.25, 0.08),
            (0.23, 0.42, 0.14),
            (0.36, 0.46, 0.17),
        ],
        Some(Biome::Badlands) => [
            (0.45, 0.33, 0.16),
            (0.52, 0.38, 0.20),
            (0.70, 0.58, 0.30),
            (0.78, 0.66, 0.38),
        ],
        Some(Biome::Marsh) => [
            (0.15, 0.22, 0.08),
            (0.24, 0.26, 0.10),
            (0.31, 0.46, 0.17),
            (0.48, 0.52, 0.23),
        ],
        Some(Biome::Mountains) => [
            (0.22, 0.31, 0.13),
            (0.31, 0.35, 0.17),
            (0.42, 0.53, 0.25),
            (0.56, 0.57, 0.32),
        ],
    }
}

/// Densité de l'herbe dans [0, 1] selon l'altitude et la pente (`up` = composante
/// verticale de la normale) : rien sur la plage, la roche ni sous l'eau.
pub fn density(height: f32, up: f32) -> f32 {
    let shore = smoothstep((height - 1.2) / 1.3);
    let flat = smoothstep((up - 0.82) / 0.08);
    let alpine = 1.0 - 0.6 * smoothstep((height - 70.0) / 40.0);
    shore * flat * alpine
}

/// Touffes de la case (cx, cz) ; `blocked(x, z)` exclut un emplacement (bâtiment,
/// rocher, gisement…).
pub fn tufts_in_cell(
    field: &HeightField,
    cx: i32,
    cz: i32,
    blocked: impl Fn(f32, f32) -> bool,
) -> Vec<Tuft> {
    let seed = field.seed().0;
    let patches = Perlin::new(seed ^ PATCH_SALT);
    let mut rng = SplitMix64::new(
        seed ^ PATCH_SALT
            ^ (cx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (cz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    let (x0, z0) = (cx as f32 * CELL_M, cz as f32 * CELL_M);
    let steps = (CELL_M / SPACING_M) as i32;
    // Le biome varie lentement : un seul relevé par case, puis un tirage par touffe.
    let weights = field.biome_weights(x0 + CELL_M / 2.0, z0 + CELL_M / 2.0);
    let mut tufts = Vec::new();
    for j in 0..steps {
        for i in 0..steps {
            // Tirages toujours consommés : une touffe refusée ne décale pas les autres.
            let (u, v) = (rng.next_f64() as f32, rng.next_f64() as f32);
            let (roll, size, yaw, tint) = (
                rng.next_f64() as f32,
                rng.next_f64() as f32,
                rng.next_f64() as f32,
                rng.next_f64() as f32,
            );
            let x = x0 + (i as f32 + u) * SPACING_M;
            let z = z0 + (j as f32 + v) * SPACING_M;
            let h = field.height_at(x, z);
            let dx = field.height_at(x + 0.5, z) - field.height_at(x - 0.5, z);
            let dz = field.height_at(x, z + 0.5) - field.height_at(x, z - 0.5);
            let up = 1.0 / (1.0 + dx * dx + dz * dz).sqrt();
            let patch =
                patches.sample(f64::from(x) / PATCH_SCALE_M, f64::from(z) / PATCH_SCALE_M) as f32;
            // Les décimales de l'orientation servent de tirage : pas d'aléa de plus.
            let biome = weights.map(|w| w.pick((yaw * 97.0).fract()));
            let dense = biome.map_or_else(|| density(h, up), |b| biome_density(b, h, up));
            let tall = biome.map_or(1.0, |b| biome_grass(b).1);
            let chance = dense * (0.55 + 0.45 * patch).clamp(0.15, 1.0);
            if roll >= chance || blocked(x, z) {
                continue;
            }
            tufts.push(Tuft {
                x,
                y: h - 0.03,
                z,
                yaw: yaw * std::f32::consts::TAU,
                height: (0.22 + 0.38 * size * (0.6 + 0.4 * chance)) * tall,
                shade: (tint * 0.45 + (1.0 - patch) * 0.3).clamp(0.0, 1.0),
                biome,
            });
        }
    }
    tufts
}

/// Maillage d'une case, en coordonnées locales au coin de la case. Normales verticales :
/// l'herbe prend la lumière comme le sol qui la porte, sans facettes.
pub fn build_mesh(tufts: &[Tuft], decor: &[Decor], corner: Vec2) -> Mesh {
    let linear = |(r, g, b)| Color::srgb(r, g, b).to_linear().to_vec4();
    let no_biome = blade_colors(None).map(linear);
    let by_biome = Biome::ALL.map(|b| blade_colors(Some(b)).map(linear));
    let vertices = tufts.len() * BLADES * 3;
    let mut positions = Vec::with_capacity(vertices);
    let mut colors = Vec::with_capacity(vertices);
    for tuft in tufts {
        let [base_lush, base_dry, tip_lush, tip_dry] =
            tuft.biome.map_or(no_biome, |b| by_biome[b as usize]);
        let base_color = base_lush.lerp(base_dry, tuft.shade).to_array();
        let tip_color = tip_lush.lerp(tip_dry, tuft.shade).to_array();
        let center = Vec3::new(tuft.x - corner.x, tuft.y, tuft.z - corner.y);
        for blade in 0..BLADES {
            let angle = tuft.yaw + blade as f32 * std::f32::consts::PI / BLADES as f32 * 1.7;
            let (s, c) = angle.sin_cos();
            let across = Vec3::new(c, 0.0, s);
            let lean = Vec3::new(-s, 0.0, c)
                * (0.25 * tuft.height)
                * if blade % 2 == 0 { 1.0 } else { -0.6 };
            let width = 0.05 + 0.025 * (blade as f32 % 2.0);
            let offset = across * (blade as f32 - 2.0) * 0.05;
            let foot = center + offset;
            let height = tuft.height * (0.7 + 0.08 * blade as f32);
            positions.push((foot - across * width).to_array());
            positions.push((foot + across * width).to_array());
            positions.push((foot + lean + Vec3::Y * height).to_array());
            colors.extend([base_color, base_color, tip_color]);
        }
    }
    let mut triangles = decor::Triangles {
        positions: &mut positions,
        colors: &mut colors,
    };
    for d in decor {
        decor::add_to_mesh(&mut triangles, d, corner);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let indices = (0..positions.len() as u32).collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cases d'herbe affichées. `generation` augmente quand des bâtiments changent : les cases
/// d'une génération plus ancienne sont reconstruites sur place (sans clignotement).
#[derive(Resource, Debug, Default)]
pub struct GrassCells {
    /// Entité, maillage (aucun pour une case nue) et génération.
    cells: HashMap<(i32, i32), (Entity, Option<Handle<Mesh>>, u32)>,
    generation: u32,
    material: Option<Handle<StandardMaterial>>,
}

impl GrassCells {
    pub fn len(&self) -> usize {
        self.cells.len()
    }
}

/// Affiche l'herbe autour du joueur, la retire au loin, et la refait autour des
/// bâtiments posés ou démontés.
pub fn stream_grass(
    player: Single<&Transform, With<Player>>,
    terrain: Res<Terrain>,
    rocks: Res<Rocks>,
    deposits: Res<Deposits>,
    buildings: Res<Buildings>,
    mut grass: ResMut<GrassCells>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if buildings.is_changed() {
        grass.generation += 1;
    }
    let material = grass
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 1.0,
                reflectance: 0.1,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        })
        .clone();
    let p = player.translation;
    let distance = |(cx, cz): (i32, i32)| {
        let (x0, z0) = (cx as f32 * CELL_M, cz as f32 * CELL_M);
        let dx = (x0 - p.x).max(p.x - x0 - CELL_M).max(0.0);
        let dz = (z0 - p.z).max(p.z - z0 - CELL_M).max(0.0);
        dx.hypot(dz)
    };

    let far: Vec<(i32, i32)> = grass
        .cells
        .keys()
        .filter(|&&cell| distance(cell) > UNLOAD_M)
        .copied()
        .collect();
    for cell in far {
        if let Some((entity, mesh, _)) = grass.cells.remove(&cell) {
            commands.entity(entity).despawn();
            if let Some(mesh) = mesh {
                meshes.remove(&mesh);
            }
        }
    }

    // Cases manquantes ou périmées, les plus proches d'abord.
    let reach = (RADIUS_M / CELL_M).ceil() as i32 + 1;
    let (pcx, pcz) = ((p.x / CELL_M).floor() as i32, (p.z / CELL_M).floor() as i32);
    let generation = grass.generation;
    let mut wanted: Vec<((i32, i32), f32)> = (pcz - reach..=pcz + reach)
        .flat_map(|cz| (pcx - reach..=pcx + reach).map(move |cx| (cx, cz)))
        .filter(|cell| {
            grass
                .cells
                .get(cell)
                .is_none_or(|&(_, _, built)| built != generation)
        })
        .map(|cell| (cell, distance(cell)))
        .filter(|&(_, d)| d <= RADIUS_M)
        .collect();
    wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let budget = if grass.cells.is_empty() {
        usize::MAX
    } else {
        CELLS_PER_FRAME
    };

    let field = &terrain.0;
    let half = field.config().half_size();
    for &(cell, _) in wanted.iter().take(budget) {
        let center = Vec2::new(
            (cell.0 as f32 + 0.5) * CELL_M,
            (cell.1 as f32 + 0.5) * CELL_M,
        );
        // Obstacles de la case, cherchés une fois : bâtiments, rochers, gisements.
        let reach = CELL_M;
        let footprints: Vec<(f32, f32, f32)> = buildings
            .0
            .iter()
            .map(|(_, b)| (b.x, b.z, b.dims().half + 0.2))
            .filter(|&(x, z, h)| {
                (x - center.x).abs() < reach + h && (z - center.y).abs() < reach + h
            })
            .collect();
        let circles: Vec<(f32, f32, f32)> = rocks
            .0
            .near(center.x, center.y, reach)
            .map(|r| (r.x, r.z, r.radius + 0.1))
            .chain(
                deposits
                    .0
                    .near(center.x, center.y, reach)
                    .map(|d| (d.x, d.z, d.radius + 0.5)),
            )
            .collect();
        let blocked = |x: f32, z: f32| {
            x.abs() > half
                || z.abs() > half
                || footprints
                    .iter()
                    .any(|&(bx, bz, h)| (x - bx).abs() < h && (z - bz).abs() < h)
                || circles
                    .iter()
                    .any(|&(cx, cz, r)| (x - cx) * (x - cx) + (z - cz) * (z - cz) < r * r)
        };
        let tufts = tufts_in_cell(field, cell.0, cell.1, blocked);
        let decor = decor::decor_in_cell(field, cell.0, cell.1, blocked);
        let corner = Vec2::new(cell.0 as f32 * CELL_M, cell.1 as f32 * CELL_M);
        let mesh = (!tufts.is_empty() || !decor.is_empty())
            .then(|| meshes.add(build_mesh(&tufts, &decor, corner)));
        match grass.cells.get_mut(&cell) {
            // Reconstruite sur place : on change seulement son maillage.
            Some((entity, old, built)) => {
                match &mesh {
                    Some(mesh) => commands.entity(*entity).insert(Mesh3d(mesh.clone())),
                    None => commands.entity(*entity).remove::<Mesh3d>(),
                };
                if let Some(old) = std::mem::replace(old, mesh) {
                    meshes.remove(&old);
                }
                *built = generation;
            }
            None => {
                let entity = commands
                    .spawn((
                        Name::new(format!("Herbe ({}, {})", cell.0, cell.1)),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(corner.x, 0.0, corner.y),
                        Visibility::default(),
                        NotShadowCaster,
                    ))
                    .id();
                if let Some(mesh) = &mesh {
                    commands.entity(entity).insert(Mesh3d(mesh.clone()));
                }
                grass.cells.insert(cell, (entity, mesh, generation));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::{WorldGenConfig, WorldSeed};

    fn field() -> HeightField {
        HeightField::generate(WorldSeed(42), &WorldGenConfig::default())
    }

    #[test]
    fn no_grass_on_beach_rock_or_underwater() {
        assert_eq!(density(-2.0, 1.0), 0.0, "sous l'eau");
        assert_eq!(density(0.5, 1.0), 0.0, "plage");
        assert_eq!(density(20.0, 0.7), 0.0, "falaise");
        assert_eq!(density(20.0, 1.0), 1.0, "prairie");
    }

    #[test]
    fn grass_follows_the_biome() {
        assert!(biome_density(Biome::Meadow, 10.0, 1.0) > biome_density(Biome::Forest, 10.0, 1.0));
        assert!(biome_density(Biome::Badlands, 10.0, 1.0) < 0.15);
        assert!(
            biome_density(Biome::Marsh, 0.8, 1.0) > 0.5,
            "au ras de l'eau"
        );
        assert_eq!(biome_density(Biome::Mountains, 160.0, 1.0), 0.0, "neige");
        assert_eq!(biome_density(Biome::Marsh, -0.5, 1.0), 0.0, "dans une mare");
    }

    #[test]
    fn same_cell_gives_the_same_grass() {
        let field = field();
        let (sx, sz) = field.find_spawn().unwrap();
        let (cx, cz) = ((sx / CELL_M).floor() as i32, (sz / CELL_M).floor() as i32);
        let a = tufts_in_cell(&field, cx, cz, |_, _| false);
        let b = tufts_in_cell(&field, cx, cz, |_, _| false);
        assert_eq!(a, b);
        assert!(
            a.len() > 100,
            "{} touffes autour du point d'apparition",
            a.len()
        );
        let (x0, z0) = (cx as f32 * CELL_M, cz as f32 * CELL_M);
        for t in &a {
            assert!((x0..x0 + CELL_M).contains(&t.x) && (z0..z0 + CELL_M).contains(&t.z));
            assert!(field.height_at(t.x, t.z) >= 1.2, "touffe sur la plage");
        }
    }

    #[test]
    fn blocked_spots_stay_bare() {
        let field = field();
        let all = tufts_in_cell(&field, 0, 0, |_, _| false);
        let some = tufts_in_cell(&field, 0, 0, |x, _| x < 8.0);
        assert!(some.iter().all(|t| t.x >= 8.0));
        // Les touffes restantes sont exactement celles de la case non bloquée.
        assert!(some.iter().all(|t| all.contains(t)));
    }

    #[test]
    fn mesh_has_three_vertices_per_blade() {
        let field = field();
        let tufts = tufts_in_cell(&field, 1, 1, |_, _| false);
        let mesh = build_mesh(&tufts, &[], Vec2::new(16.0, 16.0));
        assert_eq!(mesh.count_vertices(), tufts.len() * BLADES * 3);
    }
}
