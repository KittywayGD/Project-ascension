//! Végétation : arbres et buissons qu'on récolte à la main pour faire de la biomasse.
//!
//! Module de données (aucun ECS), sur le modèle des rochers : placement déterministe,
//! obstacles, visée et récolte. L'état persistant est l'ensemble des plantes récoltées.
//! Les plantes ne repoussent pas : la biomasse sert à démarrer, le charbon prend le relais.
//!
//! Dans les mondes à biomes (v5), chaque biome a ses espèces et sa densité.
//!
//! Le placement fait partie de `WORLDGEN_VERSION` (v4). Il est tiré **après** le relief,
//! les rochers et les gisements, avec sa propre graine : il ne déplace rien d'autre.

use std::collections::BTreeSet;

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use super::biome::Biome;
use super::deposits::DepositField;
use super::generation::{HeightField, WorldSeed};
use super::noise::{Perlin, SplitMix64};
use super::rocks::{RockField, ray_ellipsoid};
use super::spatial::SpatialGrid;
use crate::collision::Obstacle;

/// Identifiant stable d'une plante : son rang dans l'ordre de génération.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlantId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantKind {
    /// Tronc et houppier : bloque le passage, donne beaucoup de biomasse.
    Tree,
    /// Petit buisson : on passe au travers, donne un peu de biomasse.
    Bush,
}

/// Espèce : aspect, nom et biomasse. Un monde sans biomes n'a que feuillus, conifères
/// et buissons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Species {
    Broadleaf,
    Conifer,
    SnowyConifer,
    Bush,
    Cactus,
    DeadTree,
    DryShrub,
    Willow,
    Reeds,
}

impl Species {
    pub const ALL: [Species; 9] = [
        Species::Broadleaf,
        Species::Conifer,
        Species::SnowyConifer,
        Species::Bush,
        Species::Cactus,
        Species::DeadTree,
        Species::DryShrub,
        Species::Willow,
        Species::Reeds,
    ];

    /// Arbre (bloque le passage) ou buisson (on passe au travers) ?
    pub fn kind(self) -> PlantKind {
        match self {
            Species::Broadleaf
            | Species::Conifer
            | Species::SnowyConifer
            | Species::Cactus
            | Species::DeadTree
            | Species::Willow => PlantKind::Tree,
            Species::Bush | Species::DryShrub | Species::Reeds => PlantKind::Bush,
        }
    }

    /// Biomasse donnée à la récolte.
    pub fn biomass(self) -> u32 {
        match self {
            Species::Broadleaf | Species::Conifer | Species::SnowyConifer | Species::Willow => 10,
            Species::Cactus => 6,
            Species::DeadTree => 5,
            Species::Bush => 4,
            Species::Reeds => 3,
            Species::DryShrub => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Species::Broadleaf => "arbre",
            Species::Conifer | Species::SnowyConifer => "conifère",
            Species::Bush => "buisson",
            Species::Cactus => "cactus",
            Species::DeadTree => "arbre mort",
            Species::DryShrub => "broussaille",
            Species::Willow => "saule",
            Species::Reeds => "roseaux",
        }
    }

    /// (hauteur, rayon du feuillage) pour une taille dans [0, 1].
    fn size(self, size: f32) -> (f32, f32) {
        match self {
            Species::Broadleaf | Species::Conifer => (4.5 + 3.5 * size, 1.4 + 0.9 * size),
            Species::SnowyConifer => (3.5 + 3.5 * size, 1.1 + 0.8 * size),
            Species::Bush => (0.8 + 0.6 * size, 0.6 + 0.5 * size),
            Species::Cactus => (1.8 + 2.4 * size, 0.6 + 0.5 * size),
            Species::DeadTree => (3.0 + 2.5 * size, 0.9 + 0.5 * size),
            Species::DryShrub => (0.5 + 0.4 * size, 0.5 + 0.4 * size),
            Species::Willow => (4.0 + 2.5 * size, 1.9 + 1.2 * size),
            Species::Reeds => (1.2 + 0.8 * size, 0.5 + 0.4 * size),
        }
    }
}

