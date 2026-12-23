//! Fluides en conduite : types de fluide, cuves des bâtiments, conduites et réseaux.
//!
//! Les fluides ne vont jamais dans l'inventaire du joueur, ni sur un tapis : ils vivent dans
//! les **cuves** des bâtiments (entrées et sortie des ateliers, pompes, réservoirs). Une
//! **conduite** relie deux prises de fluide et ne contient rien : tout ce qui est relié forme
//! un **réseau**, recalculé à la pose ou au retrait (comme le réseau électrique). À chaque
//! tick, un réseau déplace son fluide des sorties vers les entrées, puis le surplus vers les
//! réservoirs, puis les réservoirs vers les entrées encore à remplir. Pas de pression ni de
//! débit par conduite : un réseau plein bloque ses producteurs, sans rien perdre.
//!
//! Tout est entier : litres pour les liquides, mètres cubes normaux pour les gaz.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::production::{FULL_POWER, MachineState, TICKS_PER_MINUTE};
use super::sim_world::{BuildingId, BuildingKind};
use crate::catalog::game;
use crate::catalog::named::{self, Named, core_ids};
use crate::world::deposits::DepositId;

/// Fluide transporté en conduite : tous ceux du catalogue dont le transport est `pipe`.
/// Les sauvegardes écrivent l'identifiant du catalogue (voir [`crate::catalog::named`]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FluidKind(pub(crate) u16);

// L'ordre fixe les numéros : ajouter à la fin.
core_ids! { FluidKind: FreshWater, CompressedAir, WellGas }

impl Named for FluidKind {
    const TYPE: &'static str = "FluidKind";

    fn number(self) -> u16 {
        self.0
    }

    fn id(self) -> &'static str {
        match Self::CORE_IDS.get(usize::from(self.0)) {
            Some(id) => id,
            None => game::fluid_id(self),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        game::fluid_by_id(id)
    }

    fn ids() -> &'static [&'static str] {
        game::fluid_ids()
    }
}

impl fmt::Debug for FluidKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(Named::id(*self))
    }
}

impl Serialize for FluidKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        named::serialize(*self, serializer)
    }
}

impl<'de> Deserialize<'de> for FluidKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        named::deserialize(deserializer)
    }
}

impl FluidKind {
    /// Tous les fluides du jeu, dans l'ordre du catalogue.
    pub fn all() -> impl Iterator<Item = FluidKind> {
        game::all_fluids().iter().copied()
    }

    pub fn id(self) -> &'static str {
        Named::id(self)
    }

    /// Nom en cours de phrase : « eau douce ».
    pub fn name(self) -> &'static str {
        game::fluid_name(self)
    }

    /// Unité affichée : « L » pour les liquides, « Nm³ » pour les gaz.
    pub fn unit(self) -> &'static str {
        if game::fluid_is_gas(self) {
            "Nm³"
        } else {
            "L"
        }
    }

    /// « 12 L d'eau filtrée », « 4 L de saumure ».
    pub fn quantity(self, amount: u32) -> String {
        let name = self.name();
        let elide = name
            .chars()
            .next()
            .is_some_and(|c| "aâàeéèêëiîïoôuûùyhAEÉIOUH".contains(c));
        let of = if elide { "d’" } else { "de " };
        format!("{amount} {} {of}{name}", self.unit())
    }

    /// Couleur (sRGB) du fluide dans les conduites et les jauges : stable, tirée de son
    /// identifiant. L'eau et l'air ont la leur.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            FluidKind::FreshWater => [0.25, 0.55, 0.95],
            FluidKind::CompressedAir => [0.85, 0.9, 0.95],
            FluidKind::WellGas => [0.42, 0.88, 0.84],
            _ => {
                let hash = self.id().bytes().fold(0x811c_9dc5_u32, |h, b| {
                    (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
                });
                let channel = |shift: u32| 0.25 + ((hash >> shift) & 0xff) as f32 / 255.0 * 0.65;
                [channel(0), channel(8), channel(16)]
            }
        }
    }
}

/// Contenu d'une cuve : un seul fluide à la fois.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluidStack {
    pub kind: FluidKind,
    pub amount: u32,
}

/// Cuve bornée d'un bâtiment, qui contient un seul fluide à la fois. Vide, elle accepte
/// n'importe quel fluide ; elle l'oublie dès qu'elle est vidée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluidTank {
    stack: Option<FluidStack>,
    capacity: u32,
}

/// Contenance d'une cuve d'atelier ou de pompe, dans l'unité de son fluide.
pub const MACHINE_TANK_CAPACITY: u32 = 100;

