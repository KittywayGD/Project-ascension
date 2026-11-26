//! Monde : génération déterministe (Rust pur) et présentation Bevy (terrain, eau, lumière).
//!
//! L'affichage suit le joueur : le terrain est un quadtree de tuiles (fines près de lui,
//! grossières au loin) et les rochers, plantes et gisements ne sont créés que dans un
//! rayon autour de lui. Les **données** du monde, elles, sont complètes et ne bougent pas.

pub mod biome;
pub mod decor;
pub mod deposits;
pub mod generation;
pub mod grass;
pub mod mood;
pub mod noise;
pub mod rocks;
pub mod sky;
pub mod spatial;
pub mod terrain;
pub mod vegetation;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use bevy::prelude::*;

use crate::game::{Screen, WorldSetup, reset};
use crate::player::Player;
use crate::settings::Settings;

use biome::Biome;
use deposits::{DepositField, ResourceKind};
use generation::{HeightField, WORLDGEN_VERSION, WorldGenConfig, WorldSeed};
use noise::SplitMix64;
use rocks::{Rock, RockConfig, RockField, RockId};
use spatial::{BUCKET_M, SpatialGrid};
use terrain::{TerrainTile, build_chunk_mesh, chunk_origin, select_tiles};
use vegetation::{Plant, PlantId, PlantKind, Species, Vegetation, VegetationConfig};

/// Paramètres du monde choisis au lancement (seed en argument, configuration par défaut).
#[derive(Resource, Debug, Clone)]
pub struct WorldParams {
    pub seed: WorldSeed,
    pub config: WorldGenConfig,
}

/// Heightmap du monde courant, partagée par le rendu et le déplacement du joueur.
#[derive(Resource, Debug)]
pub struct Terrain(pub HeightField);

/// Rochers destructibles du monde courant (données de jeu, indépendantes des entités).
#[derive(Resource, Debug)]
pub struct Rocks(pub RockField);

/// Gisements du monde courant (réserves infinies).
#[derive(Resource, Debug)]
pub struct Deposits(pub DepositField);

/// Végétation du monde courant : arbres et buissons à récolter (biomasse).
#[derive(Resource, Debug)]
pub struct Plants(pub Vegetation);

/// Entités affichées d'une plante : la racine (à supprimer) et le feuillage (surligné).
#[derive(Debug, Clone, Copy)]
pub struct PlantEntity {
    pub root: Entity,
    pub crown: Entity,
}

/// Correspondance plante → entités affichées.
#[derive(Resource, Debug, Default)]
pub struct PlantEntities(pub HashMap<PlantId, PlantEntity>);

/// Matériaux du feuillage : normal (plusieurs teintes par espèce) et surligné quand il est
/// visé.
#[derive(Resource, Debug)]
pub struct PlantMaterials {
    /// Dans l'ordre de `Species::ALL`.
    leaves: Vec<Vec<Handle<StandardMaterial>>>,
    pub highlighted: Handle<StandardMaterial>,
}

impl PlantMaterials {
    /// Feuillage normal d'une plante.
    pub fn leaves(&self, plant: &Plant) -> &Handle<StandardMaterial> {
        let shades = &self.leaves[plant.species as usize];
        &shades[plant.id.0 as usize % shades.len()]
    }
}

/// Correspondance rocher → entité affichée (les entités ne sont pas des identifiants stables).
#[derive(Resource, Debug, Default)]
pub struct RockEntities(pub HashMap<RockId, Entity>);

/// Matériaux des rochers : normal et surligné quand il est visé.
#[derive(Resource, Debug)]
pub struct RockMaterials {
    /// Dans l'ordre de `Biome::ALL`, puis le rocher d'un monde sans biomes.
    normal: Vec<Handle<StandardMaterial>>,
    pub highlighted: Handle<StandardMaterial>,
}

