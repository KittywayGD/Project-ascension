//! Gisements de ressources : **réserve infinie, débit limité**.
//!
//! Un gisement n'a pas de stock : il ne s'épuise jamais. Ce qui limite la production,
//! c'est le débit de l'extracteur posé dessus, modulé par la pureté du gisement.
//!
//! Module de données (aucun ECS). Le placement fait partie de la génération du monde :
//! mêmes règles de déterminisme que `generation.rs`, figé par `reference_seed_deposits`.

use super::biome::{Biome, BiomeWeights};
use super::generation::{HeightField, WorldSeed, square_ring};
use super::noise::SplitMix64;
use super::rocks::RockField;
use super::spatial::SpatialGrid;
use serde::{Deserialize, Serialize};

/// Part minimale de son biome là où se trouve une ressource exclusive.
const EXCLUSIVE_MIN_WEIGHT: f32 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    Iron,
    Copper,
    Gold,
    Stone,
    Coal,
    Oil,
    Uranium,
    // v6 : minerais du catalogue (`recipes.json`).
    Quartz,
    Limestone,
    Clay,
    Bauxite,
    Cassiterite,
    RockSalt,
    Graphite,
    Magnesite,
    // v7 : poche de gaz hélié (captée par le puits de gaz hélié, en conduite).
    Helium,
}

impl ResourceKind {
    pub const ALL: [ResourceKind; 16] = [
        ResourceKind::Iron,
        ResourceKind::Copper,
        ResourceKind::Gold,
        ResourceKind::Stone,
        ResourceKind::Coal,
        ResourceKind::Oil,
        ResourceKind::Uranium,
        ResourceKind::Quartz,
        ResourceKind::Limestone,
        ResourceKind::Clay,
        ResourceKind::Bauxite,
        ResourceKind::Cassiterite,
        ResourceKind::RockSalt,
        ResourceKind::Graphite,
        ResourceKind::Magnesite,
        ResourceKind::Helium,
    ];

    /// Ressources des mondes v3 à v5, placées avant les minerais du catalogue.
    const BASE: [ResourceKind; 7] = [
        ResourceKind::Iron,
        ResourceKind::Copper,
        ResourceKind::Gold,
        ResourceKind::Stone,
        ResourceKind::Coal,
        ResourceKind::Oil,
        ResourceKind::Uranium,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ResourceKind::Iron => "fer",
            ResourceKind::Copper => "cuivre",
            ResourceKind::Gold => "or",
            ResourceKind::Stone => "pierre",
            ResourceKind::Coal => "charbon",
            ResourceKind::Oil => "pétrole",
            ResourceKind::Uranium => "uranium",
            ResourceKind::Quartz => "quartz",
            ResourceKind::Limestone => "calcaire",
            ResourceKind::Clay => "argile",
            ResourceKind::Bauxite => "bauxite",
            ResourceKind::Cassiterite => "cassitérite",
            ResourceKind::RockSalt => "sel gemme",
            ResourceKind::Graphite => "graphite",
            ResourceKind::Magnesite => "magnésite",
            ResourceKind::Helium => "gaz hélié",
        }
    }

    /// « gisement de fer », « gisement d'or », « poche de gaz hélié ».
    pub fn deposit_name(self) -> String {
        if self == ResourceKind::Helium {
            return "poche de gaz hélié".into();
        }
        let name = self.name();
        let link = if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "d'"
        } else {
            "de "
        };
        format!("gisement {link}{name}")
    }

    /// Vrai pour une poche de gaz captée par un puits de gaz hélié (et non un extracteur).
    pub fn is_gas_pocket(self) -> bool {
        self == ResourceKind::Helium
    }

    /// Vrai pour les gisements solides extractibles à la main (hors pétrole et gaz).
    pub fn is_hand_mineable(self) -> bool {
        !matches!(self, ResourceKind::Oil | ResourceKind::Helium)
    }

    /// Biome hors duquel la ressource n'existe pas (mondes à biomes) ; `None` si elle se
    /// trouve partout.
    pub fn exclusive_biome(self) -> Option<Biome> {
        match self {
            ResourceKind::Gold | ResourceKind::Bauxite | ResourceKind::RockSalt => {
                Some(Biome::Badlands)
            }
            ResourceKind::Oil => Some(Biome::Marsh),
            ResourceKind::Uranium | ResourceKind::Cassiterite | ResourceKind::Graphite => {
                Some(Biome::Mountains)
            }
            ResourceKind::Magnesite => Some(Biome::Forest),
            ResourceKind::Iron
            | ResourceKind::Copper
            | ResourceKind::Stone
            | ResourceKind::Coal
            | ResourceKind::Quartz
            | ResourceKind::Limestone
            | ResourceKind::Clay
            | ResourceKind::Helium => None,
        }
    }

    /// Abondance en un lieu : part des emplacements possibles qui sont retenus. Une
    /// ressource exclusive évite les lisières de son biome.
    fn abundance(self, weights: &BiomeWeights) -> f64 {
        if let Some(only) = self.exclusive_biome() {
            return if weights.of(only) >= EXCLUSIVE_MIN_WEIGHT {
                1.0
            } else {
                0.0
            };
        }
        // Prairie, forêt, badlands, marais, montagnes.
        let by_biome = match self {
            ResourceKind::Iron => [0.9, 0.6, 1.0, 0.25, 0.9],
            ResourceKind::Copper => [0.8, 0.5, 1.0, 0.25, 0.8],
            ResourceKind::Stone => [0.6, 0.5, 0.8, 0.15, 1.0],
            ResourceKind::Coal => [0.6, 1.0, 0.3, 0.7, 0.6],
            // Filons siliceux, falaises calcaires, berges argileuses.
            ResourceKind::Quartz => [0.0, 0.6, 0.0, 0.0, 1.0],
            ResourceKind::Limestone => [0.8, 1.0, 0.0, 0.0, 0.0],
            ResourceKind::Clay => [0.5, 0.5, 0.0, 1.0, 0.0],
            // Poches de gaz hélié : évents tectoniques en badlands et montagnes.
            ResourceKind::Helium => [0.0, 0.0, 0.7, 0.0, 1.0],
            ResourceKind::Gold
            | ResourceKind::Oil
            | ResourceKind::Uranium
            | ResourceKind::Bauxite
            | ResourceKind::Cassiterite
            | ResourceKind::RockSalt
            | ResourceKind::Graphite
            | ResourceKind::Magnesite => unreachable!("ressources exclusives"),
        };
        by_biome[weights.dominant() as usize]
    }
}

/// Pureté d'un gisement : multiplie le débit de l'extracteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Purity {
    Impure,
    Normal,
    Pure,
}

