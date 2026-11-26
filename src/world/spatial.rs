//! Index spatial en grille : retrouver vite les objets proches d'un point.
//!
//! La carte est découpée en cases carrées de [`BUCKET_M`] ; chaque case liste les objets
//! (rochers, plantes, gisements) dont le **centre** y tombe. Une requête rend tous les
//! objets des cases touchées par un disque : c'est un sur-ensemble, que l'appelant filtre
//! avec sa propre distance. Les résultats d'un test « tous / aucun » sont donc les mêmes
//! que sur la liste complète, en ne regardant qu'une poignée d'objets.

/// Côté d'une case, en mètres. C'est aussi la maille d'affichage des rochers et plantes.
pub const BUCKET_M: f32 = 64.0;

#[derive(Debug, Clone)]
pub struct SpatialGrid {
    /// Coordonnée du bord de la carte (x et z), soit `-size / 2`.
    origin: f32,
    /// Nombre de cases par côté.
    side: usize,
    buckets: Vec<Vec<u32>>,
}

/// Grille d'une seule case (champ vide).
impl Default for SpatialGrid {
    fn default() -> Self {
        Self::new(0)
    }
}

impl SpatialGrid {
    /// Grille vide couvrant une carte de côté `size_m`, centrée sur l'origine.
    pub fn new(size_m: u32) -> Self {
        let side = (size_m as f32 / BUCKET_M).ceil().max(1.0) as usize;
        Self {
            origin: -(size_m as f32) / 2.0,
            side,
            buckets: vec![Vec::new(); side * side],
        }
    }

    /// Nombre de cases par côté.
    pub fn side(&self) -> usize {
        self.side
    }

    /// Case contenant (x, z). Les points hors carte vont dans la case du bord.
    pub fn bucket_of(&self, x: f32, z: f32) -> (usize, usize) {
        (self.axis(x), self.axis(z))
    }

    fn axis(&self, v: f32) -> usize {
        (((v - self.origin) / BUCKET_M).floor().max(0.0) as usize).min(self.side - 1)
    }

    /// Coin (x, z) minimal de la case.
    pub fn bucket_corner(&self, bx: usize, bz: usize) -> (f32, f32) {
        (
            self.origin + bx as f32 * BUCKET_M,
            self.origin + bz as f32 * BUCKET_M,
        )
    }

    pub fn insert(&mut self, index: u32, x: f32, z: f32) {
        let (bx, bz) = self.bucket_of(x, z);
        self.buckets[bz * self.side + bx].push(index);
    }

    /// Objets dont le centre est dans la case (bx, bz).
    pub fn bucket(&self, bx: usize, bz: usize) -> &[u32] {
        self.buckets
            .get(bz * self.side + bx)
            .map_or(&[], Vec::as_slice)
    }

    /// Objets dont le centre peut être à moins de `radius` de (x, z) (sur-ensemble).
    pub fn query(&self, x: f32, z: f32, radius: f32) -> impl Iterator<Item = u32> + '_ {
        let (x0, x1) = (self.axis(x - radius), self.axis(x + radius));
        let (z0, z1) = (self.axis(z - radius), self.axis(z + radius));
        (z0..=z1)
            .flat_map(move |bz| (x0..=x1).map(move |bx| (bx, bz)))
            .flat_map(|(bx, bz)| self.bucket(bx, bz).iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_returns_every_point_within_the_radius() {
        let mut grid = SpatialGrid::new(512);
        let points: Vec<(f32, f32)> = (0..400)
            .map(|i| {
                let t = i as f32;
                ((t * 37.3) % 500.0 - 250.0, (t * 91.7) % 500.0 - 250.0)
            })
            .collect();
        for (i, &(x, z)) in points.iter().enumerate() {
            grid.insert(i as u32, x, z);
        }
        for &(qx, qz, r) in &[(0.0, 0.0, 10.0), (-250.0, 240.0, 70.0), (100.0, -3.0, 1.0)] {
            let found: Vec<u32> = grid.query(qx, qz, r).collect();
            for (i, &(x, z)) in points.iter().enumerate() {
                if (x - qx).hypot(z - qz) <= r {
                    assert!(found.contains(&(i as u32)), "point {i} manquant");
                }
            }
        }
    }

    #[test]
    fn points_outside_the_map_go_to_the_edge_bucket() {
        let grid = SpatialGrid::new(512);
        assert_eq!(grid.side(), 8);
        assert_eq!(grid.bucket_of(-9999.0, 9999.0), (0, 7));
        assert_eq!(grid.bucket_of(0.0, 0.0), (4, 4));
        assert_eq!(grid.bucket_corner(4, 4), (0.0, 0.0));
    }
}