impl RockMaterials {
    /// Roche du biome où se trouve le rocher.
    pub fn normal(&self, field: &HeightField, rock: &Rock) -> &Handle<StandardMaterial> {
        let biome = field.biome_at(rock.x, rock.z);
        &self.normal[biome.map_or(Biome::COUNT, |b| b as usize)]
    }
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((sky::SkyPlugin, mood::MoodPlugin))
            .init_resource::<StreamedWorld>()
            .init_resource::<grass::GrassCells>()
            // La heightmap existe avant que le joueur ne cherche son point d'apparition.
            .add_systems(
                OnEnter(Screen::InGame),
                generate_world.in_set(WorldSetup::Generate),
            )
            .add_systems(
                OnEnter(Screen::InGame),
                (setup_world_display, spawn_water).in_set(WorldSetup::Spawn),
            )
            .add_systems(
                Update,
                (stream_terrain, stream_props, grass::stream_grass)
                    .run_if(in_state(Screen::InGame)),
            )
            .add_systems(
                OnExit(Screen::InGame),
                (reset::<StreamedWorld>, reset::<grass::GrassCells>),
            );
    }
}

/// Ce qui est affiché du monde autour du joueur (le reste n'existe qu'en données).
#[derive(Resource, Debug, Default)]
pub struct StreamedWorld {
    /// Tuiles de terrain affichées.
    tiles: HashMap<TerrainTile, Entity>,
    /// Case du joueur (pas de 16 m) au dernier choix des tuiles.
    tiles_center: Option<(i32, i32)>,
    /// Tuiles voulues pour cette position.
    wanted_tiles: Vec<TerrainTile>,
    /// Cases de carte dont les rochers, plantes et gisements sont affichés.
    cells: HashMap<(usize, usize), Entity>,
}

impl StreamedWorld {
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }
}

/// Racine des objets affichés d'une case de carte (rochers, plantes, pépites).
#[derive(Component, Debug)]
struct PropCell;

/// Maillages et matériaux partagés par tous les objets du décor.
#[derive(Resource, Debug)]
struct PropAssets {
    terrain: Handle<StandardMaterial>,
    rock: Handle<Mesh>,
    round: Handle<Mesh>,
    cone: Handle<Mesh>,
    trunk: Handle<Mesh>,
    cactus: Handle<Mesh>,
    dead_tree: Handle<Mesh>,
    reeds: Handle<Mesh>,
    bark: Handle<StandardMaterial>,
    nugget: Handle<Mesh>,
    /// Matériau des pépites, dans l'ordre de `ResourceKind::ALL`.
    ores: Vec<Handle<StandardMaterial>>,
}

fn generate_world(mut commands: Commands, params: Res<WorldParams>) {
    let start = Instant::now();
    let field = HeightField::generate(params.seed, &params.config);
    let rocks = RockField::generate(params.seed, &field, &RockConfig::default());
    let deposits = DepositField::generate_world(params.seed, &field, &rocks);
    let plants = Vegetation::generate(
        params.seed,
        &field,
        &rocks,
        &deposits,
        &VegetationConfig::default(),
    );
    info!(
        "Monde généré : seed {} · {} × {} m · gen v{} · empreinte {:016x} · {} rochers (empreinte {:016x}) · {:.0} ms",
        params.seed.0,
        params.config.size_m,
        params.config.size_m,
        WORLDGEN_VERSION.0,
        field.checksum(),
        rocks.all().len(),
        rocks.checksum(),
        start.elapsed().as_secs_f64() * 1000.0
    );
    let counts = ResourceKind::ALL
        .into_iter()
        .map(|kind| format!("{} {}", count_kind(&deposits, kind), kind.name()))
        .collect::<Vec<_>>()
        .join(", ");
    match deposits.check_quotas() {
        Ok(()) => info!(
            "Gisements : {counts} (empreinte {:016x}) · quotas OK",
            deposits.checksum()
        ),
        Err(error) => warn!("Quotas de gisements non respectés : {error}"),
    }
    info!(
        "Végétation : {} arbres, {} buissons (empreinte {:016x})",
        plants
            .all()
            .iter()
            .filter(|p| p.kind() == PlantKind::Tree)
            .count(),
        plants
            .all()
            .iter()
            .filter(|p| p.kind() == PlantKind::Bush)
            .count(),
        plants.checksum()
    );
    commands.insert_resource(Terrain(field));
    commands.insert_resource(Rocks(rocks));
    commands.insert_resource(Deposits(deposits));
    commands.insert_resource(Plants(plants));
}

fn count_kind(deposits: &DepositField, kind: ResourceKind) -> usize {
    deposits
        .all()
        .iter()
        .filter(|deposit| deposit.kind == kind)
        .count()
}

