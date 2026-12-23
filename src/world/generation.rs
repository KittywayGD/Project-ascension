//! Génération déterministe du relief : seed + configuration + version → même heightmap.
//!
//! Module en Rust pur (aucun ECS ; seulement les types mathématiques de glam),
//! testable sans fenêtre. Toute modification qui change le monde produit pour une
//! seed donnée doit incrémenter [`WORLDGEN_VERSION`] (les tests de référence le rappellent).

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use super::biome::{Biome, BiomeRelief, BiomeWeights, ClimateMap};
use super::noise::{Perlin, SplitMix64};

/// Version de la génération du monde. À incrémenter dès que le contenu généré change.
///
/// - v1 : relief + rochers.
/// - v2 : ajout des gisements (relief et rochers inchangés).
/// - v3 : ajout des gisements d'or, de pierre, de charbon, de pétrole et d'uranium.
/// - v4 : ajout de gisements de charbon côtiers et de la végétation (arbres, buissons).
/// - v5 : biomes dans les nouveaux mondes de 8 km (relief, rochers, gisements, végétation).
///   Les mondes sans biomes (`WorldGenConfig::biomes` à `false`) ne changent pas.
/// - v6 : gisements des minerais du catalogue, ajoutés après tous les autres.
/// - v7 : poches de gaz hélié, ajoutées après les minerais du catalogue.
pub const WORLDGEN_VERSION: WorldGenVersion = WorldGenVersion(7);
/// Versions dont les sauvegardes restent compatibles : chaque version n'a fait qu'**ajouter**
/// du contenu après l'existant (ou, en v5, qu'ajouter des biomes aux nouveaux mondes). Le
/// terrain, les rochers et les gisements déjà générés gardent leurs positions et identifiants.
pub const COMPATIBLE_WORLDGEN_VERSIONS: [u32; 5] = [2, 3, 4, 5, 6];

/// Au-delà de cette profondeur d'eau, on ne peut plus avancer à pied (mètres).
pub const MAX_WADING_DEPTH_M: f32 = 1.2;

/// Côté des cartes créées avant l'île de 8 km. Une sauvegarde sans taille est de ce format.
pub const LEGACY_SIZE_M: u32 = 512;
/// Côté de la carte des nouveaux mondes : une île de 8 km × 8 km.
pub const ISLAND_SIZE_M: u32 = 8192;
/// Tailles de carte acceptées (`--size`, sauvegardes).
pub const WORLD_SIZES_M: [u32; 2] = [LEGACY_SIZE_M, ISLAND_SIZE_M];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorldSeed(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldGenVersion(pub u32);

/// Paramètres de génération. Seules la taille et la présence de biomes sont sauvegardées
/// avec la seed : [`WorldGenConfig::saved`] redonne toujours les mêmes paramètres.
///
/// Repère : le monde est centré sur l'origine, x et z dans [-size/2, size/2],
/// le niveau de la mer est à y = 0.
///
/// `Default` est la carte historique de 512 m, que les anciennes sauvegardes régénèrent
/// à l'identique.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldGenConfig {
    /// Côté de la carte carrée, en mètres.
    pub size_m: u32,
    /// Écart entre deux échantillons de la heightmap, en mètres.
    pub cell_size_m: f32,
    /// Hauteur maximale théorique des reliefs au-dessus de la mer, en mètres.
    pub max_height_m: f64,
    /// Longueur d'onde du relief principal, en mètres.
    pub base_wavelength_m: f64,
    /// Nombre d'octaves de bruit (détails de plus en plus fins).
    pub octaves: u32,
    /// Facteur d'amplitude entre deux octaves.
    pub persistence: f64,
    /// Facteur de fréquence entre deux octaves.
    pub lacunarity: f64,
    /// Décalage ajouté au bruit : > 0 donne plus de terres émergées.
    pub land_bias: f64,
    /// Largeur de la bande côtière où le terrain plonge vers la mer, en mètres.
    pub coast_width_m: f64,
    /// Élévation normalisée imposée tout au bord de la carte (fond marin).
    pub border_elevation: f64,
    /// Longueur d'onde du relief continental (massifs, plaines, baies), en mètres.
    pub continent_wavelength_m: f64,
    /// Poids du relief continental ; 0 le désactive (carte de 512 m).
    pub continent_weight: f64,
    /// Côte circulaire : la terre s'efface vers un cercle inscrit dans la carte
    /// au lieu de suivre les bords du carré.
    pub round_coast: bool,
    /// Biomes : climat, relief par région, végétation et ressources propres à chacune.
    pub biomes: bool,
}

