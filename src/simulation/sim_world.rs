//! État complet de la simulation, en Rust pur : horloge, bâtiments, convoyeurs et
//! réseau électrique.
//!
//! Indépendant du rendu : une machine continue de produire que le joueur la regarde
//! ou non, et les entités Bevy ne font qu'afficher cet état.

use std::collections::{BTreeMap, BTreeSet};

use super::clock::SimClock;
use super::energy::{AccumulatorBank, GENERATOR_POWER_W, NetworkStats, PowerGrid, PowerNode};
use super::fluids::{
    FluidKind, FluidNetworks, FluidPort, FluidSource, FluidSourceKind, FluidTank,
    PIPE_MAX_LENGTH_M, PIPE_MIN_LENGTH_M, PIPES_PER_PORT, Pipe, PipeError, PortRole,
};
use super::generators::{FuelGenerator, GeneratorKind};
use super::hub::Deliveries;
use super::logistics::{CONVEYOR_MAX_LENGTH_M, CONVEYOR_MIN_LENGTH_M, Conveyor};
use super::modules::{MachineStats, Module, ModuleError, ModuleKind};
use super::production::{Crafter, CrafterKind, Extractor, Furnace, MachineState};
use super::survey::SurveyStation;
use crate::inventory::{Inventory, ItemKind};
use crate::world::deposits::{Deposit, DepositField, DepositId};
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
    // Ateliers ajoutés à la suite : les sauvegardes écrivent le nom de la variante.
    Press,
    Lathe,
    Foundry,
    Winder,
    Kiln,
    // Fluides.
    /// Pompe de captage : eau douce, au bord de l'eau.
    WaterIntake,
    /// Compresseur d'admission : air comprimé, n'importe où.
    AirIntake,
    /// Réservoir tampon : stocke un seul fluide.
    FluidReservoir,
    ProcessPlant,
    Refinery,
    ElectrolysisCell,
    // Ateliers de précision.
    Bench,
    Autoclave,
    Cleanroom,
    /// Établi : fabrication manuelle des recettes débloquées.
    Workbench,
    /// Répartiteur intelligent : filtre et trop-plein sur ses trois sorties.
    SmartSplitter,
    /// Hall d'intégration spatiale : assemble fusées et équipements orbitaux.
    Hangar,
    /// Puits de gaz hélié : capte le gaz hélié d'une poche dédiée sur l'île.
    HeliumWell,
    /// Station de prospection : révèle les gisements dans son rayon sur la carte.
    SurveyStation,
    /// Banc d'accumulateurs : stocke le surplus électrique et couvre les déficits.
    AccumulatorBank,
}

