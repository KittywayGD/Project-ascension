//! Réseau électrique, en Rust pur : connexions, réseaux et satisfaction.
//!
//! Unités : **puissance en watts** (`_w`, entiers), énergie en joules (`_j`), durée en ticks.
//!
//! - **Connexions** : un poteau relie tout bâtiment (machine ou poteau) dont le centre est à
//!   moins de `POLE_RANGE_M`. Deux machines ne se relient jamais directement.
//! - **Réseaux** : composantes connexes du graphe de connexions. Ils ne sont recalculés
//!   qu'à la pose ou au retrait d'un bâtiment, jamais à chaque tick.
//! - **Satisfaction** : à chaque tick, `p = min(1000, 1000 × produit / demandé)` millièmes,
//!   arrondi à l'entier inférieur. Toutes les machines d'un réseau tournent à `p` : en
//!   surcharge, elles ralentissent toutes ensemble (règle proportionnelle).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::clock::TICK_RATE_HZ;
use super::production::{FULL_POWER, MachineState};
use super::sim_world::BuildingId;
use crate::catalog::game;

/// Portée de connexion d'un poteau, en mètres (entre centres).
pub const POLE_RANGE_M: f32 = 10.0;

/// Puissance fournie par un générateur créatif allumé, sans combustible, en watts.
pub const GENERATOR_POWER_W: u64 = 100_000;

/// Un bâtiment vu par le réseau électrique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerNode {
    pub id: BuildingId,
    pub x: f32,
    pub z: f32,
    pub is_pole: bool,
}

/// Identifiant d'un réseau : rang du réseau trié par plus petit membre. Valable jusqu'au
/// prochain recalcul (sert à l'affichage, pas à la sauvegarde).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NetworkId(pub u32);

/// État d'un banc d'accumulateurs au dernier tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccumulatorState {
    Charging,
    Discharging,
    Full,
    #[default]
    Empty,
    Idle,
    Off,
}

impl AccumulatorState {
    pub fn name(self) -> &'static str {
        match self {
            AccumulatorState::Charging => "en charge",
            AccumulatorState::Discharging => "en décharge",
            AccumulatorState::Full => "plein",
            AccumulatorState::Empty => "vide",
            AccumulatorState::Idle => "en veille",
            AccumulatorState::Off => "éteint",
        }
    }

    /// Équivalent pour le voyant lumineux du bâtiment.
    pub fn machine_state(self) -> MachineState {
        match self {
            AccumulatorState::Charging | AccumulatorState::Full => MachineState::Active,
            AccumulatorState::Discharging | AccumulatorState::Idle => MachineState::WaitingInput,
            AccumulatorState::Empty => MachineState::NoPower,
            AccumulatorState::Off => MachineState::Off,
        }
    }
}

/// Banc d'accumulateurs : stocke le surplus du réseau et couvre les déficits.
/// Vide à la pose ; énergie comptée en joules entiers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccumulatorBank {
    pub enabled: bool,
    stored_j: u64,
    capacity_j: u64,
    /// Flux au dernier tick en watts : > 0 charge, < 0 décharge, 0 repos.
    #[serde(skip)]
    flow_w: i64,
    #[serde(skip)]
    state: AccumulatorState,
}

impl Default for AccumulatorBank {
    fn default() -> Self {
        Self::new()
    }
}

impl AccumulatorBank {
    pub fn new() -> Self {
        Self {
            enabled: true,
            stored_j: 0,
            capacity_j: game::accumulator_capacity_j(),
            flow_w: 0,
            state: AccumulatorState::Empty,
        }
    }

    pub fn stored_j(&self) -> u64 {
        self.stored_j
    }

    pub fn capacity_j(&self) -> u64 {
        self.capacity_j
    }

    pub fn remaining_capacity_j(&self) -> u64 {
        self.capacity_j.saturating_sub(self.stored_j)
    }

    pub fn charge_limit_w(&self) -> u64 {
        game::accumulator_charge_limit_w()
    }

    pub fn discharge_limit_w(&self) -> u64 {
        game::accumulator_discharge_limit_w()
    }

