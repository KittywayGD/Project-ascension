//! Biomes de l'île : climat, limites entre régions et relief propre à chacune.
//!
//! Module en Rust pur, soumis aux mêmes règles de déterminisme que `generation.rs`
//! (opérations IEEE exactes et polynômes uniquement). Il fait partie de
//! `WORLDGEN_VERSION` (v5) et ne concerne que les mondes créés avec des biomes :
//! les parties plus anciennes régénèrent leur carte sans jamais passer par ici.
//!
//! **Climat** : deux valeurs lentes, température et humidité. Chacune est une pente qui
//! traverse l'île (direction tirée de la seed) plus du bruit. Les pentes garantissent que
//! tous les biomes existent sur toutes les îles ; le bruit rend leurs frontières naturelles.
//! Chaque biome est un point de cet espace ; un lieu appartient au biome le plus proche.
//! Le centre de l'île, où l'on apparaît, est toujours tempéré.

use super::noise::{Perlin, SplitMix64};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Biome {
    /// Collines douces et herbeuses, bosquets. Biome de départ.
    Meadow,
    /// Forêt dense et vallonnée.
    Forest,
    /// Plateaux de latérite rouge en gradins, buttes, cactus.
    Badlands,
    /// Terres basses et plates, mares, roseaux.
    Marsh,
    /// Crêtes granitiques, conifères puis neige.
    Mountains,
}

impl Biome {
    pub const COUNT: usize = 5;
    /// Ordre des poids de [`BiomeWeights`].
    pub const ALL: [Biome; Biome::COUNT] = [
        Biome::Meadow,
        Biome::Forest,
        Biome::Badlands,
        Biome::Marsh,
        Biome::Mountains,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Biome::Meadow => "prairie",
            Biome::Forest => "forêt",
            Biome::Badlands => "badlands",
            Biome::Marsh => "marais",
            Biome::Mountains => "montagnes",
        }
    }

    /// Place du biome dans l'espace (température, humidité).
    fn anchor(self) -> (f64, f64) {
        match self {
            Biome::Meadow => (0.0, 0.0),
            Biome::Forest => (-0.25, 0.85),
            Biome::Badlands => (0.75, -0.60),
            Biome::Marsh => (0.80, 0.70),
            Biome::Mountains => (-0.80, -0.45),
        }
    }
}

/// Largeur des transitions, en écart de distances au carré dans l'espace climatique
/// (environ 250 m de part et d'autre de la frontière sur l'île de 8 km).
const BLEND: f64 = 0.24;

/// Part de chaque biome en un point, dans l'ordre de [`Biome::ALL`] ; la somme vaut 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeWeights(pub [f32; Biome::COUNT]);

impl BiomeWeights {
    fn from_climate(temperature: f64, humidity: f64) -> Self {
        let distances = Biome::ALL.map(|biome| {
            let (t, h) = biome.anchor();
            let (dt, dh) = (temperature - t, humidity - h);
            dt * dt + dh * dh
        });
        let nearest = distances.iter().copied().fold(f64::MAX, f64::min);
        let raw = distances.map(|d| smoothstep(1.0 - (d - nearest) / BLEND));
        let total: f64 = raw.iter().sum();
        Self(raw.map(|w| (w / total) as f32))
    }

    pub fn of(&self, biome: Biome) -> f32 {
        self.0[biome as usize]
    }

    /// Biome le plus présent.
    pub fn dominant(&self) -> Biome {
        let mut best = Biome::Meadow;
        for biome in Biome::ALL {
            if self.of(biome) > self.of(best) {
                best = biome;
            }
        }
        best
    }

    /// Tire un biome selon les poids (`roll` dans [0, 1)) : dans une transition, les
    /// plantes des deux biomes se mélangent peu à peu.
    pub fn pick(&self, roll: f32) -> Biome {
        let mut left = roll;
        for biome in Biome::ALL {
            let w = self.of(biome);
            if left < w {
                return biome;
            }
            left -= w;
        }
        self.dominant()
    }

    /// Moyenne pondérée d'une valeur par biome.
    pub fn blend(&self, value: impl Fn(Biome) -> f32) -> f32 {
        Biome::ALL
            .into_iter()
            .filter(|b| self.of(*b) > 0.0)
            .map(|b| self.of(b) * value(b))
            .sum()
    }
}

/// Écart entre deux échantillons du climat. Il varie lentement : 8 m suffisent largement.
const CLIMATE_CELL_M: f64 = 8.0;

/// Climat de toute la carte, échantillonné sur une grille large et interpolé.
#[derive(Debug, Clone)]
pub struct ClimateMap {
    half: f64,
    /// Échantillons par côté.
    side: usize,
    /// (température, humidité), ligne par ligne selon z, puis x.
    values: Vec<[f32; 2]>,
}

/// Directions possibles de la pente de température (vecteurs unitaires exacts).
const DIRECTIONS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (0.8, 0.6),
    (0.0, 1.0),
    (-0.6, 0.8),
    (-1.0, 0.0),
    (-0.8, -0.6),
    (0.0, -1.0),
    (0.6, -0.8),
];