/// Temps de construction de tuiles par image une fois le monde affiché (le premier
/// affichage, lui, construit tout d'un coup).
const TILE_BUDGET: Duration = Duration::from_millis(6);
/// Cases de décor créées au plus par image.
const CELLS_PER_FRAME: usize = 6;

/// Rayon d'affichage du décor : trois fois la distance d'affichage des bâtiments,
/// pour que forêts et rochers ne disparaissent pas juste derrière les usines.
fn prop_radius(settings: &Settings) -> f32 {
    (settings.view_distance_m as f32 * 3.0).clamp(300.0, 900.0)
}

/// Maillages et matériaux du décor ; l'affichage lui-même suit le joueur.
fn setup_world_display(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    terrain: Res<Terrain>,
) {
    // Les mondes sans biomes gardent leur décor d'origine.
    let biomes = terrain.0.config().biomes;
    let faceted = |mesh: Mesh| mesh.with_duplicated_vertices().with_computed_flat_normals();
    let matte = |color: Color| StandardMaterial {
        base_color: color,
        perceptual_roughness: 0.95,
        ..default()
    };

    // Rochers : icosphère peu subdivisée + normales plates, aspect taillé.
    let rock = meshes.add(faceted(
        Sphere::new(1.0).mesh().ico(1).expect("icosphère valide"),
    ));
    commands.insert_resource(RockMaterials {
        normal: Biome::ALL
            .into_iter()
            .map(|biome| match biome {
                Biome::Meadow => Color::srgb(0.52, 0.50, 0.47),
                Biome::Forest => Color::srgb(0.42, 0.44, 0.38),
                Biome::Badlands => Color::srgb(0.66, 0.38, 0.25),
                Biome::Marsh => Color::srgb(0.33, 0.33, 0.28),
                Biome::Mountains => Color::srgb(0.50, 0.50, 0.53),
            })
            .chain([Color::srgb(0.52, 0.50, 0.47)])
            .map(|color| {
                materials.add(StandardMaterial {
                    base_color: color,
                    perceptual_roughness: 0.9,
                    ..default()
                })
            })
            .collect(),
        highlighted: materials.add(StandardMaterial {
            base_color: Color::srgb(0.62, 0.58, 0.50),
            emissive: LinearRgba::rgb(0.25, 0.18, 0.05) * sky::GLOW,
            perceptual_roughness: 0.9,
            ..default()
        }),
    });

    // Plantes : tronc + feuillage rond ou conique.
    commands.insert_resource(PlantMaterials {
        leaves: Species::ALL
            .into_iter()
            .map(|species| {
                leaf_shades(species, biomes)
                    .iter()
                    .map(|&(r, g, b)| materials.add(matte(Color::srgb(r, g, b))))
                    .collect()
            })
            .collect(),
        highlighted: materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.68, 0.30),
            emissive: LinearRgba::rgb(0.10, 0.22, 0.04) * sky::GLOW,
            perceptual_roughness: 0.9,
            ..default()
        }),
    });

    // Gisements : pépites colorées selon la ressource.
    let mut ore = |color: Color, glow: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: color,
            emissive: glow * sky::GLOW,
            metallic: 0.4,
            perceptual_roughness: 0.5,
            ..default()
        })
    };
    let ores = ResourceKind::ALL
        .into_iter()
        .map(|kind| match kind {
            ResourceKind::Iron => ore(
                Color::srgb(0.55, 0.25, 0.16),
                LinearRgba::rgb(0.12, 0.03, 0.01),
            ),
            ResourceKind::Copper => ore(
                Color::srgb(0.85, 0.50, 0.22),
                LinearRgba::rgb(0.15, 0.07, 0.02),
            ),
            ResourceKind::Gold => ore(
                Color::srgb(0.92, 0.75, 0.24),
                LinearRgba::rgb(0.18, 0.12, 0.02),
            ),
            ResourceKind::Stone => ore(
                Color::srgb(0.48, 0.49, 0.48),
                LinearRgba::rgb(0.04, 0.04, 0.04),
            ),
            ResourceKind::Coal => ore(
                Color::srgb(0.17, 0.18, 0.19),
                LinearRgba::rgb(0.015, 0.015, 0.018),
            ),
            ResourceKind::Oil => ore(
                Color::srgb(0.11, 0.075, 0.055),
                LinearRgba::rgb(0.025, 0.012, 0.006),
            ),
            ResourceKind::Uranium => ore(
                Color::srgb(0.32, 0.72, 0.28),
                LinearRgba::rgb(0.08, 0.24, 0.04),
            ),
            ResourceKind::Quartz => ore(
                Color::srgb(0.88, 0.86, 0.94),
                LinearRgba::rgb(0.108, 0.104, 0.124),
            ),
            ResourceKind::Limestone => ore(
                Color::srgb(0.84, 0.79, 0.64),
                LinearRgba::rgb(0.099, 0.087, 0.057),
            ),
            ResourceKind::Clay => ore(
                Color::srgb(0.60, 0.50, 0.44),
                LinearRgba::rgb(0.050, 0.035, 0.027),
            ),
            ResourceKind::Bauxite => ore(
                Color::srgb(0.76, 0.27, 0.22),
                LinearRgba::rgb(0.081, 0.010, 0.007),
            ),
            ResourceKind::Cassiterite => ore(
                Color::srgb(0.30, 0.20, 0.15),
                LinearRgba::rgb(0.013, 0.006, 0.003),
            ),
            ResourceKind::RockSalt => ore(
                Color::srgb(0.95, 0.72, 0.70),
                LinearRgba::rgb(0.126, 0.073, 0.069),
            ),
            ResourceKind::Graphite => ore(
                Color::srgb(0.33, 0.35, 0.42),
                LinearRgba::rgb(0.015, 0.017, 0.025),
            ),
            ResourceKind::Magnesite => ore(
                Color::srgb(0.76, 0.88, 0.74),
                LinearRgba::rgb(0.081, 0.108, 0.077),
            ),
        })
        .collect();

    commands.insert_resource(PropAssets {
        // Couleur blanche : la teinte du sol vient des couleurs de sommets (altitude, pente).
        terrain: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.95,
            ..default()
        }),
        rock,
        round: meshes.add(if biomes {
            sunlit(faceted(cluster_mesh()))
        } else {
            faceted(Sphere::new(1.0).mesh().ico(1).expect("icosphère valide"))
        }),
        cone: meshes.add(if biomes {
            sunlit(faceted(tiered_cone_mesh()))
        } else {
            faceted(Cone::new(1.0, 1.0).mesh().resolution(7).build())
        }),
        trunk: meshes.add(Cylinder::new(1.0, 1.0).mesh().resolution(6).build()),
        cactus: meshes.add(sunlit(faceted(cactus_mesh()))),
        dead_tree: meshes.add(sunlit(faceted(dead_tree_mesh()))),
        reeds: meshes.add(sunlit(faceted(reeds_mesh()))),
        bark: materials.add(matte(Color::srgb(0.36, 0.25, 0.16))),
        nugget: meshes.add(faceted(
            Sphere::new(1.0).mesh().ico(0).expect("icosphère valide"),
        )),
        ores,
    });
    commands.insert_resource(RockEntities::default());
    commands.insert_resource(PlantEntities::default());
}

