//! Maillage du terrain par secteurs (chunks) à partir de la heightmap.
//!
//! Tous les chunks lisent la même heightmap globale (hauteurs ET normales) :
//! les sommets partagés aux frontières sont identiques, donc pas de fissures.

use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::biome::{Biome, BiomeWeights, TERRACE_M};
use super::generation::HeightField;
use super::noise::Perlin;

/// Sel du bruit de couleur du sol : purement visuel, indépendant du relief.
const COLOR_NOISE_SALT: u64 = 0xC010_7E55;
/// Taille des taches de couleur de l'herbe, en mètres.
const COLOR_NOISE_SCALE_M: f64 = 38.0;

/// Côté d'une tuile, en **échantillons** de son niveau : 64 cellules, soit 64 m au niveau 0.
pub const CHUNK_CELLS: usize = 64;

/// Une tuile est découpée en quatre dès que le joueur est à moins de ce multiple de son
/// côté. Pleine résolution jusqu'à ~250 m, un sommet tous les 2 m jusqu'à ~500 m, etc.
const SPLIT_FACTOR: f32 = 2.0;

/// Tuile de terrain d'un quadtree : au niveau `level`, elle couvre `64 × 2^level` cellules
/// et prend un échantillon sur `2^level`. Les indices ne dépendent que de la carte.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TerrainTile {
    pub level: u8,
    pub x: usize,
    pub z: usize,
}

impl TerrainTile {
    /// Écart entre deux sommets, en cellules.
    pub fn stride(self) -> usize {
        1 << self.level
    }

    /// Côté de la tuile, en cellules.
    pub fn span(self) -> usize {
        CHUNK_CELLS << self.level
    }

    fn children(self) -> [TerrainTile; 4] {
        let (x, z, level) = (self.x * 2, self.z * 2, self.level - 1);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dz)| TerrainTile {
            level,
            x: x + dx,
            z: z + dz,
        })
    }
}

/// Niveau de la tuile racine, qui couvre toute la carte.
fn root_level(field: &HeightField) -> u8 {
    let cells = field.samples() - 1;
    let mut level = 0;
    while CHUNK_CELLS << level < cells {
        level += 1;
    }
    level
}

/// Nombre de tuiles du niveau 0 par côté.
#[cfg(test)]
pub fn chunk_count(field: &HeightField) -> usize {
    (field.samples() - 1).div_ceil(CHUNK_CELLS)
}

/// Plage de cellules couverte par une tuile le long d'un axe : `[start, end)`.
fn cell_range(field: &HeightField, tile: TerrainTile, index: usize) -> (usize, usize) {
    let cells = field.samples() - 1;
    let start = index * tile.span();
    (start.min(cells), (start + tile.span()).min(cells))
}

/// Tuiles à afficher pour un joueur en (x, z) : fines près de lui, grossières au loin.
/// Elles couvrent toute la carte sans se chevaucher.
pub fn select_tiles(field: &HeightField, x: f32, z: f32) -> Vec<TerrainTile> {
    let mut tiles = Vec::new();
    let mut stack = vec![TerrainTile {
        level: root_level(field),
        x: 0,
        z: 0,
    }];
    let cell = field.config().cell_size_m;
    while let Some(tile) = stack.pop() {
        let (i0, i1) = cell_range(field, tile, tile.x);
        let (j0, j1) = cell_range(field, tile, tile.z);
        if i0 >= i1 || j0 >= j1 {
            continue; // hors carte (carte non carrée en puissance de deux)
        }
        let (x0, z0) = field.sample_position(i0, j0);
        let (x1, z1) = field.sample_position(i1, j1);
        let dx = (x0 - x).max(x - x1).max(0.0);
        let dz = (z0 - z).max(z - z1).max(0.0);
        let distance = dx.hypot(dz);
        if tile.level > 0 && distance < SPLIT_FACTOR * tile.span() as f32 * cell {
            stack.extend(tile.children());
        } else {
            tiles.push(tile);
        }
    }
    tiles
}

/// Coin (x, z) de la tuile dans le monde : sert de translation à son entité.
pub fn chunk_origin(field: &HeightField, tile: TerrainTile) -> Vec3 {
    let (i0, _) = cell_range(field, tile, tile.x);
    let (j0, _) = cell_range(field, tile, tile.z);
    let (x, z) = field.sample_position(i0, j0);
    Vec3::new(x, 0.0, z)
}

