//! Machines de production (extracteur, four, assembleur), en Rust pur et en entiers.
//!
//! Règle (voir `docs/simulation.md`) : chaque tick, une machine reçoit une **alimentation**
//! `p` en millièmes (1000 = pleine puissance, voir `energy.rs`) et avance de `p × v`, où
//! `v` est sa vitesse en pourcentage (100 sans module, voir `modules.rs`). Les
//! accumulateurs sont entiers : aucune perte, aucune dérive.
//!
//! - Extracteur au débit `r` unités/minute : l'accumulateur reçoit `r × p × v` par tick et
//!   une unité sort à chaque `TICKS_PER_MINUTE × 1000 × 100`. À pleine puissance et sans
//!   module, après `n` ticks : exactement `⌊n × r / 1200⌋` unités.
//! - Four et assembleur : une recette de `d` ticks reçoit `p × v` par tick et se termine à
//!   `d × 1000 × 100`.

use std::collections::VecDeque;
use std::sync::OnceLock;

use super::clock::TICK_RATE_HZ;
use super::fluids::{FluidKind, FluidStack, FluidTank};
use super::modules::MachineStats;
use super::sim_world::BuildingKind;
use crate::catalog::game;
use crate::catalog::named::{self, Named, core_ids};
use crate::inventory::{Inventory, ItemBuffer, ItemKind, MachineSlot};
use crate::world::deposits::{DepositId, Purity, ResourceKind};
use serde::{Deserialize, Serialize};

pub const TICKS_PER_MINUTE: u32 = TICK_RATE_HZ * 60;

/// Alimentation complète, en millièmes.
pub const FULL_POWER: u32 = 1000;

/// Capacité de l'inventaire de sortie d'un extracteur.
pub const EXTRACTOR_OUTPUT_CAPACITY: u32 = 50;

/// Capacité de l'entrée et de la sortie d'un four.
pub const FURNACE_SLOT_CAPACITY: u32 = 50;

/// Capacité de chaque entrée et de la sortie d'une machine à recettes.
pub const CRAFTER_SLOT_CAPACITY: u32 = 50;
/// Nombre maximal d'entrées d'une machine à recettes (l'assembleur les a toutes).
pub const CRAFTER_MAX_INPUTS: usize = 3;
/// Numéro d'entrée du logement de gabarit, après les entrées d'ingrédients.
pub const CRAFTER_TOOL_SLOT: usize = CRAFTER_MAX_INPUTS;
/// Entrées de fluide au plus sur une machine à recettes (prises de conduite).
pub const CRAFTER_MAX_FLUID_INPUTS: usize = 2;

/// Débit théorique d'un extracteur selon la pureté du gisement (catalogue : débit sur un
/// gisement normal).
pub fn extractor_rate_per_min(purity: Purity) -> u32 {
    game::extractor_rate_per_min() * purity.rate_percent() / 100
}

/// Une recette : 1 objet d'entrée → 1 objet de sortie, en `duration_ticks` à pleine puissance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
    pub input: ItemKind,
    pub output: ItemKind,
    pub duration_ticks: u32,
}

impl Recipe {
    /// Énergie consommée par fabrication à pleine puissance, en joules.
    pub fn energy_j(&self, power_w: u64) -> u64 {
        power_w * u64::from(self.duration_ticks) / u64::from(TICK_RATE_HZ)
    }
}

/// Recettes du four, lues dans le catalogue : la recette se choisit par l'objet déposé.
pub fn furnace_recipes() -> &'static [Recipe] {
    game::furnace_recipes()
}

pub fn furnace_recipe(input: ItemKind) -> Option<&'static Recipe> {
    furnace_recipes().iter().find(|r| r.input == input)
}

/// État d'une machine, commun à l'extracteur et au four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MachineState {
    Active,
    /// Rien à transformer (four sans minerai, assembleur sans tous ses ingrédients).
    WaitingInput,
    /// Machine à recettes sans recette : le joueur doit en choisir une.
    NoRecipe,
    /// Sortie pleine : la production est suspendue, la progression conservée.
    OutputFull,
    /// Prête à travailler mais sans courant (non reliée, ou réseau sans production).
    NoPower,
    /// Éteinte par le joueur : ne consomme rien.
    Off,
}

impl MachineState {
    pub fn name(self) -> &'static str {
        match self {
            MachineState::Active => "actif",
            MachineState::WaitingInput => "en attente d'entrée",
            MachineState::NoRecipe => "aucune recette choisie",
            MachineState::OutputFull => "bloqué (sortie pleine)",
            MachineState::NoPower => "sans énergie",
            MachineState::Off => "éteint",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Extractor {
    pub deposit: DepositId,
    pub enabled: bool,
    /// Vitesse et consommation, recalculées à chaque ajout ou retrait de module.
    pub stats: MachineStats,
    rate_per_min: u32,
    /// Accumulateur en « unités × ticks / minute × millièmes ».
    progress: u64,
    output: ItemBuffer,
    state: MachineState,
    produced_total: u64,
    placed_at_tick: u64,
    /// Ticks des productions de la dernière minute simulée (débit mesuré).
    recent: VecDeque<u64>,
}

impl Extractor {
    pub fn new(deposit: DepositId, kind: ResourceKind, purity: Purity, now: u64) -> Self {
        Self {
            deposit,
            enabled: true,
            stats: MachineStats::BASE,
            rate_per_min: extractor_rate_per_min(purity),
            progress: 0,
            output: ItemBuffer::new(
                ItemKind::ore_of(kind).expect("un extracteur ne se pose pas sur une poche de gaz"),
                EXTRACTOR_OUTPUT_CAPACITY,
            ),
            state: MachineState::NoPower,
            produced_total: 0,
            placed_at_tick: now,
            recent: VecDeque::new(),
        }
    }

    /// Débit nominal (pureté seule, sans module).
    pub fn rate_per_min(&self) -> u32 {
        self.rate_per_min
    }

    /// Débit théorique avec les modules, à pleine puissance.
    pub fn effective_rate_per_min(&self) -> f32 {
        self.rate_per_min as f32 * self.stats.speed_percent as f32 / 100.0
    }

    /// Puissance demandée quand il travaille, modules compris.
    pub fn power_demand_w(&self) -> u64 {
        self.stats
            .scale_power(game::active_power_w(BuildingKind::Extractor))
    }

    pub fn output(&self) -> &ItemBuffer {
        &self.output
    }

    pub fn output_mut(&mut self) -> &mut ItemBuffer {
        &mut self.output
    }

    pub fn state(&self) -> MachineState {
        self.state
    }

    pub fn produced_total(&self) -> u64 {
        self.produced_total
    }

    fn threshold() -> u64 {
        u64::from(TICKS_PER_MINUTE) * u64::from(FULL_POWER) * 100
    }

    /// Avancement vers la prochaine unité, entre 0 et 1.
    pub fn progress_fraction(&self) -> f32 {
        self.progress as f32 / Self::threshold() as f32
    }

    /// L'extracteur demande du courant s'il est allumé et a de la place en sortie.
    pub fn wants_power(&self) -> bool {
        self.enabled && !self.output.is_full()
    }

    /// Avance d'un tick ; `now` est le numéro du tick, `power` l'alimentation en millièmes.
    pub fn step(&mut self, now: u64, power: u32) {
        let window_start = now.saturating_sub(u64::from(TICKS_PER_MINUTE));
        while self.recent.front().is_some_and(|&t| t <= window_start) {
            self.recent.pop_front();
        }

        self.state = if !self.enabled {
            MachineState::Off
        } else if self.output.is_full() {
            MachineState::OutputFull
        } else if power == 0 {
            MachineState::NoPower
        } else {
            MachineState::Active
        };
        if self.state != MachineState::Active {
            return;
        }

        self.progress += u64::from(self.rate_per_min)
            * u64::from(power.min(FULL_POWER))
            * u64::from(self.stats.speed_percent);
        while self.progress >= Self::threshold() {
            if self.output.add(1) == 0 {
                // Plein en cours de tick : on garde la progression pour plus tard.
                self.state = MachineState::OutputFull;
                break;
            }
            self.progress -= Self::threshold();
            self.produced_total += 1;
            self.recent.push_back(now);
        }
    }

    /// Débit mesuré sur la dernière minute simulée (extrapolé si l'extracteur est plus récent).
    pub fn measured_rate_per_min(&self, now: u64) -> f32 {
        let age = now.saturating_sub(self.placed_at_tick);
        if age == 0 {
            return 0.0;
        }
        let window = age.min(u64::from(TICKS_PER_MINUTE));
        self.recent.len() as f32 * TICKS_PER_MINUTE as f32 / window as f32
    }
}

/// Four : fond un minerai en plaque. Le type de minerai déposé choisit la recette.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Furnace {
    pub enabled: bool,
    /// Vitesse et consommation, recalculées à chaque ajout ou retrait de module.
    pub stats: MachineStats,
    input: MachineSlot,
    output: MachineSlot,
    /// Avancement de la fabrication en cours, en « ticks × millièmes × pourcents ».
    progress: u64,
    state: MachineState,
    crafted_total: u64,
}

impl Default for Furnace {
    fn default() -> Self {
        Self {
            enabled: true,
            stats: MachineStats::BASE,
            input: MachineSlot::new(FURNACE_SLOT_CAPACITY),
            output: MachineSlot::new(FURNACE_SLOT_CAPACITY),
            progress: 0,
            state: MachineState::WaitingInput,
            crafted_total: 0,
        }
    }
}

impl Furnace {
    pub fn input(&self) -> &MachineSlot {
        &self.input
    }