/// Choisit les tuiles de terrain autour du joueur et construit celles qui manquent.
/// Les anciennes tuiles restent affichées tant que leurs remplaçantes ne sont pas
/// toutes prêtes : le sol ne se troue jamais.
fn stream_terrain(
    player: Single<&Transform, With<Player>>,
    terrain: Res<Terrain>,
    assets: Res<PropAssets>,
    mut streamed: ResMut<StreamedWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let field = &terrain.0;
    let p = player.translation;
    let center = ((p.x / 16.0).floor() as i32, (p.z / 16.0).floor() as i32);
    if streamed.tiles_center != Some(center) {
        streamed.tiles_center = Some(center);
        streamed.wanted_tiles = select_tiles(field, p.x, p.z);
    }

    let first_display = streamed.tiles.is_empty();
    let start = Instant::now();
    let mut missing = false;
    for tile in streamed.wanted_tiles.clone() {
        if streamed.tiles.contains_key(&tile) {
            continue;
        }
        if !first_display && start.elapsed() > TILE_BUDGET {
            missing = true;
            break;
        }
        let entity = commands
            .spawn((
                Name::new(format!("Terrain {}:({}, {})", tile.level, tile.x, tile.z)),
                tile,
                Mesh3d(meshes.add(build_chunk_mesh(field, tile))),
                MeshMaterial3d(assets.terrain.clone()),
                Transform::from_translation(chunk_origin(field, tile)),
            ))
            .id();
        streamed.tiles.insert(tile, entity);
    }
    if first_display {
        info!(
            "{} tuiles de terrain maillées en {:.0} ms",
            streamed.tiles.len(),
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    if missing {
        return;
    }
    let wanted: HashSet<TerrainTile> = streamed.wanted_tiles.iter().copied().collect();
    let stale: Vec<TerrainTile> = streamed
        .tiles
        .keys()
        .filter(|tile| !wanted.contains(tile))
        .copied()
        .collect();
    for tile in stale {
        if let Some(entity) = streamed.tiles.remove(&tile) {
            commands.entity(entity).despawn();
        }
    }
}

/// Affiche les rochers, plantes et gisements des cases proches du joueur et retire ceux
/// des cases lointaines. Les données ne sont jamais touchées.
fn stream_props(
    player: Single<&Transform, With<Player>>,
    settings: Res<Settings>,
    terrain: Res<Terrain>,
    rocks: Res<Rocks>,
    plants: Res<Plants>,
    deposits: Res<Deposits>,
    assets: Res<PropAssets>,
    rock_materials: Res<RockMaterials>,
    plant_materials: Res<PlantMaterials>,
    mut rock_entities: ResMut<RockEntities>,
    mut plant_entities: ResMut<PlantEntities>,
    mut streamed: ResMut<StreamedWorld>,
    mut commands: Commands,
) {
    let p = player.translation;
    let grid = SpatialGrid::new(terrain.0.config().size_m);
    let load = prop_radius(&settings);
    let unload = load + BUCKET_M;
    // Distance du joueur à la case la plus proche de son bord.
    let distance = |(bx, bz): (usize, usize)| {
        let (x0, z0) = grid.bucket_corner(bx, bz);
        let dx = (x0 - p.x).max(p.x - x0 - BUCKET_M).max(0.0);
        let dz = (z0 - p.z).max(p.z - z0 - BUCKET_M).max(0.0);
        dx.hypot(dz)
    };

    let stale: Vec<(usize, usize)> = streamed
        .cells
        .keys()
        .filter(|&&cell| distance(cell) > unload)
        .copied()
        .collect();
    for cell in stale {
        if let Some(root) = streamed.cells.remove(&cell) {
            commands.entity(root).despawn();
        }
        for rock in rocks.0.in_bucket(cell.0, cell.1) {
            rock_entities.0.remove(&rock.id);
        }
        for plant in plants.0.in_bucket(cell.0, cell.1) {
            plant_entities.0.remove(&plant.id);
        }
    }

    // Les cases les plus proches d'abord.
    let (cx, cz) = grid.bucket_of(p.x, p.z);
    let reach = (load / BUCKET_M).ceil() as usize + 1;
    let mut wanted: Vec<((usize, usize), f32)> = (cz.saturating_sub(reach)
        ..=(cz + reach).min(grid.side() - 1))
        .flat_map(|bz| {
            (cx.saturating_sub(reach)..=(cx + reach).min(grid.side() - 1)).map(move |bx| (bx, bz))
        })
        .filter(|cell| !streamed.cells.contains_key(cell))
        .map(|cell| (cell, distance(cell)))
        .filter(|&(_, d)| d <= load)
        .collect();
    wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let budget = if streamed.cells.is_empty() {
        usize::MAX
    } else {
        CELLS_PER_FRAME
    };
    for &(cell, _) in wanted.iter().take(budget) {
        let root = commands
            .spawn((
                Name::new(format!("Décor ({}, {})", cell.0, cell.1)),
                PropCell,
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        for rock in rocks.0.in_bucket(cell.0, cell.1) {
            let material = rock_materials.normal(&terrain.0, rock).clone();
            let entity = spawn_rock(&mut commands, root, rock, &assets, material);
            rock_entities.0.insert(rock.id, entity);
        }
        for plant in plants.0.in_bucket(cell.0, cell.1) {
            let entity = spawn_plant(&mut commands, root, plant, &assets, &plant_materials);
            plant_entities.0.insert(plant.id, entity);
        }
        for deposit in deposits.0.in_bucket(cell.0, cell.1) {
            spawn_deposit(&mut commands, root, deposit, &terrain.0, &assets);
        }
        streamed.cells.insert(cell, root);
    }
}

fn spawn_rock(
    commands: &mut Commands,
    root: Entity,
    rock: &Rock,
    assets: &PropAssets,
    material: Handle<StandardMaterial>,
) -> Entity {
    commands
        .spawn((
            Name::new(format!("Rocher #{}", rock.id.0)),
            ChildOf(root),
            Mesh3d(assets.rock.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(rock.center())
                .with_rotation(Quat::from_rotation_y(rock.yaw))
                .with_scale(rock.half_extents()),
        ))
        .id()
}

/// Teintes du feuillage. Une plante prend celle de son rang (identifiant modulo le nombre de
/// teintes) : une teinte citée une fois sur huit habille une plante sur huit.
fn leaf_shades(species: Species, biomes: bool) -> &'static [(f32, f32, f32)] {
    if !biomes {
        // Mondes d'avant les biomes : deux verts.
        return &[(0.20, 0.42, 0.18), (0.27, 0.50, 0.20)];
    }
    match species {
        // Quelques arbres dorés ou roux parmi les verts chauds.
        Species::Broadleaf => &[
            (0.30, 0.48, 0.15),
            (0.39, 0.56, 0.17),
            (0.24, 0.43, 0.15),
            (0.46, 0.58, 0.19),
            (0.34, 0.51, 0.16),
            (0.82, 0.60, 0.18),
            (0.42, 0.55, 0.17),
            (0.29, 0.47, 0.16),
            (0.78, 0.42, 0.16),
            (0.36, 0.53, 0.18),
            (0.32, 0.48, 0.14),
        ],
        Species::Bush => &[
            (0.32, 0.48, 0.16),
            (0.42, 0.54, 0.19),
            (0.26, 0.42, 0.16),
            (0.60, 0.50, 0.20),
            (0.36, 0.49, 0.17),
        ],
        Species::Conifer => &[
            (0.15, 0.35, 0.17),
            (0.20, 0.40, 0.18),
            (0.24, 0.42, 0.17),
            (0.12, 0.30, 0.16),
            (0.29, 0.42, 0.18),
        ],
        Species::SnowyConifer => &[(0.74, 0.79, 0.74), (0.60, 0.69, 0.63), (0.82, 0.84, 0.80)],
        Species::Cactus => &[(0.36, 0.48, 0.23), (0.43, 0.52, 0.27), (0.48, 0.52, 0.26)],
        Species::DeadTree => &[(0.47, 0.37, 0.27), (0.56, 0.46, 0.35)],
        Species::DryShrub => &[(0.64, 0.50, 0.23), (0.72, 0.56, 0.29), (0.58, 0.40, 0.20)],
        Species::Willow => &[
            (0.36, 0.47, 0.18),
            (0.43, 0.52, 0.20),
            (0.32, 0.43, 0.18),
            (0.56, 0.55, 0.22),
        ],
        Species::Reeds => &[(0.56, 0.55, 0.24), (0.66, 0.59, 0.29), (0.72, 0.60, 0.32)],
    }
}

/// Dégradé vertical appliqué à un feuillage : dessous à l'ombre, sommet au soleil.
fn sunlit(mesh: Mesh) -> Mesh {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh;
    };
    let (low, high) = positions.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
        (lo.min(p[1]), hi.max(p[1]))
    });
    let (shade, light) = (Vec3::new(0.62, 0.60, 0.62), Vec3::new(1.22, 1.14, 0.92));
    let colors: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let t = (p[1] - low) / (high - low).max(1e-3);
            shade.lerp(light, t).extend(1.0).to_array()
        })
        .collect();
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// Houppier fait de trois boules (une forêt en affiche des milliers), à peu près inscrit dans une sphère de rayon 1.
fn cluster_mesh() -> Mesh {
    let ball = |x: f32, y: f32, z: f32, r: f32| {
        Sphere::new(r)
            .mesh()
            .ico(1)
            .expect("icosphère valide")
            .transformed_by(Transform::from_xyz(x, y, z))
    };
    merged([
        ball(0.0, 0.26, 0.0, 0.74),
        ball(0.36, -0.26, 0.20, 0.64),
        ball(-0.34, -0.30, -0.16, 0.66),
    ])
}