impl BuildingKind {
    /// Ordre d'affichage dans le menu de construction.
    pub const ALL: [BuildingKind; 34] = [
        BuildingKind::Extractor,
        BuildingKind::SurveyStation,
        BuildingKind::BiomassBurner,
        BuildingKind::CoalGenerator,
        BuildingKind::AccumulatorBank,
        BuildingKind::Generator,
        BuildingKind::Workbench,
        BuildingKind::Furnace,
        BuildingKind::Crusher,
        BuildingKind::Mill,
        BuildingKind::Press,
        BuildingKind::Lathe,
        BuildingKind::Foundry,
        BuildingKind::Winder,
        BuildingKind::Kiln,
        BuildingKind::ProcessPlant,
        BuildingKind::Refinery,
        BuildingKind::ElectrolysisCell,
        BuildingKind::Bench,
        BuildingKind::Autoclave,
        BuildingKind::Cleanroom,
        BuildingKind::Hangar,
        BuildingKind::Assembler,
        BuildingKind::WaterIntake,
        BuildingKind::AirIntake,
        BuildingKind::HeliumWell,
        BuildingKind::FluidReservoir,
        BuildingKind::Storage,
        BuildingKind::Pole,
        BuildingKind::Hub,
        BuildingKind::Foundation,
        BuildingKind::Splitter,
        BuildingKind::SmartSplitter,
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
            BuildingKind::SmartSplitter => "Répartiteur intelligent",
            BuildingKind::Merger => "Fusionneur",
            BuildingKind::Workbench => "Établi",
            BuildingKind::Furnace => "Four",
            BuildingKind::Storage => "Coffre",
            BuildingKind::Pole => "Poteau électrique",
            BuildingKind::Hub => "Hub de livraison",
            BuildingKind::Assembler => "Assembleur",
            BuildingKind::Crusher => "Broyeur",
            BuildingKind::Mill => "Laminoir",
            BuildingKind::Press => "Presse d'emboutissage",
            BuildingKind::Lathe => "Tour et fraiseuse",
            BuildingKind::Foundry => "Fonderie à induction",
            BuildingKind::Winder => "Bobineuse et métier à tisser",
            BuildingKind::Kiln => "Four de verrerie",
            BuildingKind::WaterIntake => "Pompe de captage",
            BuildingKind::AirIntake => "Compresseur d'admission",
            BuildingKind::HeliumWell => "Puits de gaz hélié",
            BuildingKind::FluidReservoir => "Réservoir tampon",
            BuildingKind::ProcessPlant => "Réacteur de procédé",
            BuildingKind::Refinery => "Colonne de fractionnement",
            BuildingKind::ElectrolysisCell => "Cuve d'électrolyse",
            BuildingKind::Bench => "Banc d'alignement",
            BuildingKind::Autoclave => "Autoclave à composites",
            BuildingKind::Cleanroom => "Ligne de microfabrication",
            BuildingKind::Hangar => "Hall d'intégration spatiale",
            BuildingKind::SurveyStation => "Station de prospection",
            BuildingKind::AccumulatorBank => "Banc d'accumulateurs",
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
            BuildingKind::Press => Some(CrafterKind::Press),
            BuildingKind::Lathe => Some(CrafterKind::Lathe),
            BuildingKind::Foundry => Some(CrafterKind::Foundry),
            BuildingKind::Winder => Some(CrafterKind::Winder),
            BuildingKind::Kiln => Some(CrafterKind::Kiln),
            BuildingKind::ProcessPlant => Some(CrafterKind::ProcessPlant),
            BuildingKind::Refinery => Some(CrafterKind::Refinery),
            BuildingKind::ElectrolysisCell => Some(CrafterKind::ElectrolysisCell),
            BuildingKind::Bench => Some(CrafterKind::Bench),
            BuildingKind::Autoclave => Some(CrafterKind::Autoclave),
            BuildingKind::Cleanroom => Some(CrafterKind::Cleanroom),
            BuildingKind::Hangar => Some(CrafterKind::Hangar),
            _ => None,
        }
    }

    /// Pompe, compresseur ou puits de gaz correspondant.
    pub fn fluid_source(self) -> Option<FluidSourceKind> {
        match self {
            BuildingKind::WaterIntake => Some(FluidSourceKind::Water),
            BuildingKind::AirIntake => Some(FluidSourceKind::Air),
            BuildingKind::HeliumWell => Some(FluidSourceKind::Helium),
            _ => None,
        }
    }

    /// Nombre de prises de fluide. Atelier : ses entrées de conduite, puis sa sortie de
    /// conduite s'il en a une. Pompe / puits : une sortie. Réservoir : deux côtés, une seule cuve.
    pub fn fluid_ports(self) -> u8 {
        match self {
            BuildingKind::WaterIntake | BuildingKind::AirIntake | BuildingKind::HeliumWell => 1,
            BuildingKind::FluidReservoir => 2,
            _ => match self.crafter() {
                Some(c) => c.fluid_inputs() as u8 + u8::from(c.fluid_output()),
                None => 0,
            },
        }
    }

    /// Rôle de la prise de fluide `port` (`None` si elle n'existe pas).
    pub fn fluid_port_role(self, port: u8) -> Option<PortRole> {
        if port >= self.fluid_ports() {
            return None;
        }
        Some(match self {
            BuildingKind::WaterIntake | BuildingKind::AirIntake | BuildingKind::HeliumWell => {
                PortRole::Outlet
            }
            BuildingKind::FluidReservoir => PortRole::Buffer,
            _ => {
                let inlets = self.crafter().map_or(0, |c| c.fluid_inputs()) as u8;
                if port < inlets {
                    PortRole::Inlet
                } else {
                    PortRole::Outlet
                }
            }
        })
    }

    /// Nombre de sorties où brancher un convoyeur (trois pour le répartiteur).
    pub fn output_ports(self) -> u8 {
        match self {
            // Une colonne de fractionnement ne sort que des fluides.
            _ if self.crafter().is_some() => {
                u8::from(self.crafter().is_some_and(|c| c.item_output()))
            }
            BuildingKind::Extractor
            | BuildingKind::Furnace
            | BuildingKind::Storage
            | BuildingKind::Merger => 1,
            BuildingKind::Splitter | BuildingKind::SmartSplitter => ROUTER_PORTS,
            _ => 0,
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
            | BuildingKind::Splitter
            | BuildingKind::SmartSplitter => 1,
            BuildingKind::Merger => ROUTER_PORTS,
            _ if self.crafter().is_some() => self.crafter().map_or(1, |c| c.inputs() as u8),
            _ => 0,
        }
    }

    /// A-t-il une entrée qui accepte des objets d'un convoyeur ?
    pub fn has_input(self) -> bool {
        self.input_ports() > 0
    }

    /// Nombre d'emplacements de module (noyaux de production uniquement).
    pub fn module_slots(self) -> u8 {
        match self {
            BuildingKind::Extractor | BuildingKind::Furnace => 2,
            _ if self.crafter().is_some() => 2,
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
                | BuildingKind::SmartSplitter
                | BuildingKind::Merger
                | BuildingKind::FluidReservoir
                | BuildingKind::Workbench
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
            CrafterKind::Press => BuildingKind::Press,
            CrafterKind::Lathe => BuildingKind::Lathe,
            CrafterKind::Foundry => BuildingKind::Foundry,
            CrafterKind::Winder => BuildingKind::Winder,
            CrafterKind::Kiln => BuildingKind::Kiln,
            CrafterKind::ProcessPlant => BuildingKind::ProcessPlant,
            CrafterKind::Refinery => BuildingKind::Refinery,
            CrafterKind::ElectrolysisCell => BuildingKind::ElectrolysisCell,
            CrafterKind::Bench => BuildingKind::Bench,
            CrafterKind::Autoclave => BuildingKind::Autoclave,
            CrafterKind::Cleanroom => BuildingKind::Cleanroom,
            CrafterKind::Hangar => BuildingKind::Hangar,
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
    /// Répartiteur intelligent : filtre par sortie et trop-plein.
    SmartSplitter(SmartRouter),
    /// Fusionneur : ses entrées sont servies à tour de rôle.
    Merger(Router),
    /// Pompe de captage ou compresseur d'admission.
    FluidSource(FluidSource),
    /// Réservoir tampon : une cuve, sans énergie.
    Reservoir(FluidTank),
    /// Établi : pas d'état simulé, ouvre l'interface de fabrication manuelle.
    Workbench,
    /// Station de prospection : révèle les gisements dans son rayon.
    SurveyStation(SurveyStation),
    /// Banc d'accumulateurs : tampon d'énergie sur le réseau électrique.
    AccumulatorBank(AccumulatorBank),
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
            Machine::SmartSplitter(_) => BuildingKind::SmartSplitter,
            Machine::Merger(_) => BuildingKind::Merger,
            Machine::FluidSource(f) => f.kind().building(),
            Machine::Reservoir(_) => BuildingKind::FluidReservoir,
            Machine::Workbench => BuildingKind::Workbench,
            Machine::SurveyStation(_) => BuildingKind::SurveyStation,
            Machine::AccumulatorBank(_) => BuildingKind::AccumulatorBank,
        }
    }

    /// Cuve derrière la prise de fluide `port` (le réservoir a deux prises, une cuve).
    pub fn fluid_tank(&self, port: u8) -> Option<&FluidTank> {
        match self {
            Machine::FluidSource(f) if port == 0 => Some(f.tank()),
            Machine::Reservoir(tank) if port < 2 => Some(tank),
            Machine::Crafter(c) => {
                let inlets = c.kind().fluid_inputs() as u8;
                if port < inlets {
                    c.fluid_input(usize::from(port))
                } else if port == inlets && c.kind().fluid_output() {
                    Some(c.fluid_output())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn fluid_tank_mut(&mut self, port: u8) -> Option<&mut FluidTank> {
        match self {
            Machine::FluidSource(f) if port == 0 => Some(f.tank_mut()),
            Machine::Reservoir(tank) if port < 2 => Some(tank),
            Machine::Crafter(c) => {
                let inlets = c.kind().fluid_inputs() as u8;
                if port < inlets {
                    c.fluid_input_mut(usize::from(port))
                } else if port == inlets && c.kind().fluid_output() {
                    Some(c.fluid_output_mut())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Fluide attendu par une prise d'entrée d'atelier, et la place qu'il lui reste.
    fn fluid_wanted(&self, port: u8) -> Option<(FluidKind, u32)> {
        match self {
            Machine::Crafter(c) if (port as usize) < c.kind().fluid_inputs() && c.enabled => {
                c.fluid_wanted(usize::from(port))
            }
            _ => None,
        }
    }

    /// État des machines de production (`None` pour les autres bâtiments).
    pub fn state(&self) -> Option<MachineState> {
        match self {
            Machine::Extractor(e) => Some(e.state()),
            Machine::Furnace(f) => Some(f.state()),
            Machine::Crafter(a) => Some(a.state()),
            Machine::FuelGenerator(g) => Some(g.state()),
            Machine::FluidSource(f) => Some(f.state()),
            Machine::SurveyStation(s) => Some(s.state().machine_state()),
            Machine::AccumulatorBank(a) => Some(a.state().machine_state()),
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
            Machine::SmartSplitter(r) => r.accept(kind),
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
            Machine::FluidSource(f) if f.wants_power() => (0, f.power_demand_w()),
            Machine::SurveyStation(s) if s.wants_power() => (0, s.power_demand_w()),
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
            Machine::FluidSource(f) => f.enabled,
            Machine::SurveyStation(s) => s.is_scanning(),
            Machine::AccumulatorBank(a) => a.enabled,
            Machine::Storage(_)
            | Machine::Pole
            | Machine::Hub
            | Machine::Foundation
            | Machine::Splitter(_)
            | Machine::SmartSplitter(_)
            | Machine::Merger(_)
            | Machine::Reservoir(_)
            | Machine::Workbench => true,
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        match self {
            Machine::Extractor(e) => e.enabled = on,
            Machine::Generator(g) => g.enabled = on,
            Machine::FuelGenerator(g) => g.enabled = on,
            Machine::Furnace(f) => f.enabled = on,
            Machine::Crafter(a) => a.enabled = on,
            Machine::FluidSource(f) => f.enabled = on,
            Machine::AccumulatorBank(a) => a.enabled = on,
            Machine::Storage(_)
            | Machine::Pole
            | Machine::Hub
            | Machine::Foundation
            | Machine::Splitter(_)
            | Machine::SmartSplitter(_)
            | Machine::Merger(_)
            | Machine::Reservoir(_)
            | Machine::Workbench
            | Machine::SurveyStation(_) => {}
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

/// Règle d'acheminement d'une sortie d'un répartiteur intelligent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SmartRule {
    /// Accepte n'importe quel objet (après les sorties filtrées correspondantes).
    #[default]
    Any,
    /// Sortie bloquée : aucun objet n'y est envoyé.
    None,
    /// Trop-plein : reçoit un objet si aucune sortie filtrée ni « tout » ne peut le prendre.
    Overflow,
    /// Filtre dédié à un type d'objet précis (prioritaire).
    Filter(ItemKind),
}

impl SmartRule {
    /// Priorité d'envoi pour `item` (`None` : la sortie refuse cet objet).
    /// 0 = filtre exact, 1 = tout, 2 = trop-plein.
    pub fn priority(self, item: ItemKind) -> Option<u8> {
        match self {
            SmartRule::Filter(kind) if kind == item => Some(0),
            SmartRule::Any => Some(1),
            SmartRule::Overflow => Some(2),
            SmartRule::Filter(_) | SmartRule::None => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            SmartRule::Any => "Tout".into(),
            SmartRule::None => "Aucun".into(),
            SmartRule::Overflow => "Trop-plein".into(),
            SmartRule::Filter(kind) => {
                let name = kind.name();
                let mut chars = name.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                }
            }
        }
    }
}

/// Répartiteur intelligent : file de 2 objets et règle indépendante par sortie
/// (0 = avant, 1 = gauche, 2 = droite).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartRouter {
    queue: std::collections::VecDeque<ItemKind>,
    pub rules: [SmartRule; ROUTER_PORTS as usize],
    next: u8,
    passed_total: u64,
}

impl Default for SmartRouter {
    fn default() -> Self {
        Self {
            queue: std::collections::VecDeque::new(),
            rules: [SmartRule::Any; ROUTER_PORTS as usize],
            next: 0,
            passed_total: 0,
        }
    }
}

impl SmartRouter {
    pub fn queue(&self) -> impl Iterator<Item = ItemKind> + '_ {
        self.queue.iter().copied()
    }

    pub fn passed_total(&self) -> u64 {
        self.passed_total
    }

    pub fn rule(&self, port: u8) -> SmartRule {
        self.rules
            .get(usize::from(port))
            .copied()
            .unwrap_or(SmartRule::None)
    }

    pub fn set_rule(&mut self, port: u8, rule: SmartRule) {
        if let Some(slot) = self.rules.get_mut(usize::from(port)) {
            *slot = rule;
        }
    }

    fn peek(&self) -> Option<ItemKind> {
        self.queue.front().copied()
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
    /// Conduites, même espace d'identifiants. Absentes des sauvegardes d'avant les fluides.
    #[serde(default)]
    pipes: BTreeMap<BuildingId, Pipe>,
    /// Livraisons cumulées de tous les hubs (recherches de l'arbre techno).
    deliveries: Deliveries,
    /// Gisements repérés par les stations de prospection (affichés sur la carte en mode normal).
    #[serde(default)]
    surveyed_deposits: BTreeSet<DepositId>,
    /// Relevés terminés pendant `step`, en attente de résolution contre les gisements du monde.
    #[serde(skip)]
    pending_scans: Vec<(BuildingId, f32, f32, f32)>,
    /// Recalculé au chargement (`after_load`) : jamais sauvegardé.
    #[serde(skip)]
    grid: PowerGrid,
    /// Incrémenté à chaque recalcul des réseaux (pour redessiner les câbles).
    #[serde(skip)]
    grid_version: u64,
    /// Réseaux de conduites, recalculés comme les réseaux électriques.
    #[serde(skip)]
    fluid_networks: FluidNetworks,
}

impl SimWorld {
    pub fn clock(&self) -> &SimClock {
        &self.clock
    }

    /// Avance toute la simulation d'un tick : bilan électrique, machines, puis convoyeurs.
    pub fn step(&mut self) {
        self.clock.advance();
        let now = self.clock.tick();
        let balances: Vec<(BuildingId, u64, u64)> = self
            .buildings
            .iter()
            .map(|(id, b)| {
                let (produced, demanded) = b.machine.power_balance();
                (*id, produced, demanded)
            })
            .collect();
        self.grid.update_balance_with_accumulators(
            balances,
            self.buildings
                .iter_mut()
                .filter_map(|(&id, b)| match &mut b.machine {
                    Machine::AccumulatorBank(a) => Some((id, a)),
                    _ => None,
                }),
        );
        for (id, building) in &mut self.buildings {
            let power = self.grid.satisfaction_of(*id);
            match &mut building.machine {
                Machine::Extractor(e) => e.step(now, power),
                Machine::Furnace(f) => f.step(power),
                Machine::Crafter(a) => a.step(power),
                Machine::FuelGenerator(g) => g.step(self.grid.load_of(*id)),
                Machine::FluidSource(f) => f.step(power),
                Machine::SurveyStation(s) => {
                    if s.step(power) {
                        self.pending_scans
                            .push((*id, building.x, building.z, s.radius_m()));
                    }
                }
                Machine::Generator(_)
                | Machine::AccumulatorBank(_)
                | Machine::Storage(_)
                | Machine::Pole
                | Machine::Hub
                | Machine::Foundation
                | Machine::Splitter(_)
                | Machine::SmartSplitter(_)
                | Machine::Merger(_)
                | Machine::Reservoir(_)
                | Machine::Workbench => {}
            }
        }
        self.transfer_fluids();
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
        // Les répartiteurs intelligents choisissent la sortie selon l'objet en tête de file
        // (filtre exact → tout → trop-plein, puis tour de rôle) et retiennent l'objet sinon.
        let mut smart_sources: Vec<BuildingId> = Vec::new();
        let mut departures: Vec<(BuildingId, u8, BuildingId)> = Vec::new();
        for (id, c) in &self.conveyors {
            if !c.can_load() {
                continue;
            }
            let Some(building) = self.buildings.get(&c.from) else {
                continue;
            };
            if matches!(building.machine, Machine::SmartSplitter(_)) {
                if !smart_sources.contains(&c.from) {
                    smart_sources.push(c.from);
                }
            } else {
                let turn = building.machine.turn_of(c.from_port, true);
                departures.push((c.from, turn, *id));
            }
        }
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
        smart_sources.sort();
        for source_id in smart_sources {
            // Au plus ROUTER_CAPACITY objets peuvent sortir pendant le même tick.
            while let Some(Machine::SmartSplitter(router)) =
                self.buildings.get(&source_id).map(|b| &b.machine)
            {
                let Some(front) = router.peek() else {
                    break;
                };
                let chosen = self
                    .conveyors
                    .iter()
                    .filter(|(_, c)| c.from == source_id && c.can_load())
                    .filter_map(|(&belt_id, c)| {
                        let prio = router.rule(c.from_port).priority(front)?;
                        Some(((prio, router.turn_of(c.from_port), belt_id), c.from_port))
                    })
                    .min_by_key(|(key, _)| *key);
                let Some(((_, _, belt_id), port)) = chosen else {
                    // Aucune sortie autorisée et libre : l'objet reste en tête de file.
                    break;
                };
                if let Some(Machine::SmartSplitter(router)) =
                    self.buildings.get_mut(&source_id).map(|b| &mut b.machine)
                    && let Some(kind) = router.take()
                {
                    self.conveyors
                        .get_mut(&belt_id)
                        .expect("convoyeur choisi")
                        .load(kind);
                    router.served(port);
                } else {
                    break;
                }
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

    /// Pose un puits de gaz hélié au centre d'une poche de gaz hélié.
    pub fn add_helium_well(&mut self, deposit: &Deposit) -> BuildingId {
        let machine =
            Machine::FluidSource(FluidSource::on_deposit(FluidSourceKind::Helium, deposit.id));
        self.add(deposit.x, deposit.z, machine)
    }

    pub fn add_building(&mut self, kind: BuildingKind, x: f32, z: f32) -> Option<BuildingId> {
        let machine = match kind {
            BuildingKind::Extractor | BuildingKind::HeliumWell => return None, // il faut un gisement / une poche
            BuildingKind::Generator => Machine::Generator(Generator { enabled: true }),
            BuildingKind::BiomassBurner | BuildingKind::CoalGenerator => {
                Machine::FuelGenerator(FuelGenerator::new(kind.fuel_generator()?))
            }
            BuildingKind::Furnace => Machine::Furnace(Furnace::default()),
            _ if kind.crafter().is_some() => Machine::Crafter(Crafter::new(kind.crafter()?)),
            BuildingKind::Storage => Machine::Storage(Inventory::new(STORAGE_SLOTS)),
            BuildingKind::Pole => Machine::Pole,
            BuildingKind::Hub => Machine::Hub,
            BuildingKind::Foundation => Machine::Foundation,
            BuildingKind::Splitter => Machine::Splitter(Router::default()),
            BuildingKind::SmartSplitter => Machine::SmartSplitter(SmartRouter::default()),
            BuildingKind::Merger => Machine::Merger(Router::default()),
            BuildingKind::Workbench => Machine::Workbench,
            BuildingKind::SurveyStation => Machine::SurveyStation(SurveyStation::default()),
            BuildingKind::AccumulatorBank => Machine::AccumulatorBank(AccumulatorBank::new()),
            BuildingKind::WaterIntake | BuildingKind::AirIntake => {
                Machine::FluidSource(FluidSource::new(kind.fluid_source()?))
            }
            BuildingKind::FluidReservoir => {
                Machine::Reservoir(FluidTank::new(crate::catalog::game::reservoir_capacity()))
            }
            _ => return None,
        };
        Some(self.add(x, z, machine))
    }

    /// Retire un bâtiment, avec les convoyeurs qui y étaient branchés et ses modules.
    pub fn remove(&mut self, id: BuildingId) -> Option<Building> {
        let removed = self.buildings.remove(&id);
        if removed.is_some() {
            self.conveyors.retain(|_, c| c.from != id && c.to != id);
            self.modules.retain(|_, m| m.host != id);
            let had_pipes = self.pipes.values().any(|p| p.touches(id));
            self.pipes.retain(|_, p| !p.touches(id));
            if had_pipes {
                self.rebuild_fluid_networks();
            }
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
        self.rebuild_fluid_networks();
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

    // --- Fluides ---------------------------------------------------------------------

    /// Recalcule les réseaux de conduites (à la pose ou au retrait d'une conduite).
    fn rebuild_fluid_networks(&mut self) {
        let reservoirs: Vec<(FluidPort, FluidPort)> = self
            .buildings
            .iter()
            .filter(|(_, b)| matches!(b.machine, Machine::Reservoir(_)))
            .map(|(&id, _)| {
                (
                    FluidPort {
                        building: id,
                        port: 0,
                    },
                    FluidPort {
                        building: id,
                        port: 1,
                    },
                )
            })
            .collect();
        self.fluid_networks = FluidNetworks::rebuild(self.pipes.values(), reservoirs.into_iter());
    }

    /// Nombre de conduites branchées sur une prise.
    pub fn pipes_on(&self, port: FluidPort) -> usize {
        self.pipes
            .values()
            .flat_map(Pipe::ends)
            .filter(|&end| end == port)
            .count()
    }

    /// Fluide qui occupe le réseau de cette prise : celui des réservoirs, sinon celui des
    /// sorties qui en contiennent. Une prise sans conduite compte seule (sa cuve).
    pub fn network_fluid(&self, port: FluidPort) -> Option<FluidKind> {
        let ports: Vec<FluidPort> = match self.fluid_networks.network_of(port) {
            Some(n) => self.fluid_networks.ports(n).to_vec(),
            None => vec![port],
        };
        self.fluid_of_ports(&ports)
    }

    fn fluid_of_ports(&self, ports: &[FluidPort]) -> Option<FluidKind> {
        let content = |role: PortRole| {
            ports.iter().find_map(|p| {
                let machine = &self.buildings.get(&p.building)?.machine;
                (machine.kind().fluid_port_role(p.port)? == role)
                    .then(|| machine.fluid_tank(p.port)?.kind())
                    .flatten()
            })
        };
        content(PortRole::Buffer).or_else(|| content(PortRole::Outlet))
    }

    /// Vérifie qu'une conduite peut relier ces deux prises.
    pub fn check_pipe(&self, a: FluidPort, b: FluidPort, length_m: f32) -> Result<(), PipeError> {
        let (Some(ba), Some(bb)) = (
            self.buildings.get(&a.building),
            self.buildings.get(&b.building),
        ) else {
            return Err(PipeError::Missing);
        };
        if a.building == b.building {
            return Err(PipeError::SameBuilding);
        }
        if ba.machine.kind().fluid_port_role(a.port).is_none()
            || bb.machine.kind().fluid_port_role(b.port).is_none()
        {
            return Err(PipeError::NoSuchPort);
        }
        if self.pipes_on(a) >= PIPES_PER_PORT || self.pipes_on(b) >= PIPES_PER_PORT {
            return Err(PipeError::PortFull);
        }
        if self.pipes.values().any(|p| {
            let ends = p.ends();
            ends == [a, b] || ends == [b, a]
        }) {
            return Err(PipeError::Duplicate);
        }
        if let (Some(fa), Some(fb)) = (self.network_fluid(a), self.network_fluid(b))
            && fa != fb
        {
            return Err(PipeError::MixedFluids(fa, fb));
        }
        if length_m < PIPE_MIN_LENGTH_M {
            Err(PipeError::TooShort)
        } else if length_m > PIPE_MAX_LENGTH_M {
            Err(PipeError::TooLong)
        } else {
            Ok(())
        }
    }

    pub fn add_pipe(
        &mut self,
        a: FluidPort,
        b: FluidPort,
        length_m: f32,
    ) -> Result<BuildingId, PipeError> {
        self.check_pipe(a, b, length_m)?;
        let id = BuildingId(self.next_building);
        self.next_building += 1;
        self.pipes.insert(
            id,
            Pipe {
                a: a.building,
                a_port: a.port,
                b: b.building,
                b_port: b.port,
                length_m,
            },
        );
        self.rebuild_fluid_networks();
        Ok(id)
    }

    /// Retire une conduite. Elle ne contient rien : aucun fluide n'est perdu.
    pub fn remove_pipe(&mut self, id: BuildingId) -> Option<Pipe> {
        let removed = self.pipes.remove(&id);
        if removed.is_some() {
            self.rebuild_fluid_networks();
        }
        removed
    }

    pub fn pipe(&self, id: BuildingId) -> Option<&Pipe> {
        self.pipes.get(&id)
    }

    pub fn pipes(&self) -> impl Iterator<Item = (BuildingId, &Pipe)> {
        self.pipes.iter().map(|(id, p)| (*id, p))
    }

    /// Un tick de transfert dans chaque réseau, dans un ordre fixe et en entiers :
    /// sorties → entrées, surplus → réservoirs, réservoirs → entrées. Rien ne se perd :
    /// chaque litre retiré d'une cuve est ajouté à une autre.
    fn transfer_fluids(&mut self) {
        for index in 0..self.fluid_networks.networks().len() {
            let ports = self.fluid_networks.ports(index).to_vec();
            let Some(fluid) = self.fluid_of_ports(&ports) else {
                continue; // Rien à déplacer.
            };
            // (prise, quantité disponible ou place libre)
            let mut outlets: Vec<(FluidPort, u32)> = Vec::new();
            let mut inlets: Vec<(FluidPort, u32)> = Vec::new();
            // Réservoirs : (prise, stock, place), une seule fois par bâtiment.
            let mut buffers: Vec<(FluidPort, u32, u32)> = Vec::new();
            for &port in &ports {
                let Some(building) = self.buildings.get(&port.building) else {
                    continue;
                };
                let machine = &building.machine;
                match machine.kind().fluid_port_role(port.port) {
                    Some(PortRole::Outlet) => {
                        let tank = machine.fluid_tank(port.port).expect("prise de sortie");
                        if tank.kind() == Some(fluid) {
                            outlets.push((port, tank.amount()));
                        }
                    }
                    Some(PortRole::Inlet) => {
                        if let Some((wanted, space)) = machine.fluid_wanted(port.port)
                            && wanted == fluid
                            && space > 0
                        {
                            inlets.push((port, space));
                        }
                    }
                    Some(PortRole::Buffer) => {
                        if buffers.iter().any(|(p, _, _)| p.building == port.building) {
                            continue;
                        }
                        let tank = machine.fluid_tank(port.port).expect("cuve du réservoir");
                        let stock = if tank.kind() == Some(fluid) {
                            tank.amount()
                        } else {
                            0
                        };
                        buffers.push((port, stock, tank.space_for(fluid)));
                    }
                    None => {}
                }
            }
            // Mouvements nets par prise : négatif = retiré, positif = ajouté.
            let mut moves: Vec<(FluidPort, i64)> = Vec::new();
            let mut supply: u32 = outlets.iter().map(|o| o.1).sum();
            let mut taken_from_outlets: u32 = 0;
            // 1. Sorties → entrées.
            for (port, space) in &mut inlets {
                let given = (*space).min(supply);
                if given > 0 {
                    supply -= given;
                    taken_from_outlets += given;
                    *space -= given;
                    moves.push((*port, i64::from(given)));
                }
            }
            // 2. Surplus des sorties → réservoirs.
            for (port, stock, space) in &mut buffers {
                let given = (*space).min(supply);
                if given > 0 {
                    supply -= given;
                    taken_from_outlets += given;
                    *space -= given;
                    *stock += given;
                    moves.push((*port, i64::from(given)));
                }
            }
            // 3. Réservoirs → entrées encore à remplir.
            for (port, space) in &mut inlets {
                for (buffer, stock, _) in &mut buffers {
                    let given = (*space).min(*stock);
                    if given > 0 {
                        *stock -= given;
                        *space -= given;
                        moves.push((*buffer, -i64::from(given)));
                        moves.push((*port, i64::from(given)));
                    }
                }
            }
            // Les sorties se vident dans l'ordre, de ce qui a été distribué.
            for (port, available) in outlets {
                let taken = available.min(taken_from_outlets);
                if taken > 0 {
                    taken_from_outlets -= taken;
                    moves.push((port, -i64::from(taken)));
                }
            }
            for (port, delta) in moves {
                let tank = self
                    .buildings
                    .get_mut(&port.building)
                    .and_then(|b| b.machine.fluid_tank_mut(port.port))
                    .expect("cuve listée");
                if delta > 0 {
                    let added = tank.insert(fluid, delta as u32);
                    debug_assert_eq!(i64::from(added), delta, "conservation des fluides");
                } else {
                    let removed = tank.take((-delta) as u32);
                    debug_assert_eq!(i64::from(removed), -delta, "conservation des fluides");
                }
            }
        }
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

    /// Extracteur ou puits de gaz déjà posé sur ce gisement, s'il y en a un.
    pub fn extractor_on(&self, deposit: DepositId) -> Option<BuildingId> {
        self.buildings.iter().find_map(|(&id, b)| match &b.machine {
            Machine::Extractor(e) if e.deposit == deposit => Some(id),
            Machine::FluidSource(f) if f.deposit() == Some(deposit) => Some(id),
            _ => None,
        })
    }

    /// Livraisons cumulées de tous les hubs.
    pub fn deliveries(&self) -> &Deliveries {
        &self.deliveries
    }

    /// Gisements déjà repérés par les stations de prospection.
    pub fn surveyed_deposits(&self) -> &BTreeSet<DepositId> {
        &self.surveyed_deposits
    }

    /// Enregistre les gisements trouvés par chaque relevé qui vient de s'achever.
    /// Retourne `(gisements dans le rayon, nouveaux gisements)` par relevé terminé.
    pub fn resolve_surveys(&mut self, deposits: &DepositField) -> Vec<(u32, u32)> {
        let scans = std::mem::take(&mut self.pending_scans);
        let mut results = Vec::with_capacity(scans.len());
        for (id, x, z, radius) in scans {
            let r2 = radius * radius;
            let mut in_range = 0_u32;
            let mut newly_found = 0_u32;
            for d in deposits.near(x, z, radius) {
                let (dx, dz) = (d.x - x, d.z - z);
                if dx * dx + dz * dz <= r2 {
                    in_range += 1;
                    if self.surveyed_deposits.insert(d.id) {
                        newly_found += 1;
                    }
                }
            }
            if let Some(Machine::SurveyStation(station)) =
                self.buildings.get_mut(&id).map(|b| &mut b.machine)
            {
                station.record_result(in_range, newly_found);
            }
            results.push((in_range, newly_found));
        }
        results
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

#[cfg(test)]
mod fluid_tests {
    use super::*;
    use crate::catalog::game;
    use crate::simulation::fluids::{FluidKind, PipeError};
    use crate::simulation::production::{CraftRecipe, MachineState, TICKS_PER_MINUTE};

    fn run(sim: &mut SimWorld, ticks: u32) {
        for _ in 0..ticks {
            sim.step();
        }
    }

    fn port(building: BuildingId, port: u8) -> FluidPort {
        FluidPort { building, port }
    }

    fn recipe(id: &str) -> CraftRecipe {
        game::craft_by_id(id).unwrap_or_else(|| panic!("recette {id} en jeu"))
    }

    /// Générateur, poteau, pompe de captage et réacteur réglé sur l'eau filtrée, reliés.
    fn water_line() -> (SimWorld, BuildingId, BuildingId, BuildingId) {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        let pole = sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let intake = sim
            .add_building(BuildingKind::WaterIntake, 10.0, 0.0)
            .unwrap();
        let plant = sim
            .add_building(BuildingKind::ProcessPlant, 5.0, 8.0)
            .unwrap();
        assert!(
            sim.crafter_mut(plant)
                .unwrap()
                .set_recipe(recipe("MakeFilteredWater"))
        );
        sim.add_pipe(port(intake, 0), port(plant, 0), 9.0).unwrap();
        (sim, pole, intake, plant)
    }

    fn intake(sim: &SimWorld, id: BuildingId) -> &FluidSource {
        match &sim.building(id).unwrap().machine {
            Machine::FluidSource(f) => f,
            _ => panic!("pompe"),
        }
    }

    fn crafter(sim: &SimWorld, id: BuildingId) -> &crate::simulation::production::Crafter {
        match &sim.building(id).unwrap().machine {
            Machine::Crafter(c) => c,
            _ => panic!("atelier"),
        }
    }

    /// Eau pompée = eau consommée par les lots + eau encore dans les cuves.
    fn water_is_conserved(sim: &SimWorld, intake_id: BuildingId, plant: BuildingId) {
        let pumped = intake(sim, intake_id).produced_total();
        let plant = crafter(sim, plant);
        let used = plant.crafted_total() * 15;
        let held = u64::from(intake(sim, intake_id).tank().amount())
            + u64::from(plant.fluid_input(0).unwrap().amount());
        assert_eq!(pumped, used + held, "conservation de l'eau");
    }

    #[test]
    fn ports_follow_the_recipes_of_each_machine() {
        assert_eq!(BuildingKind::WaterIntake.fluid_ports(), 1);
        assert_eq!(BuildingKind::FluidReservoir.fluid_ports(), 2);
        // Réacteur : deux entrées de fluide et une sortie ; colonne : une entrée, une sortie
        // et pas de sortie sur tapis.
        assert_eq!(BuildingKind::ProcessPlant.fluid_ports(), 3);
        assert_eq!(BuildingKind::Refinery.fluid_ports(), 2);
        assert_eq!(BuildingKind::Refinery.output_ports(), 0);
        assert_eq!(BuildingKind::Refinery.input_ports(), 1);
        // Le tour reçoit l'émulsion d'usinage par une conduite.
        assert_eq!(BuildingKind::Lathe.fluid_ports(), 1);
        assert_eq!(BuildingKind::Furnace.fluid_ports(), 0);
    }

    #[test]
    fn pumped_water_becomes_filtered_water_without_loss() {
        let (mut sim, _, intake_id, plant) = water_line();
        run(&mut sim, TICKS_PER_MINUTE);
        assert_eq!(intake(&sim, intake_id).produced_total(), 120);
        let made = crafter(&sim, plant).crafted_total();
        assert!(made >= 6, "{made} lots en une minute");
        let output = crafter(&sim, plant).fluid_output().stack().unwrap();
        assert_eq!(output.kind, game::fluid_by_id("FilteredWater").unwrap());
        assert_eq!(u64::from(output.amount), made * 12);
        water_is_conserved(&sim, intake_id, plant);
    }

    #[test]
    fn a_full_network_blocks_its_producers_and_loses_nothing() {
        // La sortie du réacteur n'est reliée à rien : elle se remplit, puis tout s'arrête.
        let (mut sim, _, intake_id, plant) = water_line();
        run(&mut sim, 5 * TICKS_PER_MINUTE);
        assert_eq!(crafter(&sim, plant).state(), MachineState::OutputFull);
        // 8 lots de 12 L : un neuvième ne tiendrait pas dans la cuve de 100 L.
        assert_eq!(crafter(&sim, plant).crafted_total(), 8);
        assert_eq!(intake(&sim, intake_id).state(), MachineState::OutputFull);
        water_is_conserved(&sim, intake_id, plant);
        // Bloquée, la pompe ne demande plus de courant.
        assert!(!intake(&sim, intake_id).wants_power());
    }

    #[test]
    fn a_power_cut_keeps_progress_and_fluids() {
        let (mut sim, pole, intake_id, plant) = water_line();
        run(&mut sim, 30 * 20);
        let before = (
            intake(&sim, intake_id).produced_total(),
            crafter(&sim, plant).crafted_total(),
            crafter(&sim, plant).progress_fraction(),
        );
        sim.remove(pole);
        run(&mut sim, 30 * 20);
        assert_eq!(intake(&sim, intake_id).state(), MachineState::NoPower);
        let during = (
            intake(&sim, intake_id).produced_total(),
            crafter(&sim, plant).crafted_total(),
            crafter(&sim, plant).progress_fraction(),
        );
        assert_eq!(before, during);
        water_is_conserved(&sim, intake_id, plant);
        sim.add_building(BuildingKind::Pole, 5.0, 0.0);
        run(&mut sim, 30 * 20);
        assert!(crafter(&sim, plant).crafted_total() > before.1);
        water_is_conserved(&sim, intake_id, plant);
    }

    #[test]
    fn a_reservoir_takes_the_surplus_and_gives_it_back() {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let pump = sim
            .add_building(BuildingKind::WaterIntake, 10.0, 0.0)
            .unwrap();
        let tank = sim
            .add_building(BuildingKind::FluidReservoir, 20.0, 0.0)
            .unwrap();
        sim.add_pipe(port(pump, 0), port(tank, 0), 9.0).unwrap();
        run(&mut sim, TICKS_PER_MINUTE);
        let stored = sim
            .building(tank)
            .unwrap()
            .machine
            .fluid_tank(1)
            .unwrap()
            .amount();
        assert_eq!(stored, 120, "tout le débit d'une minute est stocké");
        // Le réacteur branché de l'autre côté du réservoir puise dans la réserve, pompe
        // éteinte.
        sim.building_mut(pump).unwrap().machine.set_enabled(false);
        let plant = sim
            .add_building(BuildingKind::ProcessPlant, 5.0, 8.0)
            .unwrap();
        sim.crafter_mut(plant)
            .unwrap()
            .set_recipe(recipe("MakeFilteredWater"));
        sim.add_pipe(port(tank, 1), port(plant, 0), 15.0).unwrap();
        run(&mut sim, TICKS_PER_MINUTE);
        let made = crafter(&sim, plant).crafted_total();
        let left = sim
            .building(tank)
            .unwrap()
            .machine
            .fluid_tank(0)
            .unwrap()
            .amount();
        let waiting = crafter(&sim, plant).fluid_input(0).unwrap().amount();
        assert_eq!(made, 8, "120 L font 8 lots de 15 L");
        assert_eq!(u64::from(left + waiting) + made * 15, 120);
    }

    #[test]
    fn a_network_carries_a_single_fluid() {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let water = sim
            .add_building(BuildingKind::WaterIntake, 10.0, 0.0)
            .unwrap();
        let air = sim.add_building(BuildingKind::AirIntake, 0.0, 8.0).unwrap();
        let tank = sim
            .add_building(BuildingKind::FluidReservoir, 20.0, 0.0)
            .unwrap();
        sim.add_pipe(port(water, 0), port(tank, 0), 9.0).unwrap();
        run(&mut sim, 40);
        assert_eq!(
            sim.network_fluid(port(tank, 1)),
            Some(FluidKind::FreshWater)
        );
        assert_eq!(
            sim.check_pipe(port(air, 0), port(tank, 1), 12.0),
            Err(PipeError::MixedFluids(
                FluidKind::CompressedAir,
                FluidKind::FreshWater
            ))
        );
        assert_eq!(
            sim.check_pipe(port(water, 0), port(tank, 0), 9.0),
            Err(PipeError::Duplicate)
        );
        assert_eq!(
            sim.check_pipe(port(water, 0), port(tank, 1), 41.0),
            Err(PipeError::TooLong)
        );
        assert_eq!(
            sim.check_pipe(port(water, 1), port(tank, 1), 5.0),
            Err(PipeError::NoSuchPort)
        );
    }

    #[test]
    fn helium_well_feeds_refinery_and_survives_save_reload() {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let pocket = Deposit {
            id: DepositId(99),
            kind: crate::world::deposits::ResourceKind::Helium,
            purity: crate::world::deposits::Purity::Normal,
            x: 10.0,
            z: 0.0,
            radius: 3.0,
        };
        let well = sim.add_helium_well(&pocket);
        assert_eq!(sim.extractor_on(pocket.id), Some(well));
        assert_eq!(
            sim.add_building(BuildingKind::HeliumWell, 0.0, 0.0),
            None,
            "un puits exige une poche de gaz"
        );
        let refinery = sim.add_building(BuildingKind::Refinery, 10.0, 8.0).unwrap();
        sim.add_building(BuildingKind::Pole, 10.0, 4.0).unwrap();
        sim.crafter_mut(refinery)
            .unwrap()
            .set_recipe(recipe("MakeHeliumGas"));
        sim.add_pipe(port(well, 0), port(refinery, 0), 8.0).unwrap();
        // 30 Nm³/min → en 2 minutes, 60 Nm³ de WellGas, de quoi raffiner plusieurs lots de 14 Nm³.
        run(&mut sim, 2 * TICKS_PER_MINUTE);
        let refined = crafter(&sim, refinery).crafted_total();
        assert!(refined >= 3, "hélium purifié produit : {refined}");
        let out_tank = crafter(&sim, refinery).fluid_output();
        assert_eq!(
            out_tank.kind(),
            crate::catalog::game::fluid_by_id("HeliumGas")
        );
        assert!(out_tank.amount() >= 30);

        let saved = ron::to_string(&sim).unwrap();
        let loaded: SimWorld = ron::from_str(&saved).unwrap();
        assert_eq!(loaded.extractor_on(pocket.id), Some(well));
        assert_eq!(crafter(&loaded, refinery).crafted_total(), refined);
    }

    #[test]
    fn hangar_crafts_avionics_rack_and_unlocks_orbital_extraction() {
        let mut sim = SimWorld::default();
        // Le hall consomme 160 kW : deux générateurs (200 kW) pour tourner à pleine puissance.
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Generator, 0.0, 4.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let hangar = sim.add_building(BuildingKind::Hangar, 10.0, 0.0).unwrap();
        let rack_recipe = recipe("MakeAvionicsRack");
        assert!(sim.crafter_mut(hangar).unwrap().set_recipe(rack_recipe));
        for &(item, count) in rack_recipe.inputs() {
            assert_eq!(sim.crafter_mut(hangar).unwrap().insert(item, count), count);
        }
        run(&mut sim, rack_recipe.duration_ticks());
        let output = crafter(&sim, hangar).output();
        assert_eq!(
            output.kind(),
            crate::catalog::game::item_by_id("AvionicsRack")
        );
        assert_eq!(output.count(), 1);
    }

    #[test]
    fn survey_station_scans_deduplicates_persists_after_dismantle_and_reload() {
        use crate::world::deposits::DepositField;
        use crate::world::generation::{HeightField, WorldGenConfig, WorldSeed};
        use crate::world::rocks::{RockConfig, RockField};

        let seed = WorldSeed(42);
        let field = HeightField::generate(seed, &WorldGenConfig::default());
        let rocks = RockField::generate(seed, &field, &RockConfig::default());
        let deposits = DepositField::generate_world(seed, &field, &rocks);
        let first = &deposits.all()[0];
        let second = deposits
            .all()
            .iter()
            .find(|d| {
                let dx = d.x - first.x;
                let dz = d.z - first.z;
                dx * dx + dz * dz > 140.0 * 140.0
            })
            .expect("second gisement éloigné");

        let mut sim = SimWorld::default();
        // Un simple brûleur à biomasse suffit pour les 1 kW de la station.
        let burner = sim
            .add_building(BuildingKind::BiomassBurner, first.x - 4.0, first.z)
            .unwrap();
        if let Some(Machine::FuelGenerator(g)) = sim.building_mut(burner).map(|b| &mut b.machine) {
            g.insert(ItemKind::Biomass, 10);
        }
        sim.add_building(BuildingKind::Pole, first.x, first.z)
            .unwrap();
        let station = sim
            .add_building(BuildingKind::SurveyStation, first.x + 4.0, first.z)
            .unwrap();

        // Au repos : demande nulle.
        sim.step();
        assert_eq!(sim.network_stats(station).unwrap().demanded_w, 0);

        // Lancer un relevé : consomme 1 kW et termine exactement au bout de 200 ticks.
        if let Some(Machine::SurveyStation(s)) = sim.building_mut(station).map(|b| &mut b.machine) {
            assert!(s.start_scan());
        }
        sim.step();
        assert_eq!(sim.network_stats(station).unwrap().demanded_w, 1_000);
        assert!(sim.resolve_surveys(&deposits).is_empty());
        for _ in 0..199 {
            sim.step();
        }
        let first_results = sim.resolve_surveys(&deposits);
        assert_eq!(first_results.len(), 1);
        assert!(first_results[0].1 >= 1);
        assert!(sim.surveyed_deposits().contains(&first.id));
        let count_after_first = sim.surveyed_deposits().len();

        // Second relevé au même endroit : aucun doublon, 0 nouveau gisement.
        if let Some(Machine::SurveyStation(s)) = sim.building_mut(station).map(|b| &mut b.machine) {
            assert!(s.start_scan());
        }
        for _ in 0..200 {
            sim.step();
        }
        let overlap = sim.resolve_surveys(&deposits);
        assert_eq!(overlap[0].1, 0);
        assert_eq!(sim.surveyed_deposits().len(), count_after_first);

        // Démontage de la station : les relevés restent acquis.
        sim.remove(station);
        assert!(sim.surveyed_deposits().contains(&first.id));

        // Nouvelle station près du second gisement.
        sim.add_building(BuildingKind::Generator, second.x - 4.0, second.z)
            .unwrap();
        sim.add_building(BuildingKind::Pole, second.x, second.z)
            .unwrap();
        let station2 = sim
            .add_building(BuildingKind::SurveyStation, second.x + 4.0, second.z)
            .unwrap();
        if let Some(Machine::SurveyStation(s)) = sim.building_mut(station2).map(|b| &mut b.machine)
        {
            assert!(s.start_scan());
        }
        for _ in 0..200 {
            sim.step();
        }
        let second_results = sim.resolve_surveys(&deposits);
        assert!(second_results[0].1 >= 1);
        assert!(sim.surveyed_deposits().contains(&first.id));
        assert!(sim.surveyed_deposits().contains(&second.id));

        // Sauvegarde et rechargement RON : les deux gisements sont retrouvés.
        let saved = ron::to_string(&sim).unwrap();
        let loaded: SimWorld = ron::from_str(&saved).unwrap();
        assert_eq!(loaded.surveyed_deposits(), sim.surveyed_deposits());
    }

    #[test]
    fn accumulator_charges_on_surplus_powers_furnace_for_60s_and_persists_exact_joules() {
        let mut sim = SimWorld::default();
        // Brûleur à biomasse (80 kW) : la charge du banc doit brûler du combustible.
        let burner = sim
            .add_building(BuildingKind::BiomassBurner, 0.0, 0.0)
            .unwrap();
        if let Some(Machine::FuelGenerator(g)) = sim.building_mut(burner).map(|b| &mut b.machine) {
            g.insert(ItemKind::Biomass, 10);
        }
        let pole = sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let bank = sim
            .add_building(BuildingKind::AccumulatorBank, 10.0, 0.0)
            .unwrap();
        let furnace = sim.add_building(BuildingKind::Furnace, 5.0, 5.0).unwrap();

        fn bank_ref(sim: &SimWorld, id: BuildingId) -> &AccumulatorBank {
            match &sim.building(id).unwrap().machine {
                Machine::AccumulatorBank(a) => a,
                _ => unreachable!(),
            }
        }
        assert_eq!(bank_ref(&sim, bank).stored_j(), 0, "vide à la pose");
        assert_eq!(bank_ref(&sim, bank).capacity_j(), 3_000_000);

        // 1. Charge à 50 kW (30 s = 600 ticks → mi-charge exacte : 1 500 000 J).
        for _ in 0..600 {
            sim.step();
        }
        assert_eq!(bank_ref(&sim, bank).stored_j(), 1_500_000);
        assert_eq!(bank_ref(&sim, bank).flow_w(), 50_000);
        // Le brûleur a bien brûlé du combustible pour charger le banc.
        if let Machine::FuelGenerator(g) = &sim.building(burner).unwrap().machine {
            assert!(
                g.burned_total() >= 1,
                "la charge doit consommer du combustible"
            );
        }

        // Sauvegarde à mi-charge : exactement le même nombre de joules après rechargement.
        let saved = ron::to_string(&sim).unwrap();
        let loaded: SimWorld = ron::from_str(&saved).unwrap();
        assert_eq!(bank_ref(&loaded, bank).stored_j(), 1_500_000);

        // 2. Isoler le banc (retrait du poteau) : l'énergie stockée est conservée.
        sim.remove(pole);
        for _ in 0..100 {
            sim.step();
        }
        assert_eq!(bank_ref(&sim, bank).stored_j(), 1_500_000);
        assert_eq!(bank_ref(&sim, bank).flow_w(), 0);

        // Reconnecter et terminer la charge jusqu'à 3 MJ (600 ticks de plus).
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        for _ in 0..600 {
            sim.step();
        }
        assert_eq!(bank_ref(&sim, bank).stored_j(), 3_000_000);

        // 3. Couper le brûleur, alimenter un four (50 kW) : tient exactement 60 s (1 200 ticks)
        //    à 100 % d'alimentation, puis tombe à 0 % dès le tick 1 201.
        sim.building_mut(burner).unwrap().machine.set_enabled(false);
        sim.furnace_mut(furnace)
            .unwrap()
            .insert(ItemKind::IronOre, 50);
        for tick in 1..=1_200 {
            sim.step();
            assert_eq!(
                sim.network_stats(furnace).unwrap().satisfaction,
                1000,
                "tick {tick} : le banc doit couvrir les 50 kW du four"
            );
        }
        assert_eq!(bank_ref(&sim, bank).stored_j(), 0);
        // Tick suivant : réserve vide → plus d'alimentation.
        sim.step();
        assert_eq!(sim.network_stats(furnace).unwrap().satisfaction, 0);
    }

    #[test]
    fn two_accumulators_never_charge_each_other_and_machines_have_priority() {
        let mut sim = SimWorld::default();
        let generator = sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let bank_a = sim
            .add_building(BuildingKind::AccumulatorBank, 10.0, 0.0)
            .unwrap();
        // Charger bank_a à 1 MJ (20 s = 400 ticks à 50 kW).
        for _ in 0..400 {
            sim.step();
        }
        // Couper le générateur et ajouter un second banc vide sur le même réseau.
        sim.building_mut(generator)
            .unwrap()
            .machine
            .set_enabled(false);
        let bank_b = sim
            .add_building(BuildingKind::AccumulatorBank, 5.0, 5.0)
            .unwrap();
        for _ in 0..200 {
            sim.step();
        }
        let stored = |sim: &SimWorld, id: BuildingId| match &sim.building(id).unwrap().machine {
            Machine::AccumulatorBank(a) => a.stored_j(),
            _ => unreachable!(),
        };
        assert_eq!(stored(&sim, bank_a), 1_000_000);
        assert_eq!(stored(&sim, bank_b), 0, "aucun transfert entre bancs");

        // Priorité aux machines : générateur 100 kW + deux fours (2 × 50 kW = 100 kW) →
        // surplus nul, les machines tournent à 100 % et les bancs ne chargent rien.
        sim.building_mut(generator)
            .unwrap()
            .machine
            .set_enabled(true);
        let f1 = sim.add_building(BuildingKind::Furnace, 5.0, -5.0).unwrap();
        let f2 = sim.add_building(BuildingKind::Furnace, 2.0, -5.0).unwrap();
        sim.furnace_mut(f1).unwrap().insert(ItemKind::IronOre, 20);
        sim.furnace_mut(f2).unwrap().insert(ItemKind::IronOre, 20);
        for _ in 0..40 {
            sim.step();
            assert_eq!(sim.network_stats(f1).unwrap().satisfaction, 1000);
        }
        assert_eq!(stored(&sim, bank_a), 1_000_000);
        assert_eq!(stored(&sim, bank_b), 0);
    }

    #[test]
    fn removing_a_pipe_or_splitting_a_network_loses_nothing() {
        let (mut sim, _, intake_id, plant) = water_line();
        run(&mut sim, 20 * 20);
        let pipe = sim.pipes().next().unwrap().0;
        sim.remove_pipe(pipe);
        // Débranchée, la pompe remplit sa cuve (120 L/min pour 100 L) puis s'arrête.
        run(&mut sim, TICKS_PER_MINUTE);
        water_is_conserved(&sim, intake_id, plant);
        assert_eq!(intake(&sim, intake_id).tank().amount(), 100);
        // Démonter la pompe emporte sa conduite, pas plus.
        sim.add_pipe(port(intake_id, 0), port(plant, 0), 9.0)
            .unwrap();
        sim.remove(intake_id);
        assert_eq!(sim.pipes().count(), 0);
    }

    #[test]
    fn saving_mid_flow_resumes_exactly() {
        let (mut straight, _, _, _) = water_line();
        let (mut saved, _, _, _) = water_line();
        run(&mut straight, 2 * TICKS_PER_MINUTE);
        run(&mut saved, 37 * 20 + 7);
        let text = ron::to_string(&saved).unwrap();
        let mut loaded: SimWorld = ron::from_str(&text).unwrap();
        loaded.after_load();
        run(&mut loaded, 2 * TICKS_PER_MINUTE - (37 * 20 + 7));
        assert_eq!(
            ron::to_string(&loaded).unwrap(),
            ron::to_string(&straight).unwrap()
        );
    }

    /// La chaîne qui ouvrait le mur : pétrole brut → charge → huile de base → cartouche.
    #[test]
    fn crude_oil_becomes_cutting_oil_cartridges() {
        let mut sim = SimWorld::default();
        sim.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        sim.add_building(BuildingKind::Generator, 0.0, 3.0).unwrap();
        sim.add_building(BuildingKind::Pole, 5.0, 0.0).unwrap();
        let feed = sim.add_building(BuildingKind::Refinery, 10.0, 0.0).unwrap();
        let oil = sim.add_building(BuildingKind::Refinery, 5.0, 8.0).unwrap();
        let plant = sim
            .add_building(BuildingKind::ProcessPlant, 5.0, -8.0)
            .unwrap();
        sim.crafter_mut(feed)
            .unwrap()
            .set_recipe(recipe("MakePetroFeed"));
        sim.crafter_mut(oil)
            .unwrap()
            .set_recipe(recipe("MakeBaseOil"));
        sim.crafter_mut(plant)
            .unwrap()
            .set_recipe(recipe("MakeCuttingOilCartridge"));
        // Colonne : entrée de fluide 0, sortie 1. Réacteur : entrées 0 et 1, sortie 2.
        sim.add_pipe(port(feed, 1), port(oil, 0), 9.0).unwrap();
        sim.add_pipe(port(oil, 1), port(plant, 0), 16.0).unwrap();
        let crude = game::item_by_id("CrudeOil").unwrap();
        let pipe_section = game::item_by_id("PipeSection").unwrap();
        assert_eq!(sim.crafter_mut(feed).unwrap().insert(crude, 40), 40);
        assert_eq!(sim.crafter_mut(plant).unwrap().insert(pipe_section, 10), 10);
        run(&mut sim, 3 * TICKS_PER_MINUTE);
        let cartridges = crafter(&sim, plant).output().stack().unwrap();
        assert_eq!(cartridges.kind.id(), "CuttingOilCartridge");
        assert!(cartridges.count >= 2);
    }

    #[test]
    fn smart_splitter_filters_overflows_and_conserves_items() {
        let mut sim = SimWorld::default();
        let source = sim.add_building(BuildingKind::Storage, 0.0, 0.0).unwrap();
        let smart = sim
            .add_building(BuildingKind::SmartSplitter, 0.0, 6.0)
            .unwrap();
        let gear_chest = sim.add_building(BuildingKind::Storage, 0.0, 12.0).unwrap();
        let circuit_chest = sim.add_building(BuildingKind::Storage, -6.0, 6.0).unwrap();
        let overflow_chest = sim.add_building(BuildingKind::Storage, 6.0, 6.0).unwrap();

        // Port 0 = Avant (engrenages), Port 1 = Gauche (circuits), Port 2 = Droite (trop-plein).
        if let Some(Machine::SmartSplitter(router)) =
            sim.building_mut(smart).map(|b| &mut b.machine)
        {
            router.set_rule(0, SmartRule::Filter(ItemKind::IronGear));
            router.set_rule(1, SmartRule::Filter(ItemKind::Circuit));
            router.set_rule(2, SmartRule::Overflow);
        }
        sim.add_conveyor(source, 0, smart, 0, 3.0).unwrap();
        sim.add_conveyor(smart, 0, gear_chest, 0, 3.0).unwrap();
        sim.add_conveyor(smart, 1, circuit_chest, 0, 3.0).unwrap();
        sim.add_conveyor(smart, 2, overflow_chest, 0, 3.0).unwrap();

        // Remplir le coffre d'engrenages presque à fond (il ne reste que 5 places).
        if let Some(Machine::Storage(inv)) = sim.building_mut(gear_chest).map(|b| &mut b.machine) {
            inv.add(ItemKind::Stone, STORAGE_SLOTS as u32 * 100 - 100);
            inv.add(ItemKind::IronGear, 95);
        }
        if let Some(Machine::Storage(inv)) = sim.building_mut(source).map(|b| &mut b.machine) {
            inv.add(ItemKind::IronGear, 12);
            inv.add(ItemKind::Circuit, 6);
        }

        for _ in 0..800 {
            sim.step();
        }
        let count = |sim: &SimWorld, id, kind| match &sim.building(id).unwrap().machine {
            Machine::Storage(inv) => inv.count(kind),
            _ => 0,
        };
        // Les 6 circuits vont tous dans circuit_chest.
        assert_eq!(count(&sim, circuit_chest, ItemKind::Circuit), 6);
        assert_eq!(count(&sim, circuit_chest, ItemKind::IronGear), 0);
        // 5 engrenages remplissent gear_chest (95 + 5 = 100), le reste part sur le tapis ou en trop-plein.
        assert_eq!(count(&sim, gear_chest, ItemKind::IronGear), 100);
        assert_eq!(count(&sim, gear_chest, ItemKind::Circuit), 0);
        let overflow_gears = count(&sim, overflow_chest, ItemKind::IronGear);
        assert!(
            overflow_gears > 0,
            "le surplus d'engrenages doit passer au trop-plein"
        );
        assert_eq!(count(&sim, overflow_chest, ItemKind::Circuit), 0);

        // Conservation exacte : tout est soit dans les coffres, soit encore sur un tapis / dans le routeur.
        let in_belts_and_router = sim
            .conveyors()
            .flat_map(|(_, c)| c.items().map(|(k, _)| k))
            .chain(match &sim.building(smart).unwrap().machine {
                Machine::SmartSplitter(r) => r.queue().collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .filter(|&k| k == ItemKind::IronGear)
            .count() as u32;
        assert_eq!(5 + overflow_gears + in_belts_and_router, 12);

        // Aller-retour RON : les règles sont conservées.
        let saved = ron::ser::to_string(&sim).unwrap();
        let loaded: SimWorld = ron::from_str(&saved).unwrap();
        let Machine::SmartSplitter(r) = &loaded.building(smart).unwrap().machine else {
            panic!("répartiteur intelligent attendu");
        };
        assert_eq!(r.rule(0), SmartRule::Filter(ItemKind::IronGear));
        assert_eq!(r.rule(1), SmartRule::Filter(ItemKind::Circuit));
        assert_eq!(r.rule(2), SmartRule::Overflow);
    }

    #[test]
    fn smart_splitter_holds_items_when_all_rules_block_and_resumes_on_rule_change() {
        let mut sim = SimWorld::default();
        let source = sim.add_building(BuildingKind::Storage, 0.0, 0.0).unwrap();
        let smart = sim
            .add_building(BuildingKind::SmartSplitter, 0.0, 6.0)
            .unwrap();
        let dest = sim.add_building(BuildingKind::Storage, 0.0, 12.0).unwrap();
        if let Some(Machine::SmartSplitter(router)) =
            sim.building_mut(smart).map(|b| &mut b.machine)
        {
            router.set_rule(0, SmartRule::Filter(ItemKind::Circuit));
        }
        sim.add_conveyor(source, 0, smart, 0, 2.0).unwrap();
        sim.add_conveyor(smart, 0, dest, 0, 2.0).unwrap();
        if let Some(Machine::Storage(inv)) = sim.building_mut(source).map(|b| &mut b.machine) {
            inv.add(ItemKind::IronPlate, 4);
        }
        for _ in 0..200 {
            sim.step();
        }
        // Bloqué : aucune plaque ne passe par un filtre Circuit.
        let dest_count = |sim: &SimWorld| match &sim.building(dest).unwrap().machine {
            Machine::Storage(inv) => inv.count(ItemKind::IronPlate),
            _ => 0,
        };
        assert_eq!(dest_count(&sim), 0);

        // Changement de règle à chaud : les plaques retenues repartent aussitôt.
        if let Some(Machine::SmartSplitter(router)) =
            sim.building_mut(smart).map(|b| &mut b.machine)
        {
            router.set_rule(0, SmartRule::Filter(ItemKind::IronPlate));
        }
        for _ in 0..300 {
            sim.step();
        }
        assert_eq!(dest_count(&sim), 4);
    }
}