impl Purity {
    /// Multiplicateur de débit, en pourcentage (entier : pas d'arrondi flottant).
    pub fn rate_percent(self) -> u32 {
        match self {
            Purity::Impure => 50,
            Purity::Normal => 100,
            Purity::Pure => 200,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Purity::Impure => "impur",
            Purity::Normal => "normal",
            Purity::Pure => "pur",
        }
    }

    /// Quantité de minerai obtenue à chaque coup de minage manuel.
    pub fn hand_mine_yield(self) -> u32 {
        match self {
            Purity::Impure => 1,
            Purity::Normal => 2,
            Purity::Pure => 3,
        }
    }
}

/// Identifiant stable d'un gisement : son rang dans l'ordre de génération.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DepositId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Deposit {
    pub id: DepositId,
    pub kind: ResourceKind,
    pub purity: Purity,
    /// Centre du gisement : c'est là que l'extracteur s'aligne.
    pub x: f32,
    pub z: f32,
    /// Rayon de la zone visible et visable, en mètres.
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DepositConfig {
    /// Nombre de gisements visés par type, dans l'ordre de `ResourceKind::ALL`.
    pub targets: Vec<(ResourceKind, u32)>,
    /// Ressources qui doivent rester accessibles sur chaque carte générée.
    pub required: Vec<ResourceKind>,
    /// Tirages essayés par type avant d'abandonner.
    pub attempts_per_kind: u32,
    pub radius_m: f32,
    /// Distance minimale aux bords de la carte.
    pub margin_m: f32,
    pub min_ground_m: f32,
    pub max_ground_m: f32,
    /// Demi-côté de l'emprise d'un extracteur, qui doit tenir sur un sol assez plat.
    pub footprint_half_m: f32,
    /// Dénivelé maximal dans l'emprise.
    pub flat_tolerance_m: f32,
    pub min_distance_same_kind_m: f32,
    pub min_distance_any_m: f32,
    /// Distance libre autour des rochers (en plus de leur rayon).
    pub rock_clearance_m: f32,
    pub spawn_clearance_m: f32,
    /// Un gisement de fer doit exister dans ce rayon autour du point d'apparition…
    pub starter_radius_m: f32,
    /// … mais pas plus près que ça.
    pub starter_min_m: f32,
}

impl Default for DepositConfig {
    fn default() -> Self {
        Self {
            targets: vec![(ResourceKind::Iron, 8), (ResourceKind::Copper, 5)],
            required: vec![ResourceKind::Iron],
            attempts_per_kind: 400,
            radius_m: 3.0,
            margin_m: 24.0,
            min_ground_m: 1.5,
            max_ground_m: 45.0,
            footprint_half_m: 1.5,
            flat_tolerance_m: 0.6,
            min_distance_same_kind_m: 70.0,
            min_distance_any_m: 30.0,
            rock_clearance_m: 3.0,
            spawn_clearance_m: 12.0,
            starter_radius_m: 64.0,
            starter_min_m: 14.0,
        }
    }
}

impl DepositConfig {
    /// Répartition de ressources complète pour le monde industriel du jeu.
    pub fn industrial_world() -> Self {
        Self {
            targets: vec![
                (ResourceKind::Iron, 8),
                (ResourceKind::Copper, 5),
                (ResourceKind::Gold, 5),
                (ResourceKind::Stone, 7),
                (ResourceKind::Coal, 6),
                (ResourceKind::Oil, 5),
                (ResourceKind::Uranium, 4),
            ],
            required: ResourceKind::BASE.to_vec(),
            ..Self::default()
        }
    }

    /// Répartition dans un monde à biomes. Les ressources exclusives sont concentrées sur
    /// un cinquième de l'île : leur nombre total est donc réduit.
    pub fn biome_world() -> Self {
        Self {
            targets: vec![
                (ResourceKind::Iron, 8),
                (ResourceKind::Copper, 6),
                (ResourceKind::Stone, 6),
                (ResourceKind::Coal, 6),
                (ResourceKind::Gold, 2),
                (ResourceKind::Oil, 2),
                (ResourceKind::Uranium, 1),
            ],
            required: ResourceKind::BASE.to_vec(),
            ..Self::default()
        }
    }

    /// Règles de terrain d'un biome : sol bas des marais, pentes et altitudes de montagne
    /// (la fondation d'un extracteur rattrape jusqu'à 2,5 m).
    fn in_biome(&self, biome: Biome) -> Self {
        let mut config = self.clone();
        match biome {
            Biome::Meadow => config.max_ground_m = 70.0,
            Biome::Forest => config.max_ground_m = 95.0,
            Biome::Badlands => config.max_ground_m = 140.0,
            Biome::Marsh => config.min_ground_m = 0.6,
            Biome::Mountains => {
                config.max_ground_m = 160.0;
                config.flat_tolerance_m = 1.4;
            }
        }
        config
    }
}

#[derive(Debug, Clone)]
pub struct DepositField {
    deposits: Vec<Deposit>,
    required: Vec<ResourceKind>,
    /// Gisement de fer garanti près du point d'apparition.
    starter: Option<DepositId>,
    /// Nombre de gisements placés avant la v6. Les suivants ne comptent pas dans le
    /// placement de la végétation, pour que les plantes gardent leurs identifiants.
    before_v6: u32,
    /// Gisements rangés par case de carte (reconstruit en fin de génération).
    grid: SpatialGrid,
    /// Plus grand rayon de gisement : marge des recherches de voisinage.
    max_radius: f32,
}

/// Facteur appliqué au nombre de gisements visés et d'essais : 1 sur la carte de 512 m,
/// proportionnel à la surface au-delà, avec une densité 4 fois plus faible (la prospection
/// doit avoir un intérêt).
pub fn area_scale(size_m: u32) -> u32 {
    let ratio = size_m / super::generation::LEGACY_SIZE_M;
    (ratio * ratio / 4).max(1)
}

/// Sites retenus pendant la génération, indexés pour tester l'espacement.
struct Sites {
    list: Vec<(ResourceKind, Purity, f32, f32)>,
    grid: SpatialGrid,
}

impl Sites {
    fn new(size_m: u32, list: Vec<(ResourceKind, Purity, f32, f32)>) -> Self {
        let mut sites = Self {
            list: Vec::with_capacity(list.len()),
            grid: SpatialGrid::new(size_m),
        };
        for site in list {
            sites.push(site);
        }
        sites
    }

    fn push(&mut self, site: (ResourceKind, Purity, f32, f32)) {
        self.grid.insert(self.list.len() as u32, site.2, site.3);
        self.list.push(site);
    }