    /// Flux instantané au dernier tick (watts) : positif en charge, négatif en décharge.
    pub fn flow_w(&self) -> i64 {
        self.flow_w
    }

    pub fn state(&self) -> AccumulatorState {
        self.state
    }

    /// Niveau de charge entre 0 et 1.
    pub fn fill_fraction(&self) -> f32 {
        if self.capacity_j == 0 {
            0.0
        } else {
            (self.stored_j as f64 / self.capacity_j as f64).clamp(0.0, 1.0) as f32
        }
    }

    /// Autonomie restante au rythme de décharge actuel, en secondes (`None` si pas en décharge).
    pub fn autonomy_s(&self) -> Option<u64> {
        if self.flow_w < 0 {
            let rate = (-self.flow_w) as u64;
            Some(self.stored_j / rate)
        } else {
            None
        }
    }

    /// Temps restant avant charge complète au rythme actuel, en secondes (`None` si pas en charge).
    pub fn time_to_full_s(&self) -> Option<u64> {
        if self.flow_w > 0 {
            let rate = self.flow_w as u64;
            Some(self.remaining_capacity_j().div_ceil(rate))
        } else {
            None
        }
    }

    /// Énergie maximale acceptable ce tick, en joules.
    pub fn max_charge_j_per_tick(&self) -> u64 {
        if !self.enabled {
            return 0;
        }
        (self.charge_limit_w() / u64::from(TICK_RATE_HZ)).min(self.remaining_capacity_j())
    }

    /// Énergie maximale restituable ce tick, en joules.
    pub fn max_discharge_j_per_tick(&self) -> u64 {
        if !self.enabled {
            return 0;
        }
        (self.discharge_limit_w() / u64::from(TICK_RATE_HZ)).min(self.stored_j)
    }

    /// Applique un transfert d'énergie ce tick (positif = charge, négatif = décharge, 0 = repos).
    pub fn apply_tick_j(&mut self, delta_j: i64) {
        let hz = i64::from(TICK_RATE_HZ);
        if !self.enabled {
            self.flow_w = 0;
            self.state = AccumulatorState::Off;
            return;
        }
        if delta_j > 0 {
            let added = (delta_j as u64).min(self.remaining_capacity_j());
            self.stored_j += added;
            self.flow_w = (added as i64) * hz;
            self.state = if added > 0 {
                AccumulatorState::Charging
            } else {
                AccumulatorState::Full
            };
        } else if delta_j < 0 {
            let taken = ((-delta_j) as u64).min(self.stored_j);
            self.stored_j -= taken;
            self.flow_w = -((taken as i64) * hz);
            self.state = if taken > 0 {
                AccumulatorState::Discharging
            } else {
                AccumulatorState::Empty
            };
        } else {
            self.flow_w = 0;
            self.state = if self.stored_j == 0 {
                AccumulatorState::Empty
            } else if self.stored_j >= self.capacity_j {
                AccumulatorState::Full
            } else {
                AccumulatorState::Idle
            };
        }
    }
}

/// Répartit `total` proportionnellement aux capacités `caps`, en entiers, sans rien perdre.
fn distribute_integer(total: u64, caps: &[u64]) -> Vec<u64> {
    let cap_sum: u64 = caps.iter().copied().sum();
    let to_move = total.min(cap_sum);
    if cap_sum == 0 || to_move == 0 {
        return vec![0; caps.len()];
    }
    let mut shares: Vec<u64> = caps
        .iter()
        .map(|&c| (u128::from(to_move) * u128::from(c) / u128::from(cap_sum)) as u64)
        .collect();
    let mut rem = to_move - shares.iter().copied().sum::<u64>();
    for (share, &cap) in shares.iter_mut().zip(caps) {
        if rem == 0 {
            break;
        }
        if *share < cap {
            *share += 1;
            rem -= 1;
        }
    }
    shares
}

