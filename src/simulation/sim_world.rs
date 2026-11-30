//! État complet de la simulation, en Rust pur : horloge, bâtiments, convoyeurs et
//! réseau électrique.
//!
//! Indépendant du rendu : une machine continue de produire que le joueur la regarde
//! ou non, et les entités Bevy ne font qu'afficher cet état.

use std::collections::BTreeMap;

use super::clock::SimClock;
use super::energy::{GENERATOR_POWER_W, NetworkStats, PowerGrid, PowerNode};
use super::generators::{FuelGenerator, GeneratorKind};
use super::hub::Deliveries;
use super::logistics::{CONVEYOR_MAX_LENGTH_M, CONVEYOR_MIN_LENGTH_M, Conveyor};
use super::modules::{MachineStats, Module, ModuleError, ModuleKind};
use super::production::{Crafter, CrafterKind, Extractor, Furnace, MachineState};
use crate::inventory::{Inventory, ItemKind};
use crate::world::deposits::{Deposit, DepositId};
use serde::{Deserialize, Serialize};

/// Identifiant stable d'un bâtiment (jamais réutilisé, à sauvegarder en V0.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BuildingId(pub u64);

/// Types de bâtiments constructibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildingKind {
    Extractor,
    Generator,
    Furnace,
    Storage,
    Pole,
    Hub,
    Assembler,
    Crusher,
    Mill,
    BiomassBurner,
    CoalGenerator,
    /// Dalle de 4 × 4 m sur laquelle on construit à plat.
    Foundation,
    /// Une entrée, trois sorties servies à tour de rôle.
    Splitter,
    /// Trois entrées servies à tour de rôle, une sortie.
    Merger,
}

impl BuildingKind {
    /// Ordre d'affichage dans le menu de construction.
    pub const ALL: [BuildingKind; 14] = [
        BuildingKind::Extractor,
        BuildingKind::BiomassBurner,
        BuildingKind::CoalGenerator,
        BuildingKind::Generator,
        BuildingKind::Furnace,
        BuildingKind::Crusher,
        BuildingKind::Mill,
        BuildingKind::Assembler,
        BuildingKind::Storage,
        BuildingKind::Pole,
        BuildingKind::Hub,
        BuildingKind::Foundation,
        BuildingKind::Splitter,
        BuildingKind::Merger,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BuildingKind::Extractor => "Extracteur",
            BuildingKind::Generator => "Générateur créatif",
            BuildingKind::BiomassBurner => "Brûleur à biomasse",
            BuildingKind::CoalGenerator => "Centrale à charbon",
            BuildingKind::Foundation => "Fondation",
            BuildingKind::Splitter => "Répartiteur",
            BuildingKind::Merger => "Fusionneur",
            BuildingKind::Furnace => "Four",
            BuildingKind::Storage => "Coffre",
            BuildingKind::Pole => "Poteau électrique",
            BuildingKind::Hub => "Hub de livraison",
            BuildingKind::Assembler => "Assembleur",
            BuildingKind::Crusher => "Broyeur",
            BuildingKind::Mill => "Laminoir",
        }
    }

    /// Générateur à combustible correspondant.
    pub fn fuel_generator(self) -> Option<GeneratorKind> {
        match self {
            BuildingKind::BiomassBurner => Some(GeneratorKind::Biomass),
            BuildingKind::CoalGenerator => Some(GeneratorKind::Coal),
            _ => None,
        }
    }

    /// Machine à recettes correspondante (assembleur, broyeur, laminoir).
    pub fn crafter(self) -> Option<CrafterKind> {
        match self {
            BuildingKind::Assembler => Some(CrafterKind::Assembler),
            BuildingKind::Crusher => Some(CrafterKind::Crusher),
            BuildingKind::Mill => Some(CrafterKind::Mill),
            _ => None,
        }
    }

    /// Nombre de sorties où brancher un convoyeur (trois pour le répartiteur).
    pub fn output_ports(self) -> u8 {
        match self {
            BuildingKind::Extractor
            | BuildingKind::Furnace
            | BuildingKind::Assembler
            | BuildingKind::Crusher
            | BuildingKind::Mill
            | BuildingKind::Storage
            | BuildingKind::Merger => 1,
            BuildingKind::Splitter => ROUTER_PORTS,
            BuildingKind::Generator
            | BuildingKind::Pole
            | BuildingKind::Hub
            | BuildingKind::BiomassBurner
            | BuildingKind::CoalGenerator
            | BuildingKind::Foundation => 0,
        }
    }

    /// A-t-il une sortie à laquelle brancher un convoyeur ?
    pub fn has_output(self) -> bool {
        self.output_ports() > 0
    }

    /// Nombre d'entrées où brancher un convoyeur (une seule, sauf les machines à recettes
    /// qui en ont une par ingrédient).
    pub fn input_ports(self) -> u8 {
        match self {
            BuildingKind::Furnace
            | BuildingKind::Storage
            | BuildingKind::Hub
            | BuildingKind::BiomassBurner
            | BuildingKind::CoalGenerator
            | BuildingKind::Splitter => 1,
            BuildingKind::Merger => ROUTER_PORTS,
            BuildingKind::Assembler | BuildingKind::Crusher | BuildingKind::Mill => {
                self.crafter().map_or(1, |c| c.inputs() as u8)
            }
            BuildingKind::Extractor
            | BuildingKind::Generator
            | BuildingKind::Pole
            | BuildingKind::Foundation => 0,
        }
    }

    /// A-t-il une entrée qui accepte des objets d'un convoyeur ?
    pub fn has_input(self) -> bool {
        self.input_ports() > 0
    }

    /// Nombre d'emplacements de module (noyaux de production uniquement).
    pub fn module_slots(self) -> u8 {
        match self {
            BuildingKind::Extractor
            | BuildingKind::Furnace
            | BuildingKind::Assembler
            | BuildingKind::Crusher
            | BuildingKind::Mill => 2,
            _ => 0,
        }
    }

    /// Fait-il partie du réseau électrique ? (le coffre n'en a pas besoin)
    pub fn is_power_node(self) -> bool {
        !matches!(
            self,
            BuildingKind::Storage
                | BuildingKind::Hub
                | BuildingKind::Foundation
                | BuildingKind::Splitter
                | BuildingKind::Merger
        )
    }
}

impl CrafterKind {
    /// Bâtiment qui porte cette machine.
    pub fn building(self) -> BuildingKind {
        match self {
            CrafterKind::Assembler => BuildingKind::Assembler,
            CrafterKind::Crusher => BuildingKind::Crusher,
            CrafterKind::Mill => BuildingKind::Mill,
        }
    }
}

/// Nombre de cases d'un coffre.
pub const STORAGE_SLOTS: usize = 18;

/// Générateur : fournit une puissance fixe tant qu'il est allumé (pas de carburant en V0).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Generator {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Machine {
    Extractor(Extractor),
    Generator(Generator),
    /// Brûleur à biomasse ou centrale à charbon.
    FuelGenerator(FuelGenerator),
    Furnace(Furnace),
    /// Assembleur, broyeur ou laminoir. « Assembler » dans les sauvegardes d'avant.
    #[serde(alias = "Assembler")]
    Crafter(Crafter),
    Storage(Inventory),
    Pole,
    /// Hub de livraison : consomme et compte tout ce qu'on lui apporte.
    Hub,
    /// Fondation : rien à simuler.
    Foundation,
    /// Répartiteur : ses sorties sont servies à tour de rôle.
    Splitter(Router),
    /// Fusionneur : ses entrées sont servies à tour de rôle.
    Merger(Router),
}