/// Indices des échantillons d'une tuile sur un axe : tous les `stride`, bord final compris.
fn axis_samples(start: usize, end: usize, stride: usize) -> Vec<usize> {
    let mut samples: Vec<usize> = (start..end).step_by(stride).collect();
    samples.push(end);
    samples
}

/// Construit le maillage d'une tuile, en coordonnées locales à la tuile.
///
/// Une « jupe » descend le long des quatre bords : entre une tuile fine et une tuile
/// grossière voisine, les bords ne coïncident pas exactement et la jupe cache la fente.
pub fn build_chunk_mesh(field: &HeightField, tile: TerrainTile) -> Mesh {
    let (i0, i1) = cell_range(field, tile, tile.x);
    let (j0, j1) = cell_range(field, tile, tile.z);
    let stride = tile.stride();
    let columns = axis_samples(i0, i1, stride);
    let rows = axis_samples(j0, j1, stride);
    let (width, depth) = (columns.len(), rows.len());
    let origin = chunk_origin(field, tile);
    let cell = field.config().cell_size_m;
    // Coordonnées globales : deux tuiles voisines obtiennent la même couleur à la frontière.
    let tint = Perlin::new(field.seed().0 ^ COLOR_NOISE_SALT);

    let vertex_count = width * depth + 2 * (width + depth);
    let mut positions = Vec::with_capacity(vertex_count);
    let mut normals = Vec::with_capacity(vertex_count);
    let mut uvs = Vec::with_capacity(vertex_count);
    let mut colors = Vec::with_capacity(vertex_count);

    for &j in &rows {
        for &i in &columns {
            let (x, z) = field.sample_position(i, j);
            let h = field.sample(i, j);
            let normal = sample_normal(field, i, j, stride, cell);
            positions.push([x - origin.x, h, z - origin.z]);
            normals.push(normal.to_array());
            // UV en mètres / 16 : prêt pour une texture qui se répète tous les 16 m.
            uvs.push([x / 16.0, z / 16.0]);
            let variation = tint.sample(
                f64::from(x) / COLOR_NOISE_SCALE_M,
                f64::from(z) / COLOR_NOISE_SCALE_M,
            ) as f32;
            colors.push(match field.biome_weights(x, z) {
                Some(weights) => biome_ground_color(h, normal.y, variation, &weights),
                None => ground_color(h, normal.y, variation),
            });
        }
    }

    let mut indices = Vec::with_capacity((width - 1) * (depth - 1) * 6 + 12 * (width + depth));
    for lj in 0..depth - 1 {
        for li in 0..width - 1 {
            let a = (lj * width + li) as u32;
            let b = a + 1;
            let c = a + width as u32;
            let d = c + 1;
            // Diagonale a → d, identique à `HeightField::height_at`. Ordre antihoraire vu du dessus.
            indices.extend_from_slice(&[a, d, b, a, c, d]);
        }
    }

    // Jupes : chaque bord est recopié plus bas. Les deux faces sont émises (pas de souci
    // d'orientation) ; à pleine résolution, elles restent sous le sol, donc invisibles.
    let skirt = (2.0 * stride as f32 * cell).clamp(1.0, 48.0);
    let edges: [Vec<usize>; 4] = [
        (0..width).collect(),
        (0..width).map(|i| (depth - 1) * width + i).collect(),
        (0..depth).map(|j| j * width).collect(),
        (0..depth).map(|j| j * width + width - 1).collect(),
    ];
    for edge in edges {
        let first = positions.len() as u32;
        for &top in &edge {
            let [x, y, z] = positions[top];
            positions.push([x, y - skirt, z]);
            normals.push(normals[top]);
            uvs.push(uvs[top]);
            colors.push(colors[top]);
        }
        for k in 0..edge.len() - 1 {
            let (a, b) = (edge[k] as u32, edge[k + 1] as u32);
            let (c, d) = (first + k as u32, first + k as u32 + 1);
            indices.extend_from_slice(&[a, c, b, b, c, d, a, b, c, b, d, c]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Normale par différences centrées sur la heightmap globale, à l'échelle de la tuile
/// (`stride` cellules) : une tuile lointaine n'hérite pas des détails qu'elle n'affiche pas.
fn sample_normal(field: &HeightField, i: usize, j: usize, stride: usize, cell: f32) -> Vec3 {
    let step = 2.0 * stride as f32 * cell;
    let dhdx = (field.sample(i + stride, j) - field.sample(i.saturating_sub(stride), j)) / step;
    let dhdz = (field.sample(i, j + stride) - field.sample(i, j.saturating_sub(stride))) / step;
    Vec3::new(-dhdx, 1.0, -dhdz).normalize()
}

/// Couleur du sol selon l'altitude, la pente (`up` = composante verticale de la normale)
/// et une variation lente dans [-1, 1] (taches d'herbe plus sèche ou plus grasse).
///
/// Paliers de pente : herbe jusqu'à ~25°, terre de 25 à 37°, roche au-delà de ~40°.
/// La roche reste ainsi réservée aux vraies falaises au lieu de griser toutes les collines.
fn ground_color(height: f32, up: f32, variation: f32) -> [f32; 4] {
    let linear = |r, g, b| Color::srgb(r, g, b).to_linear().to_vec4();
    let seabed = linear(0.50, 0.46, 0.36);
    let sand = linear(0.84, 0.77, 0.56);
    let grass_lush = linear(0.27, 0.46, 0.18);
    let grass_dry = linear(0.46, 0.53, 0.25);
    let meadow_high = linear(0.40, 0.50, 0.28);
    let dirt = linear(0.40, 0.39, 0.25);
    let rock = linear(0.47, 0.45, 0.42);

    let patch = smoothstep(variation * 1.6 * 0.5 + 0.5);
    let grass = grass_lush
        .lerp(grass_dry, patch)
        .lerp(meadow_high, smoothstep((height - 25.0) / 40.0) * 0.6);
    let mut color = if height < 0.0 {
        seabed.lerp(sand, smoothstep((height + 4.0) / 4.0))
    } else {
        sand.lerp(grass, smoothstep((height - 1.0) / 2.0))
    };
    if height >= 0.0 {
        color = color.lerp(dirt, smoothstep((0.92 - up) / 0.10) * 0.5);
    }
    // Transition courte : la roche forme des bandes nettes de falaise, pas un dégradé.
    color = color.lerp(rock, smoothstep((0.76 - up) / 0.05));
    color.to_array()
}

/// Altitude où la neige commence en montagne, en mètres (elle est complète 30 m plus haut).
pub const SNOW_LINE_M: f32 = 112.0;

/// Enneigement dans [0, 1] selon l'altitude et la pente ; la limite ondule avec `variation`.
pub fn snow_cover(height: f32, up: f32, variation: f32) -> f32 {
    let line = SNOW_LINE_M + 14.0 * variation;
    smoothstep((height - line) / 30.0) * smoothstep((up - 0.58) / 0.16)
}

/// Couleurs d'un biome : sol humide ou gras, sol sec, rivage, terre des pentes, roche.
struct Palette {
    lush: Vec4,
    dry: Vec4,
    shore: Vec4,
    dirt: Vec4,
    rock: Vec4,
}

/// Palettes dans l'ordre de `Biome::ALL`, converties une seule fois (une par sommet du
/// terrain et par pixel de la carte serait lent).
static PALETTES: LazyLock<[Palette; Biome::COUNT]> = LazyLock::new(|| Biome::ALL.map(palette));
/// Bandes des parois des badlands, de bas en haut de chaque gradin.
static STRATA: LazyLock<[Vec4; 3]> = LazyLock::new(|| {
    [(0.55, 0.26, 0.18), (0.80, 0.56, 0.38), (0.66, 0.36, 0.22)]
        .map(|(r, g, b)| Color::srgb(r, g, b).to_linear().to_vec4())
});
static SEABED: LazyLock<Vec4> =
    LazyLock::new(|| Color::srgb(0.50, 0.46, 0.36).to_linear().to_vec4());
static SNOW: LazyLock<Vec4> = LazyLock::new(|| Color::srgb(0.93, 0.95, 0.98).to_linear().to_vec4());

fn palette(biome: Biome) -> Palette {
    let linear = |r, g, b| Color::srgb(r, g, b).to_linear().to_vec4();
    let sand = linear(0.84, 0.77, 0.56);
    match biome {
        Biome::Meadow => Palette {
            lush: linear(0.31, 0.51, 0.18),
            dry: linear(0.52, 0.59, 0.25),
            shore: sand,
            dirt: linear(0.42, 0.39, 0.25),
            rock: linear(0.49, 0.47, 0.43),
        },
        Biome::Forest => Palette {
            lush: linear(0.20, 0.35, 0.13),
            dry: linear(0.34, 0.37, 0.16),
            shore: linear(0.66, 0.62, 0.48),
            dirt: linear(0.31, 0.27, 0.19),
            rock: linear(0.40, 0.41, 0.38),
        },
        Biome::Badlands => Palette {
            lush: linear(0.69, 0.41, 0.24),
            dry: linear(0.79, 0.55, 0.34),
            shore: linear(0.82, 0.62, 0.42),
            dirt: linear(0.62, 0.33, 0.20),
            rock: linear(0.61, 0.31, 0.20),
        },
        Biome::Marsh => Palette {
            lush: linear(0.23, 0.36, 0.16),
            dry: linear(0.35, 0.41, 0.19),
            shore: linear(0.31, 0.25, 0.16),
            dirt: linear(0.25, 0.21, 0.15),
            rock: linear(0.34, 0.34, 0.31),
        },
        Biome::Mountains => Palette {
            lush: linear(0.35, 0.47, 0.22),
            dry: linear(0.49, 0.52, 0.30),
            shore: linear(0.62, 0.60, 0.56),
            dirt: linear(0.42, 0.41, 0.37),
            rock: linear(0.52, 0.49, 0.46),
        },
    }
}

/// Bandes de couleur des parois des badlands, selon l'altitude.
fn strata(height: f32) -> Vec4 {
    let band = (height / TERRACE_M as f32 * 3.0).rem_euclid(3.0);
    let k = (band as usize).min(2);
    STRATA[k].lerp(STRATA[(k + 1) % 3], smoothstep(band.fract()))
}

/// Couleur du sol dans un monde à biomes (mêmes paramètres que [`ground_color`]).
pub fn biome_ground_color(
    height: f32,
    up: f32,
    variation: f32,
    weights: &BiomeWeights,
) -> [f32; 4] {
    let mix = |pick: fn(&Palette) -> Vec4| {
        Biome::ALL
            .into_iter()
            .filter(|b| weights.of(*b) > 0.0)
            .map(|b| weights.of(b) * pick(&PALETTES[b as usize]))
            .sum::<Vec4>()
    };
    let ground = mix(|p| p.lush).lerp(mix(|p| p.dry), smoothstep(variation * 0.8 + 0.5));
    let shore = mix(|p| p.shore);
    // Plage étroite ; dans les marais, l'herbe descend jusqu'à l'eau.
    let beach = weights.blend(|b| if b == Biome::Marsh { -0.1 } else { 0.15 });
    let mut color = if height < 0.0 {
        SEABED.lerp(shore, smoothstep((height + 4.0) / 4.0))
    } else {
        shore.lerp(ground, smoothstep((height - beach) / 0.5))
    };
    if height >= 0.0 {
        color = color.lerp(mix(|p| p.dirt), smoothstep((0.92 - up) / 0.10) * 0.5);
    }
    let badlands = weights.of(Biome::Badlands);
    let mut rock = mix(|p| p.rock);
    if badlands > 0.0 {
        rock = rock.lerp(strata(height), badlands);
    }
    // Les parois des badlands se colorent plus tôt : leurs gradins sont courts.
    let steep = 0.76 + 0.14 * badlands;
    color = color.lerp(rock, smoothstep((steep - up) / (0.05 + 0.07 * badlands)));
    let mountains = weights.of(Biome::Mountains);
    if mountains > 0.0 {
        // Roche nue entre l'alpage et la neige.
        let scree = smoothstep((height - 70.0 - 14.0 * variation) / 30.0) * 0.8;
        color = color.lerp(rock, mountains * scree);
        color = color.lerp(*SNOW, mountains * snow_cover(height, up, variation));
    }
    color.w = 1.0;
    color.to_array()
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::{WorldGenConfig, WorldSeed};

    fn field(size_m: u32) -> HeightField {
        let config = WorldGenConfig {
            size_m,
            ..WorldGenConfig::default()
        };
        HeightField::generate(WorldSeed(11), &config)
    }

    fn tile(level: u8, x: usize, z: usize) -> TerrainTile {
        TerrainTile { level, x, z }
    }

    #[test]
    fn chunks_cover_the_whole_map() {
        assert_eq!(chunk_count(&field(512)), 8);
        // Taille non multiple de 64 : un dernier chunk plus étroit.
        let odd = field(100);
        assert_eq!(chunk_count(&odd), 2);
        assert_eq!(cell_range(&odd, tile(0, 1, 0), 1), (64, 100));
    }

    /// Les tuiles choisies couvrent chaque cellule exactement une fois, fines près du
    /// joueur et grossières au loin.
    #[test]
    fn selected_tiles_tile_the_map_without_overlap() {
        let field = field(2048);
        let cells = field.samples() - 1;
        let half = 1024.0;
        for (px, pz) in [(0.0, 0.0), (-1000.0, 300.0), (1023.0, 1023.0)] {
            let tiles = select_tiles(&field, px, pz);
            let mut covered = vec![0u8; cells * cells];
            for t in &tiles {
                let (i0, i1) = cell_range(&field, *t, t.x);
                let (j0, j1) = cell_range(&field, *t, t.z);
                for j in j0..j1 {
                    for i in i0..i1 {
                        covered[j * cells + i] += 1;
                    }
                }
            }
            assert!(covered.iter().all(|&c| c == 1), "joueur en ({px}, {pz})");
            let (i, j) = (
                ((px + half) as usize).min(cells - 1),
                ((pz + half) as usize).min(cells - 1),
            );
            let under = tiles
                .iter()
                .find(|t| {
                    let (i0, i1) = cell_range(&field, **t, t.x);
                    let (j0, j1) = cell_range(&field, **t, t.z);
                    (i0..i1).contains(&i) && (j0..j1).contains(&j)
                })
                .unwrap();
            assert_eq!(under.level, 0, "pleine résolution sous le joueur");
            assert!(
                tiles.iter().any(|t| t.level >= 2),
                "tuiles grossières au loin"
            );
        }
    }

    #[test]
    fn coarse_tiles_skip_samples() {
        let field = field(512);
        let mesh = build_chunk_mesh(&field, tile(2, 0, 0));
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions manquantes");
        };
        // 256 cellules prises une sur quatre : 65 × 65 sommets, plus les jupes.
        assert_eq!(positions.len(), 65 * 65 + 4 * 65);
        assert_eq!(positions[1][0] - positions[0][0], 4.0);
    }

    #[test]
    fn neighbouring_chunks_share_identical_border_vertices() {
        let field = field(128);
        let left = tile(0, 0, 0);
        let right = tile(0, 1, 0);
        let world_positions = |chunk: TerrainTile| -> Vec<[f32; 3]> {
            let mesh = build_chunk_mesh(&field, chunk);
            let origin = chunk_origin(&field, chunk);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions manquantes");
            };
            positions
                .iter()
                .map(|p| [p[0] + origin.x, p[1], p[2] + origin.z])
                .collect()
        };
        let (a, b) = (world_positions(left), world_positions(right));
        let width = CHUNK_CELLS + 1;
        for row in 0..width {
            // Dernière colonne du chunk gauche = première colonne du chunk droit.
            assert_eq!(a[row * width + CHUNK_CELLS], b[row * width]);
        }
    }

    #[test]
    fn steep_slopes_turn_to_rock_and_flat_land_stays_green() {
        let flat = ground_color(20.0, 1.0, 0.0);
        let cliff = ground_color(20.0, 0.5, 0.0);
        // Herbe : vert dominant. Roche : composantes presque égales.
        assert!(flat[1] > flat[0] && flat[1] > flat[2]);
        assert!((cliff[0] - cliff[1]).abs() < 0.05);
    }

    /// Chaque biome a un sol reconnaissable.
    #[test]
    fn biomes_have_distinct_grounds() {
        let pure = |biome: Biome| {
            let mut weights = [0.0; Biome::COUNT];
            weights[biome as usize] = 1.0;
            BiomeWeights(weights)
        };
        let color = |biome, height| biome_ground_color(height, 1.0, 0.0, &pure(biome));
        let meadow = color(Biome::Meadow, 20.0);
        assert!(meadow[1] > meadow[0] && meadow[1] > meadow[2], "vert");
        let badlands = color(Biome::Badlands, 20.0);
        assert!(badlands[0] > 1.5 * badlands[1], "rouge");
        let peak = color(Biome::Mountains, 180.0);
        assert!(peak[..3].iter().all(|c| *c > 0.6), "neige : {peak:?}");
        // Pas de plage de sable dans les marais : l'herbe touche l'eau.
        assert!(color(Biome::Marsh, 0.4)[0] < color(Biome::Meadow, 0.05)[0]);
    }

    #[test]
    fn gentle_hills_stay_green_whatever_the_variation() {
        // Pente de ~20° : encore de l'herbe, pas de roche grise.
        for variation in [-1.0, 0.0, 1.0] {
            let c = ground_color(15.0, 0.94, variation);
            assert!(c[1] > c[0] && c[1] > c[2], "variation {variation} : {c:?}");
        }
    }
}