impl Default for FluidTank {
    fn default() -> Self {
        Self::new(MACHINE_TANK_CAPACITY)
    }
}

impl FluidTank {
    pub fn new(capacity: u32) -> Self {
        Self {
            stack: None,
            capacity,
        }
    }

    pub fn stack(&self) -> Option<FluidStack> {
        self.stack
    }

    pub fn kind(&self) -> Option<FluidKind> {
        self.stack.map(|s| s.kind)
    }

    pub fn amount(&self) -> u32 {
        self.stack.map_or(0, |s| s.amount)
    }

    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Place libre pour `kind` (0 si la cuve contient un autre fluide).
    pub fn space_for(&self, kind: FluidKind) -> u32 {
        match self.stack {
            None => self.capacity,
            Some(s) if s.kind == kind => self.capacity.saturating_sub(s.amount),
            Some(_) => 0,
        }
    }

    /// Ajoute jusqu'à `amount` de `kind` ; retourne la quantité acceptée.
    pub fn insert(&mut self, kind: FluidKind, amount: u32) -> u32 {
        let added = amount.min(self.space_for(kind));
        if added > 0 {
            let current = self.amount();
            self.stack = Some(FluidStack {
                kind,
                amount: current + added,
            });
        }
        added
    }

    /// Retire jusqu'à `amount` ; retourne la quantité retirée.
    pub fn take(&mut self, amount: u32) -> u32 {
        let Some(stack) = self.stack.as_mut() else {
            return 0;
        };
        let taken = amount.min(stack.amount);
        stack.amount -= taken;
        if stack.amount == 0 {
            self.stack = None;
        }
        taken
    }

    /// Vide la cuve et retourne ce qu'elle contenait (perdu pour le jeu).
    pub fn purge(&mut self) -> Option<FluidStack> {
        self.stack.take()
    }
}

/// Conduite : relie deux prises de fluide. Elle ne contient rien ; son seul rôle est de
/// mettre ses deux prises dans le même réseau.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pipe {
    pub a: BuildingId,
    pub a_port: u8,
    pub b: BuildingId,
    pub b_port: u8,
    pub length_m: f32,
}

impl Pipe {
    /// La conduite touche-t-elle ce bâtiment ?
    pub fn touches(&self, id: BuildingId) -> bool {
        self.a == id || self.b == id
    }

    /// Les deux prises reliées.
    pub fn ends(&self) -> [FluidPort; 2] {
        [
            FluidPort {
                building: self.a,
                port: self.a_port,
            },
            FluidPort {
                building: self.b,
                port: self.b_port,
            },
        ]
    }
}

/// Longueur maximale d'une conduite, comme un convoyeur.
pub const PIPE_MAX_LENGTH_M: f32 = 40.0;
/// Longueur minimale d'une conduite.
pub const PIPE_MIN_LENGTH_M: f32 = 0.5;
/// Nombre de conduites au plus sur une même prise.
pub const PIPES_PER_PORT: usize = 4;

/// Une prise de fluide d'un bâtiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FluidPort {
    pub building: BuildingId,
    pub port: u8,
}

/// Rôle d'une prise de fluide dans son réseau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortRole {
    /// Le bâtiment pousse son fluide dans le réseau (sortie d'atelier, pompe).
    Outlet,
    /// Le bâtiment tire du réseau le fluide de sa recette.
    Inlet,
    /// Réservoir : prend le surplus et rend au déficit.
    Buffer,
}

/// Raison du refus d'une conduite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeError {
    Missing,
    SameBuilding,
    /// Le bâtiment n'a pas cette prise de fluide.
    NoSuchPort,
    /// Déjà `PIPES_PER_PORT` conduites sur la prise.
    PortFull,
    /// Une conduite relie déjà ces deux prises.
    Duplicate,
    /// Les deux réseaux transportent déjà deux fluides différents.
    MixedFluids(FluidKind, FluidKind),
    TooShort,
    TooLong,
}

impl PipeError {
    pub fn message(self) -> String {
        match self {
            PipeError::Missing => "bâtiment introuvable".into(),
            PipeError::SameBuilding => "choisis la prise d'un autre bâtiment".into(),
            PipeError::NoSuchPort => "ce bâtiment n'a pas de prise de fluide ici".into(),
            PipeError::PortFull => format!("{PIPES_PER_PORT} conduites au plus par prise"),
            PipeError::Duplicate => "ces deux prises sont déjà reliées".into(),
            PipeError::MixedFluids(a, b) => format!(
                "un réseau ne transporte qu'un fluide : ici {} et là {}",
                a.name(),
                b.name()
            ),
            PipeError::TooShort => "les deux prises sont trop proches".into(),
            PipeError::TooLong => format!("trop longue ({PIPE_MAX_LENGTH_M:.0} m au maximum)"),
        }
    }
}

