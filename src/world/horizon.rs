//! Horizon : couvert forestier lointain, gros rochers et silhouettes d'usines au-delà
//! de la portée d'affichage proche.
//!
//! - **Forêts et rochers distants** : regroupés par super-cellules de `SUPER_M` (128 m =
//!   2×2 cases de 64 m) en **un seul maillage** à couleurs de sommets, sans ombres portées,
//!   construit depuis la distribution réelle de [`Plants`] et [`Rocks`]. Lorsqu'un arbre est
//!   récolté ou un rocher détruit, seule sa super-cellule est invalidée et reconstruite :
//!   une forêt rasée ne réapparaît jamais au loin.
//! - **Silhouettes d'usines distantes** : au-delà de la distance d'affichage détaillée des
//!   bâtiments (`view_distance_m`), un maillage léger regroupe les volumes, cheminées et
//!   repères de l'usine pour qu'elle reste visible depuis les crêtes.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::biome::Biome;
use super::generation::HeightField;
use super::rocks::RockField;
use super::spatial::{BUCKET_M, SpatialGrid};
use super::vegetation::{Plant, PlantKind, Species, Vegetation};
use super::{Plants, Rocks, Terrain, leaf_shades, prop_radius};
use crate::building::Buildings;
use crate::building::placement::{self, PlacedBuilding};
use crate::player::Player;
use crate::settings::Settings;
use crate::simulation::sim_world::BuildingKind;

/// Groupement de 2 × 2 cases de 64 m = 128 m par maillage d'horizon.
const BUCKETS_PER_SUPER: usize = 2;
const SUPER_M: f32 = BUCKET_M * BUCKETS_PER_SUPER as f32;
/// Portée maximale de la forêt et des repères à l'horizon (mètres).
const HORIZON_RADIUS_M: f32 = 2_200.0;
/// Marge d'hystérésis extérieure pour éviter le clignotement en limite de portée.
const HORIZON_UNLOAD_M: f32 = HORIZON_RADIUS_M + SUPER_M;
/// Super-cellules construites au plus par image en déplacement.
const SUPER_CELLS_PER_FRAME: usize = 4;
/// Rayon minimal d'un rocher pour figurer dans le décor d'horizon.
const MIN_HORIZON_ROCK_RADIUS_M: f32 = 1.6;

/// État des maillages d'horizon chargés autour du joueur.
#[derive(Resource, Debug, Default)]
pub struct HorizonState {
    material: Option<Handle<StandardMaterial>>,
    /// Super-cellule `(sx, sz)` → `(entité, nb_plantes_vivantes, nb_rochers_vivants)`.
    cells: HashMap<(usize, usize), (Entity, usize, usize)>,
    /// Maillage unique des silhouettes d'usines distantes.
    factory_entity: Option<Entity>,
    /// Empreinte du dernier maillage d'usine construit `(nb_bâtiments, case_joueur, view_dist)`.
    factory_key: Option<(usize, i32, i32, u32)>,
}