/// Végétation d'un biome.
struct BiomeFlora {
    /// Probabilité d'une plante par case, hors bosquets et dans les bosquets.
    open: f64,
    grove: f64,
    min_ground: f32,
    max_ground: f32,
    max_slope: f32,
    /// Espèces et leur part (la somme vaut 1).
    species: &'static [(f64, Species)],
}

fn flora(biome: Biome) -> BiomeFlora {
    match biome {
        Biome::Meadow => BiomeFlora {
            open: 0.05,
            grove: 0.42,
            min_ground: 1.2,
            max_ground: 70.0,
            max_slope: 0.6,
            species: &[
                (0.55, Species::Broadleaf),
                (0.07, Species::Conifer),
                (0.38, Species::Bush),
            ],
        },
        Biome::Forest => BiomeFlora {
            open: 0.55,
            grove: 0.85,
            min_ground: 1.0,
            max_ground: 95.0,
            max_slope: 0.75,
            species: &[
                (0.45, Species::Broadleaf),
                (0.33, Species::Conifer),
                (0.22, Species::Bush),
            ],
        },
        Biome::Badlands => BiomeFlora {
            open: 0.035,
            grove: 0.14,
            min_ground: 1.5,
            max_ground: 140.0,
            max_slope: 0.5,
            species: &[
                (0.34, Species::Cactus),
                (0.56, Species::DryShrub),
                (0.10, Species::DeadTree),
            ],
        },
        Biome::Marsh => BiomeFlora {
            open: 0.18,
            grove: 0.50,
            // Les roseaux poussent les pieds dans l'eau.
            min_ground: -0.35,
            max_ground: 12.0,
            max_slope: 0.6,
            species: &[
                (0.22, Species::Willow),
                (0.12, Species::DeadTree),
                (0.50, Species::Reeds),
                (0.16, Species::Bush),
            ],
        },
        Biome::Mountains => BiomeFlora {
            open: 0.10,
            grove: 0.45,
            min_ground: 1.5,
            // Plus rien au-dessus de la limite des arbres.
            max_ground: 125.0,
            max_slope: 0.85,
            species: &[
                (0.78, Species::Conifer),
                (0.14, Species::Bush),
                (0.08, Species::DeadTree),
            ],
        },
    }
}

/// Taille des arbres en forêt, par rapport aux autres biomes.
const FOREST_GROWTH: f32 = 1.5;
/// Altitude au-dessus de laquelle les conifères de montagne sont enneigés.
const SNOWY_CONIFER_M: f32 = 88.0;