    /// Accès direct à l'entrée (reprendre du minerai à la main).
    pub fn input_mut(&mut self) -> &mut MachineSlot {
        &mut self.input
    }

    pub fn output(&self) -> &MachineSlot {
        &self.output
    }

    pub fn output_mut(&mut self) -> &mut MachineSlot {
        &mut self.output
    }

    pub fn state(&self) -> MachineState {
        self.state
    }

    pub fn crafted_total(&self) -> u64 {
        self.crafted_total
    }

    /// Recette en cours, déterminée par le minerai présent en entrée.
    pub fn recipe(&self) -> Option<&'static Recipe> {
        self.input.kind().and_then(furnace_recipe)
    }

    /// Seuil de fin d'une recette pour l'accumulateur.
    fn threshold(recipe: &Recipe) -> u64 {
        u64::from(recipe.duration_ticks) * u64::from(FULL_POWER) * 100
    }

    /// Avancement de la fabrication en cours, entre 0 et 1.
    pub fn progress_fraction(&self) -> f32 {
        self.recipe()
            .map_or(0.0, |r| self.progress as f32 / Self::threshold(r) as f32)
    }

    /// Puissance demandée quand il travaille, modules compris.
    pub fn power_demand_w(&self) -> u64 {
        self.stats
            .scale_power(game::active_power_w(BuildingKind::Furnace))
    }

    /// Durée d'une fabrication à pleine puissance, modules compris, en secondes.
    pub fn craft_seconds(&self, recipe: &Recipe) -> f32 {
        recipe.duration_ticks as f32 / TICK_RATE_HZ as f32 * 100.0 / self.stats.speed_percent as f32
    }

    /// Le four accepte ce minerai s'il a une recette, que l'entrée est vide ou du même
    /// type, et que la sortie peut recevoir le produit.
    pub fn accepts(&self, kind: ItemKind) -> bool {
        furnace_recipe(kind).is_some_and(|recipe| {
            self.input.space_for(kind) > 0 && self.output.space_for(recipe.output) > 0
        })
    }

    /// Place à donner au minerai `kind` (0 s'il n'est pas accepté).
    pub fn input_space_for(&self, kind: ItemKind) -> u32 {
        if self.accepts(kind) {
            self.input.space_for(kind)
        } else {
            0
        }
    }

    /// Ajoute du minerai en entrée ; retourne le nombre accepté.
    pub fn insert(&mut self, kind: ItemKind, amount: u32) -> u32 {
        if self.accepts(kind) {
            self.input.insert(kind, amount)
        } else {
            0
        }
    }

    /// Charge le plus de minerai possible depuis l'inventaire : le type déjà présent en
    /// entrée, sinon le premier minerai accepté. Retourne (type, quantité) déplacés.
    pub fn load_from(&mut self, inventory: &mut Inventory) -> Option<(ItemKind, u32)> {
        let kind = self.input.kind().or_else(|| {
            furnace_recipes()
                .iter()
                .map(|r| r.input)
                .find(|&k| inventory.count(k) > 0 && self.accepts(k))
        })?;
        let wanted = inventory.count(kind).min(self.input_space_for(kind));
        let removed = inventory.remove(kind, wanted);
        let added = self.insert(kind, removed);
        debug_assert_eq!(removed, added, "conservation des objets");
        (added > 0).then_some((kind, added))
    }

    /// Le four demande du courant s'il est allumé et peut fabriquer.
    pub fn wants_power(&self) -> bool {
        self.enabled
            && self
                .recipe()
                .is_some_and(|r| self.output.space_for(r.output) > 0)
    }

    /// Avance d'un tick avec l'alimentation `power` (millièmes).
    pub fn step(&mut self, power: u32) {
        let Some(recipe) = self.recipe() else {
            self.progress = 0;
            self.state = if self.enabled {
                MachineState::WaitingInput
            } else {
                MachineState::Off
            };
            return;
        };
        self.state = if !self.enabled {
            MachineState::Off
        } else if self.output.space_for(recipe.output) == 0 {
            MachineState::OutputFull
        } else if power == 0 {
            MachineState::NoPower
        } else {
            MachineState::Active
        };
        if self.state != MachineState::Active {
            return;
        }

        self.progress += u64::from(power.min(FULL_POWER)) * u64::from(self.stats.speed_percent);
        if self.progress >= Self::threshold(recipe) {
            // Une seule consommation par fabrication, au moment où elle se termine.
            let consumed = self.input.take(1);
            let produced = self.output.insert(recipe.output, consumed);
            debug_assert_eq!((consumed, produced), (1, 1), "conservation au four");
            self.progress -= Self::threshold(recipe);
            self.crafted_total += u64::from(produced);
        }
    }
}

/// Machine qui fabrique selon une recette choisie par le joueur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CrafterKind {
    /// Combine plusieurs ingrédients (jusqu'à trois entrées).
    #[default]
    Assembler,
    /// Broie le minerai : deux fois plus de plaques par minerai.
    Crusher,
    /// Lamine et tréfile les plaques : tiges et fils.
    Mill,
    // Ajouts : à la suite des précédents, les sauvegardes écrivent le nom de la variante.
    /// Emboutit et frappe les plaques en pièces d'acier.
    Press,
    /// Usine les pièces de précision.
    Lathe,
    /// Fond et coule les alliages.
    Foundry,
    /// Bobine les fils et tisse les fibres.
    Winder,
    /// Cuit le verre et la céramique.
    Kiln,
    /// Mélange, sépare ou filtre : la chimie des fluides.
    ProcessPlant,
    /// Distille le pétrole en coupes.
    Refinery,
    /// Réduit les sels et les oxydes par électrolyse.
    ElectrolysisCell,
    /// Règle les ensembles tournants, les capteurs et les optiques.
    Bench,
    /// Imprègne et consolide les stratifiés.
    Autoclave,
    /// Tranches, gravure et encapsulation des puces.
    Cleanroom,
    /// Assemble et qualifie les équipements spatiaux et fusées.
    Hangar,
}

impl CrafterKind {
    /// Toutes les machines à recettes, dans l'ordre des variantes.
    pub const ALL: [CrafterKind; 15] = [
        CrafterKind::Assembler,
        CrafterKind::Crusher,
        CrafterKind::Mill,
        CrafterKind::Press,
        CrafterKind::Lathe,
        CrafterKind::Foundry,
        CrafterKind::Winder,
        CrafterKind::Kiln,
        CrafterKind::ProcessPlant,
        CrafterKind::Refinery,
        CrafterKind::ElectrolysisCell,
        CrafterKind::Bench,
        CrafterKind::Autoclave,
        CrafterKind::Cleanroom,
        CrafterKind::Hangar,
    ];