/// Constructeur léger de maillage à couleurs de sommets (1 appel de dessin par cellule).
#[derive(Default)]
struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, ca: [f32; 4], cb: [f32; 4], cc: [f32; 4]) {
        let n = (b - a).cross(c - a).normalize_or_zero().to_array();
        let base = self.positions.len() as u32;
        self.positions.extend([a.to_array(), b.to_array(), c.to_array()]);
        self.normals.extend([n, n, n]);
        self.colors.extend([ca, cb, cc]);
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// Ajoute une pyramide / cône à 5 faces (conifère lointain).
    fn add_conifer(&mut self, center: Vec3, radius: f32, height: f32, rgb: (f32, f32, f32), yaw: f32) {
        let c_bot = shade_rgba(rgb, 0.65);
        let c_top = shade_rgba(rgb, 1.18);
        let apex = center + Vec3::Y * height;
        let sides = 5;
        let mut ring = [Vec3::ZERO; 5];
        for (i, slot) in ring.iter_mut().enumerate() {
            let a = yaw + i as f32 * std::f32::consts::TAU / sides as f32;
            *slot = center + Vec3::new(a.cos() * radius, 0.0, a.sin() * radius);
        }
        for i in 0..sides {
            let j = (i + 1) % sides;
            self.push_tri(ring[i], ring[j], apex, c_bot, c_bot, c_top);
        }
    }

    /// Ajoute un volume octahédral aplati (houppier feuillu / saule / gros rocher lointain).
    fn add_canopy(&mut self, center: Vec3, rx: f32, ry: f32, rz: f32, rgb: (f32, f32, f32), yaw: f32) {
        let c_bot = shade_rgba(rgb, 0.64);
        let c_mid = shade_rgba(rgb, 0.94);
        let c_top = shade_rgba(rgb, 1.16);
        let rot = Quat::from_rotation_y(yaw);
        let top = center + Vec3::Y * ry;
        let bot = center - Vec3::Y * (ry * 0.72);
        let dirs = [
            Vec3::new(rx, 0.0, 0.0),
            Vec3::new(0.0, 0.0, rz),
            Vec3::new(-rx, 0.0, 0.0),
            Vec3::new(0.0, 0.0, -rz),
        ];
        let ring: [Vec3; 4] = dirs.map(|d| center + rot * d);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.push_tri(ring[i], ring[j], top, c_mid, c_mid, c_top);
            self.push_tri(ring[j], ring[i], bot, c_mid, c_mid, c_bot);
        }
    }

    /// Ajoute un prisme droit (silhouette d'usine ou cheminée lointaine).
    fn add_box(&mut self, center: Vec3, half: Vec3, yaw: f32, rgb: (f32, f32, f32)) {
        let rot = Quat::from_rotation_y(yaw);
        let v = |sx: f32, sy: f32, sz: f32| {
            center + rot * Vec3::new(sx * half.x, sy * half.y, sz * half.z)
        };
        let corners = [
            v(-1., -1., -1.),
            v(1., -1., -1.),
            v(1., -1., 1.),
            v(-1., -1., 1.),
            v(-1., 1., -1.),
            v(1., 1., -1.),
            v(1., 1., 1.),
            v(-1., 1., 1.),
        ];
        let c_top = shade_rgba(rgb, 1.12);
        let c_side = shade_rgba(rgb, 0.88);
        let c_bot = shade_rgba(rgb, 0.70);
        // Dessus + 4 faces latérales (le dessous est caché par le sol).
        let faces = [
            (4, 7, 6, 5, c_top, c_top),
            (0, 1, 5, 4, c_bot, c_side),
            (1, 2, 6, 5, c_bot, c_side),
            (2, 3, 7, 6, c_bot, c_side),
            (3, 0, 4, 7, c_bot, c_side),
        ];
        for (a, b, c, d, ca, cb) in faces {
            self.push_tri(corners[a], corners[b], corners[c], ca, ca, cb);
            self.push_tri(corners[a], corners[c], corners[d], ca, cb, cb);
        }
    }

    fn build(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}

fn srgb_to_lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn shade_rgba(rgb: (f32, f32, f32), factor: f32) -> [f32; 4] {
    [
        (srgb_to_lin(rgb.0) * factor).min(1.0),
        (srgb_to_lin(rgb.1) * factor).min(1.0),
        (srgb_to_lin(rgb.2) * factor).min(1.0),
        1.0,
    ]
}

fn rock_rgb(field: &HeightField, x: f32, z: f32) -> (f32, f32, f32) {
    match field.biome_at(x, z) {
        Some(Biome::Meadow) | None => (0.52, 0.50, 0.47),
        Some(Biome::Forest) => (0.42, 0.44, 0.38),
        Some(Biome::Badlands) => (0.66, 0.38, 0.25),
        Some(Biome::Marsh) => (0.33, 0.33, 0.28),
        Some(Biome::Mountains) => (0.50, 0.50, 0.53),
    }
}

fn plant_rgb(plant: &Plant, biomes: bool) -> (f32, f32, f32) {
    let shades = leaf_shades(plant.species, biomes);
    shades[plant.id.0 as usize % shades.len()]
}

/// Compte les éléments vivants d'une super-cellule (pour détecter une récolte/destruction).
fn count_super_cell(
    plants: &Vegetation,
    rocks: &RockField,
    grid: &SpatialGrid,
    sx: usize,
    sz: usize,
) -> (usize, usize) {
    let (mut p_count, mut r_count) = (0usize, 0usize);
    let side = grid.side();
    for dz in 0..BUCKETS_PER_SUPER {
        let bz = sz * BUCKETS_PER_SUPER + dz;
        if bz >= side {
            continue;
        }
        for dx in 0..BUCKETS_PER_SUPER {
            let bx = sx * BUCKETS_PER_SUPER + dx;
            if bx >= side {
                continue;
            }
            p_count += plants
                .in_bucket(bx, bz)
                .filter(|p| p.kind() == PlantKind::Tree)
                .count();
            r_count += rocks
                .in_bucket(bx, bz)
                .filter(|r| r.radius >= MIN_HORIZON_ROCK_RADIUS_M)
                .count();
        }
    }
    (p_count, r_count)
}