/// Conifère à trois étages, de hauteur 1 centrée et de rayon 1.
fn tiered_cone_mesh() -> Mesh {
    let tier = |y: f32, r: f32, h: f32| {
        Mesh::from(Cone::new(r, h).mesh().resolution(8)).transformed_by(
            Transform::from_xyz(0.0, y - 0.5 + h / 2.0, 0.0)
                .with_rotation(Quat::from_rotation_y(y * 2.0)),
        )
    };
    merged([
        tier(0.0, 1.0, 0.50),
        tier(0.26, 0.76, 0.44),
        tier(0.54, 0.50, 0.46),
    ])
}

/// Assemble des morceaux en un seul maillage (mêmes attributs : primitives de Bevy).
fn merged(parts: impl IntoIterator<Item = Mesh>) -> Mesh {
    parts
        .into_iter()
        .reduce(|mut whole, part| {
            whole.merge(&part).expect("primitives compatibles");
            whole
        })
        .expect("au moins un morceau")
}

/// Cactus candélabre, de hauteur 1 et de rayon 1.
fn cactus_mesh() -> Mesh {
    let column = |x: f32, from: f32, to: f32, r: f32| {
        Mesh::from(Cylinder::new(r, to - from).mesh().resolution(7))
            .transformed_by(Transform::from_xyz(x, (from + to) / 2.0, 0.0))
    };
    let arm = |x: f32, y: f32| {
        Mesh::from(Cylinder::new(0.5, 1.0).mesh().resolution(6)).transformed_by(
            Transform::from_xyz(x, y, 0.0)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                // Après rotation : longueur en x, épaisseur réduite par la hauteur de la plante.
                .with_scale(Vec3::new(0.07, 0.55, 0.36)),
        )
    };
    merged([
        column(0.0, 0.0, 1.0, 0.30),
        arm(0.45, 0.40),
        column(0.72, 0.37, 0.74, 0.20),
        arm(-0.45, 0.54),
        column(-0.72, 0.51, 0.86, 0.20),
    ])
}