    /// Sites dont le centre peut être à moins de `reach` de (x, z).
    fn near(
        &self,
        x: f32,
        z: f32,
        reach: f32,
    ) -> impl Iterator<Item = &(ResourceKind, Purity, f32, f32)> + '_ {
        self.grid
            .query(x, z, reach)
            .map(|index| &self.list[index as usize])
    }
}

impl DepositField {
    pub fn generate(
        seed: WorldSeed,
        field: &HeightField,
        rocks: &RockField,
        config: &DepositConfig,
    ) -> Self {
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let size_m = field.config().size_m;
        let half = field.config().half_size();
        let span = 2.0 * (half - config.margin_m);
        let scale = area_scale(size_m);
        let mut rng = SplitMix64::new(seed.0 ^ 0xDE90_5175_0BE5_1234);
        let mut sites = Sites::new(size_m, Vec::new());

        for &(kind, target) in &config.targets {
            let target = target * scale;
            let mut placed = 0;
            for _ in 0..config.attempts_per_kind * scale {
                // Toujours 3 tirages par essai.
                let (u, v, p) = (rng.next_f64() as f32, rng.next_f64() as f32, rng.next_f64());
                if placed >= target {
                    continue;
                }
                let x = u * span - span / 2.0;
                let z = v * span - span / 2.0;
                let far_from_spawn =
                    dist_sq((x, z), spawn) >= config.spawn_clearance_m * config.spawn_clearance_m;
                if far_from_spawn && site_ok(field, rocks, &sites, kind, x, z, config, true) {
                    let purity = match p {
                        p if p < 0.3 => Purity::Impure,
                        p if p < 0.85 => Purity::Normal,
                        _ => Purity::Pure,
                    };
                    sites.push((kind, purity, x, z));
                    placed += 1;
                }
            }
        }

        let mut deposits: Vec<Deposit> = sites
            .list
            .into_iter()
            .enumerate()
            .map(|(i, (kind, purity, x, z))| Deposit {
                id: DepositId(i as u32),
                kind,
                purity,
                x,
                z,
                radius: config.radius_m,
            })
            .collect();

        // Garantie de démarrage : un fer accessible à pied près du spawn, sinon on en crée un.
        let starter = nearest_reachable_iron(field, &deposits, spawn, config).or_else(|| {
            let (x, z) = find_starter_site(field, rocks, &deposits, spawn, config)?;
            let id = DepositId(deposits.len() as u32);
            deposits.push(Deposit {
                id,
                kind: ResourceKind::Iron,
                purity: Purity::Normal,
                x,
                z,
                radius: config.radius_m,
            });
            Some(id)
        });

        let mut result = Self {
            deposits,
            required: config.required.clone(),
            starter,
            before_v6: u32::MAX,
            grid: SpatialGrid::new(size_m),
            max_radius: 0.0,
        };
        result.reindex(size_m);
        result
    }

    /// Reconstruit l'index spatial après l'ajout de gisements.
    fn reindex(&mut self, size_m: u32) {
        self.grid = SpatialGrid::new(size_m);
        for d in &self.deposits {
            self.grid.insert(d.id.0, d.x, d.z);
        }
        self.max_radius = self.deposits.iter().map(|d| d.radius).fold(0.0, f32::max);
    }