/// Espèce tirée dans un biome (`roll` dans [0, 1)), selon l'altitude du sol.
fn pick_species(biome: Biome, roll: f64, ground: f32) -> Species {
    let mut left = roll;
    let mut picked = Species::Bush;
    for &(share, species) in flora(biome).species {
        picked = species;
        if left < share {
            break;
        }
        left -= share;
    }
    match picked {
        Species::Conifer if biome == Biome::Mountains && ground > SNOWY_CONIFER_M => {
            Species::SnowyConifer
        }
        // Rien d'autre que les roseaux ne pousse dans l'eau.
        other if ground < 0.15 && other != Species::Reeds => Species::Reeds,
        other => other,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plant {
    pub id: PlantId,
    pub species: Species,
    pub x: f32,
    pub z: f32,
    /// Pied de la plante (un peu sous le sol).
    pub base: f32,
    /// Hauteur totale, en mètres.
    pub height: f32,
    /// Rayon du feuillage, en mètres.
    pub crown_radius: f32,
    /// Orientation autour de Y, pour varier l'aspect, en radians.
    pub yaw: f32,
}

impl Plant {
    pub fn kind(&self) -> PlantKind {
        self.species.kind()
    }

    /// Rayon du tronc (obstacle et emprise).
    pub fn trunk_radius(&self) -> f32 {
        match self.kind() {
            PlantKind::Tree => 0.25 + 0.05 * self.height / 6.0,
            PlantKind::Bush => self.crown_radius * 0.6,
        }
    }

    /// Rayon qui gêne la pose d'un bâtiment.
    pub fn footprint_radius(&self) -> f32 {
        self.trunk_radius() + 0.3
    }

    /// Plus grand rayon horizontal de la plante (feuillage ou emprise).
    fn reach(&self) -> f32 {
        self.crown_radius.max(self.footprint_radius())
    }

    /// Enveloppe visée (ellipsoïde) : centre et demi-axes.
    fn envelope(&self) -> (Vec3, Vec3) {
        let center = Vec3::new(self.x, self.base + self.height / 2.0, self.z);
        (
            center,
            Vec3::new(self.crown_radius, self.height / 2.0, self.crown_radius),
        )
    }
}

/// Règles de placement de la végétation.
#[derive(Debug, Clone, PartialEq)]
pub struct VegetationConfig {
    /// Côté des cases de la grille (une plante au plus par case), en mètres.
    pub cell_m: f32,
    /// Probabilité d'une plante dans une case en pleine forêt…
    pub forest_chance: f64,
    /// … et en prairie.
    pub meadow_chance: f64,
    /// Taille des forêts : longueur d'onde du bruit, en mètres.
    pub forest_scale_m: f64,
    /// Part de buissons parmi les plantes.
    pub bush_share: f64,
    /// Au moins cette proportion de cases boisées autour du point d'apparition…
    pub grove_chance: f64,
    /// … entre ces deux distances (pour avoir de la biomasse sans marcher longtemps).
    pub grove_min_m: f32,
    pub grove_max_m: f32,
    /// Hauteur du sol au-dessus de la mer : ni plage ni sommets.
    pub min_ground_m: f32,
    pub max_ground_m: f32,
    /// Pente maximale (dénivelé par mètre).
    pub max_slope: f32,
    /// Distance libre autour des gisements (en plus de leur rayon) et des rochers.
    pub clearance_m: f32,
}

impl Default for VegetationConfig {
    fn default() -> Self {
        Self {
            cell_m: 7.0,
            forest_chance: 0.75,
            meadow_chance: 0.1,
            forest_scale_m: 90.0,
            bush_share: 0.35,
            grove_chance: 0.6,
            grove_min_m: 14.0,
            grove_max_m: 55.0,
            min_ground_m: 1.2,
            max_ground_m: 32.0,
            max_slope: 0.6,
            clearance_m: 4.0,
        }
    }
}

/// Toutes les plantes du monde et celles qui ont été récoltées.
#[derive(Debug, Clone, Default)]
pub struct Vegetation {
    plants: Vec<Plant>,
    harvested: BTreeSet<PlantId>,
    /// Plantes générées à la place d'un gisement ajouté plus tard : hors de l'index, elles
    /// n'existent que pour garder les identifiants des autres.
    absent: BTreeSet<PlantId>,
    /// Plantes rangées par case de carte, pour les recherches de voisinage.
    grid: SpatialGrid,
    /// Plus grand rayon horizontal d'une plante : marge des recherches.
    max_reach: f32,
}

impl Vegetation {
    pub fn generate(
        seed: WorldSeed,
        field: &HeightField,
        rocks: &RockField,
        deposits: &DepositField,
        config: &VegetationConfig,
    ) -> Self {
        let half = field.config().half_size();
        let cells = (field.config().size_m as f32 / config.cell_m) as u32;
        let spawn = field.find_spawn();
        let forest = Perlin::new(seed.0 ^ 0x7EE5_F0E5_7000_0004);
        let mut rng = SplitMix64::new(seed.0 ^ 0xB10_3A55_0000_0004);
        let mut plants = Vec::new();

        for cz in 0..cells {
            for cx in 0..cells {
                // Toujours 6 tirages par case : une règle de rejet ne décale pas les autres.
                let roll = rng.next_f64();
                let (u, v) = (rng.next_f64() as f32, rng.next_f64() as f32);
                let size = rng.next_f64() as f32;
                let species = rng.next_f64();
                let yaw = rng.next_f64() as f32 * std::f32::consts::TAU;
                // Un septième tirage, seulement dans les mondes à biomes.
                let mixing = if field.config().biomes {
                    rng.next_f64() as f32
                } else {
                    0.0
                };

                let x = (cx as f32 + u) * config.cell_m - half;
                let z = (cz as f32 + v) * config.cell_m - half;
                let woods = forest.sample(
                    f64::from(x) / config.forest_scale_m,
                    f64::from(z) / config.forest_scale_m,
                );
                // Bruit dans [-1, 1] : prairie sous -0,1, forêt dense au-dessus de 0,3.
                let density = ((woods + 0.1) / 0.4).clamp(0.0, 1.0);
                // Dans une transition, les deux végétations se mélangent case par case.
                let biome = field.biome_weights(x, z).map(|w| w.pick(mixing));
                let flora = biome.map_or(
                    BiomeFlora {
                        open: config.meadow_chance,
                        grove: config.forest_chance,
                        min_ground: config.min_ground_m,
                        max_ground: config.max_ground_m,
                        max_slope: config.max_slope,
                        species: &[],
                    },
                    flora,
                );
                let mut chance = flora.open + (flora.grove - flora.open) * density;
                let spawn_distance_sq = spawn.map_or(f32::MAX, |(sx, sz)| {
                    (x - sx) * (x - sx) + (z - sz) * (z - sz)
                });
                let (lo, hi) = (config.grove_min_m, config.grove_max_m);
                if spawn_distance_sq < lo * lo {
                    continue;
                }
                if spawn_distance_sq <= hi * hi {
                    chance = chance.max(config.grove_chance);
                }
                if roll >= chance {
                    continue;
                }

                let ground = field.height_at(x, z);
                let slope = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
                    .iter()
                    .map(|(ox, oz)| (field.height_at(x + ox, z + oz) - ground).abs())
                    .fold(0.0, f32::max);
                if !(flora.min_ground..=flora.max_ground).contains(&ground)
                    || slope > flora.max_slope
                {
                    continue;
                }
                let clear_of = |ox: f32, oz: f32, radius: f32| {
                    let min = radius + config.clearance_m;
                    (x - ox) * (x - ox) + (z - oz) * (z - oz) >= min * min
                };
                if !deposits
                    .near(x, z, config.clearance_m)
                    .filter(|d| !deposits.is_late(d))
                    .all(|d| clear_of(d.x, d.z, d.radius))
                    || !rocks
                        .candidates(x, z, config.clearance_m)
                        .all(|r| clear_of(r.x, r.z, r.radius))
                {
                    continue;
                }

                let id = PlantId(plants.len() as u32);
                let species = match biome {
                    Some(biome) => pick_species(biome, species, ground),
                    None if species < config.bush_share => Species::Bush,
                    None if id.0.is_multiple_of(3) => Species::Conifer,
                    None => Species::Broadleaf,
                };
                let (mut height, mut crown_radius) = species.size(size);
                if biome == Some(Biome::Forest) && species.kind() == PlantKind::Tree {
                    // Grands arbres, dont les houppiers se rejoignent.
                    height *= FOREST_GROWTH;
                    crown_radius *= FOREST_GROWTH;
                }
                plants.push(Plant {
                    id,
                    species,
                    x,
                    z,
                    base: ground - 0.15,
                    height,
                    crown_radius,
                    yaw,
                });
            }
        }
        let mut grid = SpatialGrid::new(field.config().size_m);
        let mut absent = BTreeSet::new();
        for plant in &plants {
            // Plante sur un gisement ajouté depuis : elle garde son identifiant (les
            // suivantes ne se décalent pas) mais n'existe plus dans le monde.
            let covered = deposits
                .near(plant.x, plant.z, config.clearance_m)
                .filter(|d| deposits.is_late(d))
                .any(|d| {
                    let min = d.radius + config.clearance_m;
                    let (dx, dz) = (plant.x - d.x, plant.z - d.z);
                    dx * dx + dz * dz < min * min
                });
            if covered {
                absent.insert(plant.id);
            } else {
                grid.insert(plant.id.0, plant.x, plant.z);
            }
        }
        let max_reach = plants.iter().map(Plant::reach).fold(0.0, f32::max);
        Self {
            plants,
            harvested: BTreeSet::new(),
            absent,
            grid,
            max_reach,
        }
    }

    /// Plantes debout dont le bord peut être à moins de `reach` de (x, z)
    /// (sur-ensemble : à filtrer avec la distance voulue).
    pub fn near(&self, x: f32, z: f32, reach: f32) -> impl Iterator<Item = &Plant> + '_ {
        self.grid
            .query(x, z, reach + self.max_reach)
            .map(|index| &self.plants[index as usize])
            .filter(|plant| !self.harvested.contains(&plant.id))
    }

    /// Plantes debout de la case de carte (bx, bz) (voir [`SpatialGrid`]).
    pub fn in_bucket(&self, bx: usize, bz: usize) -> impl Iterator<Item = &Plant> + '_ {
        self.grid
            .bucket(bx, bz)
            .iter()
            .map(|&index| &self.plants[index as usize])
            .filter(|plant| !self.harvested.contains(&plant.id))
    }

    /// Plantes debout qui touchent le rectangle donné.
    fn in_rect(
        &self,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
    ) -> impl Iterator<Item = &Plant> + '_ {
        let (cx, cz) = ((min_x + max_x) / 2.0, (min_z + max_z) / 2.0);
        let reach = (max_x - min_x).max(max_z - min_z);
        self.near(cx, cz, reach).filter(move |p| {
            let r = p.footprint_radius();
            p.x + r > min_x && p.x - r < max_x && p.z + r > min_z && p.z - r < max_z
        })
    }

    /// Toutes les plantes générées, récoltées et absentes comprises.
    pub fn all(&self) -> &[Plant] {
        &self.plants
    }

    /// Plantes encore debout.
    #[cfg(test)]
    pub fn live(&self) -> impl Iterator<Item = &Plant> {
        self.plants
            .iter()
            .filter(|plant| !self.harvested.contains(&plant.id) && !self.absent.contains(&plant.id))
    }

    pub fn live_count(&self) -> usize {
        self.plants.len() - self.harvested.union(&self.absent).count()
    }

    pub fn get(&self, id: PlantId) -> Option<&Plant> {
        self.plants.get(id.0 as usize)
    }

    /// Identifiants des plantes récoltées : c'est l'état à sauvegarder.
    pub fn harvested(&self) -> &BTreeSet<PlantId> {
        &self.harvested
    }

    /// Récolte une plante. Retourne la biomasse qu'elle donne, `None` si elle n'existe pas
    /// ou était déjà récoltée.
    pub fn harvest(&mut self, id: PlantId) -> Option<u32> {
        let biomass = self.get(id)?.species.biomass();
        self.harvested.insert(id).then_some(biomass)
    }

    /// Retire sans rien donner les plantes qui gênent une emprise rectangulaire
    /// (bâtiments posés avant la végétation, scène de démo). Retourne leur nombre.
    pub fn clear_rect(&mut self, min_x: f32, max_x: f32, min_z: f32, max_z: f32) -> usize {
        let doomed: Vec<PlantId> = self
            .in_rect(min_x, max_x, min_z, max_z)
            .map(|p| p.id)
            .collect();
        for id in &doomed {
            self.harvested.insert(*id);
        }
        doomed.len()
    }

    /// Une plante debout gêne-t-elle le rectangle donné ?
    pub fn blocks_rect(&self, min_x: f32, max_x: f32, min_z: f32, max_z: f32) -> bool {
        self.in_rect(min_x, max_x, min_z, max_z).next().is_some()
    }

    /// Troncs des arbres debout à moins de `reach` de (x, z), pour les collisions
    /// (on traverse les buissons).
    pub fn obstacles_near(
        &self,
        x: f32,
        z: f32,
        reach: f32,
    ) -> impl Iterator<Item = Obstacle> + '_ {
        self.near(x, z, reach)
            .filter(|p| p.kind() == PlantKind::Tree)
            .map(|p| Obstacle::Circle {
                x: p.x,
                z: p.z,
                radius: p.trunk_radius(),
                top: p.base + p.height,
            })
    }

    /// Première plante touchée par un rayon (`direction` normalisée).
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(PlantId, f32)> {
        self.near(origin.x, origin.z, max_distance)
            .filter_map(|p| {
                let (center, half) = p.envelope();
                ray_ellipsoid(origin, direction, center, half).map(|t| (p.id, t))
            })
            .filter(|&(_, t)| t <= max_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Empreinte de la végétation générée, pour les tests de déterminisme.
    pub fn checksum(&self) -> u64 {
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        for p in &self.plants {
            for value in [p.x, p.z, p.base, p.height, p.crown_radius, p.yaw] {
                for byte in value.to_bits().to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
                }
            }
        }
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::WorldGenConfig;
    use crate::world::rocks::RockConfig;

    fn world(seed: u64) -> (HeightField, RockField, DepositField, Vegetation) {
        let field = HeightField::generate(WorldSeed(seed), &WorldGenConfig::default());
        let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
        let deposits = DepositField::generate_industrial(WorldSeed(seed), &field, &rocks);
        let plants = Vegetation::generate(
            WorldSeed(seed),
            &field,
            &rocks,
            &deposits,
            &VegetationConfig::default(),
        );
        (field, rocks, deposits, plants)
    }

    #[test]
    fn same_seed_gives_same_vegetation() {
        let (.., a) = world(42);
        let (.., b) = world(42);
        assert_eq!(a.all(), b.all());
        assert_eq!(a.checksum(), b.checksum());
    }

    /// Seed de référence : si ce test casse, le placement de la végétation a changé.
    /// Vérifier que c'est voulu, incrémenter `WORLDGEN_VERSION`, puis mettre à jour.
    #[test]
    fn reference_seed_vegetation() {
        let (.., plants) = world(42);
        assert_eq!(
            (plants.all().len(), plants.checksum()),
            REFERENCE_VEGETATION_SEED_42
        );
    }

    /// Végétation introduite en v4.
    const REFERENCE_VEGETATION_SEED_42: (usize, u64) = (490, 8_112_904_985_896_903_925);

    /// Assez de biomasse près du point d'apparition pour démarrer, sur toutes les cartes.
    #[test]
    fn every_map_has_biomass_near_spawn() {
        for seed in 0..16 {
            let (field, _, _, plants) = world(seed);
            let (sx, sz) = field.find_spawn().unwrap();
            let near: u32 = plants
                .live()
                .filter(|p| (p.x - sx).powi(2) + (p.z - sz).powi(2) <= 50.0 * 50.0)
                .map(|p| p.species.biomass())
                .sum();
            assert!(
                near >= 100,
                "seed {seed} : {near} biomasses à moins de 50 m"
            );
            assert!(
                plants
                    .live()
                    .all(|p| (p.x - sx).powi(2) + (p.z - sz).powi(2) >= 14.0 * 14.0),
                "seed {seed} : le point d'apparition reste dégagé"
            );
        }
    }

    #[test]
    fn plants_stay_on_land_and_clear_of_deposits_and_rocks() {
        let (field, rocks, deposits, plants) = world(7);
        assert!(plants.all().len() > 300, "{} plantes", plants.all().len());
        for p in plants.all() {
            assert!(field.height_at(p.x, p.z) >= 1.2);
            for d in deposits.all() {
                assert!((p.x - d.x).hypot(p.z - d.z) >= d.radius + 4.0);
            }
            for r in rocks.all() {
                assert!((p.x - r.x).hypot(p.z - r.z) >= r.radius + 4.0);
            }
        }
    }

    /// Outil : temps et contenu de la génération complète d'une île de 8 km.
    /// `cargo test --release island_generation -- --ignored --nocapture`
    #[test]
    #[ignore = "outil manuel (plusieurs secondes)"]
    fn island_generation() {
        use crate::world::generation::ISLAND_SIZE_M;
        let config = WorldGenConfig::new_world(ISLAND_SIZE_M);
        for seed in [1, 42] {
            let t = std::time::Instant::now();
            let field = HeightField::generate(WorldSeed(seed), &config);
            let t_field = t.elapsed();
            let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
            let t_rocks = t.elapsed();
            let deposits = DepositField::generate_world(WorldSeed(seed), &field, &rocks);
            let t_deposits = t.elapsed();
            let plants = Vegetation::generate(
                WorldSeed(seed),
                &field,
                &rocks,
                &deposits,
                &VegetationConfig::default(),
            );
            let t_plants = t.elapsed();
            println!(
                "seed {seed} : relief {:?}, rochers {:?} ({}), gisements {:?} ({}, {:?}), plantes {:?} ({})",
                t_field,
                t_rocks - t_field,
                rocks.all().len(),
                t_deposits - t_rocks,
                deposits.all().len(),
                deposits.check_quotas(),
                t_plants - t_deposits,
                plants.all().len(),
            );
        }
    }

    /// v6 : les nouveaux gisements ne décalent aucune plante, mais dégagent leur place.
    #[test]
    fn late_deposits_keep_plant_identifiers() {
        for config in [
            WorldGenConfig::default(),
            WorldGenConfig::biome_island(2048),
        ] {
            let seed = WorldSeed(42);
            let field = HeightField::generate(seed, &config);
            let rocks = RockField::generate(seed, &field, &RockConfig::default());
            let before = if config.biomes {
                DepositField::generate_biomes(seed, &field, &rocks)
            } else {
                DepositField::generate_industrial(seed, &field, &rocks)
            };
            let after = DepositField::generate_world(seed, &field, &rocks);
            let grow = |deposits| {
                let rules = VegetationConfig::default();
                Vegetation::generate(seed, &field, &rocks, deposits, &rules)
            };
            let (old, new) = (grow(&before), grow(&after));
            assert_eq!(old.all(), new.all(), "mêmes plantes, mêmes identifiants");
            assert!(new.live_count() < old.live_count());
            for p in new.live() {
                for d in after.near(p.x, p.z, 4.0) {
                    assert!((p.x - d.x).hypot(p.z - d.z) >= d.radius + 3.99);
                }
            }
            let gone = old.live_count() - new.live_count();
            assert_eq!(old.live().count() - gone, new.live().count());
        }
    }

    /// Chaque biome a ses propres espèces, et de quoi démarrer autour du point d'apparition.
    #[test]
    fn each_biome_grows_its_own_species() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::biome_island(2048));
        let rocks = RockField::generate(WorldSeed(42), &field, &RockConfig::default());
        let deposits = DepositField::generate_world(WorldSeed(42), &field, &rocks);
        let plants = Vegetation::generate(
            WorldSeed(42),
            &field,
            &rocks,
            &deposits,
            &VegetationConfig::default(),
        );
        for biome in Biome::ALL {
            let mut inside = plants
                .all()
                .iter()
                .filter(|p| field.biome_weights(p.x, p.z).unwrap().of(biome) > 0.999)
                .peekable();
            assert!(inside.peek().is_some(), "{} sans plante", biome.name());
            for p in inside {
                assert!(
                    flora(biome).species.iter().any(|&(_, s)| s == p.species
                        || (s, p.species) == (Species::Conifer, Species::SnowyConifer)),
                    "{:?} en {}",
                    p.species,
                    biome.name()
                );
            }
        }
        for biome in Biome::ALL {
            let total: f64 = flora(biome).species.iter().map(|s| s.0).sum();
            assert!((total - 1.0).abs() < 1e-9, "{}", biome.name());
        }
        let (sx, sz) = field.find_spawn().unwrap();
        let near: u32 = plants
            .live()
            .filter(|p| (p.x - sx).powi(2) + (p.z - sz).powi(2) <= 50.0 * 50.0)
            .map(|p| p.species.biomass())
            .sum();
        assert!(near >= 100, "{near} biomasses près du départ");
    }

    #[test]
    fn harvesting_gives_biomass_once() {
        let (.., mut plants) = world(42);
        let tree = plants
            .all()
            .iter()
            .find(|p| p.kind() == PlantKind::Tree)
            .unwrap()
            .clone();
        let before = plants.live_count();
        assert_eq!(plants.harvest(tree.id), Some(10));
        assert_eq!(plants.harvest(tree.id), None, "déjà récolté");
        assert_eq!(plants.live_count(), before - 1);
        // Visé de face, l'arbre n'est plus là.
        let origin = Vec3::new(tree.x - 5.0, tree.base + 1.5, tree.z);
        assert!(
            plants
                .raycast(origin, Vec3::X, 10.0)
                .is_none_or(|(id, _)| id != tree.id)
        );
    }

    #[test]
    fn clearing_a_rect_removes_what_is_in_the_way() {
        let (.., mut plants) = world(42);
        let p = plants.all()[0].clone();
        assert!(plants.blocks_rect(p.x - 1.0, p.x + 1.0, p.z - 1.0, p.z + 1.0));
        assert!(plants.clear_rect(p.x - 1.0, p.x + 1.0, p.z - 1.0, p.z + 1.0) >= 1);
        assert!(!plants.blocks_rect(p.x - 1.0, p.x + 1.0, p.z - 1.0, p.z + 1.0));
        assert!(plants.harvest(p.id).is_none(), "déjà retiré");
    }
}