impl Default for WorldGenConfig {
    fn default() -> Self {
        Self {
            size_m: 512,
            cell_size_m: 1.0,
            max_height_m: 150.0,
            base_wavelength_m: 256.0,
            octaves: 5,
            persistence: 0.5,
            lacunarity: 2.0,
            land_bias: 0.2,
            coast_width_m: 96.0,
            border_elevation: -0.6,
            continent_wavelength_m: 2048.0,
            continent_weight: 0.0,
            round_coast: false,
            biomes: false,
        }
    }
}

impl WorldGenConfig {
    /// Paramètres d'un nouveau monde de côté `size_m` : la petite carte historique pour
    /// 512 m (essais rapides), une grande île à biomes sinon.
    pub fn new_world(size_m: u32) -> Self {
        Self::saved(size_m, size_m != LEGACY_SIZE_M)
    }

    /// Paramètres d'un monde existant : sa taille et la présence de biomes suffisent.
    pub fn saved(size_m: u32, biomes: bool) -> Self {
        if size_m == LEGACY_SIZE_M {
            Self::default()
        } else if biomes {
            Self::biome_island(size_m)
        } else {
            Self::island(size_m)
        }
    }

    /// Grande île découpée en biomes.
    pub fn biome_island(size_m: u32) -> Self {
        Self {
            biomes: true,
            ..Self::island(size_m)
        }
    }

    /// Grande île : relief continental, côte circulaire découpée par le bruit.
    pub fn island(size_m: u32) -> Self {
        Self {
            size_m,
            // Collines de ~640 m (détails jusqu'à 20 m) sur des massifs de ~2,4 km.
            base_wavelength_m: 640.0,
            octaves: 6,
            land_bias: 0.25,
            coast_width_m: f64::from(size_m) * 0.22,
            continent_wavelength_m: 2400.0,
            continent_weight: 0.7,
            round_coast: true,
            ..Self::default()
        }
    }

    /// Nombre de cellules par côté.
    pub fn cells(&self) -> usize {
        (self.size_m as f32 / self.cell_size_m).round() as usize
    }

    pub fn half_size(&self) -> f32 {
        self.size_m as f32 / 2.0
    }
}

/// Heightmap régulière de `(cells + 1)²` échantillons.
#[derive(Debug, Clone)]
pub struct HeightField {
    seed: WorldSeed,
    config: WorldGenConfig,
    /// Nombre d'échantillons par côté (`cells + 1`).
    samples: usize,
    /// Hauteurs en mètres, ligne par ligne selon z, puis x.
    heights: Vec<f32>,
    /// Climat, dans les mondes à biomes.
    climate: Option<ClimateMap>,
}