    /// Gisements dont la zone peut être à moins de `reach` de (x, z)
    /// (sur-ensemble : à filtrer avec la distance voulue).
    pub fn near(&self, x: f32, z: f32, reach: f32) -> impl Iterator<Item = &Deposit> + '_ {
        self.grid
            .query(x, z, reach + self.max_radius)
            .map(|index| &self.deposits[index as usize])
    }

    /// Gisements de la case de carte (bx, bz) (voir [`SpatialGrid`]).
    pub fn in_bucket(&self, bx: usize, bz: usize) -> impl Iterator<Item = &Deposit> + '_ {
        self.grid
            .bucket(bx, bz)
            .iter()
            .map(|&index| &self.deposits[index as usize])
    }

    /// Génère la carte complète tout en gardant les identifiants des gisements de fer et
    /// cuivre historiques : les nouvelles ressources sont ajoutées après le gisement de départ.
    pub fn generate_industrial(seed: WorldSeed, field: &HeightField, rocks: &RockField) -> Self {
        let mut base = Self::generate(seed, field, rocks, &DepositConfig::default());
        let config = DepositConfig::industrial_world();
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let size_m = field.config().size_m;
        let half = field.config().half_size();
        let span = 2.0 * (half - config.margin_m);
        let scale = area_scale(size_m);
        let initial_count = base.deposits.len();
        let mut sites = Sites::new(
            size_m,
            base.deposits
                .iter()
                .map(|deposit| (deposit.kind, deposit.purity, deposit.x, deposit.z))
                .collect(),
        );
        let mut rng = SplitMix64::new(seed.0 ^ 0x1AD0_57A1_1A1D_0003);

        for &(kind, target) in &config.targets {
            let target = target * scale;
            if kind == ResourceKind::Iron {
                continue;
            }
            if kind == ResourceKind::Copper {
                if !sites
                    .list
                    .iter()
                    .any(|&(resource, _, _, _)| resource == ResourceKind::Copper)
                    && let Some((x, z)) = find_resource_site(field, rocks, &sites, kind, &config)
                {
                    sites.push((kind, Purity::Normal, x, z));
                }
                continue;
            }
            let mut placed = 0;
            for _ in 0..config.attempts_per_kind * scale {
                let (u, v, p) = (rng.next_f64() as f32, rng.next_f64() as f32, rng.next_f64());
                if placed >= target {
                    continue;
                }
                let x = u * span - span / 2.0;
                let z = v * span - span / 2.0;
                let far_from_spawn =
                    dist_sq((x, z), spawn) >= config.spawn_clearance_m * config.spawn_clearance_m;
                if far_from_spawn && site_ok(field, rocks, &sites, kind, x, z, &config, true) {
                    let purity = match p {
                        p if p < 0.3 => Purity::Impure,
                        p if p < 0.85 => Purity::Normal,
                        _ => Purity::Pure,
                    };
                    sites.push((kind, purity, x, z));
                    placed += 1;
                }
            }
            if placed == 0
                && let Some((x, z)) = find_resource_site(field, rocks, &sites, kind, &config)
            {
                sites.push((kind, Purity::Normal, x, z));
            }
        }

        for (kind, purity, x, z) in sites.list.into_iter().skip(initial_count) {
            let id = DepositId(base.deposits.len() as u32);
            base.deposits.push(Deposit {
                id,
                kind,
                purity,
                x,
                z,
                radius: config.radius_m,
            });
        }
        base.add_coastal_coal(field, rocks, &config);
        base.required = config.required;
        base.reindex(size_m);
        base
    }

    /// v5 : gisements d'un monde à biomes. Fer, cuivre, pierre et charbon se trouvent
    /// partout, plus ou moins selon le biome, et toujours près du point d'apparition ;
    /// l'or, le pétrole et l'uranium seulement dans leur biome.
    pub fn generate_biomes(seed: WorldSeed, field: &HeightField, rocks: &RockField) -> Self {
        let base = DepositConfig::biome_world();
        let by_biome = Biome::ALL.map(|biome| base.in_biome(biome));
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let size_m = field.config().size_m;
        let half = field.config().half_size();
        let span = 2.0 * (half - base.margin_m);
        let scale = area_scale(size_m);
        let mut rng = SplitMix64::new(seed.0 ^ 0xB10E_DE90_5175_0005);
        let mut sites = Sites::new(size_m, Vec::new());

        // D'abord les ressources de départ, pour que rien ne prenne leur place.
        let meadow = &by_biome[Biome::Meadow as usize];
        let iron = find_starter_site(field, rocks, &[], spawn, meadow);
        if let Some((x, z)) = iron {
            sites.push((ResourceKind::Iron, Purity::Normal, x, z));
        }
        for (kind, clearance) in [
            (ResourceKind::Copper, 40.0),
            (ResourceKind::Stone, 60.0),
            (ResourceKind::Coal, 80.0),
        ] {
            let config = DepositConfig {
                spawn_clearance_m: clearance,
                ..meadow.clone()
            };
            if let Some((x, z)) = find_resource_site(field, rocks, &sites, kind, &config) {
                sites.push((kind, Purity::Normal, x, z));
            }
        }

        for &(kind, target) in &base.targets {
            let target = target * scale;
            let mut placed = 0;
            for _ in 0..base.attempts_per_kind * scale {
                // Toujours 4 tirages par essai.
                let (u, v, p) = (rng.next_f64() as f32, rng.next_f64() as f32, rng.next_f64());
                let roll = rng.next_f64();
                if placed >= target {
                    continue;
                }
                let x = u * span - span / 2.0;
                let z = v * span - span / 2.0;
                let Some(weights) = field.biome_weights(x, z) else {
                    continue;
                };
                let config = &by_biome[weights.dominant() as usize];
                let far_from_spawn =
                    dist_sq((x, z), spawn) >= config.spawn_clearance_m * config.spawn_clearance_m;
                if roll < kind.abundance(&weights)
                    && far_from_spawn
                    && site_ok(field, rocks, &sites, kind, x, z, config, true)
                {
                    let purity = match p {
                        p if p < 0.3 => Purity::Impure,
                        p if p < 0.85 => Purity::Normal,
                        _ => Purity::Pure,
                    };
                    sites.push((kind, purity, x, z));
                    placed += 1;
                }
            }
        }

        // Sécurité : une ressource exclusive absente est ajoutée dans son biome.
        for &(kind, _) in &base.targets {
            let Some(biome) = kind.exclusive_biome() else {
                continue;
            };
            if !sites.list.iter().any(|s| s.0 == kind)
                && let Some((x, z)) =
                    find_resource_site(field, rocks, &sites, kind, &by_biome[biome as usize])
            {
                sites.push((kind, Purity::Normal, x, z));
            }
        }

        let deposits = sites
            .list
            .into_iter()
            .enumerate()
            .map(|(i, (kind, purity, x, z))| Deposit {
                id: DepositId(i as u32),
                kind,
                purity,
                x,
                z,
                radius: base.radius_m,
            })
            .collect();
        let mut result = Self {
            deposits,
            required: base.required.clone(),
            starter: iron.map(|_| DepositId(0)),
            before_v6: u32::MAX,
            grid: SpatialGrid::new(size_m),
            max_radius: 0.0,
        };
        result.add_coastal_coal(field, rocks, &base);
        result.reindex(size_m);
        result
    }

    /// Gisements du monde, selon qu'il a des biomes ou non.
    pub fn generate_world(seed: WorldSeed, field: &HeightField, rocks: &RockField) -> Self {
        let mut world = if field.config().biomes {
            Self::generate_biomes(seed, field, rocks)
        } else {
            Self::generate_industrial(seed, field, rocks)
        };
        world.add_catalog_ores(seed, field, rocks);
        world.add_helium_pockets(seed, field, rocks);
        world
    }

    /// v6 : minerais du catalogue, ajoutés après tous les autres gisements. Les mondes
    /// plus anciens gardent leurs identifiants et gagnent ces gisements, jamais près du
    /// point d'apparition (la base du joueur y est souvent).
    fn add_catalog_ores(&mut self, seed: WorldSeed, field: &HeightField, rocks: &RockField) {
        /// Nombre visé par minerai : monde à biomes, puis monde sans biomes.
        const TARGETS: [(ResourceKind, u32, u32); 8] = [
            (ResourceKind::Quartz, 3, 1),
            (ResourceKind::Limestone, 3, 1),
            (ResourceKind::Clay, 3, 1),
            (ResourceKind::Bauxite, 2, 1),
            (ResourceKind::Cassiterite, 1, 1),
            (ResourceKind::RockSalt, 2, 1),
            (ResourceKind::Graphite, 1, 1),
            (ResourceKind::Magnesite, 2, 1),
        ];
        let base = DepositConfig {
            spawn_clearance_m: 80.0,
            ..DepositConfig::default()
        };
        let by_biome = Biome::ALL.map(|biome| base.in_biome(biome));
        // Rivages en pente douce : mêmes tolérances que le charbon côtier.
        let banks = DepositConfig {
            min_ground_m: 0.8,
            flat_tolerance_m: 1.2,
            ..base.clone()
        };
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let size_m = field.config().size_m;
        let half = field.config().half_size();
        let span = 2.0 * (half - base.margin_m);
        let scale = area_scale(size_m);
        let mut rng = SplitMix64::new(seed.0 ^ 0xCA7A_106E_0000_0006);
        self.before_v6 = self.deposits.len() as u32;
        let mut sites = Sites::new(
            size_m,
            self.deposits
                .iter()
                .map(|d| (d.kind, d.purity, d.x, d.z))
                .collect(),
        );

        for (kind, with_biomes, without) in TARGETS {
            let target = scale
                * if field.config().biomes {
                    with_biomes
                } else {
                    without
                };
            let mut placed = 0;
            for _ in 0..base.attempts_per_kind * scale {
                // Toujours 4 tirages par essai.
                let (u, v, p) = (rng.next_f64() as f32, rng.next_f64() as f32, rng.next_f64());
                let roll = rng.next_f64();
                if placed >= target {
                    continue;
                }
                let x = u * span - span / 2.0;
                let z = v * span - span / 2.0;
                if dist_sq((x, z), spawn) < base.spawn_clearance_m * base.spawn_clearance_m {
                    continue;
                }
                let biome = field.biome_at(x, z);
                let abundance = field
                    .biome_weights(x, z)
                    .map_or(1.0, |weights| kind.abundance(&weights));
                let config = biome.map_or(&base, |b| &by_biome[b as usize]);
                // Hors des marais, l'argile se trouve sur les berges : un sol bas, au bord
                // des lacs et de la mer.
                let bank = kind == ResourceKind::Clay && biome != Some(Biome::Marsh);
                let on_bank = !bank || field.height_at(x, z) <= BANK_MAX_GROUND_M;
                let config = if bank { &banks } else { config };
                if roll < abundance
                    && on_bank
                    && site_ok(field, rocks, &sites, kind, x, z, config, true)
                {
                    let purity = match p {
                        p if p < 0.3 => Purity::Impure,
                        p if p < 0.85 => Purity::Normal,
                        _ => Purity::Pure,
                    };
                    sites.push((kind, purity, x, z));
                    placed += 1;
                }
            }
            // Sécurité : au moins un gisement de chaque, au plus près du départ.
            if placed == 0 {
                let config = kind
                    .exclusive_biome()
                    .filter(|_| field.config().biomes)
                    .map_or(&base, |b| &by_biome[b as usize]);
                // Petite carte déjà pleine : on accepte des gisements plus serrés.
                let tight = DepositConfig {
                    min_distance_any_m: 14.0,
                    flat_tolerance_m: 1.4,
                    spawn_clearance_m: 30.0,
                    ..config.clone()
                };
                if let Some((x, z)) = find_resource_site(field, rocks, &sites, kind, config)
                    .or_else(|| find_resource_site(field, rocks, &sites, kind, &tight))
                {
                    sites.push((kind, Purity::Normal, x, z));
                }
            }
        }

        for (kind, purity, x, z) in sites.list.into_iter().skip(self.before_v6 as usize) {
            let id = DepositId(self.deposits.len() as u32);
            self.deposits.push(Deposit {
                id,
                kind,
                purity,
                x,
                z,
                radius: base.radius_m,
            });
        }
        self.required.extend(TARGETS.map(|(kind, ..)| kind));
        self.reindex(size_m);
    }

    /// v7 : poches de gaz hélié, ajoutées après les minerais du catalogue. Les mondes v2–v6
    /// gardent leurs identifiants de gisements et de plantes, et gagnent ces poches.
    fn add_helium_pockets(&mut self, seed: WorldSeed, field: &HeightField, rocks: &RockField) {
        let base = DepositConfig {
            spawn_clearance_m: 80.0,
            ..DepositConfig::default()
        };
        let by_biome = Biome::ALL.map(|biome| base.in_biome(biome));
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let size_m = field.config().size_m;
        let half = field.config().half_size();
        let span = 2.0 * (half - base.margin_m);
        let scale = area_scale(size_m);
        let target = scale * if field.config().biomes { 2 } else { 1 };
        let mut rng = SplitMix64::new(seed.0 ^ 0x4E11_0000_0000_0007);
        let initial_count = self.deposits.len();
        let mut sites = Sites::new(
            size_m,
            self.deposits
                .iter()
                .map(|d| (d.kind, d.purity, d.x, d.z))
                .collect(),
        );
        let mut placed = 0;
        for _ in 0..base.attempts_per_kind * scale {
            let (u, v, p) = (rng.next_f64() as f32, rng.next_f64() as f32, rng.next_f64());
            let roll = rng.next_f64();
            if placed >= target {
                continue;
            }
            let x = u * span - span / 2.0;
            let z = v * span - span / 2.0;
            if dist_sq((x, z), spawn) < base.spawn_clearance_m * base.spawn_clearance_m {
                continue;
            }
            let biome = field.biome_at(x, z);
            let abundance = field
                .biome_weights(x, z)
                .map_or(1.0, |weights| ResourceKind::Helium.abundance(&weights));
            let config = biome.map_or(&base, |b| &by_biome[b as usize]);
            if roll < abundance
                && site_ok(
                    field,
                    rocks,
                    &sites,
                    ResourceKind::Helium,
                    x,
                    z,
                    config,
                    true,
                )
            {
                let purity = match p {
                    p if p < 0.3 => Purity::Impure,
                    p if p < 0.85 => Purity::Normal,
                    _ => Purity::Pure,
                };
                sites.push((ResourceKind::Helium, purity, x, z));
                placed += 1;
            }
        }
        // Sécurité : au moins une poche de gaz hélié sur chaque carte.
        if placed == 0 {
            let tight = DepositConfig {
                min_distance_any_m: 14.0,
                flat_tolerance_m: 1.4,
                spawn_clearance_m: 30.0,
                ..base.clone()
            };
            if let Some((x, z)) =
                find_resource_site(field, rocks, &sites, ResourceKind::Helium, &base).or_else(
                    || find_resource_site(field, rocks, &sites, ResourceKind::Helium, &tight),
                )
            {
                sites.push((ResourceKind::Helium, Purity::Normal, x, z));
            }
        }
        for (kind, purity, x, z) in sites.list.into_iter().skip(initial_count) {
            let id = DepositId(self.deposits.len() as u32);
            self.deposits.push(Deposit {
                id,
                kind,
                purity,
                x,
                z,
                radius: base.radius_m,
            });
        }
        self.required.push(ResourceKind::Helium);
        self.reindex(size_m);
    }

    /// Gisement ajouté en v6, après la végétation (voir `before_v6`).
    pub fn is_late(&self, deposit: &Deposit) -> bool {
        deposit.id.0 >= self.before_v6
    }

    /// v4 : gisements de charbon **au bord de l'eau**, pour la centrale à charbon qui pompe
    /// son eau sur place. Ajoutés après tous les autres (identifiants suivants) : les
    /// mondes plus anciens gardent leurs gisements et en gagnent de nouveaux. Le premier
    /// est le site côtier le plus proche du point d'apparition.
    fn add_coastal_coal(&mut self, field: &HeightField, rocks: &RockField, config: &DepositConfig) {
        const STEP_M: f32 = 4.0;
        let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
        let half = field.config().half_size() - config.margin_m;
        let mut sites = Sites::new(
            field.config().size_m,
            self.deposits
                .iter()
                .map(|d| (d.kind, d.purity, d.x, d.z))
                .collect(),
        );
        // Les rivages sont en pente douce : on tolère plus de dénivelé sous l'extracteur
        // (sa fondation rattrape jusqu'à 2,5 m).
        let config = &DepositConfig {
            flat_tolerance_m: 1.2,
            min_ground_m: 1.0,
            min_distance_same_kind_m: 50.0,
            ..config.clone()
        };
        let rings = (half / STEP_M) as i32;
        let mut added = 0;
        for (dx, dz) in (1..=rings).flat_map(square_ring) {
            if added == COASTAL_COAL_DEPOSITS {
                break;
            }
            let (x, z) = (spawn.0 + dx as f32 * STEP_M, spawn.1 + dz as f32 * STEP_M);
            let coastal = x.abs() <= half
                && z.abs() <= half
                && field.height_at(x, z) <= COASTAL_MAX_GROUND_M
                && dist_sq((x, z), spawn) >= config.spawn_clearance_m * config.spawn_clearance_m
                && water_nearby(field, x, z)
                && site_ok(field, rocks, &sites, ResourceKind::Coal, x, z, config, true);
            if coastal {
                sites.push((ResourceKind::Coal, Purity::Normal, x, z));
                self.deposits.push(Deposit {
                    id: DepositId(self.deposits.len() as u32),
                    kind: ResourceKind::Coal,
                    purity: Purity::Normal,
                    x,
                    z,
                    radius: config.radius_m,
                });
                added += 1;
            }
        }
    }

    pub fn all(&self) -> &[Deposit] {
        &self.deposits
    }

    pub fn get(&self, id: DepositId) -> Option<&Deposit> {
        self.deposits.get(id.0 as usize)
    }

    pub fn starter(&self) -> Option<DepositId> {
        self.starter
    }

    /// Gisement dont la zone contient le point (x, z).
    pub fn find_at(&self, x: f32, z: f32) -> Option<&Deposit> {
        // Le plus petit identifiant d'abord, comme un parcours de la liste complète.
        self.near(x, z, 0.0)
            .filter(|d| dist_sq((x, z), (d.x, d.z)) <= d.radius * d.radius)
            .min_by_key(|d| d.id)
    }

    /// Contrôle après génération : ressources obligatoires et gisement de démarrage.
    pub fn check_quotas(&self) -> Result<(), String> {
        for &kind in &self.required {
            if !self.deposits.iter().any(|d| d.kind == kind) {
                return Err(format!("aucun gisement de {}", kind.name()));
            }
        }
        if self.starter.is_none() {
            return Err("aucun gisement de fer accessible près du point d'apparition".into());
        }
        Ok(())
    }

    pub fn checksum(&self) -> u64 {
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let mut feed = |bytes: &[u8]| {
            for &byte in bytes {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
        };
        for d in &self.deposits {
            feed(&[d.kind as u8, d.purity as u8]);
            feed(&d.x.to_bits().to_le_bytes());
            feed(&d.z.to_bits().to_le_bytes());
        }
        feed(&self.starter.map_or(u32::MAX, |id| id.0).to_le_bytes());
        hash
    }
}