/// Tronc nu et quelques branches, de hauteur 1 et de rayon 1.
fn dead_tree_mesh() -> Mesh {
    let trunk = Mesh::from(Cone::new(0.17, 1.0).mesh().resolution(6))
        .transformed_by(Transform::from_xyz(0.0, 0.5, 0.0));
    let branch = |yaw: f32, y: f32, length: f32| {
        Mesh::from(Cone::new(0.07, length).mesh().resolution(5)).transformed_by(
            Transform::from_xyz(0.0, y, 0.0)
                * Transform::from_rotation(
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_z(-0.85),
                )
                * Transform::from_xyz(0.0, length / 2.0, 0.0),
        )
    };
    merged([
        trunk,
        branch(0.3, 0.42, 0.75),
        branch(2.3, 0.52, 0.62),
        branch(4.1, 0.60, 0.55),
        branch(5.4, 0.70, 0.40),
    ])
}

/// Touffe de roseaux, de hauteur 1 et de rayon 1.
fn reeds_mesh() -> Mesh {
    merged((0..9).map(|k| {
        let k = k as f32;
        // Répartition en spirale (angle d'or), tiges plus penchées vers le bord.
        let (angle, d) = (k * 2.4, (k / 9.0).sqrt() * 0.75);
        let height = 1.0 - 0.35 * (k * 0.37).fract();
        Mesh::from(Cone::new(0.07, height).mesh().resolution(4)).transformed_by(
            Transform::from_xyz(angle.cos() * d, height / 2.0, angle.sin() * d).with_rotation(
                Quat::from_axis_angle(Vec3::new(angle.sin(), 0.0, -angle.cos()), 0.15 * d),
            ),
        )
    }))
}