impl ClimateMap {
    pub fn generate(seed: u64, size_m: u32) -> Self {
        let half = f64::from(size_m) / 2.0;
        let side = (f64::from(size_m) / CLIMATE_CELL_M) as usize + 1;
        let mut rng = SplitMix64::new(seed ^ 0xC11A_7E00_B10E_0005);
        let (ax, az) = DIRECTIONS[(rng.next_u64() % 8) as usize];
        // L'humidité est perpendiculaire à la température, dans un sens ou dans l'autre.
        let turn = if rng.next_u64().is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let (bx, bz) = (-az * turn, ax * turn);
        let offsets: [f64; 4] = std::array::from_fn(|_| rng.next_f64() * 4096.0);
        let temperature = Perlin::new(seed ^ 0x7E3F_0000_0000_0005);
        let humidity = Perlin::new(seed ^ 0x3A1D_0000_0000_0005);

        // Tout est proportionnel à l'île : les plus petites ont aussi tous les biomes.
        let radius = half * 0.58;
        let wavelength = half * 0.42;
        let calm = half * 0.16;
        let values = (0..side * side)
            .map(|k| {
                let x = (k % side) as f64 * CLIMATE_CELL_M - half;
                let z = (k / side) as f64 * CLIMATE_CELL_M - half;
                let noise = |perlin: &Perlin, ox: f64, oz: f64| {
                    let (u, v) = (x / wavelength + ox, z / wavelength + oz);
                    perlin.sample(u, v)
                        + 0.55 * perlin.sample(u * 2.3 + oz, v * 2.3 + ox)
                        + 0.20 * perlin.sample(u * 6.1 - ox, v * 6.1 - oz)
                        + 0.07 * perlin.sample(u * 17.0 + ox, v * 17.0 - oz)
                };
                // Sans bruit au centre : le point d'apparition est en pleine prairie.
                let away = smoothstep((x * x + z * z) / (calm * calm));
                let t = (ax * x + az * z) / radius
                    + 0.85 * away * noise(&temperature, offsets[0], offsets[1]);
                let h = (bx * x + bz * z) / radius
                    + 0.85 * away * noise(&humidity, offsets[2], offsets[3]);
                [t as f32, h as f32]
            })
            .collect();
        Self { half, side, values }
    }

    /// Part de chaque biome en (x, z).
    pub fn weights(&self, x: f64, z: f64) -> BiomeWeights {
        let last = (self.side - 1) as f64;
        let gx = ((x + self.half) / CLIMATE_CELL_M).clamp(0.0, last);
        let gz = ((z + self.half) / CLIMATE_CELL_M).clamp(0.0, last);
        let i = (gx.floor() as usize).min(self.side - 2);
        let j = (gz.floor() as usize).min(self.side - 2);
        let (fx, fz) = (gx - i as f64, gz - j as f64);
        let at = |i: usize, j: usize, c: usize| f64::from(self.values[j * self.side + i][c]);
        let mix = |c: usize| {
            let top = at(i, j, c) + fx * (at(i + 1, j, c) - at(i, j, c));
            let bottom = at(i, j + 1, c) + fx * (at(i + 1, j + 1, c) - at(i, j + 1, c));
            top + fz * (bottom - top)
        };
        BiomeWeights::from_climate(mix(0), mix(1))
    }
}

/// Hauteur d'un gradin des badlands, en mètres.
pub const TERRACE_M: f64 = 11.0;

/// Relief propre aux biomes, appliqué au relief général de l'île.
#[derive(Debug, Clone)]
pub struct BiomeRelief {
    noise: Perlin,
    offset: (f64, f64),
    /// Rayon autour du centre où le sol est relevé, pour toujours y avoir de la terre.
    home: f64,
}

impl BiomeRelief {
    pub fn new(seed: u64, size_m: u32) -> Self {
        let mut rng = SplitMix64::new(seed ^ 0x8E11_EF00_B10E_0005);
        Self {
            noise: Perlin::new(seed ^ 0x2E11_EF00_0000_0005),
            offset: (rng.next_f64() * 4096.0, rng.next_f64() * 4096.0),
            home: f64::from(size_m) * 0.09,
        }
    }

    /// Bruit de longueur d'onde `scale_m`, décalé par `salt` pour ne pas se répéter.
    fn sample(&self, x: f64, z: f64, scale_m: f64, salt: f64) -> f64 {
        self.noise.sample(
            x / scale_m + self.offset.0 + salt,
            z / scale_m + self.offset.1 - salt,
        )
    }