/// Hauteur maximale d'une berge argileuse au-dessus de l'eau, en mètres.
const BANK_MAX_GROUND_M: f32 = 3.0;
/// Nombre de gisements de charbon côtiers ajoutés (v4).
pub const COASTAL_COAL_DEPOSITS: usize = 3;
/// Un gisement côtier est sur un sol bas, près du rivage.
const COASTAL_MAX_GROUND_M: f32 = 6.0;
/// L'eau doit être à moins de cette distance du gisement…
pub const COASTAL_WATER_RANGE_M: f32 = 14.0;
/// … et assez profonde pour une prise d'eau.
pub const INTAKE_MIN_DEPTH_M: f32 = 0.5;

/// Y a-t-il de l'eau assez profonde à moins de `COASTAL_WATER_RANGE_M` de (x, z) ?
/// Huit directions, tous les 2 m à partir de 6 m (l'emprise de l'extracteur reste au sec).
pub fn water_nearby(field: &HeightField, x: f32, z: f32) -> bool {
    const DIRECTIONS: [(f32, f32); 8] = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (0.707, 0.707),
        (0.707, -0.707),
        (-0.707, 0.707),
        (-0.707, -0.707),
    ];
    DIRECTIONS.iter().any(|&(dx, dz)| {
        (3..=(COASTAL_WATER_RANGE_M / 2.0) as i32).any(|k| {
            let d = k as f32 * 2.0;
            field.height_at(x + dx * d, z + dz * d) < -INTAKE_MIN_DEPTH_M
        })
    })
}