/// Bilan d'un réseau au dernier tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkStats {
    pub members: Vec<BuildingId>,
    pub produced_w: u64,
    pub demanded_w: u64,
    /// Alimentation des machines du réseau, en millièmes.
    pub satisfaction: u32,
    /// Énergie totale stockée dans les accumulateurs du réseau, en joules.
    pub battery_stored_j: u64,
    /// Capacité totale des accumulateurs du réseau, en joules.
    pub battery_capacity_j: u64,
    /// Flux cumulé des accumulateurs ce tick : > 0 charge, < 0 décharge (watts).
    pub battery_flow_w: i64,
}

/// Connexions et découpage en réseaux, recalculés à chaque changement de bâtiments.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerGrid {
    edges: Vec<(BuildingId, BuildingId)>,
    network_of: BTreeMap<BuildingId, NetworkId>,
    networks: Vec<NetworkStats>,
}

impl PowerGrid {
    pub fn build(nodes: &[PowerNode]) -> Self {
        let mut nodes = nodes.to_vec();
        nodes.sort_by_key(|n| n.id);
        let range_sq = POLE_RANGE_M * POLE_RANGE_M;

        // Grille spatiale de la taille de la portée : on ne compare un bâtiment qu'aux
        // 9 cases voisines (coût linéaire au lieu de quadratique).
        let cell_of = |x: f32, z: f32| {
            (
                (x / POLE_RANGE_M).floor() as i32,
                (z / POLE_RANGE_M).floor() as i32,
            )
        };
        let mut cells: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        for (i, n) in nodes.iter().enumerate() {
            cells.entry(cell_of(n.x, n.z)).or_default().push(i);
        }
        let mut edges = Vec::new();
        for (i, a) in nodes.iter().enumerate() {
            let (cx, cz) = cell_of(a.x, a.z);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for &j in cells.get(&(cx + dx, cz + dz)).into_iter().flatten() {
                        let b = &nodes[j];
                        let (ox, oz) = (a.x - b.x, a.z - b.z);
                        if j > i && (a.is_pole || b.is_pole) && ox * ox + oz * oz <= range_sq {
                            edges.push((a.id, b.id));
                        }
                    }
                }
            }
        }
        // Ordre canonique : le résultat ne dépend pas du parcours de la grille.
        edges.sort();

        // Union-find sur les indices (nœuds triés par identifiant).
        let index: BTreeMap<BuildingId, usize> =
            nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let mut parent: Vec<usize> = (0..nodes.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for (a, b) in &edges {
            let (ra, rb) = (root(&mut parent, index[a]), root(&mut parent, index[b]));
            // La plus petite racine gagne : résultat indépendant de l'ordre des arêtes.
            let (low, high) = (ra.min(rb), ra.max(rb));
            parent[high] = low;
        }

        // Réseaux numérotés dans l'ordre de leur plus petit membre.
        let mut network_of = BTreeMap::new();
        let mut networks: Vec<NetworkStats> = Vec::new();
        let mut by_root: BTreeMap<usize, NetworkId> = BTreeMap::new();
        for (i, node) in nodes.iter().enumerate() {
            let r = root(&mut parent, i);
            let id = *by_root.entry(r).or_insert_with(|| {
                networks.push(NetworkStats {
                    satisfaction: FULL_POWER,
                    ..NetworkStats::default()
                });
                NetworkId(networks.len() as u32 - 1)
            });
            networks[id.0 as usize].members.push(node.id);
            network_of.insert(node.id, id);
        }

        Self {
            edges,
            network_of,
            networks,
        }
    }

    /// Paires de bâtiments reliés par un câble.
    pub fn edges(&self) -> &[(BuildingId, BuildingId)] {
        &self.edges
    }

    pub fn network_of(&self, id: BuildingId) -> Option<NetworkId> {
        self.network_of.get(&id).copied()
    }

    pub fn network(&self, id: NetworkId) -> Option<&NetworkStats> {
        self.networks.get(id.0 as usize)
    }

    pub fn networks(&self) -> &[NetworkStats] {
        &self.networks
    }

    /// Enregistre le bilan du tick et calcule la satisfaction de chaque réseau.
    /// `balance` donne, pour chaque bâtiment, (puissance produite, puissance demandée).
    pub fn update_balance(&mut self, balance: impl IntoIterator<Item = (BuildingId, u64, u64)>) {
        for network in &mut self.networks {
            network.produced_w = 0;
            network.demanded_w = 0;
            network.battery_stored_j = 0;
            network.battery_capacity_j = 0;
            network.battery_flow_w = 0;
        }
        for (id, produced, demanded) in balance {
            if let Some(n) = self.network_of.get(&id) {
                let network = &mut self.networks[n.0 as usize];
                network.produced_w += produced;
                network.demanded_w += demanded;
            }
        }
        for network in &mut self.networks {
            network.satisfaction = satisfaction(network.produced_w, network.demanded_w);
        }
    }

    /// Résout le bilan électrique d'un tick en servant d'abord les machines, puis en
    /// chargeant les bancs d'accumulateurs sur le surplus ou en les déchargeant sur le déficit.
    /// Deux bancs d'un même réseau ne peuvent jamais se charger mutuellement.
    pub fn update_balance_with_accumulators<'a>(
        &mut self,
        balance: impl IntoIterator<Item = (BuildingId, u64, u64)>,
        accumulators: impl IntoIterator<Item = (BuildingId, &'a mut AccumulatorBank)>,
    ) {
        self.update_balance(balance);
        let hz = u64::from(TICK_RATE_HZ);
        let mut by_net: Vec<Vec<(BuildingId, &'a mut AccumulatorBank)>> =
            (0..self.networks.len()).map(|_| Vec::new()).collect();
        for (id, bank) in accumulators {
            if let Some(n) = self.network_of.get(&id) {
                by_net[n.0 as usize].push((id, bank));
            } else {
                bank.apply_tick_j(0);
            }
        }
        for (network, banks) in self.networks.iter_mut().zip(by_net.iter_mut()) {
            if banks.is_empty() {
                continue;
            }
            // Ordre canonique par identifiant de bâtiment.
            banks.sort_by_key(|(id, _)| *id);
            let gen_w = network.produced_w;
            let machine_w = network.demanded_w;
            if gen_w > machine_w {
                // Surplus : charge uniquement (jamais de décharge simultanée).
                let surplus_j = (gen_w - machine_w) / hz;
                let caps: Vec<u64> = banks
                    .iter()
                    .map(|(_, b)| b.max_charge_j_per_tick())
                    .collect();
                let shares = distribute_integer(surplus_j, &caps);
                let mut total_j = 0_u64;
                for ((_, bank), share) in banks.iter_mut().zip(shares) {
                    bank.apply_tick_j(share as i64);
                    total_j += share;
                }
                let charged_w = total_j * hz;
                network.demanded_w += charged_w;
                network.battery_flow_w = charged_w as i64;
            } else if machine_w > gen_w {
                // Déficit : décharge uniquement.
                let deficit_j = (machine_w - gen_w) / hz;
                let caps: Vec<u64> = banks
                    .iter()
                    .map(|(_, b)| b.max_discharge_j_per_tick())
                    .collect();
                let shares = distribute_integer(deficit_j, &caps);
                let mut total_j = 0_u64;
                for ((_, bank), share) in banks.iter_mut().zip(shares) {
                    bank.apply_tick_j(-(share as i64));
                    total_j += share;
                }
                let discharged_w = total_j * hz;
                network.produced_w += discharged_w;
                network.battery_flow_w = -(discharged_w as i64);
            } else {
                for (_, bank) in banks.iter_mut() {
                    bank.apply_tick_j(0);
                }
            }
            for (_, bank) in banks.iter() {
                network.battery_stored_j += bank.stored_j();
                network.battery_capacity_j += bank.capacity_j();
            }
            network.satisfaction = satisfaction(network.produced_w, network.demanded_w);
        }
    }

    /// Charge (millièmes) du réseau d'un bâtiment : part de la puissance offerte qui est
    /// demandée, au plus 1000. Les générateurs à combustible brûlent en proportion.
    pub fn load_of(&self, id: BuildingId) -> u32 {
        self.network_of(id)
            .and_then(|n| self.network(n))
            .map_or(0, |n| load(n.produced_w, n.demanded_w))
    }

    /// Alimentation (millièmes) du réseau d'un bâtiment ; 0 s'il n'est dans aucun réseau.
    pub fn satisfaction_of(&self, id: BuildingId) -> u32 {
        self.network_of(id)
            .and_then(|n| self.network(n))
            .map_or(0, |n| n.satisfaction)
    }
}