impl Machine {
    pub fn kind(&self) -> BuildingKind {
        match self {
            Machine::Extractor(_) => BuildingKind::Extractor,
            Machine::Generator(_) => BuildingKind::Generator,
            Machine::FuelGenerator(g) => match g.kind() {
                GeneratorKind::Biomass => BuildingKind::BiomassBurner,
                GeneratorKind::Coal => BuildingKind::CoalGenerator,
            },
            Machine::Furnace(_) => BuildingKind::Furnace,
            Machine::Crafter(c) => c.kind().building(),
            Machine::Storage(_) => BuildingKind::Storage,
            Machine::Pole => BuildingKind::Pole,
            Machine::Hub => BuildingKind::Hub,
            Machine::Foundation => BuildingKind::Foundation,
            Machine::Splitter(_) => BuildingKind::Splitter,
            Machine::Merger(_) => BuildingKind::Merger,
        }
    }

    /// État des machines de production (`None` pour les autres bâtiments).
    pub fn state(&self) -> Option<MachineState> {
        match self {
            Machine::Extractor(e) => Some(e.state()),
            Machine::Furnace(f) => Some(f.state()),
            Machine::Crafter(a) => Some(a.state()),
            Machine::FuelGenerator(g) => Some(g.state()),
            _ => None,
        }
    }

    /// Retire un objet de la sortie (pour un convoyeur).
    fn take_output(&mut self) -> Option<ItemKind> {
        match self {
            Machine::Extractor(e) => {
                let kind = e.output().kind();
                (e.output_mut().take(1) == 1).then_some(kind)
            }
            Machine::Furnace(f) => {
                let kind = f.output().kind()?;
                (f.output_mut().take(1) == 1).then_some(kind)
            }
            Machine::Crafter(a) => {
                let kind = a.output().kind()?;
                (a.output_mut().take(1) == 1).then_some(kind)
            }
            Machine::Splitter(r) | Machine::Merger(r) => r.take(),
            Machine::Storage(inventory) => {
                // Dernière case non vide : le coffre se vide « par la fin ».
                let index = (0..inventory.slots().len())
                    .rev()
                    .find(|&i| inventory.slot(i).is_some())?;
                let kind = inventory.slot(index)?.kind;
                (inventory.take_at(index, 1) == 1).then_some(kind)
            }
            _ => None,
        }
    }

    /// Fait entrer un objet (venu d'un convoyeur) ; `false` s'il est refusé.
    fn accept_input(&mut self, kind: ItemKind) -> bool {
        match self {
            Machine::Furnace(f) => f.insert(kind, 1) == 1,
            Machine::Crafter(a) => a.insert(kind, 1) == 1,
            Machine::FuelGenerator(g) => g.insert(kind, 1) == 1,
            Machine::Splitter(r) | Machine::Merger(r) => r.accept(kind),
            Machine::Storage(inventory) => inventory.add(kind, 1) == 1,
            Machine::Hub => true,
            _ => false,
        }
    }

    /// (puissance produite, puissance demandée) ce tick, en watts.
    fn power_balance(&self) -> (u64, u64) {
        match self {
            Machine::Generator(g) if g.enabled => (GENERATOR_POWER_W, 0),
            Machine::FuelGenerator(g) => (g.offer_w(), 0),
            Machine::Extractor(e) if e.wants_power() => (0, e.power_demand_w()),
            Machine::Furnace(f) if f.wants_power() => (0, f.power_demand_w()),
            Machine::Crafter(a) if a.wants_power() => (0, a.power_demand_w()),
            _ => (0, 0),
        }
    }

    /// Allumé / éteint (les poteaux sont toujours actifs).
    pub fn enabled(&self) -> bool {
        match self {
            Machine::Extractor(e) => e.enabled,
            Machine::Generator(g) => g.enabled,
            Machine::FuelGenerator(g) => g.enabled,
            Machine::Furnace(f) => f.enabled,
            Machine::Crafter(a) => a.enabled,
            Machine::Storage(_)
            | Machine::Pole
            | Machine::Hub
            | Machine::Foundation
            | Machine::Splitter(_)
            | Machine::Merger(_) => true,
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        match self {
            Machine::Extractor(e) => e.enabled = on,
            Machine::Generator(g) => g.enabled = on,
            Machine::FuelGenerator(g) => g.enabled = on,
            Machine::Furnace(f) => f.enabled = on,
            Machine::Crafter(a) => a.enabled = on,
            Machine::Storage(_)
            | Machine::Pole
            | Machine::Hub
            | Machine::Foundation
            | Machine::Splitter(_)
            | Machine::Merger(_) => {}
        }
    }

    /// Ordre de service des ports d'un répartiteur (sorties) ou d'un fusionneur (entrées) :
    /// rang du port `port` en partant du prochain à servir. 0 pour les autres bâtiments.
    fn turn_of(&self, port: u8, outputs: bool) -> u8 {
        match self {
            Machine::Splitter(r) if outputs => r.turn_of(port),
            Machine::Merger(r) if !outputs => r.turn_of(port),
            _ => port,
        }
    }

    /// Le port `port` vient d'être servi : le tour passe au suivant.
    fn served(&mut self, port: u8, outputs: bool) {
        match self {
            Machine::Splitter(r) if outputs => r.served(port),
            Machine::Merger(r) if !outputs => r.served(port),
            _ => {}
        }
    }
}

/// Nombre de sorties d'un répartiteur et d'entrées d'un fusionneur.
pub const ROUTER_PORTS: u8 = 3;
/// Objets en attente dans un répartiteur ou un fusionneur.
pub const ROUTER_CAPACITY: usize = 2;

/// Répartiteur ou fusionneur : une petite file, et le port dont c'est le tour.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Router {
    queue: std::collections::VecDeque<ItemKind>,
    next: u8,
    passed_total: u64,
}

impl Router {
    pub fn queue(&self) -> impl Iterator<Item = ItemKind> + '_ {
        self.queue.iter().copied()
    }

    pub fn passed_total(&self) -> u64 {
        self.passed_total
    }

    fn accept(&mut self, kind: ItemKind) -> bool {
        if self.queue.len() >= ROUTER_CAPACITY {
            return false;
        }
        self.queue.push_back(kind);
        true
    }

    fn take(&mut self) -> Option<ItemKind> {
        let kind = self.queue.pop_front()?;
        self.passed_total += 1;
        Some(kind)
    }

    fn turn_of(&self, port: u8) -> u8 {
        (port + ROUTER_PORTS - self.next % ROUTER_PORTS) % ROUTER_PORTS
    }

    fn served(&mut self, port: u8) {
        self.next = (port + 1) % ROUTER_PORTS;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Building {
    /// Centre horizontal (x, z) : sert aux connexions électriques.
    pub x: f32,
    pub z: f32,
    pub machine: Machine,
}

/// Raison du refus d'un convoyeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConveyorError {
    Missing,
    SameBuilding,
    NoOutput,
    NoInput,
    NoSuchInput,
    OutputTaken,
    InputTaken,
    TooShort,
    TooLong,
}