    pub fn name(self) -> &'static str {
        match self {
            CrafterKind::Assembler => "assembleur",
            CrafterKind::Crusher => "broyeur",
            CrafterKind::Mill => "laminoir",
            CrafterKind::Press => "presse",
            CrafterKind::Lathe => "tour",
            CrafterKind::Foundry => "fonderie",
            CrafterKind::Winder => "bobineuse",
            CrafterKind::Kiln => "four de verrerie",
            CrafterKind::ProcessPlant => "réacteur de procédé",
            CrafterKind::Refinery => "colonne de fractionnement",
            CrafterKind::ElectrolysisCell => "cuve d'électrolyse",
            CrafterKind::Bench => "banc d'alignement",
            CrafterKind::Autoclave => "autoclave",
            CrafterKind::Cleanroom => "ligne de microfabrication",
            CrafterKind::Hangar => "hall d'intégration spatiale",
        }
    }

    /// Puissance demandée en marche, sans module, en watts.
    pub fn power_w(self) -> u64 {
        game::active_power_w(self.building())
    }

    /// Nombre d'entrées : autant que d'ingrédients dans sa plus grosse recette.
    pub fn inputs(self) -> usize {
        // Calculé une fois : la simulation le demande pour les prises des machines.
        static INPUTS: OnceLock<[usize; CrafterKind::ALL.len()]> = OnceLock::new();
        INPUTS.get_or_init(|| {
            CrafterKind::ALL.map(|kind| {
                kind.recipes()
                    .map(|recipe| recipe.inputs().len())
                    .max()
                    .unwrap_or(1)
            })
        })[self as usize]
    }

    /// Prises de conduite en entrée : autant que de fluides dans sa plus grosse recette.
    pub fn fluid_inputs(self) -> usize {
        static INPUTS: OnceLock<[usize; CrafterKind::ALL.len()]> = OnceLock::new();
        INPUTS.get_or_init(|| {
            CrafterKind::ALL.map(|kind| {
                kind.recipes()
                    .map(|recipe| recipe.fluid_inputs().len())
                    .max()
                    .unwrap_or(0)
            })
        })[self as usize]
    }

    /// A-t-elle une prise de conduite en sortie (une de ses recettes produit un fluide) ?
    pub fn fluid_output(self) -> bool {
        static OUTPUT: OnceLock<[bool; CrafterKind::ALL.len()]> = OnceLock::new();
        OUTPUT.get_or_init(|| {
            CrafterKind::ALL.map(|kind| {
                kind.recipes()
                    .any(|recipe| matches!(recipe.output(), Product::Fluid(..)))
            })
        })[self as usize]
    }

    /// A-t-elle une sortie sur tapis (une de ses recettes produit un objet) ?
    pub fn item_output(self) -> bool {
        static OUTPUT: OnceLock<[bool; CrafterKind::ALL.len()]> = OnceLock::new();
        OUTPUT.get_or_init(|| {
            CrafterKind::ALL.map(|kind| {
                kind.recipes()
                    .any(|recipe| matches!(recipe.output(), Product::Item(..)))
            })
        })[self as usize]
    }

    /// Recettes que cette machine sait faire, dans l'ordre d'affichage.
    pub fn recipes(self) -> impl Iterator<Item = CraftRecipe> {
        CraftRecipe::all().filter(move |recipe| recipe.machine() == self)
    }
}

/// Une recette de machine, lue dans le catalogue : machine, ingrédients, produit et durée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeDef {
    pub machine: CrafterKind,
    /// Nom de la recette, pour les boutons.
    pub name: String,
    /// Un ingrédient solide par entrée (trois au plus).
    pub inputs: Vec<(ItemKind, u32)>,
    /// Un fluide par prise de conduite (deux au plus), dans l'ordre des prises.
    pub fluid_inputs: Vec<(FluidKind, u32)>,
    /// Gabarit réutilisable (creuset, photomasque) : il doit être dans la machine, il
    /// n'est jamais consommé.
    pub tool: Option<ItemKind>,
    /// Un seul produit : pas de sous-produit à trier.
    pub output: Product,
    /// Durée d'une fabrication à pleine puissance, sans module, en ticks.
    pub duration_ticks: u32,
}

/// Produit d'une recette : un objet (sortie sur tapis) ou un fluide (sortie en conduite).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    Item(ItemKind, u32),
    Fluid(FluidKind, u32),
}

impl Product {
    /// L'objet produit, s'il va sur tapis.
    pub fn item(self) -> Option<(ItemKind, u32)> {
        match self {
            Product::Item(kind, count) => Some((kind, count)),
            Product::Fluid(..) => None,
        }
    }

    /// « 2 engrenages », « 12 L d'eau filtrée ».
    pub fn quantity(self) -> String {
        match self {
            Product::Item(kind, count) => kind.quantity(count),
            Product::Fluid(kind, amount) => kind.quantity(amount),
        }
    }
}

/// Recette d'une machine à recettes, choisie par le joueur dans le panneau de la machine.
/// Le code en nomme quelques-unes ; les autres n'existent que dans le catalogue. Les
/// sauvegardes écrivent leur identifiant : ne pas le renommer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CraftRecipe(pub(crate) u16);

core_ids! { CraftRecipe:
    Gear, Wire, Circuit, StoneBrick, Carbon, SteelPlate, Plastic, AdvancedCircuit, Battery,
    UraniumFuelRod, NuclearCore, FusionCore, QuantumProcessor, PowerCell, IronRod, Motor,
    CrushIron, CrushCopper,
}

impl Named for CraftRecipe {
    const TYPE: &'static str = "CraftRecipe";

    fn number(self) -> u16 {
        self.0
    }

    fn id(self) -> &'static str {
        match Self::CORE_IDS.get(usize::from(self.0)) {
            Some(id) => id,
            None => game::craft_id(self),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        game::craft_by_id(id)
    }

    fn ids() -> &'static [&'static str] {
        game::craft_ids()
    }
}

impl std::fmt::Debug for CraftRecipe {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for CraftRecipe {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        named::serialize(*self, serializer)
    }
}

impl<'de> Deserialize<'de> for CraftRecipe {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        named::deserialize(deserializer)
    }
}

impl CraftRecipe {
    /// Recettes nommées par le code, dans leur ordre d'affichage.
    pub(crate) const CORE_DISPLAY: [CraftRecipe; 18] = [
        CraftRecipe::CrushIron,
        CraftRecipe::CrushCopper,
        CraftRecipe::Wire,
        CraftRecipe::IronRod,
        CraftRecipe::Gear,
        CraftRecipe::Motor,
        CraftRecipe::Circuit,
        CraftRecipe::StoneBrick,
        CraftRecipe::Carbon,
        CraftRecipe::SteelPlate,
        CraftRecipe::Plastic,
        CraftRecipe::AdvancedCircuit,
        CraftRecipe::Battery,
        CraftRecipe::UraniumFuelRod,
        CraftRecipe::NuclearCore,
        CraftRecipe::FusionCore,
        CraftRecipe::QuantumProcessor,
        CraftRecipe::PowerCell,
    ];

    /// Toutes les recettes du jeu, dans l'ordre d'affichage des panneaux.
    pub fn all() -> impl Iterator<Item = CraftRecipe> {
        game::all_recipes().iter().copied()
    }

    /// Identifiant du catalogue, aussi écrit dans les sauvegardes.
    pub fn id(self) -> &'static str {
        Named::id(self)
    }

    /// Ingrédients, produit et durée, lus dans le catalogue sous le même identifiant.
    pub fn def(self) -> &'static RecipeDef {
        game::craft_recipe(self)
    }

    /// Machine qui fait cette recette.
    pub fn machine(self) -> CrafterKind {
        self.def().machine
    }

    /// Ingrédients solides d'une fabrication, un par entrée de la machine.
    pub fn inputs(self) -> &'static [(ItemKind, u32)] {
        &self.def().inputs
    }

    /// Fluides d'une fabrication, un par prise de conduite de la machine.
    pub fn fluid_inputs(self) -> &'static [(FluidKind, u32)] {
        &self.def().fluid_inputs
    }

    /// Gabarit à poser dans la machine, jamais consommé.
    pub fn tool(self) -> Option<ItemKind> {
        self.def().tool
    }

    /// Produit d'une fabrication.
    pub fn output(self) -> Product {
        self.def().output
    }

    /// Durée d'une fabrication à pleine puissance, sans module.
    pub fn duration_ticks(self) -> u32 {
        self.def().duration_ticks
    }

    /// Nom du produit, pour les boutons.
    pub fn name(self) -> &'static str {
        &self.def().name
    }

    /// « 1 plaque de fer + 3 fils de cuivre → 1 circuit ».
    pub fn describe(self) -> String {
        let inputs: Vec<String> = self
            .inputs()
            .iter()
            .map(|&(kind, count)| kind.quantity(count))
            .chain(
                self.fluid_inputs()
                    .iter()
                    .map(|&(kind, amount)| kind.quantity(amount)),
            )
            .collect();
        let tool = match self.tool() {
            Some(tool) => format!(" (gabarit : {}, non consommé)", tool.name()),
            None => String::new(),
        };
        format!(
            "{} → {}{tool}",
            inputs.join(" + "),
            self.output().quantity()
        )
    }
}

/// Logement du gabarit d'une machine à recettes : un seul objet.
fn tool_slot() -> MachineSlot {
    MachineSlot::new(1)
}