/// Construit le maillage d'horizon d'une super-cellule 128 × 128 m.
fn build_super_cell_mesh(
    field: &HeightField,
    plants: &Vegetation,
    rocks: &RockField,
    grid: &SpatialGrid,
    sx: usize,
    sz: usize,
) -> Option<(Mesh, usize, usize)> {
    let biomes = field.config().biomes;
    let side = grid.side();
    let mut b = MeshBuilder::default();
    let (mut p_count, mut r_count) = (0usize, 0usize);

    for dz in 0..BUCKETS_PER_SUPER {
        let bz = sz * BUCKETS_PER_SUPER + dz;
        if bz >= side {
            continue;
        }
        for dx in 0..BUCKETS_PER_SUPER {
            let bx = sx * BUCKETS_PER_SUPER + dx;
            if bx >= side {
                continue;
            }
            for plant in plants.in_bucket(bx, bz) {
                if plant.kind() != PlantKind::Tree {
                    continue;
                }
                p_count += 1;
                let rgb = plant_rgb(plant, biomes);
                let (h, r) = (plant.height, plant.crown_radius);
                match plant.species {
                    Species::Conifer | Species::SnowyConifer => {
                        let base_y = plant.base + h * 0.16;
                        b.add_conifer(
                            Vec3::new(plant.x, base_y, plant.z),
                            r * 1.05,
                            h * 0.88,
                            rgb,
                            plant.yaw,
                        );
                    }
                    Species::Broadleaf | Species::Willow => {
                        let crown_h = h * 0.72;
                        let center = Vec3::new(plant.x, plant.base + h - crown_h * 0.5, plant.z);
                        b.add_canopy(center, r * 1.08, crown_h * 0.52, r * 1.08, rgb, plant.yaw);
                    }
                    Species::DeadTree | Species::Cactus => {
                        b.add_conifer(
                            Vec3::new(plant.x, plant.base, plant.z),
                            r * 0.55,
                            h,
                            rgb,
                            plant.yaw,
                        );
                    }
                    Species::Bush | Species::DryShrub | Species::Reeds => {}
                }
            }
            for rock in rocks.in_bucket(bx, bz) {
                if rock.radius < MIN_HORIZON_ROCK_RADIUS_M {
                    continue;
                }
                r_count += 1;
                let he = rock.half_extents();
                let rgb = rock_rgb(field, rock.x, rock.z);
                b.add_canopy(rock.center(), he.x, he.y, he.z, rgb, rock.yaw);
            }
        }
    }

    (!b.is_empty()).then(|| (b.build(), p_count, r_count))
}

/// Couleur de famille d'une silhouette d'usine lointaine.
fn building_landmark_rgb(kind: BuildingKind) -> (f32, f32, f32) {
    match kind {
        BuildingKind::Extractor => (0.88, 0.47, 0.13),
        BuildingKind::Generator
        | BuildingKind::BiomassBurner
        | BuildingKind::CoalGenerator
        | BuildingKind::AccumulatorBank
        | BuildingKind::Pole => (0.42, 0.34, 0.70),
        BuildingKind::Hub => (0.92, 0.88, 0.78),
        BuildingKind::Storage
        | BuildingKind::Splitter
        | BuildingKind::SmartSplitter
        | BuildingKind::Merger
        | BuildingKind::Workbench => (0.58, 0.46, 0.32),
        BuildingKind::WaterIntake
        | BuildingKind::AirIntake
        | BuildingKind::HeliumWell
        | BuildingKind::FluidReservoir => (0.76, 0.82, 0.84),
        BuildingKind::SurveyStation => (0.24, 0.62, 0.78),
        BuildingKind::Foundation => (0.64, 0.64, 0.61),
        _ => (0.60, 0.29, 0.20),
    }
}