    /// Élévation normalisée, **avant** la côte : chaque biome est plus ou moins haut et
    /// accidenté. Les marais sont aplatis juste au-dessus de la mer. `inland` (dans [0, 1])
    /// rend peu à peu son relief d'origine à la côte : elle garde ses baies et ses îlots.
    pub fn shape(&self, e: f64, weights: &BiomeWeights, x: f64, z: f64, inland: f64) -> f64 {
        let shaped: f64 = Biome::ALL
            .into_iter()
            .map(|biome| {
                let w = f64::from(weights.of(biome));
                let value = match biome {
                    Biome::Meadow => 0.20 + 0.72 * (e - 0.16),
                    Biome::Forest => 0.24 + 0.85 * (e - 0.16),
                    Biome::Badlands => 0.38 + 0.50 * (e - 0.16),
                    Biome::Marsh => 0.13 + 0.16 * (e - 0.16),
                    Biome::Mountains => 0.42 + 0.60 * (e - 0.16),
                };
                w * value
            })
            .sum();
        let d = (x * x + z * z) / (self.home * self.home);
        let keep = 0.15 + 0.85 * inland;
        e + (shaped - e) * keep + 0.14 * smoothstep(1.0 - d)
    }

    /// Hauteur finale, en mètres, à partir du relief général `h`.
    pub fn carve(&self, h: f64, weights: &BiomeWeights, x: f64, z: f64) -> f64 {
        let w = |biome| f64::from(weights.of(biome));
        let mut out = h;

        let forest = w(Biome::Forest);
        if forest > 0.0 {
            // Vallons courts, absents du rivage.
            let hills = self.sample(x, z, 95.0, 3.7) + 0.5 * self.sample(x, z, 41.0, 9.1);
            out += forest * smoothstep((h - 1.0) / 8.0) * 4.0 * hills;
        }
        let mountains = w(Biome::Mountains);
        if mountains > 0.0 {
            out += mountains * smoothstep((h - 2.0) / 22.0) * 175.0 * self.ridges(x, z);
        }
        let badlands = w(Biome::Badlands);
        if badlands > 0.0 {
            // Buttes isolées, puis gradins : sommets plats, parois raides.
            let butte = smoothstep((self.sample(x, z, 310.0, 21.3) - 0.22) / 0.16);
            let raw = h + 24.0 * butte + 2.5 * self.sample(x, z, 60.0, 5.9);
            let q = raw / TERRACE_M;
            let floor = q.floor();
            let r = q - floor;
            let stepped = (floor + 0.14 * r + 0.86 * smoothstep((r - 0.70) / 0.16)) * TERRACE_M;
            out += badlands * smoothstep((h - 2.0) / 7.0) * (stepped - h);
        }
        let marsh = w(Biome::Marsh);
        if marsh > 0.0 {
            // Sol à fleur d'eau et mares : jamais assez profondes pour bloquer le passage.
            // Étangs et terres fermes à grande échelle, mares à petite échelle.
            let pools = 0.75
                + 2.3 * self.sample(x, z, 260.0, 61.9)
                + 1.0 * self.sample(x, z, 72.0, 13.7)
                + 0.4 * self.sample(x, z, 23.0, 31.1);
            let land = smoothstep((h + 0.4) / 1.6);
            out += marsh * land * (pools.max(-0.9) - h);
        }
        out
    }

    /// Crêtes dans [0, 1] : quatre octaves de bruit replié. Le détail s'efface dans les
    /// vallées, qui restent praticables (et constructibles).
    fn ridges(&self, x: f64, z: f64) -> f64 {
        let (mut scale, mut amplitude, mut carry) = (820.0, 1.0, 1.0);
        let (mut sum, mut total) = (0.0, 0.0);
        for octave in 0..4 {
            let fold = 1.0
                - self
                    .sample(x, z, scale, 47.0 + 11.0 * f64::from(octave))
                    .abs();
            let ridge = fold * fold * carry;
            sum += amplitude * ridge;
            total += amplitude;
            carry = (ridge * 1.4).min(1.0);
            scale *= 0.46;
            amplitude *= 0.45;
        }
        let r = sum / total;
        r * r
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_sum_to_one_and_vary_smoothly() {
        let climate = ClimateMap::generate(42, 2048);
        let mut previous: Option<BiomeWeights> = None;
        for k in 0..4000 {
            let x = -1000.0 + f64::from(k) * 0.5;
            let weights = climate.weights(x, 130.0);
            let sum: f32 = weights.0.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "somme {sum}");
            if let Some(before) = previous {
                for (a, b) in before.0.iter().zip(weights.0) {
                    assert!((a - b).abs() < 0.08, "saut de biome en x = {x}");
                }
            }
            previous = Some(weights);
        }
    }

    #[test]
    fn the_center_is_always_meadow() {
        for seed in 0..32 {
            let climate = ClimateMap::generate(seed, 8192);
            assert!(climate.weights(0.0, 0.0).of(Biome::Meadow) > 0.99);
            assert_eq!(
                climate.weights(250.0, -250.0).dominant(),
                Biome::Meadow,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn picking_follows_the_weights() {
        let weights = BiomeWeights([0.25, 0.0, 0.75, 0.0, 0.0]);
        assert_eq!(weights.pick(0.0), Biome::Meadow);
        assert_eq!(weights.pick(0.24), Biome::Meadow);
        assert_eq!(weights.pick(0.26), Biome::Badlands);
        assert_eq!(weights.pick(0.999), Biome::Badlands);
        assert_eq!(weights.dominant(), Biome::Badlands);
    }
}