/// Pompe de captage (eau douce), compresseur d'admission (air comprimé) ou puits de gaz hélié.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FluidSourceKind {
    Water,
    Air,
    Helium,
}

impl FluidSourceKind {
    pub fn fluid(self) -> FluidKind {
        match self {
            FluidSourceKind::Water => FluidKind::FreshWater,
            FluidSourceKind::Air => FluidKind::CompressedAir,
            FluidSourceKind::Helium => FluidKind::WellGas,
        }
    }

    pub fn building(self) -> BuildingKind {
        match self {
            FluidSourceKind::Water => BuildingKind::WaterIntake,
            FluidSourceKind::Air => BuildingKind::AirIntake,
            FluidSourceKind::Helium => BuildingKind::HeliumWell,
        }
    }

    /// Débit à pleine puissance, par minute.
    pub fn rate_per_min(self) -> u32 {
        game::fluid_per_min(self.building())
    }
}

/// Pompe, compresseur ou puits de gaz : remplit sa cuve au débit du catalogue, tant qu'elle
/// a de la place et du courant. Même calcul entier que l'extracteur.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FluidSource {
    kind: FluidSourceKind,
    /// Poche de gaz occupée (puits de gaz hélié uniquement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deposit: Option<DepositId>,
    pub enabled: bool,
    tank: FluidTank,
    /// Accumulateur en « débit × millièmes » ; une unité à chaque `TICKS_PER_MINUTE × 1000`.
    progress: u64,
    state: MachineState,
    produced_total: u64,
}

impl FluidSource {
    pub fn new(kind: FluidSourceKind) -> Self {
        Self {
            kind,
            deposit: None,
            enabled: true,
            tank: FluidTank::default(),
            progress: 0,
            state: MachineState::Active,
            produced_total: 0,
        }
    }

    /// Puits posé sur une poche de gaz (`DepositId`).
    pub fn on_deposit(kind: FluidSourceKind, deposit: DepositId) -> Self {
        Self {
            deposit: Some(deposit),
            ..Self::new(kind)
        }
    }

    pub fn deposit(&self) -> Option<DepositId> {
        self.deposit
    }

    pub fn kind(&self) -> FluidSourceKind {
        self.kind
    }

    pub fn tank(&self) -> &FluidTank {
        &self.tank
    }

    pub fn tank_mut(&mut self) -> &mut FluidTank {
        &mut self.tank
    }

    pub fn state(&self) -> MachineState {
        self.state
    }

    pub fn produced_total(&self) -> u64 {
        self.produced_total
    }

    pub fn power_demand_w(&self) -> u64 {
        game::active_power_w(self.kind.building())
    }

    /// Demande du courant si elle est allumée et que sa cuve a de la place.
    pub fn wants_power(&self) -> bool {
        self.enabled && self.tank.space_for(self.kind.fluid()) > 0
    }

    fn threshold() -> u64 {
        u64::from(TICKS_PER_MINUTE) * u64::from(FULL_POWER)
    }

    /// Avance d'un tick avec l'alimentation `power` (millièmes).
    pub fn step(&mut self, power: u32) {
        let fluid = self.kind.fluid();
        self.state = if !self.enabled {
            MachineState::Off
        } else if self.tank.space_for(fluid) == 0 {
            MachineState::OutputFull
        } else if power == 0 {
            MachineState::NoPower
        } else {
            MachineState::Active
        };
        if self.state != MachineState::Active {
            return;
        }
        self.progress += u64::from(self.kind.rate_per_min()) * u64::from(power.min(FULL_POWER));
        let ready = self.progress / Self::threshold();
        if ready > 0 {
            let made = self
                .tank
                .insert(fluid, ready.min(u64::from(u32::MAX)) as u32);
            self.progress -= u64::from(made) * Self::threshold();
            self.produced_total += u64::from(made);
            if u64::from(made) < ready {
                // Cuve pleine : on garde au plus une unité d'avance.
                self.progress = self.progress.min(Self::threshold());
            }
        }
    }
}

/// Réseaux de conduites : composantes connexes des prises reliées par des conduites.
/// Jamais sauvegardé : recalculé au chargement, à la pose et au retrait.
#[derive(Debug, Default, Clone)]
pub struct FluidNetworks {
    /// Prises de chaque réseau, triées (ordre de service déterministe).
    networks: Vec<Vec<FluidPort>>,
    /// Réseau de chaque prise reliée.
    of_port: BTreeMap<FluidPort, usize>,
}