/// Ajoute la silhouette reconnaissable (corps + cheminée/tour) d'un bâtiment lointain.
fn push_building_landmark(b: &mut MeshBuilder, placed: &PlacedBuilding) {
    if matches!(placed.kind, BuildingKind::Pole | BuildingKind::Foundation) {
        return;
    }
    let d = placement::dims(placed.kind);
    let rgb = building_landmark_rgb(placed.kind);
    let body_h = (d.height * 0.65).max(1.0);
    let yaw = f32::from(placed.rotation) * std::f32::consts::FRAC_PI_2;
    let base = Vec3::new(placed.x, placed.base_y, placed.z);
    b.add_box(
        base + Vec3::Y * (body_h * 0.5),
        Vec3::new(d.half * 0.9, body_h * 0.5, d.half * 0.9),
        yaw,
        rgb,
    );
    // Repères verticaux caractéristiques (cheminées, tours, flèche du Hub).
    match placed.kind {
        BuildingKind::Furnace
        | BuildingKind::Foundry
        | BuildingKind::CoalGenerator
        | BuildingKind::BiomassBurner => {
            let stack_h = d.height + 0.6;
            b.add_box(
                base + Vec3::Y * (stack_h * 0.5),
                Vec3::new(0.32, stack_h * 0.5, 0.32),
                yaw,
                (0.45, 0.46, 0.48),
            );
        }
        BuildingKind::Refinery | BuildingKind::HeliumWell => {
            b.add_box(
                base + Vec3::Y * (d.height * 0.55),
                Vec3::new(0.55, d.height * 0.55, 0.55),
                yaw,
                (0.82, 0.86, 0.88),
            );
        }
        BuildingKind::Hub => {
            b.add_box(
                base + Vec3::Y * (d.height * 0.55),
                Vec3::new(0.48, d.height * 0.55, 0.48),
                yaw,
                (0.92, 0.72, 0.26),
            );
        }
        BuildingKind::Hangar => {
            b.add_box(
                base + Vec3::Y * (d.height * 0.55),
                Vec3::new(1.15, d.height * 0.48, 0.95),
                yaw,
                (0.24, 0.34, 0.50),
            );
        }
        _ => {}
    }
}