impl HeightField {
    pub fn generate(seed: WorldSeed, config: &WorldGenConfig) -> Self {
        let cells = config.cells();
        let samples = cells + 1;
        let noise = Perlin::new(seed.0);

        // Un décalage par octave évite que les octaves s'alignent sur l'origine.
        let mut rng = SplitMix64::new(seed.0 ^ 0xA5A5_5A5A_DEAD_BEEF);
        let offsets: Vec<(f64, f64)> = (0..config.octaves)
            .map(|_| (rng.next_f64() * 4096.0, rng.next_f64() * 4096.0))
            .collect();

        // Relief continental : bruit et décalage à part, pour ne rien changer aux
        // tirages des octaves (la carte de 512 m reste identique).
        let continent = Continent {
            noise: Perlin::new(seed.0 ^ 0xC0_17_1E_47),
            offset: {
                let mut rng = SplitMix64::new(seed.0 ^ 0x5EA_C0A5_7000_0005);
                (rng.next_f64() * 4096.0, rng.next_f64() * 4096.0)
            },
        };

        let climate = config
            .biomes
            .then(|| ClimateMap::generate(seed.0, config.size_m));
        let relief = BiomeRelief::new(seed.0, config.size_m);
        let biomes = climate.as_ref().map(|climate| (climate, &relief));

        let half = f64::from(config.half_size());
        let cell = f64::from(config.cell_size_m);
        let mut heights = vec![0.0_f32; samples * samples];
        // Chaque échantillon ne dépend que de sa position : découper les lignes entre
        // plusieurs fils donne exactement la même heightmap.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let rows_per_band = samples.div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (band, rows) in heights.chunks_mut(rows_per_band * samples).enumerate() {
                let (noise, offsets, continent) = (&noise, &offsets, &continent);
                scope.spawn(move || {
                    for (k, height) in rows.iter_mut().enumerate() {
                        let (j, i) = (band * rows_per_band + k / samples, k % samples);
                        let (x, z) = (i as f64 * cell - half, j as f64 * cell - half);
                        *height =
                            elevation_at(noise, offsets, continent, biomes, config, x, z) as f32;
                    }
                });
            }
        });

        Self {
            seed,
            config: config.clone(),
            samples,
            heights,
            climate,
        }
    }

    /// Part de chaque biome en (x, z) ; `None` dans un monde sans biomes.
    pub fn biome_weights(&self, x: f32, z: f32) -> Option<BiomeWeights> {
        self.climate
            .as_ref()
            .map(|climate| climate.weights(f64::from(x), f64::from(z)))
    }

    /// Biome dominant en (x, z) ; `None` dans un monde sans biomes.
    pub fn biome_at(&self, x: f32, z: f32) -> Option<Biome> {
        self.biome_weights(x, z).map(|weights| weights.dominant())
    }

    /// Endroit le plus proche de `from` qui est au sec et bien à l'intérieur d'un biome.
    /// Outil de développement (console, captures) : ne sert pas à la génération.
    pub fn find_biome(&self, biome: Biome, from: (f32, f32)) -> Option<(f32, f32)> {
        const STEP_M: f32 = 32.0;
        let half = self.config.half_size();
        let rings = (2.0 * half / STEP_M) as i32;
        (0..=rings)
            .flat_map(square_ring)
            .map(|(dx, dz)| (from.0 + dx as f32 * STEP_M, from.1 + dz as f32 * STEP_M))
            .filter(|&(x, z)| x.abs() <= half && z.abs() <= half)
            .find(|&(x, z)| {
                self.biome_weights(x, z)
                    .is_some_and(|weights| weights.of(biome) > 0.95)
                    // Au milieu du biome, pas sur sa frontière.
                    && [(96.0, 0.0), (-96.0, 0.0), (0.0, 96.0), (0.0, -96.0)]
                        .iter()
                        .all(|(ox, oz)| self.biome_at(x + ox, z + oz) == Some(biome))
                    && self.height_at(x, z) > 0.3
            })
    }

    pub fn seed(&self) -> WorldSeed {
        self.seed
    }

    pub fn config(&self) -> &WorldGenConfig {
        &self.config
    }

    /// Nombre d'échantillons par côté.
    pub fn samples(&self) -> usize {
        self.samples
    }

    /// Hauteur de l'échantillon (i, j), indices bornés à la grille.
    pub fn sample(&self, i: usize, j: usize) -> f32 {
        let last = self.samples - 1;
        self.heights[j.min(last) * self.samples + i.min(last)]
    }

    /// Position monde (x, z) de l'échantillon (i, j).
    pub fn sample_position(&self, i: usize, j: usize) -> (f32, f32) {
        let half = self.config.half_size();
        let cell = self.config.cell_size_m;
        (i as f32 * cell - half, j as f32 * cell - half)
    }

    /// Hauteur du sol en (x, z), exactement sur les triangles du maillage.
    ///
    /// Chaque cellule est coupée selon la diagonale (i, j) → (i+1, j+1), comme dans
    /// `terrain.rs` : marcher sur le terrain suit donc la surface affichée.
    /// Hors carte, on prend la hauteur du bord le plus proche.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let half = self.config.half_size();
        let cell = self.config.cell_size_m;
        let last = (self.samples - 1) as f32;
        let gx = ((x + half) / cell).clamp(0.0, last);
        let gz = ((z + half) / cell).clamp(0.0, last);
        // Sur le bord max, on se place dans la dernière cellule.
        let i = (gx.floor() as usize).min(self.samples - 2);
        let j = (gz.floor() as usize).min(self.samples - 2);
        let (fx, fz) = (gx - i as f32, gz - j as f32);

        let a = self.sample(i, j);
        let b = self.sample(i + 1, j);
        let c = self.sample(i, j + 1);
        let d = self.sample(i + 1, j + 1);
        if fx >= fz {
            // Triangle (a, b, d)
            a + fx * (b - a) + fz * (d - b)
        } else {
            // Triangle (a, c, d)
            a + fz * (c - a) + fx * (d - c)
        }
    }

    /// Point d'apparition : la première terre émergée et peu pentue en partant du centre,
    /// parcourue en spirale carrée (déterministe). Dans un monde à biomes, toujours en
    /// prairie. Retourne `None` si la carte est sous l'eau.
    pub fn find_spawn(&self) -> Option<(f32, f32)> {
        const STEP_M: f32 = 4.0;
        const MIN_HEIGHT_M: f32 = 2.0;
        const MAX_SLOPE: f32 = 0.5; // dénivelé / distance horizontale

        let half = self.config.half_size();
        let rings = (half / STEP_M) as i32;
        for ring in 0..rings {
            for (dx, dz) in square_ring(ring) {
                let (x, z) = (dx as f32 * STEP_M, dz as f32 * STEP_M);
                let h = self.height_at(x, z);
                let slope = [(1.0, 0.0), (0.0, 1.0)]
                    .iter()
                    .map(|(ox, oz)| (self.height_at(x + ox, z + oz) - h).abs())
                    .fold(0.0, f32::max);
                if h >= MIN_HEIGHT_M
                    && slope <= MAX_SLOPE
                    && self.biome_at(x, z).is_none_or(|b| b == Biome::Meadow)
                {
                    return Some((x, z));
                }
            }
        }
        None
    }

    /// Distance du premier point de terrain touché par un rayon (`direction` normalisée).
    ///
    /// Marche par pas de 25 cm puis affine par dichotomie. Gameplay uniquement
    /// (visée, placement) : ne sert pas à la génération.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<f32> {
        const STEP_M: f32 = 0.25;
        let below = |t: f32| {
            let p = origin + direction * t;
            p.y <= self.height_at(p.x, p.z)
        };
        if below(0.0) {
            return Some(0.0);
        }
        let mut previous = 0.0;
        let mut t = STEP_M;
        while t <= max_distance + STEP_M {
            let t_clamped = t.min(max_distance);
            if below(t_clamped) {
                let (mut lo, mut hi) = (previous, t_clamped);
                for _ in 0..12 {
                    let mid = (lo + hi) / 2.0;
                    if below(mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                return Some(hi);
            }
            if t_clamped >= max_distance {
                break;
            }
            previous = t_clamped;
            t += STEP_M;
        }
        None
    }

    /// Indique si l'on peut marcher en ligne droite entre deux points sans eau profonde.
    pub fn walkable_line(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        let (dx, dz) = (to.0 - from.0, to.1 - from.1);
        let steps = (dx.abs().max(dz.abs()).ceil() as usize).max(1);
        (0..=steps).all(|k| {
            let t = k as f32 / steps as f32;
            self.height_at(from.0 + dx * t, from.1 + dz * t) >= -MAX_WADING_DEPTH_M
        })
    }

    /// Empreinte des hauteurs (FNV-1a sur les bits), pour les tests de déterminisme.
    pub fn checksum(&self) -> u64 {
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        for h in &self.heights {
            for byte in h.to_bits().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
            }
        }
        hash
    }
}