/// Lit les entrées d'une machine à recettes. Les assembleurs sauvegardés avant le
/// passage à trois entrées n'en avaient que deux : on complète avec des entrées vides.
fn deserialize_inputs<'de, D>(
    deserializer: D,
) -> Result<[MachineSlot; CRAFTER_MAX_INPUTS], D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Slots;
    impl<'de> serde::de::Visitor<'de> for Slots {
        type Value = [MachineSlot; CRAFTER_MAX_INPUTS];

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "au plus {CRAFTER_MAX_INPUTS} entrées")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut slots: Vec<MachineSlot> = Vec::with_capacity(CRAFTER_MAX_INPUTS);
            while let Some(slot) = seq.next_element()? {
                if slots.len() == CRAFTER_MAX_INPUTS {
                    return Err(serde::de::Error::invalid_length(slots.len() + 1, &self));
                }
                slots.push(slot);
            }
            slots.resize_with(CRAFTER_MAX_INPUTS, || {
                MachineSlot::new(CRAFTER_SLOT_CAPACITY)
            });
            Ok(slots.try_into().expect("taille complétée"))
        }
    }
    deserializer.deserialize_tuple(CRAFTER_MAX_INPUTS, Slots)
}

/// Machine à recettes (assembleur, broyeur, laminoir) : transforme ses ingrédients selon
/// la recette choisie. Chaque ingrédient a son entrée ; ils ne sont **consommés qu'à la
/// fin** d'une fabrication, tous ensemble.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Crafter {
    /// Absent des sauvegardes d'avant le broyeur et le laminoir : c'était un assembleur.
    #[serde(default)]
    kind: CrafterKind,
    pub enabled: bool,
    /// Vitesse et consommation, recalculées à chaque ajout ou retrait de module.
    pub stats: MachineStats,
    recipe: Option<CraftRecipe>,
    #[serde(deserialize_with = "deserialize_inputs")]
    inputs: [MachineSlot; CRAFTER_MAX_INPUTS],
    output: MachineSlot,
    /// Cuves des prises de conduite. Absentes des sauvegardes d'avant les fluides.
    #[serde(default)]
    fluid_inputs: [FluidTank; CRAFTER_MAX_FLUID_INPUTS],
    #[serde(default)]
    fluid_output: FluidTank,
    /// Logement du gabarit (un seul objet, jamais consommé). Absent des sauvegardes
    /// d'avant les gabarits.
    #[serde(default = "tool_slot")]
    tool: MachineSlot,
    /// Avancement de la fabrication en cours, en « ticks × millièmes × pourcents ».
    progress: u64,
    state: MachineState,
    crafted_total: u64,
}

impl Crafter {
    pub fn new(kind: CrafterKind) -> Self {
        Self {
            kind,
            enabled: true,
            stats: MachineStats::BASE,
            recipe: None,
            inputs: std::array::from_fn(|_| MachineSlot::new(CRAFTER_SLOT_CAPACITY)),
            output: MachineSlot::new(CRAFTER_SLOT_CAPACITY),
            fluid_inputs: Default::default(),
            fluid_output: FluidTank::default(),
            tool: tool_slot(),
            progress: 0,
            state: MachineState::NoRecipe,
            crafted_total: 0,
        }
    }

    pub fn kind(&self) -> CrafterKind {
        self.kind
    }

    pub fn recipe(&self) -> Option<CraftRecipe> {
        self.recipe
    }

    /// La machine est-elle vide (entrées et sortie) ? Il faut qu'elle le soit pour changer
    /// de recette.
    pub fn is_empty(&self) -> bool {
        self.output.count() == 0
            && self.inputs.iter().all(|slot| slot.count() == 0)
            && self.tool.count() == 0
            && self.fluids_empty()
    }

    /// Les cuves de fluide sont-elles vides ?
    pub fn fluids_empty(&self) -> bool {
        self.fluid_output.amount() == 0 && self.fluid_inputs.iter().all(|t| t.amount() == 0)
    }

    /// Vide toutes les cuves de fluide (le fluide est perdu : il ne va pas dans
    /// l'inventaire). Retourne ce qui a été jeté.
    pub fn purge_fluids(&mut self) -> Vec<FluidStack> {
        self.fluid_inputs
            .iter_mut()
            .chain([&mut self.fluid_output])
            .filter_map(FluidTank::purge)
            .collect()
    }

    /// Cuve de la prise de conduite d'entrée `index`.
    pub fn fluid_input(&self, index: usize) -> Option<&FluidTank> {
        self.fluid_inputs.get(index)
    }

    pub fn fluid_input_mut(&mut self, index: usize) -> Option<&mut FluidTank> {
        self.fluid_inputs.get_mut(index)
    }

    /// Cuve de la prise de conduite de sortie.
    pub fn fluid_output(&self) -> &FluidTank {
        &self.fluid_output
    }

    pub fn fluid_output_mut(&mut self) -> &mut FluidTank {
        &mut self.fluid_output
    }

    /// Fluide attendu sur la prise d'entrée `index` par la recette, et la place libre.
    pub fn fluid_wanted(&self, index: usize) -> Option<(FluidKind, u32)> {
        let (kind, _) = *self.recipe?.fluid_inputs().get(index)?;
        Some((kind, self.fluid_inputs.get(index)?.space_for(kind)))
    }

    /// Change de recette, seulement si la machine est vide (rien ne peut se perdre) et
    /// que la recette est la sienne. La fabrication en cours est abandonnée (elle n'a
    /// encore rien consommé).
    pub fn set_recipe(&mut self, recipe: CraftRecipe) -> bool {
        if !self.is_empty() || recipe.machine() != self.kind {
            return false;
        }
        if self.recipe != Some(recipe) {
            self.recipe = Some(recipe);
            self.progress = 0;
        }
        true
    }

    /// Après un chargement : une recette passée sur une autre machine (le fil de cuivre
    /// se fait maintenant au laminoir) est retirée. Le contenu reste à reprendre à la main.
    pub fn drop_foreign_recipe(&mut self) -> Option<CraftRecipe> {
        let foreign = self.recipe.filter(|r| r.machine() != self.kind)?;
        self.recipe = None;
        self.progress = 0;
        self.state = MachineState::NoRecipe;
        Some(foreign)
    }

    /// Entrée `index` ; la dernière, `CRAFTER_TOOL_SLOT`, est le logement du gabarit.
    pub fn input(&self, index: usize) -> Option<&MachineSlot> {
        match index {
            CRAFTER_TOOL_SLOT => Some(&self.tool),
            _ => self.inputs.get(index),
        }
    }

    pub fn input_mut(&mut self, index: usize) -> Option<&mut MachineSlot> {
        match index {
            CRAFTER_TOOL_SLOT => Some(&mut self.tool),
            _ => self.inputs.get_mut(index),
        }
    }

    pub fn output(&self) -> &MachineSlot {
        &self.output
    }

    pub fn output_mut(&mut self) -> &mut MachineSlot {
        &mut self.output
    }

    pub fn state(&self) -> MachineState {
        self.state
    }

    pub fn crafted_total(&self) -> u64 {
        self.crafted_total
    }

    fn threshold(recipe: CraftRecipe) -> u64 {
        u64::from(recipe.duration_ticks()) * u64::from(FULL_POWER) * 100
    }

    /// Avancement de la fabrication en cours, entre 0 et 1.
    pub fn progress_fraction(&self) -> f32 {
        self.recipe
            .map_or(0.0, |r| self.progress as f32 / Self::threshold(r) as f32)
    }

    /// Puissance demandée quand elle travaille, modules compris.
    pub fn power_demand_w(&self) -> u64 {
        self.stats.scale_power(self.kind.power_w())
    }

    /// Durée d'une fabrication à pleine puissance, modules compris, en secondes.
    pub fn craft_seconds(&self, recipe: CraftRecipe) -> f32 {
        recipe.duration_ticks() as f32 / TICK_RATE_HZ as f32 * 100.0
            / self.stats.speed_percent as f32
    }

    /// Entrée qui reçoit cet ingrédient, selon la recette.
    /// Le gabarit va dans son logement (`CRAFTER_TOOL_SLOT`).
    pub fn input_index_of(&self, kind: ItemKind) -> Option<usize> {
        let recipe = self.recipe?;
        if recipe.tool() == Some(kind) {
            return Some(CRAFTER_TOOL_SLOT);
        }
        recipe.inputs().iter().position(|&(k, _)| k == kind)
    }

    /// Place à donner à `kind` (0 si la recette n'en veut pas).
    pub fn input_space_for(&self, kind: ItemKind) -> u32 {
        self.input_index_of(kind)
            .and_then(|i| self.input(i))
            .map_or(0, |slot| slot.space_for(kind))
    }