/// Met à jour les forêts/rochers d'horizon et les silhouettes d'usines distantes.
#[allow(clippy::too_many_arguments)]
pub(super) fn stream_horizon(
    player: Single<&Transform, With<Player>>,
    terrain: Res<Terrain>,
    plants: Res<Plants>,
    rocks: Res<Rocks>,
    buildings: Res<Buildings>,
    settings: Res<Settings>,
    mut state: ResMut<HorizonState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let material = state
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.94,
                ..default()
            })
        })
        .clone();

    let p = player.translation;
    let grid = SpatialGrid::new(terrain.0.config().size_m);
    let super_side = grid.side().div_ceil(BUCKETS_PER_SUPER);
    let near = prop_radius(&settings);
    let inner_load = (near - BUCKET_M * 0.5).max(0.0);
    let inner_unload = (near - BUCKET_M).max(0.0);

    let super_dist = |(sx, sz): (usize, usize)| {
        let (x0, z0) = grid.bucket_corner(sx * BUCKETS_PER_SUPER, sz * BUCKETS_PER_SUPER);
        let dx = (x0 - p.x).max(p.x - x0 - SUPER_M).max(0.0);
        let dz = (z0 - p.z).max(p.z - z0 - SUPER_M).max(0.0);
        dx.hypot(dz)
    };

    // 1. Décharge les super-cellules trop proches (prises en charge en détail) ou trop loin,
    //    et invalide celles dont le nombre de plantes/rochers a changé (récolte / construction).
    let check_dirty = plants.is_changed() || rocks.is_changed();
    let stale: Vec<(usize, usize)> = state
        .cells
        .iter()
        .filter_map(|(&cell, &(_, prev_p, prev_r))| {
            let d = super_dist(cell);
            if d < inner_unload || d > HORIZON_UNLOAD_M {
                return Some(cell);
            }
            if check_dirty {
                let (cur_p, cur_r) = count_super_cell(&plants.0, &rocks.0, &grid, cell.0, cell.1);
                if (cur_p, cur_r) != (prev_p, prev_r) {
                    return Some(cell);
                }
            }
            None
        })
        .collect();
    for cell in stale {
        if let Some((entity, _, _)) = state.cells.remove(&cell) {
            commands.entity(entity).despawn();
        }
    }

    // 2. Charge les super-cellules manquantes dans l'anneau d'horizon (les plus proches d'abord).
    let (cx, cz) = grid.bucket_of(p.x, p.z);
    let (scx, scz) = (cx / BUCKETS_PER_SUPER, cz / BUCKETS_PER_SUPER);
    let reach = (HORIZON_RADIUS_M / SUPER_M).ceil() as usize + 1;
    let mut wanted: Vec<((usize, usize), f32)> = (scz.saturating_sub(reach)
        ..=(scz + reach).min(super_side - 1))
        .flat_map(|sz| {
            (scx.saturating_sub(reach)..=(scx + reach).min(super_side - 1))
                .map(move |sx| (sx, sz))
        })
        .filter(|cell| !state.cells.contains_key(cell))
        .map(|cell| (cell, super_dist(cell)))
        .filter(|&(_, d)| d >= inner_load && d <= HORIZON_RADIUS_M)
        .collect();
    wanted.sort_by(|a, b| a.1.total_cmp(&b.1));

    let budget = if state.cells.is_empty() {
        usize::MAX
    } else {
        SUPER_CELLS_PER_FRAME
    };
    for &(cell, _) in wanted.iter().take(budget) {
        if let Some((mesh, p_count, r_count)) =
            build_super_cell_mesh(&terrain.0, &plants.0, &rocks.0, &grid, cell.0, cell.1)
        {
            let entity = commands
                .spawn((
                    Name::new(format!("Horizon ({}, {})", cell.0, cell.1)),
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    NotShadowCaster,
                ))
                .id();
            state.cells.insert(cell, (entity, p_count, r_count));
        }
    }

    // 3. Silhouettes d'usines distantes (reconstruites seulement si le joueur change de
    //    case de 32 m, si les bâtiments changent ou si la portée change).
    let fkey = (
        buildings.0.iter().count(),
        (p.x / 32.0).floor() as i32,
        (p.z / 32.0).floor() as i32,
        settings.view_distance_m,
    );
    if state.factory_key != Some(fkey) || buildings.is_changed() {
        state.factory_key = Some(fkey);
        if let Some(old) = state.factory_entity.take() {
            commands.entity(old).despawn();
        }
        let min_d = settings.view_distance_m as f32;
        let max_d = HORIZON_RADIUS_M;
        let mut fb = MeshBuilder::default();
        for (_, placed) in buildings.0.iter() {
            let d = Vec2::new(placed.x - p.x, placed.z - p.z).length();
            if d >= min_d && d <= max_d {
                push_building_landmark(&mut fb, placed);
            }
        }
        if !fb.is_empty() {
            let entity = commands
                .spawn((
                    Name::new("Usines à l'horizon"),
                    Mesh3d(meshes.add(fb.build())),
                    MeshMaterial3d(material),
                    NotShadowCaster,
                ))
                .id();
            state.factory_entity = Some(entity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::deposits::DepositField;
    use crate::world::generation::{WorldGenConfig, WorldSeed};
    use crate::world::rocks::RockConfig;
    use crate::world::vegetation::VegetationConfig;

    #[test]
    fn horizon_super_cell_drops_harvested_trees() {
        let seed = WorldSeed(42);
        let config = WorldGenConfig {
            size_m: 512,
            biomes: true,
            ..WorldGenConfig::default()
        };
        let field = HeightField::generate(seed, &config);
        let rocks = RockField::generate(seed, &field, &RockConfig::default());
        let deposits = DepositField::generate_world(seed, &field, &rocks);
        let mut plants =
            Vegetation::generate(seed, &field, &rocks, &deposits, &VegetationConfig::default());
        let grid = SpatialGrid::new(config.size_m);

        // Trouve une super-cellule qui contient au moins un arbre.
        let tree = plants
            .all()
            .iter()
            .find(|p| p.kind() == PlantKind::Tree)
            .expect("au moins un arbre sur la carte")
            .clone();
        let (bx, bz) = grid.bucket_of(tree.x, tree.z);
        let (sx, sz) = (bx / BUCKETS_PER_SUPER, bz / BUCKETS_PER_SUPER);

        let (before_p, _) = count_super_cell(&plants, &rocks, &grid, sx, sz);
        assert!(before_p >= 1);
        assert!(build_super_cell_mesh(&field, &plants, &rocks, &grid, sx, sz).is_some());

        // Récolter l'arbre fait baisser le compte de la super-cellule (déclenche son rebuild).
        assert!(plants.harvest(tree.id).is_some());
        let (after_p, _) = count_super_cell(&plants, &rocks, &grid, sx, sz);
        assert_eq!(after_p, before_p - 1);
    }

    #[test]
    fn factory_landmark_mesh_includes_tall_chimneys() {
        let mut b = MeshBuilder::default();
        let furnace = PlacedBuilding {
            kind: BuildingKind::Furnace,
            x: 300.0,
            z: 0.0,
            base_y: 10.0,
            foundation_bottom: 9.0,
            rotation: 0,
        };
        push_building_landmark(&mut b, &furnace);
        assert!(!b.is_empty());
        assert!(b.positions.iter().any(|p| p[1] > 13.0));
    }
}