/// Bruit du relief continental et son décalage.
struct Continent {
    noise: Perlin,
    offset: (f64, f64),
}

/// Élévation en mètres au point (x, z).
fn elevation_at(
    noise: &Perlin,
    offsets: &[(f64, f64)],
    continent: &Continent,
    biomes: Option<(&ClimateMap, &BiomeRelief)>,
    config: &WorldGenConfig,
    x: f64,
    z: f64,
) -> f64 {
    // Bruit fractal (fBm) normalisé dans [-1, 1].
    let mut frequency = 1.0 / config.base_wavelength_m;
    let mut amplitude = 1.0;
    let (mut sum, mut total) = (0.0, 0.0);
    for &(ox, oz) in offsets {
        sum += amplitude * noise.sample(x * frequency + ox, z * frequency + oz);
        total += amplitude;
        frequency *= config.lacunarity;
        amplitude *= config.persistence;
    }
    let mut e = sum / total + config.land_bias;
    if config.continent_weight != 0.0 {
        let f = 1.0 / config.continent_wavelength_m;
        let (ox, oz) = continent.offset;
        // Deux octaves larges : massifs et grandes plaines, baies sur la côte.
        let c = continent.noise.sample(x * f + ox, z * f + oz)
            + 0.5 * continent.noise.sample(x * f * 2.0 + oz, z * f * 2.0 + ox);
        e += config.continent_weight * c / 1.5;
    }

    // Bande côtière : le terrain plonge vers le fond marin près des bords.
    let half = f64::from(config.half_size());
    let mask = if config.round_coast {
        // Sur les carrés des distances (sans racine) : 1 à l'intérieur du cercle
        // `half - coast_width`, 0 sur le cercle inscrit.
        let inner = half - config.coast_width_m;
        let t = (half * half - (x * x + z * z)) / (half * half - inner * inner);
        smoothstep(t)
    } else {
        smoothstep((half - x.abs().max(z.abs())) / config.coast_width_m)
    };
    let biomes = biomes.map(|(climate, relief)| (climate.weights(x, z), relief));
    if let Some((weights, relief)) = &biomes {
        e = relief.shape(e, weights, x, z, smoothstep((mask - 0.45) / 0.5));
    }
    e = config.border_elevation + (e - config.border_elevation) * mask;

    // e·|e| : plaines douces, reliefs plus marqués en altitude, symétrique sous la mer.
    let h = e * e.abs() * config.max_height_m;
    match &biomes {
        Some((weights, relief)) => relief.carve(h, weights, x, z),
        None => h,
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cases du carré de « rayon » `ring` autour de l'origine, dans un ordre fixe.
pub(crate) fn square_ring(ring: i32) -> Vec<(i32, i32)> {
    if ring == 0 {
        return vec![(0, 0)];
    }
    let mut cells = Vec::with_capacity(8 * ring as usize);
    for k in -ring..ring {
        cells.push((k, -ring)); // bas, vers la droite
        cells.push((ring, k)); // droite, vers le haut
        cells.push((-k, ring)); // haut, vers la gauche
        cells.push((-ring, -k)); // gauche, vers le bas
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_config() -> WorldGenConfig {
        WorldGenConfig {
            size_m: 128,
            ..WorldGenConfig::default()
        }
    }

    #[test]
    fn same_seed_and_config_give_same_terrain() {
        let config = small_config();
        let a = HeightField::generate(WorldSeed(1234), &config);
        let b = HeightField::generate(WorldSeed(1234), &config);
        assert_eq!(a.checksum(), b.checksum());
    }

    #[test]
    fn different_seeds_give_different_terrain() {
        let config = small_config();
        let a = HeightField::generate(WorldSeed(1), &config);
        let b = HeightField::generate(WorldSeed(2), &config);
        assert_ne!(a.checksum(), b.checksum());
    }

    /// Seed de référence : si ce test casse, le relief a changé.
    /// Vérifier que c'est voulu, incrémenter `WORLDGEN_VERSION`, puis mettre à jour la valeur.
    #[test]
    fn reference_seed_checksum() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::default());
        assert_eq!(field.checksum(), REFERENCE_CHECKSUM_SEED_42);
    }

    /// Relief inchangé depuis la v1.
    const REFERENCE_CHECKSUM_SEED_42: u64 = 15_990_239_262_009_807_748;

    /// Île de référence (même code que l'île de 8 km, en plus petit) : si ce test casse,
    /// le relief des grandes îles a changé. Même procédure que pour la carte de 512 m.
    #[test]
    fn reference_island_checksum() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::island(1024));
        assert_eq!(field.checksum(), REFERENCE_ISLAND_SEED_42);
    }

    const REFERENCE_ISLAND_SEED_42: u64 = 16_956_000_996_035_869_446;

    /// Île à biomes de référence (v5). Même procédure.
    #[test]
    fn reference_biome_island_checksum() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::biome_island(1024));
        assert_eq!(field.checksum(), REFERENCE_BIOME_ISLAND_SEED_42);
    }

    const REFERENCE_BIOME_ISLAND_SEED_42: u64 = 15_786_832_543_656_250_784;

    /// Tous les biomes ont une vraie place sur toutes les îles, et le relief les respecte.
    #[test]
    fn every_island_has_every_biome() {
        for seed in 0..12 {
            let field = HeightField::generate(WorldSeed(seed), &WorldGenConfig::biome_island(2048));
            let (land, shares, _) = land_shares(&field);
            assert!((0.3..0.65).contains(&land), "seed {seed} : terre {land}");
            for biome in Biome::ALL {
                assert!(
                    shares[biome as usize] > 0.04,
                    "seed {seed} : {} {:.3}",
                    biome.name(),
                    shares[biome as usize]
                );
            }
            let (x, z) = field.find_spawn().expect("point d'apparition");
            assert_eq!(field.biome_at(x, z), Some(Biome::Meadow));
            assert!(
                x.abs().max(z.abs()) <= 64.0,
                "seed {seed} : départ décentré"
            );
        }
    }

    /// Les mares se traversent à pied : jamais plus profondes que le gué.
    #[test]
    fn marsh_pools_can_be_waded() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::biome_island(2048));
        let mut pools = 0;
        for j in (0..field.samples()).step_by(4) {
            for i in (0..field.samples()).step_by(4) {
                let (x, z) = field.sample_position(i, j);
                let inland = x * x + z * z < 550.0 * 550.0;
                if inland && field.biome_weights(x, z).unwrap().of(Biome::Marsh) > 0.999 {
                    let h = field.sample(i, j);
                    assert!(h >= -MAX_WADING_DEPTH_M, "{h} m en ({x}, {z})");
                    pools += usize::from(h < 0.0);
                }
            }
        }
        assert!(pools > 50, "{pools} points sous l'eau");
    }

    #[test]
    fn raycast_finds_the_ground_below() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::default());
        let (x, z) = (10.0, -5.0);
        let ground = field.height_at(x, z);
        let origin = Vec3::new(x, ground + 5.0, z);
        let t = field
            .raycast(origin, Vec3::NEG_Y, 20.0)
            .expect("sol touché");
        assert!((t - 5.0).abs() < 0.01, "{t}");
        assert_eq!(
            field.raycast(origin, Vec3::NEG_Y, 3.0),
            None,
            "hors de portée"
        );
        assert_eq!(field.raycast(origin, Vec3::Y, 20.0), None, "vers le ciel");
    }

    #[test]
    fn grid_has_expected_size() {
        let field = HeightField::generate(WorldSeed(5), &small_config());
        assert_eq!(field.samples(), 129);
        assert_eq!(field.sample_position(0, 0), (-64.0, -64.0));
        assert_eq!(field.sample_position(128, 128), (64.0, 64.0));
    }

    #[test]
    fn border_is_under_the_sea() {
        let field = HeightField::generate(WorldSeed(77), &small_config());
        let last = field.samples() - 1;
        for k in 0..field.samples() {
            for (i, j) in [(k, 0), (k, last), (0, k), (last, k)] {
                assert!(field.sample(i, j) < 0.0, "bord émergé en ({i}, {j})");
            }
        }
    }

    #[test]
    fn height_at_matches_samples_on_grid_points() {
        let field = HeightField::generate(WorldSeed(3), &small_config());
        for (i, j) in [(0, 0), (10, 20), (64, 64), (127, 3), (128, 128)] {
            let (x, z) = field.sample_position(i, j);
            assert_eq!(field.height_at(x, z), field.sample(i, j));
        }
    }

    #[test]
    fn height_at_follows_the_mesh_diagonal() {
        let field = HeightField::generate(WorldSeed(3), &small_config());
        let (x, z) = field.sample_position(30, 40);
        let a = field.sample(30, 40);
        let d = field.sample(31, 41);
        // Le milieu de la diagonale est la moyenne de ses deux extrémités.
        let mid = field.height_at(x + 0.5, z + 0.5);
        assert!((mid - (a + d) / 2.0).abs() < 1e-4);
    }

    #[test]
    fn spawn_is_on_dry_land_for_many_seeds() {
        let config = WorldGenConfig::default();
        for seed in 0..12 {
            let field = HeightField::generate(WorldSeed(seed), &config);
            let (x, z) = field.find_spawn().expect("aucun point d'apparition");
            let half = config.half_size();
            assert!(x.abs() <= half && z.abs() <= half);
            assert!(field.height_at(x, z) >= 2.0, "seed {seed}");
        }
    }

    /// Outil : vue du dessus d'îles à biomes (une image PPM par seed, 1 pixel = 8 m), avec
    /// la part de chaque biome.
    /// `ASCENSION_PREVIEW_DIR=dossier cargo test --release preview_islands -- --ignored --nocapture`
    #[test]
    #[ignore = "outil manuel"]
    fn preview_islands() {
        let Ok(dir) = std::env::var("ASCENSION_PREVIEW_DIR") else {
            return;
        };
        let config = WorldGenConfig::biome_island(ISLAND_SIZE_M);
        for seed in [1, 2, 3, 4, 5, 42] {
            let start = std::time::Instant::now();
            let field = HeightField::generate(WorldSeed(seed), &config);
            let elapsed = start.elapsed();
            let step = 8;
            let side = (field.samples() - 1) / step;
            let image = format!("P6 {side} {side} 255\n")
                .into_bytes()
                .into_iter()
                .chain(
                    crate::ui::map::render_map(&field, side)
                        .chunks(4)
                        .flat_map(|p| p[..3].to_vec()),
                )
                .collect::<Vec<u8>>();
            std::fs::write(format!("{dir}/island-{seed}.ppm"), image).unwrap();
            let (land, shares, peak) = land_shares(&field);
            println!(
                "seed {seed} : {:.0} ms, terre {:.0} %, sommet {peak:.0} m, spawn {:?}, {}",
                elapsed.as_secs_f64() * 1000.0,
                land * 100.0,
                field.find_spawn(),
                Biome::ALL
                    .map(|b| format!("{} {:.0} %", b.name(), shares[b as usize] * 100.0))
                    .join(", ")
            );
        }
    }

    /// Part de terre émergée, part de chaque biome sur la terre, plus haut sommet.
    fn land_shares(field: &HeightField) -> (f32, [f32; Biome::COUNT], f32) {
        let step = 16;
        let side = (field.samples() - 1) / step;
        let mut counts = [0usize; Biome::COUNT];
        let mut peak = f32::MIN;
        for j in 0..side {
            for i in 0..side {
                let h = field.sample(i * step, j * step);
                peak = peak.max(h);
                if h > 0.0 {
                    let (x, z) = field.sample_position(i * step, j * step);
                    counts[field.biome_at(x, z).unwrap() as usize] += 1;
                }
            }
        }
        let land: usize = counts.iter().sum();
        (
            land as f32 / (side * side) as f32,
            counts.map(|c| c as f32 / land as f32),
            peak,
        )
    }

    #[test]
    fn square_rings_cover_each_cell_once() {
        for ring in 0..5 {
            let cells = square_ring(ring);
            let expected = if ring == 0 { 1 } else { 8 * ring as usize };
            assert_eq!(cells.len(), expected);
            let mut sorted = cells.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), expected);
            assert!(cells.iter().all(|(x, z)| x.abs().max(z.abs()) == ring));
        }
    }
}