/// Plante : un tronc et un feuillage, ou une seule pièce (buissons, cactus, arbres morts).
fn spawn_plant(
    commands: &mut Commands,
    root: Entity,
    plant: &Plant,
    assets: &PropAssets,
    materials: &PlantMaterials,
) -> PlantEntity {
    let (h, r) = (plant.height, plant.crown_radius);
    let plant_root = commands
        .spawn((
            Name::new(format!("Plante #{}", plant.id.0)),
            ChildOf(root),
            Transform::from_xyz(plant.x, plant.base, plant.z)
                .with_rotation(Quat::from_rotation_y(plant.yaw)),
            Visibility::default(),
        ))
        .id();
    // Maillage du feuillage et part de la hauteur occupée par le tronc (0 : pas de tronc).
    let (mesh, trunk_share) = match plant.species {
        Species::Broadleaf => (&assets.round, 0.5),
        Species::Willow => (&assets.round, 0.6),
        Species::Conifer | Species::SnowyConifer => (&assets.cone, 0.3),
        Species::Bush | Species::DryShrub => (&assets.round, 0.0),
        Species::Cactus => (&assets.cactus, 0.0),
        Species::DeadTree => (&assets.dead_tree, 0.0),
        Species::Reeds => (&assets.reeds, 0.0),
    };
    let trunk_h = h * trunk_share;
    if trunk_h > 0.0 {
        let tr = plant.trunk_radius();
        commands.spawn((
            ChildOf(plant_root),
            Mesh3d(assets.trunk.clone()),
            MeshMaterial3d(assets.bark.clone()),
            Transform::from_xyz(0.0, trunk_h / 2.0, 0.0).with_scale(Vec3::new(tr, trunk_h, tr)),
        ));
    }
    let crown_h = h - trunk_h * 0.6;
    let crown_transform = match plant.species {
        // Maillages de hauteur 1 posés au sol.
        Species::Cactus | Species::DeadTree | Species::Reeds => {
            Transform::from_scale(Vec3::new(r, h, r))
        }
        // Cône de hauteur 1, centré.
        Species::Conifer | Species::SnowyConifer => {
            Transform::from_xyz(0.0, h - crown_h / 2.0, 0.0).with_scale(Vec3::new(r, crown_h, r))
        }
        // Sphère de rayon 1, centrée.
        Species::Broadleaf | Species::Willow | Species::Bush | Species::DryShrub => {
            Transform::from_xyz(0.0, h - crown_h / 2.0, 0.0).with_scale(Vec3::new(
                r,
                crown_h / 2.0,
                r,
            ))
        }
    };
    let crown = commands
        .spawn((
            ChildOf(plant_root),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(materials.leaves(plant).clone()),
            crown_transform,
        ))
        .id();
    PlantEntity {
        root: plant_root,
        crown,
    }
}