impl ConveyorError {
    pub fn message(self) -> &'static str {
        match self {
            ConveyorError::Missing => "bâtiment introuvable",
            ConveyorError::SameBuilding => "choisis un autre bâtiment comme destination",
            ConveyorError::NoOutput => "ce bâtiment n'a pas de sortie",
            ConveyorError::NoInput => "ce bâtiment n'a pas d'entrée",
            ConveyorError::NoSuchInput => "ce bâtiment n'a pas cette entrée",
            ConveyorError::OutputTaken => "cette sortie a déjà un convoyeur",
            ConveyorError::InputTaken => "cette entrée a déjà un convoyeur",
            ConveyorError::TooShort => "les deux bâtiments sont trop proches",
            ConveyorError::TooLong => "trop long (40 m au maximum)",
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SimWorld {
    clock: SimClock,
    next_building: u64,
    /// `BTreeMap` : ordre d'itération déterministe (par identifiant).
    buildings: BTreeMap<BuildingId, Building>,
    /// Convoyeurs, dans le même espace d'identifiants que les bâtiments.
    conveyors: BTreeMap<BuildingId, Conveyor>,
    /// Modules fixés sur les machines, même espace d'identifiants.
    modules: BTreeMap<BuildingId, Module>,
    /// Livraisons cumulées de tous les hubs (recherches de l'arbre techno).
    deliveries: Deliveries,
    /// Recalculé au chargement (`after_load`) : jamais sauvegardé.
    #[serde(skip)]
    grid: PowerGrid,
    /// Incrémenté à chaque recalcul des réseaux (pour redessiner les câbles).
    #[serde(skip)]
    grid_version: u64,
}

impl SimWorld {
    pub fn clock(&self) -> &SimClock {
        &self.clock
    }

    /// Avance toute la simulation d'un tick : bilan électrique, machines, puis convoyeurs.
    pub fn step(&mut self) {
        self.clock.advance();
        let now = self.clock.tick();
        self.grid
            .update_balance(self.buildings.iter().map(|(id, b)| {
                let (produced, demanded) = b.machine.power_balance();
                (*id, produced, demanded)
            }));
        for (id, building) in &mut self.buildings {
            let power = self.grid.satisfaction_of(*id);
            match &mut building.machine {
                Machine::Extractor(e) => e.step(now, power),
                Machine::Furnace(f) => f.step(power),
                Machine::Crafter(a) => a.step(power),
                Machine::FuelGenerator(g) => g.step(self.grid.load_of(*id)),
                Machine::Generator(_)
                | Machine::Storage(_)
                | Machine::Pole
                | Machine::Hub
                | Machine::Foundation
                | Machine::Splitter(_)
                | Machine::Merger(_) => {}
            }
        }
        for conveyor in self.conveyors.values_mut() {
            conveyor.advance();
        }
        // Livraisons, groupées par destination ; un fusionneur sert ses entrées à tour de
        // rôle, les autres bâtiments dans l'ordre des convoyeurs.
        let mut arrivals: Vec<(BuildingId, u8, BuildingId)> = self
            .conveyors
            .iter()
            .filter(|(_, c)| c.arrived().is_some())
            .filter_map(|(id, c)| {
                let turn = self.buildings.get(&c.to)?.machine.turn_of(c.to_port, false);
                Some((c.to, turn, *id))
            })
            .collect();
        arrivals.sort();
        for (dest_id, _, id) in arrivals {
            let conveyor = self.conveyors.get_mut(&id).expect("convoyeur listé");
            let (Some(kind), Some(dest)) = (conveyor.arrived(), self.buildings.get_mut(&dest_id))
            else {
                continue;
            };
            if dest.machine.accept_input(kind) {
                conveyor.deliver();
                dest.machine.served(conveyor.to_port, false);
                if dest.machine.kind() == BuildingKind::Hub {
                    self.deliveries.record(kind, 1, now);
                }
            }
        }
        // Chargements, groupés par source ; un répartiteur sert ses sorties à tour de rôle.
        let mut departures: Vec<(BuildingId, u8, BuildingId)> = self
            .conveyors
            .iter()
            .filter(|(_, c)| c.can_load())
            .filter_map(|(id, c)| {
                let turn = self
                    .buildings
                    .get(&c.from)?
                    .machine
                    .turn_of(c.from_port, true);
                Some((c.from, turn, *id))
            })
            .collect();
        departures.sort();
        for (source_id, _, id) in departures {
            let conveyor = self.conveyors.get_mut(&id).expect("convoyeur listé");
            if let Some(source) = self.buildings.get_mut(&source_id)
                && let Some(kind) = source.machine.take_output()
            {
                conveyor.load(kind);
                source.machine.served(conveyor.from_port, true);
            }
        }
    }

    fn add(&mut self, x: f32, z: f32, machine: Machine) -> BuildingId {
        let id = BuildingId(self.next_building);
        self.next_building += 1;
        self.buildings.insert(id, Building { x, z, machine });
        self.rebuild_grid();
        id
    }

    /// Pose un extracteur au centre du gisement.
    pub fn add_extractor(&mut self, deposit: &Deposit) -> BuildingId {
        let machine = Machine::Extractor(Extractor::new(
            deposit.id,
            deposit.kind,
            deposit.purity,
            self.clock.tick(),
        ));
        self.add(deposit.x, deposit.z, machine)
    }

    pub fn add_building(&mut self, kind: BuildingKind, x: f32, z: f32) -> Option<BuildingId> {
        let machine = match kind {
            BuildingKind::Extractor => return None, // il faut un gisement
            BuildingKind::Generator => Machine::Generator(Generator { enabled: true }),
            BuildingKind::BiomassBurner | BuildingKind::CoalGenerator => {
                Machine::FuelGenerator(FuelGenerator::new(kind.fuel_generator()?))
            }
            BuildingKind::Furnace => Machine::Furnace(Furnace::default()),
            BuildingKind::Assembler | BuildingKind::Crusher | BuildingKind::Mill => {
                Machine::Crafter(Crafter::new(kind.crafter()?))
            }
            BuildingKind::Storage => Machine::Storage(Inventory::new(STORAGE_SLOTS)),
            BuildingKind::Pole => Machine::Pole,
            BuildingKind::Hub => Machine::Hub,
            BuildingKind::Foundation => Machine::Foundation,
            BuildingKind::Splitter => Machine::Splitter(Router::default()),
            BuildingKind::Merger => Machine::Merger(Router::default()),
        };
        Some(self.add(x, z, machine))
    }

    /// Retire un bâtiment, avec les convoyeurs qui y étaient branchés et ses modules.
    pub fn remove(&mut self, id: BuildingId) -> Option<Building> {
        let removed = self.buildings.remove(&id);
        if removed.is_some() {
            self.conveyors.retain(|_, c| c.from != id && c.to != id);
            self.modules.retain(|_, m| m.host != id);
            self.rebuild_grid();
        }
        removed
    }

    /// Vérifie qu'un module de ce type peut se fixer sur l'emplacement `socket` de `host`.
    pub fn check_module(
        &self,
        host: BuildingId,
        socket: u8,
        kind: ModuleKind,
    ) -> Result<(), ModuleError> {
        let building = self.buildings.get(&host).ok_or(ModuleError::Missing)?;
        let host_kind = building.machine.kind();
        if !kind.fits(host_kind) {
            Err(ModuleError::Incompatible)
        } else if socket >= host_kind.module_slots() {
            Err(ModuleError::NoSuchSocket)
        } else if self.module_at(host, socket).is_some() {
            Err(ModuleError::SocketTaken)
        } else {
            Ok(())
        }
    }

    /// Fixe un module et recalcule aussitôt les statistiques de la machine.
    pub fn attach_module(
        &mut self,
        host: BuildingId,
        socket: u8,
        kind: ModuleKind,
    ) -> Result<BuildingId, ModuleError> {
        self.check_module(host, socket, kind)?;
        let id = BuildingId(self.next_building);
        self.next_building += 1;
        self.modules.insert(id, Module { kind, host, socket });
        self.refresh_stats(host);
        Ok(id)
    }

    /// Retire un module ; le contenu de la machine n'est pas touché.
    pub fn detach_module(&mut self, id: BuildingId) -> Option<Module> {
        let module = self.modules.remove(&id)?;
        self.refresh_stats(module.host);
        Some(module)
    }

    pub fn module(&self, id: BuildingId) -> Option<&Module> {
        self.modules.get(&id)
    }

    pub fn modules(&self) -> impl Iterator<Item = (BuildingId, &Module)> {
        self.modules.iter().map(|(id, m)| (*id, m))
    }

    /// Modules d'une machine, par emplacement croissant.
    pub fn modules_of(&self, host: BuildingId) -> Vec<(BuildingId, Module)> {
        let mut list: Vec<_> = self
            .modules
            .iter()
            .filter(|(_, m)| m.host == host)
            .map(|(id, m)| (*id, *m))
            .collect();
        list.sort_by_key(|(_, m)| m.socket);
        list
    }

    fn module_at(&self, host: BuildingId, socket: u8) -> Option<BuildingId> {
        self.modules
            .iter()
            .find(|(_, m)| m.host == host && m.socket == socket)
            .map(|(id, _)| *id)
    }

    /// Premier emplacement libre de la machine, s'il en reste.
    #[cfg(test)]
    pub fn free_socket(&self, host: BuildingId) -> Option<u8> {
        let slots = self.buildings.get(&host)?.machine.kind().module_slots();
        (0..slots).find(|&s| self.module_at(host, s).is_none())
    }

    /// Recalcule les statistiques d'une machine d'après ses modules.
    fn refresh_stats(&mut self, host: BuildingId) {
        let stats =
            MachineStats::from_modules(self.modules_of(host).into_iter().map(|(_, m)| m.kind));
        match self.buildings.get_mut(&host).map(|b| &mut b.machine) {
            Some(Machine::Extractor(e)) => e.stats = stats,
            Some(Machine::Furnace(f)) => f.stats = stats,
            Some(Machine::Crafter(a)) => a.stats = stats,
            _ => {}
        }
    }

    /// Statistiques actuelles d'une machine (de base si elle n'en a pas).
    pub fn stats_of(&self, host: BuildingId) -> MachineStats {
        match self.buildings.get(&host).map(|b| &b.machine) {
            Some(Machine::Extractor(e)) => e.stats,
            Some(Machine::Furnace(f)) => f.stats,
            Some(Machine::Crafter(a)) => a.stats,
            _ => MachineStats::BASE,
        }
    }

    /// Vérifie qu'un convoyeur peut relier la sortie de `from` à l'entrée `to_port` de `to`.
    pub fn check_conveyor(
        &self,
        from: BuildingId,
        from_port: u8,
        to: BuildingId,
        to_port: u8,
        length_m: f32,
    ) -> Result<(), ConveyorError> {
        let (Some(source), Some(dest)) = (self.buildings.get(&from), self.buildings.get(&to))
        else {
            return Err(ConveyorError::Missing);
        };
        if from == to {
            Err(ConveyorError::SameBuilding)
        } else if from_port >= source.machine.kind().output_ports() {
            Err(ConveyorError::NoOutput)
        } else if !dest.machine.kind().has_input() {
            Err(ConveyorError::NoInput)
        } else if to_port >= dest.machine.kind().input_ports() {
            Err(ConveyorError::NoSuchInput)
        } else if !self.output_port_free(from, from_port) {
            Err(ConveyorError::OutputTaken)
        } else if !self.input_free(to, to_port) {
            Err(ConveyorError::InputTaken)
        } else if length_m < CONVEYOR_MIN_LENGTH_M {
            Err(ConveyorError::TooShort)
        } else if length_m > CONVEYOR_MAX_LENGTH_M {
            Err(ConveyorError::TooLong)
        } else {
            Ok(())
        }
    }

    /// Ce bâtiment a-t-il une sortie libre pour un nouveau convoyeur ?
    pub fn output_free(&self, id: BuildingId) -> Result<(), ConveyorError> {
        let building = self.buildings.get(&id).ok_or(ConveyorError::Missing)?;
        let outputs = building.machine.kind().output_ports();
        if outputs == 0 {
            Err(ConveyorError::NoOutput)
        } else if (0..outputs).all(|port| !self.output_port_free(id, port)) {
            Err(ConveyorError::OutputTaken)
        } else {
            Ok(())
        }
    }

    /// Aucun convoyeur ne part-il de la sortie `port` de ce bâtiment ?
    pub fn output_port_free(&self, id: BuildingId, port: u8) -> bool {
        !self
            .conveyors
            .values()
            .any(|c| c.from == id && c.from_port == port)
    }

    /// Aucun convoyeur n'arrive-t-il sur l'entrée `port` de ce bâtiment ?
    pub fn input_free(&self, id: BuildingId, port: u8) -> bool {
        !self
            .conveyors
            .values()
            .any(|c| c.to == id && c.to_port == port)
    }

    pub fn add_conveyor(
        &mut self,
        from: BuildingId,
        from_port: u8,
        to: BuildingId,
        to_port: u8,
        length_m: f32,
    ) -> Result<BuildingId, ConveyorError> {
        self.check_conveyor(from, from_port, to, to_port, length_m)?;
        let id = BuildingId(self.next_building);
        self.next_building += 1;
        self.conveyors
            .insert(id, Conveyor::new(from, from_port, to, to_port, length_m));
        Ok(id)
    }

    /// Retire un convoyeur ; les objets qu'il transportait sont perdus (mode créatif).
    pub fn remove_conveyor(&mut self, id: BuildingId) -> Option<Conveyor> {
        self.conveyors.remove(&id)
    }

    pub fn conveyor(&self, id: BuildingId) -> Option<&Conveyor> {
        self.conveyors.get(&id)
    }

    pub fn conveyors(&self) -> impl Iterator<Item = (BuildingId, &Conveyor)> {
        self.conveyors.iter().map(|(id, c)| (*id, c))
    }

    /// À appeler après un chargement : recalcule ce qui n'est pas sauvegardé (réseaux).
    pub fn after_load(&mut self) {
        for building in self.buildings.values_mut() {
            if let Machine::Crafter(c) = &mut building.machine {
                c.drop_foreign_recipe();
            }
        }
        self.rebuild_grid();
    }

    /// Recalcule connexions et réseaux : seulement à la pose ou au retrait d'un bâtiment.
    fn rebuild_grid(&mut self) {
        let nodes: Vec<PowerNode> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.machine.kind().is_power_node())
            .map(|(id, b)| PowerNode {
                id: *id,
                x: b.x,
                z: b.z,
                is_pole: b.machine.kind() == BuildingKind::Pole,
            })
            .collect();
        self.grid = PowerGrid::build(&nodes);
        self.grid_version += 1;
    }

    pub fn building(&self, id: BuildingId) -> Option<&Building> {
        self.buildings.get(&id)
    }

    pub fn building_mut(&mut self, id: BuildingId) -> Option<&mut Building> {
        self.buildings.get_mut(&id)
    }

    pub fn buildings(&self) -> impl Iterator<Item = (BuildingId, &Building)> {
        self.buildings.iter().map(|(id, b)| (*id, b))
    }

    #[cfg(test)]
    pub fn extractor(&self, id: BuildingId) -> Option<&Extractor> {
        match &self.buildings.get(&id)?.machine {
            Machine::Extractor(e) => Some(e),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn furnace(&self, id: BuildingId) -> Option<&Furnace> {
        match &self.buildings.get(&id)?.machine {
            Machine::Furnace(f) => Some(f),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn crafter_mut(&mut self, id: BuildingId) -> Option<&mut Crafter> {
        match &mut self.buildings.get_mut(&id)?.machine {
            Machine::Crafter(a) => Some(a),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn furnace_mut(&mut self, id: BuildingId) -> Option<&mut Furnace> {
        match &mut self.buildings.get_mut(&id)?.machine {
            Machine::Furnace(f) => Some(f),
            _ => None,
        }
    }

    pub fn extractors(&self) -> impl Iterator<Item = (BuildingId, &Extractor)> {
        self.buildings
            .iter()
            .filter_map(|(id, b)| match &b.machine {
                Machine::Extractor(e) => Some((*id, e)),
                _ => None,
            })
    }

    /// Extracteur déjà posé sur ce gisement, s'il y en a un.
    pub fn extractor_on(&self, deposit: DepositId) -> Option<BuildingId> {
        self.extractors()
            .find(|(_, e)| e.deposit == deposit)
            .map(|(id, _)| id)
    }

    /// Livraisons cumulées de tous les hubs.
    pub fn deliveries(&self) -> &Deliveries {
        &self.deliveries
    }

    /// Livre à la main `count` objets à un hub ; retourne `false` si ce n'est pas un hub.
    /// L'appelant retire d'abord les objets de l'inventaire du joueur (conservation).
    pub fn deliver_by_hand(&mut self, hub: BuildingId, kind: ItemKind, count: u64) -> bool {
        let is_hub = self
            .buildings
            .get(&hub)
            .is_some_and(|b| b.machine.kind() == BuildingKind::Hub);
        if is_hub {
            self.deliveries.record(kind, count, self.clock.tick());
        }
        is_hub
    }

    pub fn grid(&self) -> &PowerGrid {
        &self.grid
    }

    pub fn grid_version(&self) -> u64 {
        self.grid_version
    }

    /// Bilan du réseau auquel appartient ce bâtiment.
    pub fn network_stats(&self, id: BuildingId) -> Option<&NetworkStats> {
        self.grid.network_of(id).and_then(|n| self.grid.network(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ItemKind;
    use crate::simulation::production::{MachineState, TICKS_PER_MINUTE};
    use crate::world::deposits::{Purity, ResourceKind};

    fn deposit(id: u32, x: f32, purity: Purity) -> Deposit {
        Deposit {
            id: DepositId(id),
            kind: ResourceKind::Iron,
            purity,
            x,
            z: 0.0,
            radius: 3.0,
        }
    }

    fn run(sim: &mut SimWorld, ticks: u32) {
        for _ in 0..ticks {
            sim.step();
        }
    }

    /// Générateur en 0, poteau en 5, extracteur en 10 : tout est relié.
    fn powered_extractor() -> (SimWorld, BuildingId, BuildingId, BuildingId) {
        let mut sim = SimWorld::default();
        let generator = sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        let pole = sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let extractor = sim.add_extractor(&deposit(0, 10.0, Purity::Normal));
        (sim, generator, pole, extractor)
    }

    #[test]
    fn ids_are_never_reused() {
        let mut sim = SimWorld::default();
        let a = sim.add_extractor(&deposit(0, 0.0, Purity::Normal));
        sim.remove(a);
        let b = sim.add_extractor(&deposit(0, 0.0, Purity::Normal));
        assert_ne!(a, b);
        assert_eq!(sim.extractor_on(DepositId(0)), Some(b));
        assert_eq!(sim.extractor_on(DepositId(1)), None);
    }

    #[test]
    fn isolated_machine_has_no_power() {
        let mut sim = SimWorld::default();
        let e = sim.add_extractor(&deposit(0, 0.0, Purity::Normal));
        run(&mut sim, TICKS_PER_MINUTE);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::NoPower);
        assert_eq!(sim.extractor(e).unwrap().produced_total(), 0);
    }

    #[test]
    fn generator_pole_machine_produces_at_full_rate() {
        let (mut sim, _, _, e) = powered_extractor();
        run(&mut sim, TICKS_PER_MINUTE);
        let stats = sim.network_stats(e).unwrap();
        assert_eq!(
            (stats.produced_w, stats.demanded_w, stats.satisfaction),
            (100_000, 30_000, 1000)
        );
        assert_eq!(sim.extractor(e).unwrap().produced_total(), 30);
    }

    #[test]
    fn cutting_the_cable_stops_the_machine_and_reconnecting_resumes_it() {
        let (mut sim, _, pole, e) = powered_extractor();
        run(&mut sim, 600); // 15 unités
        sim.remove(pole);
        run(&mut sim, 600);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::NoPower);
        assert_eq!(sim.extractor(e).unwrap().produced_total(), 15);

        sim.add_building(BuildingKind::Pole, 5.0, 0.0);
        run(&mut sim, 600);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::Active);
        assert_eq!(sim.extractor(e).unwrap().produced_total(), 30);
    }

    #[test]
    fn switching_the_generator_off_stops_the_network() {
        let (mut sim, generator, _, e) = powered_extractor();
        sim.building_mut(generator)
            .unwrap()
            .machine
            .set_enabled(false);
        run(&mut sim, 100);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::NoPower);
        sim.building_mut(generator)
            .unwrap()
            .machine
            .set_enabled(true);
        run(&mut sim, 100);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::Active);
    }

    #[test]
    fn overload_slows_every_machine_proportionally() {
        // 1 générateur (100 kW) pour 2 extracteurs (60 kW) + 1 four (50 kW) = 110 kW.
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0);
        sim.add_building(BuildingKind::Pole, 4.0, 0.0);
        let a = sim.add_extractor(&deposit(0, 8.0, Purity::Normal));
        let b = sim.add_extractor(&deposit(1, 4.0, Purity::Normal));
        let f = sim.add_building(BuildingKind::Furnace, 0.0, 5.0).unwrap();
        sim.furnace_mut(f).unwrap().insert(ItemKind::IronOre, 50);
        run(&mut sim, TICKS_PER_MINUTE);

        let stats = sim.network_stats(a).unwrap();
        assert_eq!((stats.demanded_w, stats.satisfaction), (110_000, 909));
        // 30/min × 0,909 ≈ 27 unités chacun.
        for id in [a, b] {
            assert_eq!(sim.extractor(id).unwrap().produced_total(), 27);
        }
    }

    #[test]
    fn furnace_smelts_when_powered() {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0);
        sim.add_building(BuildingKind::Pole, 5.0, 0.0);
        let f = sim.add_building(BuildingKind::Furnace, 10.0, 0.0).unwrap();
        sim.furnace_mut(f).unwrap().insert(ItemKind::IronOre, 10);
        run(&mut sim, 20 * 20); // 20 s → 10 plaques
        let furnace = sim.furnace(f).unwrap();
        assert_eq!(furnace.output().count(), 10);
        assert_eq!(furnace.output().kind(), Some(ItemKind::IronPlate));
    }

    fn storage_items(sim: &SimWorld, id: BuildingId, kind: ItemKind) -> u32 {
        match &sim.building(id).unwrap().machine {
            Machine::Storage(inventory) => inventory.count(kind),
            _ => panic!("pas un coffre"),
        }
    }

    /// Chaîne complète, sans fenêtre : gisement → extracteur → four → coffre.
    #[test]
    fn extractor_to_furnace_to_storage_chain_runs_unattended() {
        let (mut sim, _, _, extractor) = powered_extractor();
        // Le four (au sud du poteau) est relié au réseau ; le coffre n'en a pas besoin.
        let furnace = sim.add_building(BuildingKind::Furnace, 5.0, 6.0).unwrap();
        let storage = sim.add_building(BuildingKind::Storage, 5.0, 14.0).unwrap();
        sim.add_conveyor(extractor, 0, furnace, 0, 8.0).unwrap();
        sim.add_conveyor(furnace, 0, storage, 0, 8.0).unwrap();

        run(&mut sim, 5 * TICKS_PER_MINUTE);
        // 30 minerais/min pendant 5 min, moins ce qui est encore en route.
        let plates = storage_items(&sim, storage, ItemKind::IronPlate);
        assert!((140..=150).contains(&plates), "{plates} plaques");

        // Conservation : tout minerai extrait est quelque part (four, tapis, coffre…).
        let produced = sim.extractor(extractor).unwrap().produced_total();
        let in_extractor = u64::from(sim.extractor(extractor).unwrap().output().count());
        let f = sim.furnace(furnace).unwrap();
        let on_belts: u64 = sim.conveyors().map(|(_, c)| c.len() as u64).sum();
        let total = in_extractor
            + on_belts
            + u64::from(f.input().count())
            + u64::from(f.output().count())
            + u64::from(plates);
        assert_eq!(total, produced);
    }

    #[test]
    fn conveyors_need_free_ports_and_a_reasonable_length() {
        let (mut sim, generator, pole, extractor) = powered_extractor();
        let furnace = sim.add_building(BuildingKind::Furnace, 5.0, 6.0).unwrap();
        let storage = sim.add_building(BuildingKind::Storage, 5.0, 14.0).unwrap();
        assert_eq!(
            sim.check_conveyor(generator, 0, furnace, 0, 5.0),
            Err(ConveyorError::NoOutput)
        );
        assert_eq!(
            sim.check_conveyor(extractor, 0, pole, 0, 5.0),
            Err(ConveyorError::NoInput)
        );
        assert_eq!(
            sim.check_conveyor(furnace, 0, furnace, 0, 5.0),
            Err(ConveyorError::SameBuilding)
        );
        assert_eq!(
            sim.check_conveyor(extractor, 0, furnace, 0, 60.0),
            Err(ConveyorError::TooLong)
        );
        sim.add_conveyor(extractor, 0, furnace, 0, 8.0).unwrap();
        assert_eq!(
            sim.check_conveyor(extractor, 0, storage, 0, 8.0),
            Err(ConveyorError::OutputTaken)
        );
        assert_eq!(
            sim.check_conveyor(storage, 0, furnace, 0, 8.0),
            Err(ConveyorError::InputTaken)
        );
    }

    fn chest_count(sim: &SimWorld, chest: BuildingId) -> u32 {
        match &sim.building(chest).unwrap().machine {
            Machine::Storage(inventory) => {
                inventory.slots().iter().flatten().map(|s| s.count).sum()
            }
            _ => 0,
        }
    }

    /// Un extracteur (30/min) dans un répartiteur : trois coffres reçoivent chacun un tiers.
    #[test]
    fn splitter_shares_a_belt_in_turn() {
        let (mut sim, _, _, extractor) = powered_extractor();
        let splitter = sim.add_building(BuildingKind::Splitter, 10.0, 8.0).unwrap();
        let chests: Vec<BuildingId> = [4.0, 10.0, 16.0]
            .iter()
            .map(|&x| sim.add_building(BuildingKind::Storage, x, 16.0).unwrap())
            .collect();
        sim.add_conveyor(extractor, 0, splitter, 0, 8.0).unwrap();
        for (port, &chest) in chests.iter().enumerate() {
            sim.add_conveyor(splitter, port as u8, chest, 0, 8.0)
                .unwrap();
        }
        // Trois sorties, trois tapis : plus de place.
        let spare = sim.add_building(BuildingKind::Storage, 10.0, 24.0).unwrap();
        assert_eq!(sim.output_free(splitter), Err(ConveyorError::OutputTaken));
        assert_eq!(
            sim.check_conveyor(splitter, 3, spare, 0, 8.0),
            Err(ConveyorError::NoOutput)
        );

        run(&mut sim, 3 * TICKS_PER_MINUTE);
        let counts: Vec<u32> = chests.iter().map(|&c| chest_count(&sim, c)).collect();
        let total: u32 = counts.iter().sum();
        assert!(total >= 80, "{counts:?}");
        let (lo, hi) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
        assert!(hi - lo <= 1, "partage inégal : {counts:?}");
    }

    /// Une sortie bloquée (coffre plein) est sautée : le reste passe par les autres.
    #[test]
    fn splitter_skips_a_blocked_output() {
        let (mut sim, _, _, extractor) = powered_extractor();
        let splitter = sim.add_building(BuildingKind::Splitter, 10.0, 8.0).unwrap();
        let full = sim.add_building(BuildingKind::Storage, 4.0, 16.0).unwrap();
        let open = sim.add_building(BuildingKind::Storage, 16.0, 16.0).unwrap();
        if let Some(Machine::Storage(inventory)) = sim.building_mut(full).map(|b| &mut b.machine) {
            for _ in 0..STORAGE_SLOTS {
                inventory.add(ItemKind::Circuit, 100);
            }
        }
        sim.add_conveyor(extractor, 0, splitter, 0, 8.0).unwrap();
        sim.add_conveyor(splitter, 1, full, 0, 8.0).unwrap();
        sim.add_conveyor(splitter, 2, open, 0, 8.0).unwrap();
        run(&mut sim, 3 * TICKS_PER_MINUTE);
        // Le tapis bloqué garde ses quelques objets ; tout le reste arrive dans l'autre coffre.
        assert!(chest_count(&sim, open) >= 70, "{}", chest_count(&sim, open));
        assert_eq!(
            sim.extractor(extractor).unwrap().state(),
            MachineState::Active,
            "l'extracteur ne se bloque pas"
        );
    }

    /// Deux coffres pleins dans un fusionneur : ils se vident à parts égales, à 60/min.
    #[test]
    fn merger_takes_its_inputs_in_turn() {
        let mut sim = SimWorld::default();
        let left = sim.add_building(BuildingKind::Storage, 0.0, 0.0).unwrap();
        let right = sim.add_building(BuildingKind::Storage, 10.0, 0.0).unwrap();
        let merger = sim.add_building(BuildingKind::Merger, 5.0, 8.0).unwrap();
        let sink = sim.add_building(BuildingKind::Storage, 5.0, 16.0).unwrap();
        for (chest, kind) in [(left, ItemKind::IronPlate), (right, ItemKind::CopperPlate)] {
            if let Some(Machine::Storage(inventory)) =
                sim.building_mut(chest).map(|b| &mut b.machine)
            {
                inventory.add(kind, 500);
            }
        }
        sim.add_conveyor(left, 0, merger, 1, 8.0).unwrap();
        sim.add_conveyor(right, 0, merger, 2, 8.0).unwrap();
        assert_eq!(
            sim.check_conveyor(sink, 0, merger, 1, 8.0),
            Err(ConveyorError::InputTaken)
        );
        sim.add_conveyor(merger, 0, sink, 0, 8.0).unwrap();
        run(&mut sim, 2 * TICKS_PER_MINUTE);
        let iron = 500 - chest_count(&sim, left);
        let copper = 500 - chest_count(&sim, right);
        let arrived = chest_count(&sim, sink);
        // Un seul tapis de sortie : 60/min au plus, moins la mise en route.
        assert!((100..=120).contains(&arrived), "{arrived} arrivés");
        assert!(iron.abs_diff(copper) <= 3, "fer {iron}, cuivre {copper}");
    }

    #[test]
    fn machines_saved_as_assembler_load_as_crafters() {
        let text = "Assembler((enabled:true,stats:(speed_percent:100,power_percent:100),recipe:Some(Gear),inputs:((stack:None,capacity:50),(stack:None,capacity:50)),output:(stack:None,capacity:50),progress:0,state:NoRecipe,crafted_total:0))";
        let machine: Machine = ron::from_str(text).unwrap();
        assert_eq!(machine.kind(), BuildingKind::Assembler);
        let again: Machine = ron::from_str(&ron::ser::to_string(&machine).unwrap()).unwrap();
        assert_eq!(again.kind(), BuildingKind::Assembler);
    }

    /// Extracteur → broyeur → four : deux fois plus de plaques qu'avec le four seul.
    #[test]
    fn crushing_line_doubles_the_plates() {
        use crate::simulation::production::CraftRecipe;
        let (mut sim, _, _, extractor) = powered_extractor();
        // Extracteur 30 kW + broyeur 60 kW + four 50 kW : il faut deux générateurs.
        sim.add_building(BuildingKind::Generator, 0.0, -5.0)
            .unwrap();
        let crusher = sim.add_building(BuildingKind::Crusher, 8.0, 6.0).unwrap();
        let furnace = sim.add_building(BuildingKind::Furnace, 2.0, 7.0).unwrap();
        let chest = sim.add_building(BuildingKind::Storage, 2.0, 14.0).unwrap();
        assert_eq!(BuildingKind::Crusher.input_ports(), 1);
        assert!(
            sim.crafter_mut(crusher)
                .unwrap()
                .set_recipe(CraftRecipe::CrushIron)
        );
        sim.add_conveyor(extractor, 0, crusher, 0, 8.0).unwrap();
        sim.add_conveyor(crusher, 0, furnace, 0, 8.0).unwrap();
        sim.add_conveyor(furnace, 0, chest, 0, 8.0).unwrap();

        run(&mut sim, 3 * TICKS_PER_MINUTE);
        let ore = sim.extractor(extractor).unwrap().produced_total();
        let plates = sim.furnace(furnace).unwrap().crafted_total();
        assert_eq!(ore, 90);
        // 60 plaques/min en régime établi, moins la mise en route des tapis.
        assert!(
            (150..=180).contains(&plates),
            "{plates} plaques pour {ore} minerais"
        );
        assert!(plates <= 2 * ore);
    }

    /// Un assembleur de circuits nourri par deux tapis, un par entrée.
    #[test]
    fn assembler_takes_one_conveyor_per_input() {
        use crate::simulation::production::CraftRecipe;
        let (mut sim, ..) = powered_extractor();
        let assembler = sim.add_building(BuildingKind::Assembler, 5.0, 6.0).unwrap();
        let plates = sim.add_building(BuildingKind::Storage, 0.0, 14.0).unwrap();
        let wires = sim.add_building(BuildingKind::Storage, 10.0, 14.0).unwrap();
        let spare = sim.add_building(BuildingKind::Storage, 5.0, 20.0).unwrap();
        for (chest, kind) in [(plates, ItemKind::IronPlate), (wires, ItemKind::CopperWire)] {
            let Some(Machine::Storage(inventory)) = sim.building_mut(chest).map(|b| &mut b.machine)
            else {
                panic!("pas un coffre");
            };
            inventory.add(kind, 100);
        }
        assert!(
            sim.crafter_mut(assembler)
                .unwrap()
                .set_recipe(CraftRecipe::Circuit)
        );

        // Le fil arrive sur l'entrée 0 : chaque ingrédient trouve son entrée tout seul.
        sim.add_conveyor(wires, 0, assembler, 0, 8.0).unwrap();
        assert_eq!(
            sim.check_conveyor(spare, 0, assembler, 0, 8.0),
            Err(ConveyorError::InputTaken)
        );
        assert_eq!(
            sim.check_conveyor(spare, 0, assembler, 3, 8.0),
            Err(ConveyorError::NoSuchInput)
        );
        sim.add_conveyor(plates, 0, assembler, 1, 8.0).unwrap();

        run(&mut sim, TICKS_PER_MINUTE);
        let Some(Machine::Crafter(a)) = sim.building(assembler).map(|b| &b.machine) else {
            panic!("pas un assembleur");
        };
        // 20 circuits/min au plus, moins la mise en route des tapis.
        let circuits = a.output().count();
        assert!((15..=20).contains(&circuits), "{circuits} circuits");
        // Conservation : chaque circuit a pris 1 plaque et 3 fils.
        let left = |chest, kind| match &sim.building(chest).unwrap().machine {
            Machine::Storage(inventory) => inventory.count(kind),
            _ => 0,
        };
        let on_belts = |kind| -> u32 {
            sim.conveyors()
                .flat_map(|(_, c)| c.items())
                .filter(|(k, _)| *k == kind)
                .count() as u32
        };
        let waiting = |kind| {
            a.input_index_of(kind)
                .map_or(0, |i| a.input(i).unwrap().count())
        };
        assert_eq!(
            left(plates, ItemKind::IronPlate)
                + on_belts(ItemKind::IronPlate)
                + waiting(ItemKind::IronPlate)
                + circuits,
            100
        );
        assert_eq!(
            left(wires, ItemKind::CopperWire)
                + on_belts(ItemKind::CopperWire)
                + waiting(ItemKind::CopperWire)
                + 3 * circuits,
            100
        );
    }

    #[test]
    fn single_input_buildings_have_only_port_zero() {
        let (mut sim, _, _, extractor) = powered_extractor();
        let furnace = sim.add_building(BuildingKind::Furnace, 5.0, 6.0).unwrap();
        assert_eq!(
            sim.check_conveyor(extractor, 0, furnace, 1, 8.0),
            Err(ConveyorError::NoSuchInput)
        );
        assert!(sim.check_conveyor(extractor, 0, furnace, 0, 8.0).is_ok());
    }

    #[test]
    fn removing_a_building_removes_its_conveyors() {
        let (mut sim, _, _, extractor) = powered_extractor();
        let storage = sim.add_building(BuildingKind::Storage, 5.0, 14.0).unwrap();
        let belt = sim.add_conveyor(extractor, 0, storage, 0, 8.0).unwrap();
        sim.remove(storage);
        assert!(sim.conveyor(belt).is_none());
        assert!(sim.output_free(extractor).is_ok());
    }

    #[test]
    fn storage_is_not_part_of_the_power_grid() {
        let (mut sim, ..) = powered_extractor();
        let storage = sim.add_building(BuildingKind::Storage, 5.0, 2.0).unwrap();
        assert!(sim.network_stats(storage).is_none());
    }

    #[test]
    fn modules_change_rate_and_demand_immediately() {
        let (mut sim, _, _, e) = powered_extractor();
        let speed = sim.attach_module(e, 0, ModuleKind::Speed).unwrap();
        run(&mut sim, TICKS_PER_MINUTE);
        assert_eq!(sim.extractor(e).unwrap().produced_total(), 45);
        assert_eq!(sim.network_stats(e).unwrap().demanded_w, 48_000);

        let efficiency = sim.attach_module(e, 1, ModuleKind::Efficiency).unwrap();
        assert_eq!(sim.stats_of(e).power_percent, 130);
        sim.detach_module(speed);
        sim.detach_module(efficiency);
        assert_eq!(sim.stats_of(e), MachineStats::BASE);
    }

    #[test]
    fn module_rules_sockets_and_compatibility() {
        let (mut sim, generator, _, e) = powered_extractor();
        assert_eq!(
            sim.attach_module(generator, 0, ModuleKind::Speed),
            Err(ModuleError::Incompatible)
        );
        sim.attach_module(e, 0, ModuleKind::Speed).unwrap();
        assert_eq!(
            sim.attach_module(e, 0, ModuleKind::Efficiency),
            Err(ModuleError::SocketTaken)
        );
        assert_eq!(sim.free_socket(e), Some(1));
        sim.attach_module(e, 1, ModuleKind::Speed).unwrap();
        assert_eq!(sim.free_socket(e), None);
        assert_eq!(
            sim.attach_module(e, 2, ModuleKind::Speed),
            Err(ModuleError::NoSuchSocket)
        );
    }

    #[test]
    fn detaching_keeps_the_machine_contents() {
        let mut sim = SimWorld::default();
        let f = sim.add_building(BuildingKind::Furnace, 0.0, 0.0).unwrap();
        sim.furnace_mut(f).unwrap().insert(ItemKind::IronOre, 12);
        let m = sim.attach_module(f, 0, ModuleKind::Speed).unwrap();
        sim.detach_module(m);
        assert_eq!(sim.furnace(f).unwrap().input().count(), 12);
        assert!(sim.module(m).is_none());
    }

    #[test]
    fn removing_a_machine_removes_its_modules() {
        let (mut sim, _, _, e) = powered_extractor();
        let m = sim.attach_module(e, 0, ModuleKind::Efficiency).unwrap();
        sim.remove(e);
        assert!(sim.module(m).is_none(), "pas de module fantôme");
        assert_eq!(sim.modules().count(), 0);
    }

    #[test]
    fn hub_counts_what_conveyors_bring() {
        let (mut sim, _, _, extractor) = powered_extractor();
        let hub = sim.add_building(BuildingKind::Hub, 5.0, 14.0).unwrap();
        sim.add_conveyor(extractor, 0, hub, 0, 8.0).unwrap();
        assert!(
            sim.network_stats(hub).is_none(),
            "le hub n'a pas besoin d'énergie"
        );
        run(&mut sim, 2 * TICKS_PER_MINUTE);
        let delivered = sim.deliveries().total(ItemKind::IronOre);
        // 60 minerais extraits en 2 min, moins ceux encore sur le tapis (≤ 6).
        assert!((54..=60).contains(&delivered), "{delivered}");
        assert_eq!(sim.deliveries().per_minute(sim.clock().tick()), 30);
    }

    #[test]
    fn hand_delivery_only_works_on_a_hub() {
        let (mut sim, generator, ..) = powered_extractor();
        let hub = sim.add_building(BuildingKind::Hub, 30.0, 0.0).unwrap();
        assert!(!sim.deliver_by_hand(generator, ItemKind::IronPlate, 10));
        assert!(sim.deliver_by_hand(hub, ItemKind::IronPlate, 10));
        assert_eq!(sim.deliveries().total(ItemKind::IronPlate), 10);
    }

    /// Première recherche d'une partie normale : 5 minerais de fer livrés à la main, avant
    /// d'avoir des convoyeurs.
    #[test]
    fn iron_ore_delivered_by_hand_completes_cartography() {
        let (mut sim, ..) = powered_extractor();
        let hub = sim.add_building(BuildingKind::Hub, 30.0, 0.0).unwrap();
        let cartography = crate::catalog::get().tech_ix("Cartography").unwrap();
        assert!(!super::super::tech::is_researched(
            cartography,
            sim.deliveries(),
            false
        ));
        assert!(sim.deliver_by_hand(hub, ItemKind::IronOre, 5));
        assert!(super::super::tech::is_researched(
            cartography,
            sim.deliveries(),
            false
        ));
    }

    /// Test de charge (M7) : 250 unités complètes = 1 000 bâtiments + 250 convoyeurs.
    /// Lancer avec `cargo test --features dev stress -- --ignored --nocapture`.
    #[test]
    #[ignore = "mesure de performance, à lancer à la main"]
    fn stress_thousand_buildings() {
        use std::time::Instant;
        let mut sim = SimWorld::default();
        let setup = Instant::now();
        for unit in 0..250u32 {
            let (x, z) = ((unit % 16) as f32 * 25.0, (unit / 16) as f32 * 25.0);
            sim.add_building(BuildingKind::Generator, x, z);
            sim.add_building(BuildingKind::Pole, x + 5.0, z);
            let e = sim.add_extractor(&Deposit {
                id: DepositId(unit),
                kind: ResourceKind::Iron,
                purity: Purity::Normal,
                x: x + 10.0,
                z,
                radius: 3.0,
            });
            let f = sim
                .add_building(BuildingKind::Furnace, x + 5.0, z + 6.0)
                .unwrap();
            sim.add_conveyor(e, 0, f, 0, 7.0).unwrap();
        }
        let setup = setup.elapsed();
        let ticks = TICKS_PER_MINUTE;
        let start = Instant::now();
        run(&mut sim, ticks);
        let per_tick = start.elapsed().as_secs_f64() * 1e6 / f64::from(ticks);
        println!(
            "{} bâtiments, {} convoyeurs : pose {:.0} ms, {per_tick:.0} µs par tick ({:.2} % d'un cœur à 20 Hz)",
            sim.buildings().count(),
            sim.conveyors().count(),
            setup.as_secs_f64() * 1000.0,
            per_tick * 20.0 / 1e6 * 100.0
        );
        assert_eq!(sim.buildings().count(), 1000);
        assert!(per_tick < 5_000.0, "trop lent : {per_tick:.0} µs par tick");
    }

    #[test]
    fn switched_off_machines_do_not_consume() {
        let (mut sim, _, _, e) = powered_extractor();
        sim.building_mut(e).unwrap().machine.set_enabled(false);
        run(&mut sim, 10);
        assert_eq!(sim.network_stats(e).unwrap().demanded_w, 0);
        assert_eq!(sim.extractor(e).unwrap().state(), MachineState::Off);
    }

    /// La simulation ne dépend que du nombre de ticks, pas de leur regroupement par frame.
    #[test]
    fn result_depends_only_on_the_number_of_ticks() {
        let (mut slow, _, _, a) = powered_extractor();
        let (mut fast, _, _, b) = powered_extractor();
        run(&mut slow, 600);
        for _frame in 0..6 {
            run(&mut fast, 100);
        }
        assert_eq!(slow.clock(), fast.clock());
        let (ea, eb) = (slow.extractor(a).unwrap(), fast.extractor(b).unwrap());
        assert_eq!(ea.produced_total(), eb.produced_total());
        assert_eq!(ea.output(), eb.output());
    }
}