fn dist_sq(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dz * dz
}

/// Le site convient-il à un gisement (et donc à un extracteur) ?
fn site_ok(
    field: &HeightField,
    rocks: &RockField,
    existing: &Sites,
    kind: ResourceKind,
    x: f32,
    z: f32,
    config: &DepositConfig,
    check_same_kind: bool,
) -> bool {
    let ground = field.height_at(x, z);
    if !(config.min_ground_m..=config.max_ground_m).contains(&ground) {
        return false;
    }
    // Emprise de l'extracteur assez plate : 9 points sur un carré.
    let h = config.footprint_half_m;
    let samples = [-h, 0.0, h].into_iter().flat_map(|ox| {
        [-h, 0.0, h]
            .into_iter()
            .map(move |oz| field.height_at(x + ox, z + oz))
    });
    let (lo, hi) = samples.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if hi - lo > config.flat_tolerance_m {
        return false;
    }
    let reach = config
        .min_distance_same_kind_m
        .max(config.min_distance_any_m);
    let spaced = existing.near(x, z, reach).all(|&(other, _, ox, oz)| {
        let min = if check_same_kind && other == kind {
            config.min_distance_same_kind_m
        } else {
            config.min_distance_any_m
        };
        dist_sq((x, z), (ox, oz)) >= min * min
    });
    let reach = config.radius_m + config.rock_clearance_m;
    let clear_of_rocks = rocks.candidates(x, z, reach).all(|rock| {
        let min = rock.radius + config.radius_m + config.rock_clearance_m;
        dist_sq((x, z), (rock.x, rock.z)) >= min * min
    });
    spaced && clear_of_rocks
}