/// Amas de pépites de minerai, colorées selon la ressource. Purement visuel : pas
/// d'obstacle, la visée passe par la zone du gisement.
fn spawn_deposit(
    commands: &mut Commands,
    root: Entity,
    deposit: &deposits::Deposit,
    field: &HeightField,
    assets: &PropAssets,
) {
    let kind = ResourceKind::ALL
        .iter()
        .position(|k| *k == deposit.kind)
        .unwrap_or(0);
    let material = &assets.ores[kind];
    // Aspect seulement (pas la génération) : graine dérivée de l'identifiant.
    let mut rng = SplitMix64::new(u64::from(deposit.id.0) ^ 0x0BE5);
    let count = 6 + deposit.purity.rate_percent() / 25; // plus pur = plus de pépites
    for _ in 0..count {
        let angle = rng.next_f64() as f32 * std::f32::consts::TAU;
        let distance = rng.next_f64() as f32 * deposit.radius * 0.85;
        let size = 0.25 + rng.next_f64() as f32 * 0.4;
        let (x, z) = (
            deposit.x + angle.cos() * distance,
            deposit.z + angle.sin() * distance,
        );
        let y = field.height_at(x, z) - size * 0.3;
        commands.spawn((
            Name::new(format!("Gisement #{}", deposit.id.0)),
            ChildOf(root),
            Mesh3d(assets.nugget.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(x, y, z)
                .with_rotation(Quat::from_rotation_y(angle))
                .with_scale(Vec3::new(size, size * 0.7, size)),
        ));
    }
}

/// Mer simplifiée au niveau y = 0. Très grande (30 km) : son bord se perd dans la brume
/// et ne découpe jamais l'horizon.
fn spawn_water(
    mut commands: Commands,
    terrain: Res<Terrain>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let size = (terrain.0.config().size_m as f32 * 4.0).max(30_000.0);
    commands.spawn((
        Name::new("Mer"),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size, size))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.06, 0.24, 0.38, 0.86),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.08,
            reflectance: 0.3,
            ..default()
        })),
    ));
}