    /// Ajoute un ingrédient (ou le gabarit) dans son entrée ; retourne le nombre accepté.
    pub fn insert(&mut self, kind: ItemKind, amount: u32) -> u32 {
        match self.input_index_of(kind).and_then(|i| self.input_mut(i)) {
            Some(slot) => slot.insert(kind, amount),
            None => 0,
        }
    }

    /// Charge depuis l'inventaire tous les ingrédients de la recette qu'il contient.
    /// Retourne les (type, quantité) déplacés.
    pub fn load_from(&mut self, inventory: &mut Inventory) -> Vec<(ItemKind, u32)> {
        let Some(recipe) = self.recipe else {
            return Vec::new();
        };
        recipe
            .inputs()
            .iter()
            .map(|&(kind, _)| kind)
            .chain(recipe.tool())
            .filter_map(|kind| {
                let wanted = inventory.count(kind).min(self.input_space_for(kind));
                let removed = inventory.remove(kind, wanted);
                let added = self.insert(kind, removed);
                debug_assert_eq!(removed, added, "conservation des objets");
                (added > 0).then_some((kind, added))
            })
            .collect()
    }

    /// Tous les ingrédients d'une fabrication sont-ils là ?
    fn has_ingredients(&self, recipe: CraftRecipe) -> bool {
        recipe
            .inputs()
            .iter()
            .zip(&self.inputs)
            .all(|(&(kind, count), slot)| slot.kind() == Some(kind) && slot.count() >= count)
            && recipe
                .fluid_inputs()
                .iter()
                .zip(&self.fluid_inputs)
                .all(|(&(kind, amount), tank)| tank.kind() == Some(kind) && tank.amount() >= amount)
            && recipe
                .tool()
                .is_none_or(|tool| self.tool.kind() == Some(tool))
    }

    fn output_has_room(&self, recipe: CraftRecipe) -> bool {
        match recipe.output() {
            Product::Item(kind, count) => self.output.space_for(kind) >= count,
            Product::Fluid(kind, amount) => self.fluid_output.space_for(kind) >= amount,
        }
    }

    /// La machine demande du courant si elle est allumée et peut fabriquer.
    pub fn wants_power(&self) -> bool {
        self.enabled
            && self
                .recipe
                .is_some_and(|r| self.has_ingredients(r) && self.output_has_room(r))
    }

    /// Avance d'un tick avec l'alimentation `power` (millièmes).
    pub fn step(&mut self, power: u32) {
        self.state = match self.recipe {
            _ if !self.enabled => MachineState::Off,
            None => MachineState::NoRecipe,
            Some(r) if !self.has_ingredients(r) => MachineState::WaitingInput,
            Some(r) if !self.output_has_room(r) => MachineState::OutputFull,
            Some(_) if power == 0 => MachineState::NoPower,
            Some(_) => MachineState::Active,
        };
        let Some(recipe) = self.recipe.filter(|_| self.state == MachineState::Active) else {
            return;
        };

        self.progress += u64::from(power.min(FULL_POWER)) * u64::from(self.stats.speed_percent);
        if self.progress >= Self::threshold(recipe) {
            // Tous les ingrédients sont consommés ensemble, à la fin de la fabrication.
            for (&(_, count), slot) in recipe.inputs().iter().zip(&mut self.inputs) {
                let consumed = slot.take(count);
                debug_assert_eq!(consumed, count, "conservation à la fabrication");
            }
            for (&(_, amount), tank) in recipe.fluid_inputs().iter().zip(&mut self.fluid_inputs) {
                let consumed = tank.take(amount);
                debug_assert_eq!(consumed, amount, "conservation à la fabrication");
            }
            let produced = match recipe.output() {
                Product::Item(kind, count) => (self.output.insert(kind, count), count),
                Product::Fluid(kind, amount) => (self.fluid_output.insert(kind, amount), amount),
            };
            debug_assert_eq!(produced.0, produced.1, "conservation à la fabrication");
            self.progress -= Self::threshold(recipe);
            self.crafted_total += 1;
        }
    }
}

/// Identifiant stable d'une recette faisable à l'établi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandRecipeId {
    /// Fonte basique d'un minerai brut (index dans `furnace_recipes()`).
    Smelt(usize),
    /// Recette d'atelier solide sans fluide ni gabarit.
    Craft(CraftRecipe),
}

/// Une recette fabricable à la main sur l'établi.
#[derive(Debug, Clone)]
pub struct HandRecipe {
    pub id: HandRecipeId,
    pub name: String,
    pub inputs: Vec<(ItemKind, u32)>,
    pub output: (ItemKind, u32),
    /// Durée d'une fabrication manuelle, en secondes.
    pub duration_s: f32,
}

impl CrafterKind {
    /// Les ateliers dont les recettes solides (sans fluide ni gabarit) sont faisables à l'établi.
    /// Exclut broyage lourd, fonderie, verrerie, chimie, raffinage, électrolyse, autoclave et salle blanche.
    pub fn is_hand_craftable(self) -> bool {
        matches!(
            self,
            CrafterKind::Mill
                | CrafterKind::Assembler
                | CrafterKind::Press
                | CrafterKind::Lathe
                | CrafterKind::Winder
                | CrafterKind::Bench
        )
    }
}

fn hand_duration_s(duration_ticks: u32) -> f32 {
    (duration_ticks as f32 / TICK_RATE_HZ as f32 * 0.45).clamp(0.35, 2.5)
}

/// Recettes débloquées et fabricables à la main sur l'établi (façon Satisfactory).
/// Inclut la fonte des minerais bruts (débloquée dès le départ) et les recettes solides
/// débloquées des ateliers manuels, sans fluide, sans pétrole brut et sans gabarit.
pub fn hand_craftable_recipes(
    deliveries: &super::hub::Deliveries,
    creative: bool,
) -> Vec<HandRecipe> {
    let mut out = Vec::new();
    // 1. Fonte de base des minerais bruts (pas les minerais broyés, qui passent par le broyeur).
    for (index, recipe) in furnace_recipes().iter().enumerate() {
        if matches!(
            recipe.input,
            ItemKind::CrushedIronOre | ItemKind::CrushedCopperOre
        ) {
            continue;
        }
        let mut name = recipe.output.name().to_string();
        if let Some(first) = name.chars().next() {
            name = first.to_uppercase().chain(name.chars().skip(1)).collect();
        }
        out.push(HandRecipe {
            id: HandRecipeId::Smelt(index),
            name,
            inputs: vec![(recipe.input, 1)],
            output: (recipe.output, 1),
            duration_s: hand_duration_s(recipe.duration_ticks),
        });
    }
    // 2. Recettes d'ateliers manuels débloquées, uniquement solides, sans fluide ni gabarit.
    for recipe in CraftRecipe::all() {
        if !super::tech::is_unlocked(super::tech::Unlock::Recipe(recipe), deliveries, creative) {
            continue;
        }
        let def = recipe.def();
        if !def.machine.is_hand_craftable()
            || !def.fluid_inputs.is_empty()
            || def.tool.is_some()
            || def.inputs.iter().any(|&(k, _)| k == ItemKind::CrudeOil)
        {
            continue;
        }
        let Product::Item(out_kind, out_count) = def.output else {
            continue;
        };
        out.push(HandRecipe {
            id: HandRecipeId::Craft(recipe),
            name: def.name.clone(),
            inputs: def.inputs.clone(),
            output: (out_kind, out_count),
            duration_s: hand_duration_s(def.duration_ticks),
        });
    }
    out
}

/// Peut-on fabriquer une fois `recipe` depuis `inventory` ?
pub fn can_hand_craft(recipe: &HandRecipe, inventory: &Inventory) -> Result<(), &'static str> {
    if recipe
        .inputs
        .iter()
        .any(|&(kind, count)| inventory.count(kind) < count)
    {
        return Err("Ingrédients manquants");
    }
    let (out_kind, out_count) = recipe.output;
    if inventory.space_for(out_kind) < out_count {
        // Cas limite : consommer les ingrédients peut libérer une case.
        let mut trial = inventory.clone();
        for &(kind, count) in &recipe.inputs {
            trial.remove(kind, count);
        }
        if trial.space_for(out_kind) < out_count {
            return Err("Inventaire plein");
        }
    }
    Ok(())
}