fn nearest_reachable_iron(
    field: &HeightField,
    deposits: &[Deposit],
    spawn: (f32, f32),
    config: &DepositConfig,
) -> Option<DepositId> {
    let max_sq = config.starter_radius_m * config.starter_radius_m;
    deposits
        .iter()
        .filter(|d| d.kind == ResourceKind::Iron)
        .map(|d| (d, dist_sq((d.x, d.z), spawn)))
        .filter(|&(d, dist)| dist <= max_sq && field.walkable_line(spawn, (d.x, d.z)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(d, _)| d.id)
}

fn find_resource_site(
    field: &HeightField,
    rocks: &RockField,
    existing: &Sites,
    kind: ResourceKind,
    config: &DepositConfig,
) -> Option<(f32, f32)> {
    const STEP_M: f32 = 4.0;
    let spawn = field.find_spawn().unwrap_or((0.0, 0.0));
    let half = field.config().half_size() - config.margin_m;
    let rings = (half / STEP_M) as i32;
    (1..=rings)
        .flat_map(square_ring)
        .map(|(dx, dz)| (spawn.0 + dx as f32 * STEP_M, spawn.1 + dz as f32 * STEP_M))
        .find(|&(x, z)| {
            x.abs() <= half
                && z.abs() <= half
                && dist_sq((x, z), spawn) >= config.spawn_clearance_m * config.spawn_clearance_m
                // Sans effet dans un monde sans biomes.
                && field
                    .biome_weights(x, z)
                    .is_none_or(|here| kind.abundance(&here) > 0.0)
                && site_ok(field, rocks, existing, kind, x, z, config, true)
        })
}

/// Cherche en spirale autour du spawn un site de fer valide et accessible à pied.
fn find_starter_site(
    field: &HeightField,
    rocks: &RockField,
    deposits: &[Deposit],
    spawn: (f32, f32),
    config: &DepositConfig,
) -> Option<(f32, f32)> {
    const STEP_M: f32 = 4.0;
    let existing = Sites::new(
        field.config().size_m,
        deposits
            .iter()
            .map(|d| (d.kind, d.purity, d.x, d.z))
            .collect(),
    );
    let first_ring = (config.starter_min_m / STEP_M).ceil() as i32;
    let last_ring = (config.starter_radius_m / STEP_M) as i32;
    (first_ring..=last_ring)
        .flat_map(square_ring)
        .map(|(dx, dz)| (spawn.0 + dx as f32 * STEP_M, spawn.1 + dz as f32 * STEP_M))
        .find(|&(x, z)| {
            // Distance réelle (le carré déborde du cercle dans les coins).
            dist_sq((x, z), spawn) <= config.starter_radius_m * config.starter_radius_m
                && site_ok(
                    field,
                    rocks,
                    &existing,
                    ResourceKind::Iron,
                    x,
                    z,
                    config,
                    false,
                )
                && field.walkable_line(spawn, (x, z))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::WorldGenConfig;
    use crate::world::rocks::RockConfig;

    fn world(seed: u64) -> (HeightField, RockField, DepositField) {
        let field = HeightField::generate(WorldSeed(seed), &WorldGenConfig::default());
        let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
        let deposits =
            DepositField::generate(WorldSeed(seed), &field, &rocks, &DepositConfig::default());
        (field, rocks, deposits)
    }

    #[test]
    fn same_seed_gives_same_deposits() {
        let (_, _, a) = world(42);
        let (_, _, b) = world(42);
        assert_eq!(a.all(), b.all());
        assert_eq!(a.starter(), b.starter());
    }

    /// Seed de référence : si ce test casse, le placement des gisements a changé.
    /// Vérifier que c'est voulu, incrémenter `WORLDGEN_VERSION`, puis mettre à jour.
    #[test]
    fn reference_seed_deposits() {
        let (_, _, deposits) = world(42);
        assert_eq!(
            (deposits.all().len(), deposits.checksum()),
            REFERENCE_DEPOSITS_SEED_42
        );
    }

    /// Placement introduit en v2.
    const REFERENCE_DEPOSITS_SEED_42: (usize, u64) = (13, 9_833_645_354_855_604_123);

    #[test]
    fn quotas_and_starter_hold_for_many_seeds() {
        for seed in 0..24 {
            let (field, _, deposits) = world(seed);
            deposits
                .check_quotas()
                .unwrap_or_else(|e| panic!("seed {seed} : {e}"));
            let starter = deposits.get(deposits.starter().unwrap()).unwrap();
            assert_eq!(starter.kind, ResourceKind::Iron);
            let spawn = field.find_spawn().unwrap();
            assert!(
                dist_sq((starter.x, starter.z), spawn) <= 64.0 * 64.0,
                "seed {seed}"
            );
            assert!(
                field.walkable_line(spawn, (starter.x, starter.z)),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn deposits_respect_terrain_spacing_and_rocks() {
        let config = DepositConfig::default();
        for seed in [1, 2, 3, 42] {
            let (field, rocks, deposits) = world(seed);
            let half = field.config().half_size();
            for d in deposits.all() {
                let ground = field.height_at(d.x, d.z);
                assert!(ground >= config.min_ground_m, "gisement dans l'eau");
                assert!(d.x.abs() <= half && d.z.abs() <= half);
                for rock in rocks.all() {
                    let min = rock.radius + config.radius_m;
                    assert!(dist_sq((d.x, d.z), (rock.x, rock.z)) >= min * min);
                }
                for other in deposits.all().iter().filter(|o| o.id != d.id) {
                    let dist = dist_sq((d.x, d.z), (other.x, other.z)).sqrt();
                    assert!(dist >= config.min_distance_any_m, "{dist} m");
                }
                assert_eq!(deposits.get(d.id), Some(d));
            }
        }
    }

    /// Chaque carte a du charbon au bord de l'eau, pour la centrale à charbon.
    #[test]
    fn every_map_has_coal_by_the_water() {
        for seed in 0..16 {
            let field = HeightField::generate(WorldSeed(seed), &WorldGenConfig::default());
            let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
            let deposits = DepositField::generate_industrial(WorldSeed(seed), &field, &rocks);
            deposits
                .check_quotas()
                .unwrap_or_else(|e| panic!("seed {seed} : {e}"));
            let coastal: Vec<_> = deposits
                .all()
                .iter()
                .filter(|d| d.kind == ResourceKind::Coal && water_nearby(&field, d.x, d.z))
                .collect();
            assert!(
                coastal.len() >= COASTAL_COAL_DEPOSITS,
                "seed {seed} : {} gisements de charbon côtiers",
                coastal.len()
            );
            let spawn = field.find_spawn().unwrap();
            let nearest = coastal
                .iter()
                .map(|d| dist_sq((d.x, d.z), spawn).sqrt())
                .fold(f32::MAX, f32::min);
            assert!(
                nearest <= 250.0,
                "seed {seed} : le plus proche à {nearest:.0} m"
            );
        }
    }

    /// Monde à biomes : ressources exclusives dans leur biome, départ bien pourvu.
    #[test]
    fn biome_worlds_keep_rare_resources_in_their_biome() {
        for seed in [1, 2, 3, 42] {
            let field = HeightField::generate(WorldSeed(seed), &WorldGenConfig::biome_island(2048));
            let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
            let deposits = DepositField::generate_world(WorldSeed(seed), &field, &rocks);
            deposits
                .check_quotas()
                .unwrap_or_else(|e| panic!("seed {seed} : {e}"));
            for d in deposits.all() {
                if let Some(only) = d.kind.exclusive_biome() {
                    let here = field.biome_weights(d.x, d.z).unwrap();
                    assert!(
                        here.of(only) >= EXCLUSIVE_MIN_WEIGHT,
                        "seed {seed} : {} en {}",
                        d.kind.name(),
                        here.dominant().name()
                    );
                }
            }
            let spawn = field.find_spawn().unwrap();
            for kind in [
                ResourceKind::Iron,
                ResourceKind::Copper,
                ResourceKind::Stone,
                ResourceKind::Coal,
            ] {
                let nearest = deposits
                    .all()
                    .iter()
                    .filter(|d| d.kind == kind)
                    .map(|d| dist_sq((d.x, d.z), spawn).sqrt())
                    .fold(f32::MAX, f32::min);
                assert!(
                    nearest <= 200.0,
                    "seed {seed} : {} à {nearest:.0} m",
                    kind.name()
                );
            }
        }
    }

    /// v6 : les minerais du catalogue s'ajoutent sans toucher aux gisements existants, et
    /// il y en a de chaque sorte sur toutes les cartes.
    #[test]
    fn catalog_ores_are_added_after_the_existing_deposits() {
        let configs = (0..16)
            .map(|seed| (seed, WorldGenConfig::default()))
            .chain((0..8).map(|seed| (seed, WorldGenConfig::biome_island(2048))));
        for (seed, config) in configs {
            let field = HeightField::generate(WorldSeed(seed), &config);
            let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
            let before = if config.biomes {
                DepositField::generate_biomes(WorldSeed(seed), &field, &rocks)
            } else {
                DepositField::generate_industrial(WorldSeed(seed), &field, &rocks)
            };
            let after = DepositField::generate_world(WorldSeed(seed), &field, &rocks);
            assert_eq!(&after.all()[..before.all().len()], before.all());
            assert_eq!(after.starter(), before.starter());
            // L'argile ne se limite pas aux marais.
            if config.biomes {
                assert!(
                    after.all().iter().any(|d| d.kind == ResourceKind::Clay
                        && field.biome_at(d.x, d.z) != Some(Biome::Marsh)),
                    "seed {seed} : pas d'argile de berge"
                );
            }
            assert_eq!(after.required.len(), ResourceKind::ALL.len());
            after
                .check_quotas()
                .unwrap_or_else(|e| panic!("seed {seed}, {} m : {e}", config.size_m));
            for d in after.all() {
                assert_eq!(after.is_late(d), d.id.0 as usize >= before.all().len());
            }
        }
    }

    /// Chaque ressource donne un objet (ou un fluide pour le gaz hélié) du catalogue.
    #[test]
    fn every_resource_is_in_the_catalog() {
        let catalog = include_str!("../../assets/data/recipes.json");
        for kind in ResourceKind::ALL {
            if kind.is_gas_pocket() {
                assert!(crate::inventory::ItemKind::ore_of(kind).is_none());
                assert!(catalog.contains("\"id\": \"WellGas\""));
            } else {
                let item = crate::inventory::ItemKind::ore_of(kind).expect("minerai");
                assert!(
                    catalog.contains(&format!("\"id\": \"{item:?}\"")),
                    "{item:?} absent de recipes.json"
                );
            }
        }
    }

    #[test]
    fn deposit_names_are_elided() {
        assert_eq!(ResourceKind::Iron.deposit_name(), "gisement de fer");
        assert_eq!(ResourceKind::Clay.deposit_name(), "gisement d'argile");
        assert_eq!(ResourceKind::Uranium.deposit_name(), "gisement d'uranium");
        assert_eq!(ResourceKind::Helium.deposit_name(), "poche de gaz hélié");
    }

    #[test]
    fn find_at_uses_the_deposit_radius() {
        let (_, _, deposits) = world(42);
        let d = &deposits.all()[0];
        assert_eq!(deposits.find_at(d.x + 2.9, d.z).map(|f| f.id), Some(d.id));
        assert_eq!(deposits.find_at(d.x + 3.1, d.z).map(|f| f.id), None);
    }

    #[test]
    fn purity_scales_the_rate() {
        assert_eq!(Purity::Impure.rate_percent(), 50);
        assert_eq!(Purity::Normal.rate_percent(), 100);
        assert_eq!(Purity::Pure.rate_percent(), 200);
    }

    #[test]
    fn only_solid_deposits_are_hand_mineable() {
        assert!(!ResourceKind::Oil.is_hand_mineable());
        assert!(!ResourceKind::Helium.is_hand_mineable());
        assert!(ResourceKind::Helium.is_gas_pocket());
        for kind in ResourceKind::ALL {
            assert_eq!(
                kind.is_hand_mineable(),
                !matches!(kind, ResourceKind::Oil | ResourceKind::Helium)
            );
        }
        assert_eq!(Purity::Impure.hand_mine_yield(), 1);
        assert_eq!(Purity::Normal.hand_mine_yield(), 2);
        assert_eq!(Purity::Pure.hand_mine_yield(), 3);
    }

    /// v7 : les poches de gaz hélié s'ajoutent après les minerais v6 sans changer aucun
    /// gisement existant, et chaque monde en comporte au moins une.
    #[test]
    fn helium_pockets_are_added_after_v6_deposits() {
        for seed in [1, 7, 42] {
            for config in [
                WorldGenConfig::default(),
                WorldGenConfig::biome_island(2048),
            ] {
                let field = HeightField::generate(WorldSeed(seed), &config);
                let rocks = RockField::generate(WorldSeed(seed), &field, &RockConfig::default());
                let mut v6 = if config.biomes {
                    DepositField::generate_biomes(WorldSeed(seed), &field, &rocks)
                } else {
                    DepositField::generate_industrial(WorldSeed(seed), &field, &rocks)
                };
                v6.add_catalog_ores(WorldSeed(seed), &field, &rocks);
                let v7 = DepositField::generate_world(WorldSeed(seed), &field, &rocks);
                assert_eq!(&v7.all()[..v6.all().len()], v6.all());
                let helium: Vec<_> = v7
                    .all()
                    .iter()
                    .skip(v6.all().len())
                    .filter(|d| d.kind == ResourceKind::Helium)
                    .collect();
                assert!(
                    !helium.is_empty(),
                    "seed {seed}, {} m : aucune poche de gaz hélié",
                    config.size_m
                );
                for d in helium {
                    assert!(v7.is_late(d));
                }
            }
        }
    }
}