impl FluidNetworks {
    /// Recalcule les réseaux. `joined` : prises d'un même bâtiment qui partagent une cuve
    /// (les deux côtés d'un réservoir), toujours dans le même réseau.
    pub fn rebuild<'a>(
        pipes: impl Iterator<Item = &'a Pipe>,
        joined: impl Iterator<Item = (FluidPort, FluidPort)>,
    ) -> Self {
        let mut parent: BTreeMap<FluidPort, FluidPort> = BTreeMap::new();
        fn find(parent: &mut BTreeMap<FluidPort, FluidPort>, p: FluidPort) -> FluidPort {
            let mut root = p;
            while let Some(&up) = parent.get(&root) {
                if up == root {
                    break;
                }
                root = up;
            }
            // Compression du chemin.
            let mut cur = p;
            while cur != root {
                let next = parent[&cur];
                parent.insert(cur, root);
                cur = next;
            }
            root
        }
        let union = |parent: &mut BTreeMap<FluidPort, FluidPort>, a: FluidPort, b: FluidPort| {
            parent.entry(a).or_insert(a);
            parent.entry(b).or_insert(b);
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra != rb {
                // La plus petite prise devient la racine : résultat indépendant de l'ordre.
                let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                parent.insert(hi, lo);
            }
        };
        for pipe in pipes {
            let [a, b] = pipe.ends();
            union(&mut parent, a, b);
        }
        for (a, b) in joined {
            // Seules les prises déjà reliées comptent : une prise sans conduite reste seule.
            if parent.contains_key(&a) || parent.contains_key(&b) {
                union(&mut parent, a, b);
            }
        }
        let mut by_root: BTreeMap<FluidPort, Vec<FluidPort>> = BTreeMap::new();
        let all: Vec<FluidPort> = parent.keys().copied().collect();
        for port in all {
            let root = find(&mut parent, port);
            by_root.entry(root).or_default().push(port);
        }
        let mut result = FluidNetworks::default();
        for (index, ports) in by_root.into_values().enumerate() {
            for &port in &ports {
                result.of_port.insert(port, index);
            }
            result.networks.push(ports);
        }
        result
    }

    /// Prises de chaque réseau, dans un ordre fixe.
    pub fn networks(&self) -> &[Vec<FluidPort>] {
        &self.networks
    }

    /// Réseau d'une prise (`None` : aucune conduite).
    pub fn network_of(&self, port: FluidPort) -> Option<usize> {
        self.of_port.get(&port).copied()
    }

    /// Prises du réseau `index`.
    pub fn ports(&self, index: usize) -> &[FluidPort] {
        self.networks.get(index).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipe(a: u64, ap: u8, b: u64, bp: u8) -> Pipe {
        Pipe {
            a: BuildingId(a),
            a_port: ap,
            b: BuildingId(b),
            b_port: bp,
            length_m: 4.0,
        }
    }

    fn port(b: u64, p: u8) -> FluidPort {
        FluidPort {
            building: BuildingId(b),
            port: p,
        }
    }

    #[test]
    fn tank_holds_one_fluid_and_forgets_it_when_empty() {
        let mut tank = FluidTank::new(10);
        assert_eq!(tank.insert(FluidKind::FreshWater, 7), 7);
        assert_eq!(tank.insert(FluidKind::CompressedAir, 1), 0);
        assert_eq!(tank.insert(FluidKind::FreshWater, 7), 3);
        assert_eq!(tank.take(20), 10);
        assert_eq!(tank.kind(), None);
        assert_eq!(tank.insert(FluidKind::CompressedAir, 4), 4);
    }

    #[test]
    fn networks_are_connected_components_and_reservoir_sides_are_joined() {
        // 1 — 2 et 3 — 4 : deux réseaux. Le réservoir 2 a deux côtés (0 et 1).
        let pipes = [pipe(1, 0, 2, 0), pipe(2, 1, 3, 0), pipe(4, 0, 5, 0)];
        let separate = FluidNetworks::rebuild(pipes.iter(), std::iter::empty());
        assert_ne!(
            separate.network_of(port(1, 0)),
            separate.network_of(port(3, 0))
        );
        let joined = FluidNetworks::rebuild(pipes.iter(), [(port(2, 0), port(2, 1))].into_iter());
        assert_eq!(joined.network_of(port(1, 0)), joined.network_of(port(3, 0)));
        assert_ne!(joined.network_of(port(1, 0)), joined.network_of(port(4, 0)));
        assert_eq!(joined.network_of(port(9, 0)), None);
        assert_eq!(joined.networks().len(), 2);
    }
}