/// Fabrique une fois `recipe` dans `inventory`, de façon atomique (sans perte ni duplication).
pub fn try_hand_craft(recipe: &HandRecipe, inventory: &mut Inventory) -> Result<(), &'static str> {
    can_hand_craft(recipe, inventory)?;
    for &(kind, count) in &recipe.inputs {
        let removed = inventory.remove(kind, count);
        debug_assert_eq!(removed, count, "conservation à l'établi");
    }
    let (out_kind, out_count) = recipe.output;
    let added = inventory.add(out_kind, out_count);
    debug_assert_eq!(added, out_count, "conservation à l'établi");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extractor(purity: Purity) -> Extractor {
        Extractor::new(DepositId(0), ResourceKind::Iron, purity, 0)
    }

    fn run(e: &mut Extractor, from: u64, ticks: u64) {
        run_at(e, from, ticks, FULL_POWER);
    }

    fn run_at(e: &mut Extractor, from: u64, ticks: u64, power: u32) {
        for t in from + 1..=from + ticks {
            e.step(t, power);
        }
    }

    #[test]
    fn rates_follow_purity() {
        assert_eq!(extractor_rate_per_min(Purity::Impure), 15);
        assert_eq!(extractor_rate_per_min(Purity::Normal), 30);
        assert_eq!(extractor_rate_per_min(Purity::Pure), 60);
    }

    #[test]
    fn produces_exactly_the_rate_each_simulated_minute() {
        for purity in [Purity::Impure, Purity::Normal] {
            let mut e = extractor(purity);
            run(&mut e, 0, u64::from(TICKS_PER_MINUTE));
            assert_eq!(
                e.produced_total(),
                u64::from(e.rate_per_min()),
                "{purity:?}"
            );
        }
    }

    #[test]
    fn half_power_means_half_speed() {
        let mut e = extractor(Purity::Normal);
        run_at(&mut e, 0, u64::from(TICKS_PER_MINUTE), 500);
        assert_eq!(e.produced_total(), 15);
        assert_eq!(e.state(), MachineState::Active);
    }

    #[test]
    fn no_power_or_switched_off_produces_nothing_and_keeps_progress() {
        let mut e = extractor(Purity::Normal);
        run(&mut e, 0, 30); // un peu de progression
        let progress = e.progress;
        run_at(&mut e, 30, 600, 0);
        assert_eq!(e.state(), MachineState::NoPower);
        e.enabled = false;
        run(&mut e, 630, 600);
        assert_eq!(e.state(), MachineState::Off);
        assert!(!e.wants_power());
        assert_eq!((e.produced_total(), e.progress), (0, progress));
    }

    #[test]
    fn speed_modules_raise_the_rate_and_the_demand() {
        let mut e = extractor(Purity::Normal);
        e.stats = MachineStats {
            speed_percent: 150,
            power_percent: 160,
        };
        run(&mut e, 0, u64::from(TICKS_PER_MINUTE));
        assert_eq!(e.produced_total(), 45);
        assert_eq!(e.power_demand_w(), 48_000);
        assert_eq!(e.effective_rate_per_min(), 45.0);
    }

    #[test]
    fn furnace_speed_shortens_the_recipe() {
        let mut f = furnace_with(ItemKind::IronOre, 10);
        f.stats.speed_percent = 200; // 1 s par plaque
        run_furnace(&mut f, 20, FULL_POWER);
        assert_eq!(f.output().count(), 1);
        assert_eq!(f.craft_seconds(&furnace_recipes()[0]), 1.0);
    }

    #[test]
    fn no_loss_with_uneven_rates() {
        let mut e = extractor(Purity::Normal);
        e.rate_per_min = 7;
        for minute in 0..10u64 {
            run(
                &mut e,
                minute * u64::from(TICKS_PER_MINUTE),
                u64::from(TICKS_PER_MINUTE),
            );
            e.output_mut().take_all();
        }
        assert_eq!(e.produced_total(), 70);
        // floor(n × r / 1200) à tout instant
        let mut f = extractor(Purity::Normal);
        f.rate_per_min = 7;
        run(&mut f, 0, 1000);
        assert_eq!(f.produced_total(), 1000 * 7 / 1200);
    }

    #[test]
    fn stops_when_full_and_resumes_without_losing_progress() {
        let mut e = extractor(Purity::Pure); // 60/min, sortie de 50
        run(&mut e, 0, u64::from(TICKS_PER_MINUTE));
        assert_eq!(e.output().count(), EXTRACTOR_OUTPUT_CAPACITY);
        assert_eq!(e.state(), MachineState::OutputFull);
        assert!(!e.wants_power(), "plein : ne demande plus de courant");
        let blocked = e.produced_total();

        run(&mut e, 1200, 1200);
        assert_eq!(e.produced_total(), blocked);

        // On vide : la production reprend au même rythme (30 en 30 s à 60/min).
        assert_eq!(e.output_mut().take_all(), 50);
        run(&mut e, 2400, 600);
        assert_eq!(e.state(), MachineState::Active);
        assert_eq!(e.produced_total(), blocked + 30);
    }

    #[test]
    fn deposit_never_runs_out() {
        let mut e = extractor(Purity::Normal);
        let minute = u64::from(TICKS_PER_MINUTE);
        for m in 0..600 {
            run(&mut e, m * minute, minute);
            e.output_mut().take_all();
        }
        assert_eq!(e.produced_total(), 600 * 30);
    }

    #[test]
    fn measured_rate_matches_theory_once_the_window_is_full() {
        let mut e = extractor(Purity::Normal);
        let minute = u64::from(TICKS_PER_MINUTE);
        for m in 0..3 {
            run(&mut e, m * minute, minute);
            e.output_mut().take_all();
        }
        assert!((e.measured_rate_per_min(3 * minute) - 30.0).abs() < 1.01);
    }

    fn furnace_with(kind: ItemKind, count: u32) -> Furnace {
        let mut f = Furnace::default();
        assert_eq!(f.insert(kind, count), count);
        f
    }

    fn run_furnace(f: &mut Furnace, ticks: u32, power: u32) {
        for _ in 0..ticks {
            f.step(power);
        }
    }

    #[test]
    fn furnace_smelts_one_plate_every_two_seconds() {
        let mut f = furnace_with(ItemKind::IronOre, 10);
        run_furnace(&mut f, 39, FULL_POWER);
        assert_eq!(f.output().count(), 0, "pas encore");
        run_furnace(&mut f, 1, FULL_POWER);
        assert_eq!(
            f.output().stack().map(|s| (s.kind, s.count)),
            Some((ItemKind::IronPlate, 1))
        );
        assert_eq!(f.input().count(), 9, "un seul minerai consommé");
        run_furnace(&mut f, 9 * 40 + 100, FULL_POWER);
        assert_eq!((f.input().count(), f.output().count()), (0, 10));
        assert_eq!(f.state(), MachineState::WaitingInput);
        assert!(!f.wants_power());
    }

    #[test]
    fn furnace_recipe_costs_100_kilojoules() {
        assert_eq!(
            furnace_recipes()[0].energy_j(game::active_power_w(BuildingKind::Furnace)),
            100_000
        );
    }

    #[test]
    fn furnace_slows_down_and_stops_with_power() {
        let mut f = furnace_with(ItemKind::CopperOre, 5);
        run_furnace(&mut f, 80, 500); // demi-puissance : 4 s pour une plaque
        assert_eq!(f.output().count(), 1);
        run_furnace(&mut f, 200, 0);
        assert_eq!(f.state(), MachineState::NoPower);
        assert_eq!(f.output().count(), 1);
    }

    #[test]
    fn furnace_rejects_items_without_recipe_or_incompatible_output() {
        let mut f = Furnace::default();
        assert_eq!(
            f.insert(ItemKind::IronPlate, 5),
            0,
            "pas de recette pour une plaque"
        );
        assert_eq!(f.insert(ItemKind::IronOre, 1), 1);
        run_furnace(&mut f, 40, FULL_POWER);
        // La sortie contient des plaques de fer : le cuivre est refusé tant qu'elle n'est pas vidée.
        assert!(!f.accepts(ItemKind::CopperOre));
        f.output_mut().take(1);
        assert!(f.accepts(ItemKind::CopperOre));
    }

    #[test]
    fn loading_from_the_inventory_conserves_items() {
        let mut inventory = Inventory::new(3);
        inventory.add(ItemKind::CopperOre, 80);
        inventory.add(ItemKind::IronOre, 10);
        let mut f = Furnace::default();
        // Le fer passe en premier (ordre des recettes), dans la limite de la place.
        assert_eq!(f.load_from(&mut inventory), Some((ItemKind::IronOre, 10)));
        assert_eq!(inventory.count(ItemKind::IronOre), 0);
        // L'entrée contient du fer : le cuivre n'est pas mélangé.
        assert_eq!(f.load_from(&mut inventory), None);
        assert_eq!(inventory.count(ItemKind::CopperOre), 80);
        assert_eq!(f.input().count(), 10);
    }

    #[test]
    fn furnace_blocks_when_output_is_full() {
        let mut f = furnace_with(ItemKind::IronOre, 50);
        run_furnace(&mut f, 50 * 40 + 10, FULL_POWER);
        assert_eq!(f.output().count(), 50);
        assert_eq!(f.input().count(), 0);
        // Remplir de nouveau l'entrée : la sortie est pleine, le four se bloque.
        assert_eq!(f.insert(ItemKind::IronOre, 3), 0, "sortie pleine : refusé");
    }

    fn run_crafter(a: &mut Crafter, ticks: u32, power: u32) {
        for _ in 0..ticks {
            a.step(power);
        }
    }

    fn crafter(recipe: CraftRecipe) -> Crafter {
        let mut a = Crafter::new(recipe.machine());
        assert!(a.set_recipe(recipe));
        a
    }

    #[test]
    fn assembler_waits_for_a_recipe() {
        let mut a = Crafter::new(CrafterKind::Assembler);
        assert_eq!(
            a.insert(ItemKind::IronPlate, 5),
            0,
            "sans recette, rien n'entre"
        );
        run_crafter(&mut a, 10, FULL_POWER);
        assert_eq!(a.state(), MachineState::NoRecipe);
        assert!(!a.wants_power());
    }

    #[test]
    fn assembler_makes_a_gear_from_two_plates_in_four_seconds() {
        let mut a = crafter(CraftRecipe::Gear);
        assert_eq!(a.insert(ItemKind::CopperPlate, 5), 0, "pas un ingrédient");
        assert_eq!(a.insert(ItemKind::IronPlate, 5), 5);
        run_crafter(&mut a, 79, FULL_POWER);
        assert_eq!(a.output().count(), 0, "pas encore");
        assert_eq!(a.input(0).unwrap().count(), 5, "rien consommé avant la fin");
        run_crafter(&mut a, 1, FULL_POWER);
        assert_eq!(
            a.output().stack().map(|s| (s.kind, s.count)),
            Some((ItemKind::IronGear, 1))
        );
        assert_eq!(a.input(0).unwrap().count(), 3);
        // Une plaque restante ne suffit pas : l'assembleur attend sans consommer.
        run_crafter(&mut a, 200, FULL_POWER);
        assert_eq!((a.input(0).unwrap().count(), a.output().count()), (1, 2));
        assert_eq!(a.state(), MachineState::WaitingInput);
        assert!(!a.wants_power());
    }

    #[test]
    fn assembler_needs_every_ingredient_of_a_circuit() {
        let mut a = crafter(CraftRecipe::Circuit);
        // Chaque ingrédient va dans son entrée, quel que soit l'ordre d'arrivée.
        assert_eq!(a.insert(ItemKind::CopperWire, 6), 6);
        assert_eq!(a.input(1).unwrap().kind(), Some(ItemKind::CopperWire));
        run_crafter(&mut a, 100, FULL_POWER);
        assert_eq!(a.state(), MachineState::WaitingInput, "il manque le fer");
        assert_eq!(a.insert(ItemKind::IronPlate, 1), 1);
        assert_eq!(a.input(0).unwrap().kind(), Some(ItemKind::IronPlate));
        run_crafter(&mut a, 60, FULL_POWER);
        assert_eq!(a.output().count(), 1);
        assert_eq!(a.input(0).unwrap().count(), 0);
        assert_eq!(a.input(1).unwrap().count(), 3);
    }

    #[test]
    fn motor_uses_the_three_inputs_of_the_assembler() {
        let mut a = crafter(CraftRecipe::Motor);
        assert_eq!(CrafterKind::Assembler.inputs(), 3);
        a.insert(ItemKind::CopperWire, 8);
        a.insert(ItemKind::IronRod, 4);
        run_crafter(&mut a, 200, FULL_POWER);
        assert_eq!(
            a.state(),
            MachineState::WaitingInput,
            "il manque l'engrenage"
        );
        a.insert(ItemKind::IronGear, 2);
        run_crafter(&mut a, 2 * 120, FULL_POWER);
        assert_eq!(
            a.output().stack().map(|s| (s.kind, s.count)),
            Some((ItemKind::ElectricMotor, 2))
        );
        assert!(
            (0..3).all(|i| a.input(i).unwrap().count() == 0),
            "tout consommé"
        );
    }

    #[test]
    fn mill_draws_two_wires_per_plate() {
        let mut a = crafter(CraftRecipe::Wire);
        a.insert(ItemKind::CopperPlate, 30);
        // 30 plaques/min (un four) donnent 60 fils/min : de quoi nourrir 20 circuits/min.
        run_crafter(&mut a, TICKS_PER_MINUTE / 2, FULL_POWER);
        assert_eq!(a.output().count(), 30, "15 plaques en 30 s");
        assert_eq!(a.input(0).unwrap().count(), 15);
        assert_eq!(a.power_demand_w(), CrafterKind::Mill.power_w());
    }

    #[test]
    fn crushing_doubles_the_plates_per_ore() {
        let mut crusher = crafter(CraftRecipe::CrushIron);
        crusher.insert(ItemKind::IronOre, 30);
        // Un broyeur suit un extracteur normal : 30 minerais/min → 60 broyés/min.
        run_crafter(&mut crusher, TICKS_PER_MINUTE / 2, FULL_POWER);
        assert_eq!(crusher.output().count(), 30);
        assert_eq!(crusher.input(0).unwrap().count(), 15);

        // Le minerai broyé fond en 1 s : un four suit le broyeur.
        let mut f = furnace_with(ItemKind::CrushedIronOre, 30);
        run_furnace(&mut f, 30 * TICK_RATE_HZ, FULL_POWER);
        assert_eq!(
            f.output().stack().map(|s| (s.kind, s.count)),
            Some((ItemKind::IronPlate, 30))
        );
    }

    #[test]
    fn crafter_stops_when_output_cannot_take_a_whole_batch() {
        let mut a = crafter(CraftRecipe::Wire);
        a.insert(ItemKind::CopperPlate, 50);
        run_crafter(&mut a, 25 * 40 + 10, FULL_POWER);
        assert_eq!(a.output().count(), 50);
        assert_eq!(a.input(0).unwrap().count(), 25);
        // 49 fils en sortie : la place restante (1) ne suffit pas pour 2 fils.
        a.output_mut().take(1);
        run_crafter(&mut a, 100, FULL_POWER);
        assert_eq!(a.state(), MachineState::OutputFull);
        assert_eq!(a.output().count(), 49);
        assert_eq!(a.input(0).unwrap().count(), 25, "rien consommé");
    }

    #[test]
    fn recipe_changes_only_when_empty_and_on_the_right_machine() {
        let mut a = crafter(CraftRecipe::Gear);
        a.insert(ItemKind::IronPlate, 3);
        assert!(!a.set_recipe(CraftRecipe::Circuit), "des plaques attendent");
        assert_eq!(a.recipe(), Some(CraftRecipe::Gear));
        a.input_mut(0).unwrap().take(3);
        assert!(
            !a.set_recipe(CraftRecipe::Wire),
            "le fil se fait au laminoir"
        );
        assert!(a.set_recipe(CraftRecipe::Circuit));
        assert_eq!(a.recipe(), Some(CraftRecipe::Circuit));
        assert_eq!(a.progress_fraction(), 0.0);
    }

    #[test]
    fn assembler_loads_ingredients_from_the_inventory() {
        let mut inventory = Inventory::new(4);
        inventory.add(ItemKind::IronPlate, 80);
        inventory.add(ItemKind::CopperWire, 10);
        inventory.add(ItemKind::CopperOre, 10);
        let mut a = crafter(CraftRecipe::Circuit);
        let moved = a.load_from(&mut inventory);
        assert_eq!(
            moved,
            vec![(ItemKind::IronPlate, 50), (ItemKind::CopperWire, 10)]
        );
        assert_eq!(inventory.count(ItemKind::IronPlate), 30);
        assert_eq!(inventory.count(ItemKind::CopperWire), 0);
        assert_eq!(
            inventory.count(ItemKind::CopperOre),
            10,
            "pas un ingrédient"
        );
    }

    #[test]
    fn assembler_speeds_up_with_modules_and_slows_down_with_power() {
        let mut a = crafter(CraftRecipe::Gear);
        a.stats.speed_percent = 200;
        a.insert(ItemKind::IronPlate, 10);
        run_crafter(&mut a, 40, FULL_POWER);
        assert_eq!(a.output().count(), 1, "×2 : 2 s par engrenage");
        a.stats.speed_percent = 100;
        run_crafter(&mut a, 80, 500);
        assert_eq!(a.output().count(), 1, "demi-puissance : 8 s");
        run_crafter(&mut a, 80, 500);
        assert_eq!(a.output().count(), 2);
    }

    #[test]
    fn every_recipe_fits_its_machine() {
        for recipe in CraftRecipe::all() {
            let inputs = recipe.inputs();
            assert!(inputs.len() <= recipe.machine().inputs());
            assert!(!inputs.is_empty() || !recipe.fluid_inputs().is_empty());
            assert!(recipe.machine().inputs() <= CRAFTER_MAX_INPUTS);
            assert!(recipe.fluid_inputs().len() <= recipe.machine().fluid_inputs());
            assert!(recipe.machine().fluid_inputs() <= CRAFTER_MAX_FLUID_INPUTS);
            for (i, (kind, count)) in inputs.iter().enumerate() {
                assert!(*count <= CRAFTER_SLOT_CAPACITY);
                assert!(
                    inputs[i + 1..].iter().all(|(k, _)| k != kind),
                    "{recipe:?} : un ingrédient par entrée"
                );
            }
            if let Some(tool) = recipe.tool() {
                assert!(
                    inputs.iter().all(|&(k, _)| k != tool),
                    "{recipe:?} : gabarit à part"
                );
            }
            match recipe.output() {
                Product::Item(_, n) => assert!(n <= CRAFTER_SLOT_CAPACITY),
                Product::Fluid(_, n) => {
                    assert!(n <= crate::simulation::fluids::MACHINE_TANK_CAPACITY)
                }
            }
        }
        assert_eq!(
            CraftRecipe::all().count(),
            CrafterKind::ALL
                .iter()
                .map(|k| k.recipes().count())
                .sum::<usize>()
        );
        assert_eq!(CrafterKind::Crusher.inputs(), 1);
        assert_eq!(CrafterKind::Mill.inputs(), 1);
    }

    #[test]
    fn a_tool_is_needed_but_never_consumed() {
        let recipe = CraftRecipe::from_id("MakeSiliconBoule").expect("recette à gabarit");
        let crucible = ItemKind::from_id("CeramicCrucible").unwrap();
        let silicon = ItemKind::from_id("ElectronicSilicon").unwrap();
        assert_eq!(recipe.tool(), Some(crucible));
        assert_eq!(recipe.machine(), CrafterKind::Cleanroom);
        let mut a = crafter(recipe);
        assert_eq!(a.insert(silicon, 8), 8);
        run_crafter(&mut a, recipe.duration_ticks() * 2, FULL_POWER);
        assert_eq!(
            a.state(),
            MachineState::WaitingInput,
            "pas de gabarit, pas de fabrication"
        );
        assert!(!a.wants_power());

        assert_eq!(a.input_space_for(crucible), 1);
        assert_eq!(a.insert(crucible, 2), 1, "un seul gabarit");
        assert_eq!(a.insert(crucible, 1), 0, "logement occupé");
        run_crafter(&mut a, recipe.duration_ticks() * 2, FULL_POWER);
        assert_eq!(a.crafted_total(), 2);
        assert_eq!(a.input(0).unwrap().count(), 0, "silicium consommé");
        assert_eq!(
            a.input(CRAFTER_TOOL_SLOT).unwrap().count(),
            1,
            "gabarit gardé"
        );

        // Il reste dans la machine : elle n'est pas vide, la recette ne change pas encore.
        a.output_mut().take(50);
        assert!(!a.is_empty());
        assert!(!a.set_recipe(recipe));
        assert_eq!(a.input_mut(CRAFTER_TOOL_SLOT).unwrap().take(1), 1);
        assert!(a.is_empty());
    }

    /// Un assembleur sauvegardé avant le broyeur : deux entrées et pas de `kind`.
    const OLD_ASSEMBLER: &str = "(enabled:true,stats:(speed_percent:100,power_percent:100),recipe:Some(Circuit),inputs:((stack:Some((kind:IronPlate,count:4)),capacity:50),(stack:Some((kind:CopperWire,count:7)),capacity:50)),output:(stack:None,capacity:50),progress:0,state:NoRecipe,crafted_total:0)";

    #[test]
    fn assemblers_saved_with_two_inputs_still_load() {
        let a: Crafter = ron::from_str(OLD_ASSEMBLER).unwrap();
        assert_eq!(a.kind(), CrafterKind::Assembler);
        assert_eq!(a.recipe(), Some(CraftRecipe::Circuit));
        assert_eq!(a.input(1).unwrap().count(), 7);
        assert_eq!(a.input(2).unwrap().count(), 0);
        assert_eq!(a.input(2).unwrap().capacity(), CRAFTER_SLOT_CAPACITY);
        assert_eq!(
            a.input(CRAFTER_TOOL_SLOT).unwrap().capacity(),
            1,
            "logement de gabarit"
        );
        // Et l'aller-retour garde tout.
        let again: Crafter = ron::from_str(&ron::ser::to_string(&a).unwrap()).unwrap();
        assert_eq!(again.input(0).unwrap().count(), 4);
    }

    #[test]
    fn an_old_wire_assembler_loses_its_recipe_but_keeps_its_plates() {
        let text = OLD_ASSEMBLER
            .replace("Some(Circuit)", "Some(Wire)")
            .replace("kind:IronPlate", "kind:CopperPlate");
        let mut a: Crafter = ron::from_str(&text).unwrap();
        assert_eq!(a.drop_foreign_recipe(), Some(CraftRecipe::Wire));
        assert_eq!(a.recipe(), None);
        assert_eq!(a.input(0).unwrap().count(), 4, "rien ne disparaît");
        assert_eq!(a.drop_foreign_recipe(), None);
    }

    #[test]
    fn workbench_exposes_only_unlocked_solid_hand_craftable_recipes() {
        let mut deliveries = crate::simulation::hub::Deliveries::default();
        let starter = hand_craftable_recipes(&deliveries, false);
        // Au départ : uniquement la fonte des minerais bruts, aucune recette verrouillée.
        assert!(
            starter
                .iter()
                .all(|r| matches!(r.id, HandRecipeId::Smelt(_)))
        );
        assert!(starter.iter().any(|r| r.output.0 == ItemKind::IronPlate));

        // Débloquer Cartographie + Laminage ouvre les recettes du laminoir à l'établi.
        deliveries.record(ItemKind::IronOre, 5, 0);
        deliveries.record(ItemKind::CopperPlate, 40, 0);
        let after_mill = hand_craftable_recipes(&deliveries, false);
        assert!(
            after_mill
                .iter()
                .any(|r| r.id == HandRecipeId::Craft(CraftRecipe::Wire))
        );
        assert!(
            after_mill
                .iter()
                .any(|r| r.id == HandRecipeId::Craft(CraftRecipe::IronRod))
        );
        assert!(
            !after_mill
                .iter()
                .any(|r| r.id == HandRecipeId::Craft(CraftRecipe::Gear))
        );

        // Même en créatif, aucune recette à fluide, gabarit, pétrole brut ou atelier lourd.
        let creative = hand_craftable_recipes(&deliveries, true);
        assert!(
            !creative
                .iter()
                .any(|r| r.inputs.iter().any(|&(k, _)| k == ItemKind::CrudeOil))
        );
        assert!(
            !creative
                .iter()
                .any(|r| r.id == HandRecipeId::Craft(CraftRecipe::CrushIron))
        );
    }

    #[test]
    fn workbench_crafting_is_atomic_and_handles_full_inventory() {
        let deliveries = crate::simulation::hub::Deliveries::default();
        let iron_plate = hand_craftable_recipes(&deliveries, false)
            .into_iter()
            .find(|r| r.output.0 == ItemKind::IronPlate)
            .expect("plaque de fer à l'établi");
        let mut inv = Inventory::new(1);
        assert!(try_hand_craft(&iron_plate, &mut inv).is_err());

        // 1 minerai dans une seule case : le consommer libère la case pour la plaque !
        inv.add(ItemKind::IronOre, 1);
        assert!(try_hand_craft(&iron_plate, &mut inv).is_ok());
        assert_eq!(inv.count(ItemKind::IronOre), 0);
        assert_eq!(inv.count(ItemKind::IronPlate), 1);

        // 2 minerais dans 1 seule case : consommer 1 laisse 1 minerai, donc pas de place pour la plaque.
        let mut tight = Inventory::new(1);
        tight.add(ItemKind::IronOre, 2);
        assert!(try_hand_craft(&iron_plate, &mut tight).is_err());
        assert_eq!(tight.count(ItemKind::IronOre), 2, "aucune perte si plein");
    }
}