/// `min(1000, 1000 × demandé / produit)`, arrondi au supérieur (un générateur ne fournit
/// jamais moins que ce qui est consommé) ; 0 sans production.
pub fn load(produced_w: u64, demanded_w: u64) -> u32 {
    let full = u64::from(FULL_POWER);
    if produced_w == 0 {
        return 0;
    }
    (demanded_w * full).div_ceil(produced_w).min(full) as u32
}

/// `min(1000, 1000 × produit / demandé)`, arrondi à l'inférieur ; 1000 sans demande.
pub fn satisfaction(produced_w: u64, demanded_w: u64) -> u32 {
    let full = u64::from(FULL_POWER);
    (produced_w * full)
        .checked_div(demanded_w)
        .map_or(FULL_POWER, |p| p.min(full) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, x: f32, is_pole: bool) -> PowerNode {
        PowerNode {
            id: BuildingId(id),
            x,
            z: 0.0,
            is_pole,
        }
    }

    #[test]
    fn machines_need_a_pole_to_connect() {
        // Deux machines côte à côte, sans poteau : deux réseaux isolés.
        let grid = PowerGrid::build(&[node(0, 0.0, false), node(1, 3.0, false)]);
        assert!(grid.edges().is_empty());
        assert_eq!(grid.networks().len(), 2);

        let grid =
            PowerGrid::build(&[node(0, 0.0, false), node(1, 3.0, false), node(2, 1.5, true)]);
        assert_eq!(grid.networks().len(), 1);
        assert_eq!(
            grid.network_of(BuildingId(0)),
            grid.network_of(BuildingId(1))
        );
    }

    #[test]
    fn poles_chain_within_range_only() {
        let grid = PowerGrid::build(&[
            node(0, 0.0, false),
            node(1, 8.0, true),
            node(2, 17.0, true),
            node(3, 26.0, false),
            node(4, 40.0, true), // trop loin de tout
        ]);
        assert_eq!(
            grid.network_of(BuildingId(0)),
            grid.network_of(BuildingId(3))
        );
        assert_ne!(
            grid.network_of(BuildingId(0)),
            grid.network_of(BuildingId(4))
        );
    }

    #[test]
    fn loops_do_not_double_count() {
        // Trois poteaux en triangle + une machine : un seul réseau, chaque membre une fois.
        let nodes = [
            PowerNode {
                id: BuildingId(0),
                x: 0.0,
                z: 0.0,
                is_pole: true,
            },
            PowerNode {
                id: BuildingId(1),
                x: 6.0,
                z: 0.0,
                is_pole: true,
            },
            PowerNode {
                id: BuildingId(2),
                x: 3.0,
                z: 5.0,
                is_pole: true,
            },
            PowerNode {
                id: BuildingId(3),
                x: 3.0,
                z: 2.0,
                is_pole: false,
            },
        ];
        let mut grid = PowerGrid::build(&nodes);
        assert_eq!(grid.networks().len(), 1);
        assert_eq!(grid.networks()[0].members.len(), 4);
        grid.update_balance([(BuildingId(3), 0, 50_000), (BuildingId(0), 100_000, 0)]);
        assert_eq!(grid.networks()[0].demanded_w, 50_000);
        assert_eq!(grid.satisfaction_of(BuildingId(3)), 1000);
    }

    #[test]
    fn result_does_not_depend_on_node_order() {
        let a = [node(0, 0.0, false), node(1, 5.0, true), node(2, 9.0, false)];
        let mut b = a;
        b.reverse();
        assert_eq!(PowerGrid::build(&a), PowerGrid::build(&b));
    }

    #[test]
    fn satisfaction_is_proportional_and_capped() {
        assert_eq!(satisfaction(100_000, 0), 1000);
        assert_eq!(satisfaction(100_000, 80_000), 1000);
        assert_eq!(satisfaction(100_000, 110_000), 909);
        assert_eq!(satisfaction(0, 30_000), 0);
    }
}
