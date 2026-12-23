//! Construction : outil choisi dans le menu (B), fantôme, rotation (R), pose (clic gauche),
//! démontage (clic droit). Affiche aussi les bâtiments, leurs voyants, les câbles et les
//! convoyeurs avec les objets qu'ils transportent.
//!
//! Les règles sont dans `placement.rs` (Rust pur) ; ce module ne fait qu'afficher et
//! relier les entrées du joueur à la simulation. Pose gratuite en V0 (mode créatif).

pub mod placement;

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::input::keyboard::Key;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::cinema::HudRoot;
use bevy::world_serialization::WorldInstanceReady;

use crate::app::PlayState;
use crate::catalog;
use crate::game::GameSession;
use crate::game::{Screen, WorldSetup, reset};
use crate::interaction::{Aim, Target, update_target};
use crate::inventory::ItemKind;
use crate::player::PlayerInventory;
use crate::player::{PLAYER_RADIUS, Player};
use crate::settings::Settings;
use crate::simulation::Simulation;
use crate::simulation::energy::{GENERATOR_POWER_W, POLE_RANGE_M};
use crate::simulation::fluids::{FluidKind, FluidPort, PIPE_MAX_LENGTH_M, PIPES_PER_PORT};
use crate::simulation::generators::GeneratorKind;
use crate::simulation::logistics::{
    CONVEYOR_MAX_LENGTH_M, CONVEYOR_SPEED_MPS, conveyor_max_rate_per_min,
};
use crate::simulation::modules::ModuleKind;
use crate::simulation::production::{
    CraftRecipe, CrafterKind, MachineState, extractor_rate_per_min,
};
use crate::simulation::sim_world::{BuildingId, BuildingKind, Machine, STORAGE_SLOTS, SimWorld};
use crate::simulation::tech::{
    self, Cost, Unlock, building_cost, conveyor_cost, describe, is_unlocked, module_cost,
    pipe_cost, technology_for_unlock,
};
use crate::sound::{PlaySound, SoundCue};
use crate::world::daynight::{Daylight, DaylightSet};
use crate::world::sky::GLOW;
use crate::world::{Deposits, Plants, Rocks, Terrain};
use placement::{
    ConveyorPreview, MODULE_HALF, ModulePreview, PipePreview, PlacedBuilding, PlacedBuildings,
    PlacementContext, PlacementPreview, dims, preview, preview_conveyor, preview_module,
    preview_pipe,
};

/// Onglets du menu de construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuildCategory {
    #[default]
    Production,
    Energy,
    Logistics,
    Modules,
    /// Fondations, murs, escaliers… : rien encore, l'onglet les attend.
    Foundations,
    Fluids,
}

impl BuildCategory {
    pub const ALL: [BuildCategory; 6] = [
        BuildCategory::Production,
        BuildCategory::Energy,
        BuildCategory::Logistics,
        BuildCategory::Fluids,
        BuildCategory::Modules,
        BuildCategory::Foundations,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BuildCategory::Production => "Production",
            BuildCategory::Energy => "Énergie",
            BuildCategory::Logistics => "Logistique",
            BuildCategory::Modules => "Modules",
            BuildCategory::Foundations => "Fondations",
            BuildCategory::Fluids => "Fluides",
        }
    }
}

/// Outil de construction choisi dans le menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildTool {
    Building(BuildingKind),
    Conveyor,
    /// Conduite de fluide, d'une prise à une autre.
    Pipe,
    Module(ModuleKind),
}

impl BuildTool {
    /// Ordre d'affichage dans le menu de construction (regroupé par onglet).
    pub const ALL: [BuildTool; 38] = [
        BuildTool::Building(BuildingKind::Workbench),
        BuildTool::Building(BuildingKind::Extractor),
        BuildTool::Building(BuildingKind::SurveyStation),
        BuildTool::Building(BuildingKind::Furnace),
        BuildTool::Building(BuildingKind::Mill),
        BuildTool::Building(BuildingKind::Assembler),
        BuildTool::Building(BuildingKind::Crusher),
        BuildTool::Building(BuildingKind::Press),
        BuildTool::Building(BuildingKind::Lathe),
        BuildTool::Building(BuildingKind::Foundry),
        BuildTool::Building(BuildingKind::Winder),
        BuildTool::Building(BuildingKind::Kiln),
        BuildTool::Building(BuildingKind::ProcessPlant),
        BuildTool::Building(BuildingKind::Refinery),
        BuildTool::Building(BuildingKind::ElectrolysisCell),
        BuildTool::Building(BuildingKind::Bench),
        BuildTool::Building(BuildingKind::Autoclave),
        BuildTool::Building(BuildingKind::Cleanroom),
        BuildTool::Building(BuildingKind::Hangar),
        BuildTool::Building(BuildingKind::BiomassBurner),
        BuildTool::Building(BuildingKind::CoalGenerator),
        BuildTool::Building(BuildingKind::AccumulatorBank),
        BuildTool::Building(BuildingKind::Pole),
        BuildTool::Building(BuildingKind::Generator),
        BuildTool::Conveyor,
        BuildTool::Building(BuildingKind::Splitter),
        BuildTool::Building(BuildingKind::SmartSplitter),
        BuildTool::Building(BuildingKind::Merger),
        BuildTool::Building(BuildingKind::Storage),
        BuildTool::Building(BuildingKind::Hub),
        BuildTool::Building(BuildingKind::WaterIntake),
        BuildTool::Building(BuildingKind::AirIntake),
        BuildTool::Building(BuildingKind::HeliumWell),
        BuildTool::Pipe,
        BuildTool::Building(BuildingKind::FluidReservoir),
        BuildTool::Module(ModuleKind::Speed),
        BuildTool::Module(ModuleKind::Efficiency),
        BuildTool::Building(BuildingKind::Foundation),
    ];

    /// Onglet du menu de construction.
    pub fn category(self) -> BuildCategory {
        match self {
            BuildTool::Building(kind) => match kind {
                BuildingKind::Workbench
                | BuildingKind::Extractor
                | BuildingKind::SurveyStation
                | BuildingKind::Furnace
                | BuildingKind::Mill
                | BuildingKind::Assembler
                | BuildingKind::Crusher
                | BuildingKind::Press
                | BuildingKind::Lathe
                | BuildingKind::Foundry
                | BuildingKind::Winder
                | BuildingKind::Kiln
                | BuildingKind::ProcessPlant
                | BuildingKind::Refinery
                | BuildingKind::ElectrolysisCell
                | BuildingKind::Bench
                | BuildingKind::Autoclave
                | BuildingKind::Cleanroom
                | BuildingKind::Hangar => BuildCategory::Production,
                BuildingKind::WaterIntake
                | BuildingKind::AirIntake
                | BuildingKind::HeliumWell
                | BuildingKind::FluidReservoir => BuildCategory::Fluids,
                BuildingKind::BiomassBurner
                | BuildingKind::CoalGenerator
                | BuildingKind::AccumulatorBank
                | BuildingKind::Generator
                | BuildingKind::Pole => BuildCategory::Energy,
                BuildingKind::Storage
                | BuildingKind::Hub
                | BuildingKind::Splitter
                | BuildingKind::SmartSplitter
                | BuildingKind::Merger => BuildCategory::Logistics,
                BuildingKind::Foundation => BuildCategory::Foundations,
            },
            BuildTool::Conveyor => BuildCategory::Logistics,
            BuildTool::Pipe => BuildCategory::Fluids,
            BuildTool::Module(_) => BuildCategory::Modules,
        }
    }

    /// Technologie qui doit débloquer cet outil.
    pub fn unlock(self) -> Unlock {
        match self {
            BuildTool::Building(kind) => Unlock::Building(kind),
            BuildTool::Conveyor => Unlock::Conveyor,
            BuildTool::Pipe => Unlock::Pipe,
            BuildTool::Module(kind) => Unlock::Module(kind),
        }
    }

    /// Coût affiché dans le menu (convoyeur : par tranche de 2 m).
    pub fn cost_label(self) -> String {
        match self {
            BuildTool::Building(kind) => describe(&building_cost(kind)),
            BuildTool::Conveyor => "1 plaque de fer par 2 m".into(),
            BuildTool::Pipe => format!(
                "{} par {} m",
                describe(catalog::game::pipe_cost()),
                catalog::game::pipe_segment_m()
            ),
            BuildTool::Module(kind) => describe(&module_cost(kind)),
        }
    }

    /// Prix d'une pose (convoyeur et conduite : d'une tranche).
    pub fn unit_cost(self) -> Cost {
        match self {
            BuildTool::Building(kind) => building_cost(kind),
            BuildTool::Conveyor => conveyor_cost(tech::CONVEYOR_METERS_PER_PLATE),
            BuildTool::Pipe => pipe_cost(catalog::game::pipe_segment_m() as f32),
            BuildTool::Module(kind) => module_cost(kind),
        }
    }

    /// Raison pour laquelle l'outil est verrouillé, `None` s'il est disponible.
    pub fn locked_reason(self, sim: &Simulation, creative: bool) -> Option<String> {
        let unlock = self.unlock();
        if is_unlocked(unlock, sim.world.deliveries(), creative) {
            return None;
        }
        if tech::creative_only(unlock) {
            return Some("réservé au mode créatif".to_string());
        }
        let Some(id) = technology_for_unlock(unlock) else {
            return Some("verrouillé : technologie inconnue".to_string());
        };
        let technology = tech::technology(id);
        let deliveries = sim.world.deliveries();
        let needs: Vec<String> = tech::requirements(id)
            .into_iter()
            .filter_map(|r| {
                let missing = r.amount.saturating_sub(r.delivered(deliveries));
                (missing > 0).then(|| r.quantity(missing))
            })
            .collect();
        let parents: Vec<&str> = technology
            .parents
            .iter()
            .filter(|&&p| !tech::is_researched(p, deliveries, creative))
            .map(|&p| tech::technology(p).name.as_str())
            .collect();
        let mut reasons = Vec::new();
        if !parents.is_empty() {
            reasons.push(format!("prérequis : {}", parents.join(" + ")));
        }
        if !needs.is_empty() {
            reasons.push(format!("livrer {}", needs.join(" et ")));
        }
        Some(format!(
            "verrouillé : « {} » ({})",
            technology.name,
            reasons.join(" · ")
        ))
    }

    pub fn name(self) -> &'static str {
        match self {
            BuildTool::Building(kind) => kind.name(),
            BuildTool::Conveyor => "Convoyeur",
            BuildTool::Pipe => "Conduite",
            BuildTool::Module(kind) => kind.name(),
        }
    }

    /// Ligne de caractéristiques (énergie, débit…) pour le menu.
    pub fn stats(self) -> String {
        match self {
            BuildTool::Building(BuildingKind::Extractor) => format!(
                "{} kW · 15 à 60 /min selon la pureté",
                catalog::game::active_power_w(BuildingKind::Extractor) / 1000
            ),
            BuildTool::Building(BuildingKind::Generator) => {
                format!("+{} kW · sans combustible", GENERATOR_POWER_W / 1000)
            }
            BuildTool::Building(BuildingKind::BiomassBurner) => format!(
                "+{} kW · 1 biomasse / 20 s à fond",
                GeneratorKind::Biomass.power_w() / 1000
            ),
            BuildTool::Building(BuildingKind::CoalGenerator) => format!(
                "+{} kW · 1 charbon / 20 s à fond · eau",
                GeneratorKind::Coal.power_w() / 1000
            ),
            BuildTool::Building(BuildingKind::Furnace) => {
                format!(
                    "{} kW · 1 plaque / 2 s (1 s broyé)",
                    catalog::game::active_power_w(BuildingKind::Furnace) / 1000
                )
            }
            BuildTool::Building(BuildingKind::Assembler) => {
                format!("{} kW · 3 entrées", CrafterKind::Assembler.power_w() / 1000)
            }
            BuildTool::Building(BuildingKind::Crusher) => {
                format!(
                    "{} kW · 1 minerai → 2 broyés",
                    CrafterKind::Crusher.power_w() / 1000
                )
            }
            BuildTool::Building(BuildingKind::Mill) => {
                format!(
                    "{} kW · 1 plaque → 2 fils ou tiges",
                    CrafterKind::Mill.power_w() / 1000
                )
            }
            BuildTool::Building(
                kind @ (BuildingKind::Press
                | BuildingKind::Lathe
                | BuildingKind::Foundry
                | BuildingKind::Winder
                | BuildingKind::Kiln
                | BuildingKind::ProcessPlant
                | BuildingKind::Refinery
                | BuildingKind::ElectrolysisCell
                | BuildingKind::Bench
                | BuildingKind::Autoclave
                | BuildingKind::Cleanroom
                | BuildingKind::Hangar),
            ) => {
                let plural = |n: u8| if n > 1 { "s" } else { "" };
                let (inputs, fluids) = (kind.input_ports(), kind.fluid_ports());
                format!(
                    "{} kW · {inputs} entrée{}{} (recette au choix)",
                    catalog::game::active_power_w(kind) / 1000,
                    plural(inputs),
                    if fluids > 0 {
                        format!(" · {fluids} prise{} de fluide", plural(fluids))
                    } else {
                        String::new()
                    }
                )
            }
            BuildTool::Building(
                kind @ (BuildingKind::WaterIntake
                | BuildingKind::AirIntake
                | BuildingKind::HeliumWell),
            ) => {
                let source = kind.fluid_source().expect("pompe");
                format!(
                    "{} kW · {} {}/min de {}",
                    catalog::game::active_power_w(kind) / 1000,
                    source.rate_per_min(),
                    source.fluid().unit(),
                    source.fluid().name()
                )
            }
            BuildTool::Building(BuildingKind::FluidReservoir) => format!(
                "{} L ou Nm³ · un seul fluide · sans énergie",
                catalog::game::reservoir_capacity()
            ),
            BuildTool::Pipe => {
                format!("{PIPE_MAX_LENGTH_M:.0} m max · {PIPES_PER_PORT} conduites par prise")
            }
            BuildTool::Building(BuildingKind::Storage) => format!("{STORAGE_SLOTS} cases"),
            BuildTool::Building(BuildingKind::Foundation) => {
                "dalle 4 × 4 m · empilable par 1 m".to_string()
            }
            BuildTool::Building(BuildingKind::Workbench) => {
                "sans énergie · fabrication manuelle".to_string()
            }
            BuildTool::Building(BuildingKind::SurveyStation) => format!(
                "{} kW en relevé · rayon {} m · {:.0} s",
                catalog::game::active_power_w(BuildingKind::SurveyStation) / 1000,
                catalog::game::survey_radius_m(),
                catalog::game::survey_scan_ticks() as f32
                    / crate::simulation::clock::TICK_RATE_HZ as f32
            ),
            BuildTool::Building(BuildingKind::AccumulatorBank) => format!(
                "{:.1} MJ · ±{} kW",
                catalog::game::accumulator_capacity_j() as f64 / 1_000_000.0,
                catalog::game::accumulator_charge_limit_w() / 1000
            ),
            BuildTool::Building(BuildingKind::Splitter) => {
                "1 entrée → 3 sorties, à tour de rôle".to_string()
            }
            BuildTool::Building(BuildingKind::SmartSplitter) => {
                "1 entrée → 3 sorties filtrables + trop-plein".to_string()
            }
            BuildTool::Building(BuildingKind::Merger) => {
                "3 entrées → 1 sortie, à tour de rôle".to_string()
            }
            BuildTool::Building(BuildingKind::Pole) => format!("portée {POLE_RANGE_M:.0} m"),
            BuildTool::Building(BuildingKind::Hub) => "accepte tout · recherches".to_string(),
            BuildTool::Conveyor => format!(
                "{}/min max · {CONVEYOR_MAX_LENGTH_M:.0} m max",
                conveyor_max_rate_per_min()
            ),
            BuildTool::Module(kind) => format!(
                "vitesse {:+} % · consommation {:+} %",
                kind.speed_bonus(),
                kind.power_bonus()
            ),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            BuildTool::Building(BuildingKind::Extractor) => {
                "Se pose sur un gisement et en extrait le minerai, sans fin."
            }
            BuildTool::Building(BuildingKind::Generator) => {
                "Mode créatif : alimente les machines reliées par des poteaux, sans rien brûler."
            }
            BuildTool::Building(BuildingKind::BiomassBurner) => {
                "Brûle la biomasse des arbres et buissons (clic gauche pour récolter). Entrée à l'arrière."
            }
            BuildTool::Building(BuildingKind::CoalGenerator) => {
                "Brûle du charbon avec l'eau qu'elle pompe : au bord de l'eau, dos à la mer. Charbon par l'avant."
            }
            BuildTool::Building(BuildingKind::Furnace) => {
                "Fond le minerai en plaques. Entrée à l'arrière, sortie à l'avant."
            }
            BuildTool::Building(BuildingKind::Assembler) => {
                "Assemble pièces, moteurs et circuits (recette au choix, E). Trois entrées à l'arrière."
            }
            BuildTool::Building(BuildingKind::Crusher) => {
                "Broie le minerai : le minerai broyé fond deux fois plus vite et donne deux fois plus de plaques."
            }
            BuildTool::Building(BuildingKind::Mill) => {
                "Lamine le fer en tiges et tréfile le cuivre en fils (recette au choix, E)."
            }
            BuildTool::Building(
                kind @ (BuildingKind::Press
                | BuildingKind::Lathe
                | BuildingKind::Foundry
                | BuildingKind::Winder
                | BuildingKind::Kiln
                | BuildingKind::ProcessPlant
                | BuildingKind::Refinery
                | BuildingKind::ElectrolysisCell
                | BuildingKind::Bench
                | BuildingKind::Autoclave
                | BuildingKind::Cleanroom
                | BuildingKind::Hangar
                | BuildingKind::AirIntake
                | BuildingKind::HeliumWell
                | BuildingKind::FluidReservoir
                | BuildingKind::SurveyStation
                | BuildingKind::AccumulatorBank),
            ) => catalog::game::building_role(kind),
            BuildTool::Building(BuildingKind::WaterIntake) => {
                "Pompe l'eau douce : au bord de l'eau (mer ou lac), dos à l'eau. Sortie à l'avant (bloc vert)."
            }
            BuildTool::Pipe => {
                "Relie deux prises de fluide (blocs verts). Deux clics. Tout ce qui est relié forme un réseau qui ne transporte qu'un fluide."
            }
            BuildTool::Building(BuildingKind::Storage) => {
                "Stocke tout ce qu'on lui apporte. Entrée à l'arrière, sortie à l'avant."
            }
            BuildTool::Building(BuildingKind::Workbench) => {
                "Permet de fabriquer à la main (E) les recettes solides déjà débloquées."
            }
            BuildTool::Building(BuildingKind::Splitter) => {
                "Partage un tapis entre jusqu'à trois : sorties devant et sur les côtés. Une sortie bloquée est sautée."
            }
            BuildTool::Building(BuildingKind::SmartSplitter) => {
                "Trie les objets par sortie (filtre dédié, tout, trop-plein ou aucun). Réglage via E."
            }
            BuildTool::Building(BuildingKind::Merger) => {
                "Réunit jusqu'à trois tapis en un : entrées derrière et sur les côtés, sortie devant."
            }
            BuildTool::Building(BuildingKind::Foundation) => {
                "Sol plat aligné sur une grille de 4 m : vise un bord pour prolonger, le dessus pour empiler. Les bâtiments s'y posent à plat."
            }
            BuildTool::Building(BuildingKind::Pole) => {
                "Relie au réseau tout bâtiment à portée, et les autres poteaux."
            }
            BuildTool::Building(BuildingKind::Hub) => {
                "Reçoit les livraisons (entrée à l'arrière), qui terminent les recherches."
            }
            BuildTool::Conveyor => {
                "Relie une sortie (bloc jaune) à une entrée (bloc bleu). Deux clics."
            }
            BuildTool::Module(ModuleKind::Speed) => {
                "Se fixe sur le toit d'une machine de production : plus rapide, plus gourmand."
            }
            BuildTool::Module(ModuleKind::Efficiency) => {
                "Se fixe sur le toit d'une machine de production : consomme moins."
            }
        }
    }
}

#[derive(Resource, Debug)]
pub struct BuildMode {
    pub active: bool,
    pub tool: BuildTool,
    /// Orientation du prochain bâtiment, en quarts de tour.
    pub rotation: u8,
    /// Convoyeur en cours de pose : bâtiment de départ déjà choisi.
    pub conveyor_from: Option<BuildingId>,
    /// Conduite en cours de pose : prise de départ déjà choisie.
    pub pipe_from: Option<FluidPort>,
    /// Recette reprise à la pipette : la machine posée la reçoit.
    pub recipe: Option<CraftRecipe>,
}

impl Default for BuildMode {
    fn default() -> Self {
        Self {
            active: false,
            tool: BuildTool::Building(BuildingKind::Extractor),
            rotation: 0,
            conveyor_from: None,
            pipe_from: None,
            recipe: None,
        }
    }
}

impl BuildMode {
    /// Passe en mode pose avec l'outil choisi.
    pub fn select(&mut self, tool: BuildTool) {
        self.active = true;
        self.tool = tool;
        self.conveyor_from = None;
        self.pipe_from = None;
        self.recipe = None;
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.conveyor_from = None;
        self.pipe_from = None;
    }
}

/// La scène de démonstration est-elle demandée au lancement (`--demo`) ?
#[derive(Resource, Debug, Default)]
pub struct DemoRequested(pub bool);

/// L'usine vitrine est-elle demandée au lancement (`--showcase`), et avec quel
/// approvisionnement ?
#[derive(Resource, Debug, Default)]
pub struct ShowcaseRequested(pub Option<crate::showcase::Supply>);

/// Point de vue sur l'usine vitrine construite : (œil, centre visé). Le joueur y apparaît
/// en vol, et les captures `--screenshot` visent le centre.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ShowcaseView(pub Option<(Vec3, Vec3)>);

/// Bâtiments posés (données de jeu) et leurs entités d'affichage.
#[derive(Resource, Debug, Default)]
pub struct Buildings(pub PlacedBuildings);

#[derive(Resource, Debug, Default)]
struct BuildingEntities(HashMap<BuildingId, Entity>);

/// Faut-il charger (`Some(true)`) ou décharger (`Some(false)`) l'affichage d'un bâtiment
/// à cette distance horizontale du joueur ? `None` : ne rien changer.
/// `load_m` / `unload_m` : distances réglées dans les options (150 / 170 m par défaut).
pub fn visibility_change(distance: f32, loaded: bool, load_m: f32, unload_m: f32) -> Option<bool> {
    match (loaded, distance) {
        (false, d) if d <= load_m => Some(true),
        (true, d) if d > unload_m => Some(false),
        _ => None,
    }
}

/// Bilan de l'affichage : seuls les bâtiments proches ont des entités, la simulation
/// continue pour tous (M6).
#[derive(Resource, Debug, Default)]
pub struct StreamStats {
    pub loaded: usize,
    pub total: usize,
    /// Incrémenté à chaque chargement / déchargement (pour redessiner les câbles).
    version: u64,
}

/// Aperçu de pose courant (pour le fantôme et le bandeau d'aide).
#[derive(Resource, Debug, Default)]
pub struct Preview {
    pub building: Option<PlacementPreview>,
    pub conveyor: Option<ConveyorPreview>,
    pub pipe: Option<PipePreview>,
    /// Conduite : prise de départ visée, avant le premier clic.
    pub pipe_hover: Option<FluidPort>,
    pub module: Option<ModulePreview>,
    /// Prix de ce qui est visé (vide en mode créatif ou s'il n'y a rien à poser).
    pub cost: Cost,
    /// Verrouillé, ou pas assez de plaques : la pose est refusée pour cette raison.
    pub blocked: Option<String>,
}

/// Résultat de la dernière pose ou du dernier démontage, affiché quelques secondes.
#[derive(Resource, Debug, Default)]
pub struct BuildFeedback {
    pub text: String,
    pub until: f32,
}

impl BuildFeedback {
    fn show(&mut self, text: impl Into<String>, time: &Time<Real>) {
        self.text = text.into();
        self.until = time.elapsed_secs() + 3.0;
    }
}

/// Dernières poses de la partie, pour Ctrl+Z (⌘Z) : la plus récente à la fin. Jamais
/// sauvegardé ; une entrée dont l'objet a déjà disparu est sautée.
#[derive(Resource, Debug, Default)]
pub struct PlacedHistory {
    recent: Vec<Aim>,
    /// Poses depuis le début de la partie (pour savoir si un clic a posé quelque chose).
    total: u64,
}

/// Poses mémorisées au plus.
const HISTORY_LEN: usize = 20;

impl PlacedHistory {
    fn push(&mut self, aim: Aim) {
        if self.recent.len() == HISTORY_LEN {
            self.recent.remove(0);
        }
        self.recent.push(aim);
        self.total += 1;
    }
}

/// Rôle d'une pièce de modèle : certaines changent d'aspect selon l'état de la machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartRole {
    Plain,
    /// Voyant d'état.
    Light,
    /// Lanterne de travail en haut d'un poteau (s'allume au crépuscule/nuit si alimenté).
    PoleLamp,
    /// Entrée (bloc bleu), où arrive un convoyeur.
    InputPort,
    /// Sortie (bloc jaune), d'où part un convoyeur.
    OutputPort,
    /// Prise de fluide (bloc vert), où se branche une conduite.
    FluidPort,
}

/// Modèle exporté de Blender (sources dans `art/`, voir docs/visual-style.md).
/// Il remplace les pièces `Plain` du bâtiment, qui ne servent plus qu'au fantôme de pose.
/// Ce qui change avec l'état de la machine (gueule du four, faisceau de l'extracteur) est
/// dans ses animations.
struct BuildingModel {
    scene: Handle<WorldAsset>,
    graph: Handle<AnimationGraph>,
    /// Pose fixe : machine arrêtée, sans courant ou en attente.
    idle: AnimationNodeIndex,
    /// Boucle jouée quand la machine travaille.
    working: AnimationNodeIndex,
}

/// Modèles embarqués dans le binaire : une build release se lance seule, sans dossier `assets/`
/// à côté de l'exécutable (Bevy le cherche là, sauf lancé par `cargo run`).
/// Porte des étoiles (décor de l'usine vitrine, animée par `stargate.rs`).
pub const GATE_MODEL: &str = "embedded://models/stargate.glb";
/// Modèles 3D de bâtiments (tous sauf `Foundation`, qui reste une dalle légère).
const BUILDING_MODELS: [(BuildingKind, &str); 33] = [
    (BuildingKind::Extractor, "embedded://models/extractor.glb"),
    (BuildingKind::Furnace, "embedded://models/furnace.glb"),
    (BuildingKind::Mill, "embedded://models/mill.glb"),
    (BuildingKind::Assembler, "embedded://models/assembler.glb"),
    (BuildingKind::Crusher, "embedded://models/crusher.glb"),
    (BuildingKind::Press, "embedded://models/press.glb"),
    (BuildingKind::Lathe, "embedded://models/lathe.glb"),
    (BuildingKind::Foundry, "embedded://models/foundry.glb"),
    (BuildingKind::Winder, "embedded://models/winder.glb"),
    (BuildingKind::Kiln, "embedded://models/kiln.glb"),
    (
        BuildingKind::ProcessPlant,
        "embedded://models/process_plant.glb",
    ),
    (BuildingKind::Refinery, "embedded://models/refinery.glb"),
    (
        BuildingKind::ElectrolysisCell,
        "embedded://models/electrolysis_cell.glb",
    ),
    (BuildingKind::Bench, "embedded://models/bench.glb"),
    (BuildingKind::Autoclave, "embedded://models/autoclave.glb"),
    (BuildingKind::Cleanroom, "embedded://models/cleanroom.glb"),
    (BuildingKind::Hangar, "embedded://models/hangar.glb"),
    (BuildingKind::Generator, "embedded://models/generator.glb"),
    (
        BuildingKind::BiomassBurner,
        "embedded://models/biomass_burner.glb",
    ),
    (
        BuildingKind::CoalGenerator,
        "embedded://models/coal_generator.glb",
    ),
    (
        BuildingKind::AccumulatorBank,
        "embedded://models/accumulator_bank.glb",
    ),
    (BuildingKind::Pole, "embedded://models/pole.glb"),
    (
        BuildingKind::SurveyStation,
        "embedded://models/survey_station.glb",
    ),
    (BuildingKind::Workbench, "embedded://models/workbench.glb"),
    (BuildingKind::Storage, "embedded://models/storage.glb"),
    (BuildingKind::Hub, "embedded://models/hub.glb"),
    (BuildingKind::Splitter, "embedded://models/splitter.glb"),
    (
        BuildingKind::SmartSplitter,
        "embedded://models/smart_splitter.glb",
    ),
    (BuildingKind::Merger, "embedded://models/merger.glb"),
    (
        BuildingKind::WaterIntake,
        "embedded://models/water_intake.glb",
    ),
    (BuildingKind::AirIntake, "embedded://models/air_intake.glb"),
    (BuildingKind::HeliumWell, "embedded://models/helium_well.glb"),
    (
        BuildingKind::FluidReservoir,
        "embedded://models/fluid_reservoir.glb",
    ),
];
/// Contenu des modèles, sous leur chemin dans la source `embedded://`.
pub const EMBEDDED_MODELS: [(&str, &[u8]); 34] = [
    (
        "models/extractor.glb",
        include_bytes!("../../assets/models/extractor.glb"),
    ),
    (
        "models/furnace.glb",
        include_bytes!("../../assets/models/furnace.glb"),
    ),
    (
        "models/mill.glb",
        include_bytes!("../../assets/models/mill.glb"),
    ),
    (
        "models/assembler.glb",
        include_bytes!("../../assets/models/assembler.glb"),
    ),
    (
        "models/crusher.glb",
        include_bytes!("../../assets/models/crusher.glb"),
    ),
    (
        "models/press.glb",
        include_bytes!("../../assets/models/press.glb"),
    ),
    (
        "models/lathe.glb",
        include_bytes!("../../assets/models/lathe.glb"),
    ),
    (
        "models/foundry.glb",
        include_bytes!("../../assets/models/foundry.glb"),
    ),
    (
        "models/winder.glb",
        include_bytes!("../../assets/models/winder.glb"),
    ),
    (
        "models/kiln.glb",
        include_bytes!("../../assets/models/kiln.glb"),
    ),
    (
        "models/process_plant.glb",
        include_bytes!("../../assets/models/process_plant.glb"),
    ),
    (
        "models/refinery.glb",
        include_bytes!("../../assets/models/refinery.glb"),
    ),
    (
        "models/electrolysis_cell.glb",
        include_bytes!("../../assets/models/electrolysis_cell.glb"),
    ),
    (
        "models/bench.glb",
        include_bytes!("../../assets/models/bench.glb"),
    ),
    (
        "models/autoclave.glb",
        include_bytes!("../../assets/models/autoclave.glb"),
    ),
    (
        "models/cleanroom.glb",
        include_bytes!("../../assets/models/cleanroom.glb"),
    ),
    (
        "models/hangar.glb",
        include_bytes!("../../assets/models/hangar.glb"),
    ),
    (
        "models/generator.glb",
        include_bytes!("../../assets/models/generator.glb"),
    ),
    (
        "models/biomass_burner.glb",
        include_bytes!("../../assets/models/biomass_burner.glb"),
    ),
    (
        "models/coal_generator.glb",
        include_bytes!("../../assets/models/coal_generator.glb"),
    ),
    (
        "models/accumulator_bank.glb",
        include_bytes!("../../assets/models/accumulator_bank.glb"),
    ),
    (
        "models/pole.glb",
        include_bytes!("../../assets/models/pole.glb"),
    ),
    (
        "models/survey_station.glb",
        include_bytes!("../../assets/models/survey_station.glb"),
    ),
    (
        "models/workbench.glb",
        include_bytes!("../../assets/models/workbench.glb"),
    ),
    (
        "models/storage.glb",
        include_bytes!("../../assets/models/storage.glb"),
    ),
    (
        "models/hub.glb",
        include_bytes!("../../assets/models/hub.glb"),
    ),
    (
        "models/splitter.glb",
        include_bytes!("../../assets/models/splitter.glb"),
    ),
    (
        "models/smart_splitter.glb",
        include_bytes!("../../assets/models/smart_splitter.glb"),
    ),
    (
        "models/merger.glb",
        include_bytes!("../../assets/models/merger.glb"),
    ),
    (
        "models/water_intake.glb",
        include_bytes!("../../assets/models/water_intake.glb"),
    ),
    (
        "models/air_intake.glb",
        include_bytes!("../../assets/models/air_intake.glb"),
    ),
    (
        "models/helium_well.glb",
        include_bytes!("../../assets/models/helium_well.glb"),
    ),
    (
        "models/fluid_reservoir.glb",
        include_bytes!("../../assets/models/fluid_reservoir.glb"),
    ),
    (
        "models/stargate.glb",
        include_bytes!("../../assets/models/stargate.glb"),
    ),
];
/// Familles de formes 3D pour les objets transportés sur convoyeur (docs/genesis.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemShape {
    Ore,
    Crystal,
    CrushedOre,
    Ingot,
    Plate,
    Brick,
    Rod,
    Beam,
    Wire,
    Cable,
    Gear,
    Circuit,
    Processor,
    Motor,
    Battery,
    Canister,
    Quantum,
    Component,
}

impl ItemShape {
    pub const ALL: [ItemShape; 18] = [
        ItemShape::Ore,
        ItemShape::Crystal,
        ItemShape::CrushedOre,
        ItemShape::Ingot,
        ItemShape::Plate,
        ItemShape::Brick,
        ItemShape::Rod,
        ItemShape::Beam,
        ItemShape::Wire,
        ItemShape::Cable,
        ItemShape::Gear,
        ItemShape::Circuit,
        ItemShape::Processor,
        ItemShape::Motor,
        ItemShape::Battery,
        ItemShape::Canister,
        ItemShape::Quantum,
        ItemShape::Component,
    ];

    pub fn asset_path(self) -> &'static str {
        match self {
            ItemShape::Ore => "embedded://models/items/ore.glb",
            ItemShape::Crystal => "embedded://models/items/crystal.glb",
            ItemShape::CrushedOre => "embedded://models/items/crushed_ore.glb",
            ItemShape::Ingot => "embedded://models/items/ingot.glb",
            ItemShape::Plate => "embedded://models/items/plate.glb",
            ItemShape::Brick => "embedded://models/items/brick.glb",
            ItemShape::Rod => "embedded://models/items/rod.glb",
            ItemShape::Beam => "embedded://models/items/beam.glb",
            ItemShape::Wire => "embedded://models/items/wire.glb",
            ItemShape::Cable => "embedded://models/items/cable.glb",
            ItemShape::Gear => "embedded://models/items/gear.glb",
            ItemShape::Circuit => "embedded://models/items/circuit.glb",
            ItemShape::Processor => "embedded://models/items/processor.glb",
            ItemShape::Motor => "embedded://models/items/motor.glb",
            ItemShape::Battery => "embedded://models/items/battery.glb",
            ItemShape::Canister => "embedded://models/items/canister.glb",
            ItemShape::Quantum => "embedded://models/items/quantum.glb",
            ItemShape::Component => "embedded://models/items/component.glb",
        }
    }

    /// Classe tout objet du catalogue dans une silhouette 3D lisible sans couleur.
    pub fn of(kind: ItemKind) -> Self {
        match kind {
            ItemKind::IronOre
            | ItemKind::CopperOre
            | ItemKind::GoldOre
            | ItemKind::Stone
            | ItemKind::Coal
            | ItemKind::UraniumOre
            | ItemKind::Limestone
            | ItemKind::Bauxite
            | ItemKind::Cassiterite
            | ItemKind::Magnesite => ItemShape::Ore,
            ItemKind::Quartz | ItemKind::RockSalt => ItemShape::Crystal,
            ItemKind::CrushedIronOre
            | ItemKind::CrushedCopperOre
            | ItemKind::Clay
            | ItemKind::FlakeGraphite
            | ItemKind::Biomass => ItemShape::CrushedOre,
            ItemKind::Carbon => ItemShape::Ingot,
            ItemKind::IronPlate
            | ItemKind::CopperPlate
            | ItemKind::GoldPlate
            | ItemKind::SteelPlate
            | ItemKind::UraniumPlate
            | ItemKind::Plastic => ItemShape::Plate,
            ItemKind::StoneBrick => ItemShape::Brick,
            ItemKind::IronRod | ItemKind::UraniumFuelRod => ItemShape::Rod,
            ItemKind::CopperWire => ItemShape::Wire,
            ItemKind::IronGear => ItemShape::Gear,
            ItemKind::Circuit | ItemKind::AdvancedCircuit => ItemShape::Circuit,
            ItemKind::QuantumProcessor => ItemShape::Processor,
            ItemKind::ElectricMotor => ItemShape::Motor,
            ItemKind::Battery | ItemKind::PowerCell => ItemShape::Battery,
            ItemKind::CrudeOil => ItemShape::Canister,
            ItemKind::NuclearCore | ItemKind::FusionCore => ItemShape::Quantum,
            _ => {
                let id = kind.id().to_ascii_lowercase();
                let has = |keys: &[&str]| keys.iter().any(|k| id.contains(k));
                if has(&[
                    "quantum", "core", "resonant", "stabilizer", "stargate", "gate", "flux",
                    "plasma", "singularity",
                ]) {
                    ItemShape::Quantum
                } else if has(&["wire", "coil", "winding", "filament"]) {
                    ItemShape::Wire
                } else if has(&["processor", "chip", "cpu", "sensor", "probe", "scanner", "diode"]) {
                    ItemShape::Processor
                } else if has(&["circuit", "board", "relay", "terminal", "avionics", "controller"]) {
                    ItemShape::Circuit
                } else if has(&["gear", "impeller", "bearing", "blade", "rotor", "turbine", "wheel"]) {
                    ItemShape::Gear
                } else if has(&[
                    "motor", "pump", "valve", "hoist", "drum", "fan", "exchanger", "compressor",
                    "actuator", "thruster", "engine", "drill",
                ]) {
                    ItemShape::Motor
                } else if has(&["battery", "cell", "capacitor", "accumulator"]) {
                    ItemShape::Battery
                } else if has(&[
                    "canister", "vessel", "tank", "dished", "barrel", "pod", "bay", "charge",
                    "cask", "cartridge", "bottle", "soute",
                ]) {
                    ItemShape::Canister
                } else if has(&["crystal", "prism", "lens", "optic", "mirror", "glass", "quartz"]) {
                    ItemShape::Crystal
                } else if has(&["beam", "channel", "frame", "gantry", "spar", "girder", "truss", "rail"]) {
                    ItemShape::Beam
                } else if has(&[
                    "rod", "shaft", "pipe", "tube", "screw", "stud", "rivet", "axle", "conduit",
                    "earthing",
                ]) {
                    ItemShape::Rod
                } else if has(&["cable", "harness", "flange", "ring", "seal", "gasket", "coupling"]) {
                    ItemShape::Cable
                } else if has(&[
                    "plate", "strip", "foil", "sheet", "panel", "wafer", "shim", "spring",
                ]) {
                    ItemShape::Plate
                } else if has(&["brick", "tile", "ceramic", "refractory", "block"]) {
                    ItemShape::Brick
                } else if has(&["ingot", "alloy", "bar", "billet", "slug"]) {
                    ItemShape::Ingot
                } else if has(&[
                    "crushed", "powder", "sand", "dust", "sponge", "oxide", "ash", "slag", "salt",
                    "clay", "cake", "flour", "granule",
                ]) {
                    ItemShape::CrushedOre
                } else if has(&["ore", "rutile", "pyrochlore", "stone", "mineral"]) {
                    ItemShape::Ore
                } else {
                    ItemShape::Component
                }
            }
        }
    }
}

/// Contenu des maillages d'objets embarqués dans le binaire.
const EMBEDDED_ITEM_MODELS: [(&str, &[u8]); 18] = [
    (
        "models/items/ore.glb",
        include_bytes!("../../assets/models/items/ore.glb"),
    ),
    (
        "models/items/crystal.glb",
        include_bytes!("../../assets/models/items/crystal.glb"),
    ),
    (
        "models/items/crushed_ore.glb",
        include_bytes!("../../assets/models/items/crushed_ore.glb"),
    ),
    (
        "models/items/ingot.glb",
        include_bytes!("../../assets/models/items/ingot.glb"),
    ),
    (
        "models/items/plate.glb",
        include_bytes!("../../assets/models/items/plate.glb"),
    ),
    (
        "models/items/brick.glb",
        include_bytes!("../../assets/models/items/brick.glb"),
    ),
    (
        "models/items/rod.glb",
        include_bytes!("../../assets/models/items/rod.glb"),
    ),
    (
        "models/items/beam.glb",
        include_bytes!("../../assets/models/items/beam.glb"),
    ),
    (
        "models/items/wire.glb",
        include_bytes!("../../assets/models/items/wire.glb"),
    ),
    (
        "models/items/cable.glb",
        include_bytes!("../../assets/models/items/cable.glb"),
    ),
    (
        "models/items/gear.glb",
        include_bytes!("../../assets/models/items/gear.glb"),
    ),
    (
        "models/items/circuit.glb",
        include_bytes!("../../assets/models/items/circuit.glb"),
    ),
    (
        "models/items/processor.glb",
        include_bytes!("../../assets/models/items/processor.glb"),
    ),
    (
        "models/items/motor.glb",
        include_bytes!("../../assets/models/items/motor.glb"),
    ),
    (
        "models/items/battery.glb",
        include_bytes!("../../assets/models/items/battery.glb"),
    ),
    (
        "models/items/canister.glb",
        include_bytes!("../../assets/models/items/canister.glb"),
    ),
    (
        "models/items/quantum.glb",
        include_bytes!("../../assets/models/items/quantum.glb"),
    ),
    (
        "models/items/component.glb",
        include_bytes!("../../assets/models/items/component.glb"),
    ),
];

/// Ordre des animations dans le .glb (une piste NLA par animation, exportées dans cet ordre).
const MODEL_IDLE_CLIP: usize = 0;
const MODEL_WORKING_CLIP: usize = 1;
/// Fondu entre la pose fixe et la boucle de travail.
const MODEL_TRANSITION: Duration = Duration::from_millis(300);
/// La machine doit rester inactive ce temps-là avant que son modèle s'arrête : évite de
/// relancer l'animation à chaque tick où la sortie est pleine un instant.
const MODEL_IDLE_DELAY_S: f32 = 0.6;

struct Part {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    offset: Vec3,
    rotation: Quat,
    role: PartRole,
}

#[derive(Resource)]
struct BuildingAssets {
    unit_cube: Handle<Mesh>,
    cable: Handle<Mesh>,
    belt: Handle<Mesh>,
    belt_rail: Handle<Mesh>,
    /// Conduite : cylindre de longueur 1 le long de Z.
    pipe: Handle<Mesh>,
    /// Conduite vide, puis une par fluide.
    pipe_empty: Handle<StandardMaterial>,
    pipe_materials: HashMap<FluidKind, Handle<StandardMaterial>>,
    /// Flèche peinte sur le tapis, pointe vers -Z local (sens de déplacement).
    chevron: Handle<Mesh>,
    item_meshes: HashMap<ItemShape, Handle<Mesh>>,
    parts: HashMap<BuildingKind, Vec<Part>>,
    models: HashMap<BuildingKind, BuildingModel>,
    foundation_material: Handle<StandardMaterial>,
    cable_material: Handle<StandardMaterial>,
    belt_material: Handle<StandardMaterial>,
    rail_material: Handle<StandardMaterial>,
    chevron_material: Handle<StandardMaterial>,
    item_materials: HashMap<ItemKind, Handle<StandardMaterial>>,
    light_active: Handle<StandardMaterial>,
    light_waiting: Handle<StandardMaterial>,
    light_no_power: Handle<StandardMaterial>,
    light_off: Handle<StandardMaterial>,
    pole_lamp_on: Handle<StandardMaterial>,
    pole_lamp_off: Handle<StandardMaterial>,
    ghost_valid: Handle<StandardMaterial>,
    ghost_invalid: Handle<StandardMaterial>,
    /// Ports du fantôme : toujours bleu (entrée) et jaune (sortie), quelle que soit la validité.
    ghost_input: Handle<StandardMaterial>,
    ghost_output: Handle<StandardMaterial>,
    ghost_fluid: Handle<StandardMaterial>,
    module_body: Handle<Mesh>,
    module_cap: Handle<Mesh>,
    module_materials: HashMap<ModuleKind, Handle<StandardMaterial>>,
    module_glow: HashMap<ModuleKind, Handle<StandardMaterial>>,
    module_idle: Handle<StandardMaterial>,
}

#[derive(Component)]
struct Ghost(BuildingKind);

#[derive(Component)]
struct ConveyorGhost;

#[derive(Component)]
struct PipeGhost;

/// Affichage d'une conduite.
#[derive(Component)]
struct PipeVisual(BuildingId);

#[derive(Component)]
struct ModuleGhost;

/// Affichage d'un module posé.
#[derive(Component)]
struct ModuleVisual(BuildingId);

/// Pastille d'un module, allumée quand sa machine travaille.
#[derive(Component)]
struct ModuleIndicator(BuildingId);

#[derive(Component)]
struct GhostPart;

/// Port d'un fantôme : garde sa couleur bleue ou jaune.
#[derive(Component)]
struct GhostPort;

#[derive(Component)]
struct Foundation;

#[derive(Component)]
struct StatusLight(BuildingId);

/// Globe lumineux d'un poteau électrique (allumé la nuit quand le réseau produit du courant).
#[derive(Component)]
struct PoleLamp(BuildingId);

/// Rôle d'une source de lumière locale portée par un bâtiment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FactoryLightKind {
    /// Lampe de travail en haut d'un poteau : s'allume au crépuscule/nuit si le réseau est alimenté.
    Pole,
    /// Foyer d'un four ou générateur à combustible : lueur chaude vacillante quand actif.
    Forge,
    /// Faisceau de l'extracteur : lueur cyan quand actif.
    Laser,
    /// Balise dorée du hub : toujours allumée au crépuscule/nuit.
    Hub,
}

/// Source de lumière locale (sans ombres) portée par un bâtiment.
#[derive(Component)]
struct FactoryLight {
    id: BuildingId,
    kind: FactoryLightKind,
    /// Intensité nominale (lumens) à pleine nuit.
    nominal_lumens: f32,
}

/// Émissions de référence en plein jour (multipliées par `GLOW`, atténuées la nuit pour
/// compenser l'ouverture d'exposition de la caméra).
const EMISSIVE_ACTIVE: LinearRgba = LinearRgba::rgb(0.5, 4.0, 0.8);
const EMISSIVE_WAITING: LinearRgba = LinearRgba::rgb(4.0, 1.8, 0.2);
const EMISSIVE_NO_POWER: LinearRgba = LinearRgba::rgb(4.0, 0.3, 0.2);
const EMISSIVE_POLE_LAMP: LinearRgba = LinearRgba::rgb(3.6, 2.3, 0.85);
const EMISSIVE_MODULE_SPEED: LinearRgba = LinearRgba::rgb(0.3, 2.5, 4.0);
const EMISSIVE_MODULE_EFF: LinearRgba = LinearRgba::rgb(0.6, 4.0, 0.8);

/// Distance (m) à partir de laquelle les lumières d'usine s'estompent, puis s'éteignent.
const FACTORY_LIGHT_FADE_START_M: f32 = 65.0;
const FACTORY_LIGHT_FADE_END_M: f32 = 95.0;

/// Racine du modèle 3D d'un bâtiment ; son animation est branchée quand la scène est prête.
#[derive(Component)]
struct ModelRoot(BuildingId, BuildingKind);

/// Lecteur d'animation d'un modèle : joue `working` tant que la machine travaille.
#[derive(Component)]
struct ModelAnimator {
    id: BuildingId,
    kind: BuildingKind,
    working: bool,
    /// Dernier instant (s) où la machine travaillait.
    last_active: f32,
}

#[derive(Component)]
struct Cable;

/// Affichage d'un convoyeur : la racine est orientée de la sortie vers l'entrée.
#[derive(Component)]
struct ConveyorVisual {
    id: BuildingId,
    length: f32,
    /// Cubes recyclés pour afficher les objets transportés.
    pool: Vec<Entity>,
}

#[derive(Component)]
struct BuildHud;

#[derive(Component)]
struct BuildHudHeader;

#[derive(Component)]
enum BuildHudField {
    Title,
    Meta,
    Cost,
    Recipe,
    Status,
    Feedback,
}

#[derive(Component)]
struct BuildHudHints;

pub struct BuildingPlugin;

impl Plugin for BuildingPlugin {
    fn build(&self, app: &mut App) {
        let embedded = app.world().resource::<EmbeddedAssetRegistry>();
        for (path, bytes) in EMBEDDED_MODELS {
            embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
        }
        for (path, bytes) in EMBEDDED_ITEM_MODELS {
            embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
        }
        app.init_resource::<BuildMode>()
            .init_resource::<Buildings>()
            .init_resource::<BuildingEntities>()
            .init_resource::<Preview>()
            .init_resource::<StreamStats>()
            .init_resource::<BuildFeedback>()
            .init_resource::<PlacedHistory>()
            .init_resource::<DemoRequested>()
            .init_resource::<ShowcaseRequested>()
            .init_resource::<ShowcaseView>()
            .add_systems(Startup, setup_assets)
            .add_observer(attach_model_animation)
            .add_systems(
                OnEnter(Screen::InGame),
                (build_demo_scene, build_showcase_scene).in_set(WorldSetup::Restore),
            )
            .add_systems(OnExit(Screen::InGame), reset::<ShowcaseView>)
            .add_systems(
                OnEnter(Screen::InGame),
                (spawn_ghosts, spawn_hud).in_set(WorldSetup::Spawn),
            )
            .add_systems(
                OnExit(Screen::InGame),
                (
                    reset::<BuildMode>,
                    reset::<Buildings>,
                    reset::<BuildingEntities>,
                    reset::<Preview>,
                    reset::<StreamStats>,
                    reset::<BuildFeedback>,
                    reset::<PlacedHistory>,
                ),
            )
            .add_systems(
                Update,
                (
                    pipette,
                    rotate_key,
                    update_preview,
                    check_cost,
                    update_ghosts,
                    place,
                    remove,
                )
                    .chain()
                    .after(update_target)
                    .run_if(in_state(PlayState::Running)),
            )
            .add_systems(
                Update,
                (
                    stream_buildings,
                    update_status_parts,
                    adapt_emissives_to_night,
                    update_factory_lights,
                    update_model_animations,
                    update_cables,
                    sync_conveyors,
                    sync_pipes,
                    update_pipe_colors,
                    sync_modules,
                    update_module_indicators,
                    update_conveyor_items,
                    update_hud,
                )
                    .chain()
                    .after(remove)
                    .after(DaylightSet)
                    .run_if(in_state(Screen::InGame)),
            );
    }
}

fn setup_assets(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let plain = |materials: &mut Assets<StandardMaterial>, color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: 0.6,
            ..default()
        })
    };
    // Émissions × `GLOW` : l'exposition « plein soleil » les assombrit sinon.
    let glow = |materials: &mut Assets<StandardMaterial>, color: Color, emissive: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: color,
            emissive: emissive * GLOW,
            ..default()
        })
    };
    let metal = |materials: &mut Assets<StandardMaterial>, color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            metallic: 0.8,
            perceptual_roughness: 0.35,
            ..default()
        })
    };
    let ghost = |materials: &mut Assets<StandardMaterial>, color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })
    };

    // Palette par famille (voir docs/visual-style.md) :
    // extraction = orange, énergie = violet, transformation = brique,
    // logistique = bois, livraison (hub) = blanc et or. Ports : bleu = entrée, jaune = sortie.
    let orange = plain(&mut materials, Color::srgb(0.88, 0.47, 0.13));
    let steel = plain(&mut materials, Color::srgb(0.36, 0.37, 0.40));
    let silver = metal(&mut materials, Color::srgb(0.78, 0.79, 0.82));
    let output = plain(&mut materials, Color::srgb(0.98, 0.80, 0.15));
    let input = plain(&mut materials, Color::srgb(0.18, 0.48, 0.98));
    // Fluides : prises vertes, cuves d'acier clair.
    let fluid = plain(&mut materials, Color::srgb(0.15, 0.78, 0.50));
    let tank_white = metal(&mut materials, Color::srgb(0.82, 0.86, 0.88));
    let energy = plain(&mut materials, Color::srgb(0.38, 0.30, 0.66));
    let energy_dark = plain(&mut materials, Color::srgb(0.22, 0.18, 0.40));
    let brick = plain(&mut materials, Color::srgb(0.60, 0.29, 0.20));
    let wood = plain(&mut materials, Color::srgb(0.45, 0.32, 0.20));
    let crate_wood = plain(&mut materials, Color::srgb(0.66, 0.50, 0.29));
    let hub_white = plain(&mut materials, Color::srgb(0.90, 0.89, 0.85));
    let hub_gold = metal(&mut materials, Color::srgb(0.92, 0.72, 0.28));
    let light_active = glow(&mut materials, Color::srgb(0.2, 0.9, 0.3), EMISSIVE_ACTIVE);
    let light_waiting = glow(&mut materials, Color::srgb(1.0, 0.6, 0.1), EMISSIVE_WAITING);
    let light_no_power = glow(
        &mut materials,
        Color::srgb(1.0, 0.15, 0.1),
        EMISSIVE_NO_POWER,
    );
    let light_off = plain(&mut materials, Color::srgb(0.25, 0.25, 0.25));
    let pole_lamp_on = glow(
        &mut materials,
        Color::srgb(1.0, 0.90, 0.65),
        EMISSIVE_POLE_LAMP,
    );
    let pole_lamp_off = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.65, 0.68),
        perceptual_roughness: 0.35,
        ..default()
    });
    let mouth = plain(&mut materials, Color::srgb(0.08, 0.06, 0.05));
    let concrete = plain(&mut materials, Color::srgb(0.70, 0.70, 0.67));

    let part = |mesh: Handle<Mesh>, material: &Handle<StandardMaterial>, offset: Vec3, role| Part {
        mesh,
        material: material.clone(),
        offset,
        rotation: Quat::IDENTITY,
        role,
    };
    // Cylindre couché le long de l'axe X local (tambour de turbine).
    let lying = |mesh: Handle<Mesh>, material: &Handle<StandardMaterial>, offset: Vec3| Part {
        mesh,
        material: material.clone(),
        offset,
        rotation: Quat::from_rotation_z(FRAC_PI_2),
        role: PartRole::Plain,
    };
    let light_mesh = meshes.add(Sphere::new(0.24));
    // Ports : bloc jaune = sortie, bloc bleu = entrée (même position que dans `placement.rs`).
    let port_z = meshes.add(Cuboid::new(0.8, 0.8, 0.3));
    let fluid_port_mesh = meshes.add(Cuboid::new(0.5, 0.5, 0.5));
    // Prises de fluide d'un bâtiment, rentrées de 15 cm dans sa face.
    let fluid_parts = |kind: BuildingKind| -> Vec<Part> {
        let half = placement::dims(kind).half;
        placement::fluid_ports(kind)
            .into_iter()
            .map(|p| {
                let on_face = |v: f32| {
                    if v.abs() >= half - 0.01 {
                        v.signum() * 0.15
                    } else {
                        0.0
                    }
                };
                let inset = Vec3::new(on_face(p.x), 0.0, on_face(p.z));
                Part {
                    mesh: fluid_port_mesh.clone(),
                    material: fluid.clone(),
                    offset: p - inset,
                    rotation: Quat::IDENTITY,
                    role: PartRole::FluidPort,
                }
            })
            .collect()
    };
    let mut parts = HashMap::new();
    // Extracteur : modèle Blender (tour laser à l'avant, toit arrière pour les modules).
    // Ces pièces `Plain` en reprennent la silhouette pour le fantôme de pose ; le voyant
    // est posé sur le capot de la tête laser.
    parts.insert(
        BuildingKind::Extractor,
        vec![
            part(
                meshes.add(Cuboid::new(2.92, 0.18, 2.92)),
                &steel,
                Vec3::new(0.0, 0.09, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(2.4, 1.22, 2.4)),
                &orange,
                Vec3::new(0.0, 0.79, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cylinder::new(0.5, 0.98)),
                &steel,
                Vec3::new(0.0, 1.89, -0.45),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.84, 0.4, 0.84)),
                &orange,
                Vec3::new(0.0, 2.55, -0.45),
                PartRole::Plain,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.6, -1.35),
                PartRole::OutputPort,
            ),
            part(
                light_mesh.clone(),
                &light_active,
                Vec3::new(0.0, 2.84, -0.45),
                PartRole::Light,
            ),
        ],
    );
    // Générateur : caisson violet (énergie) et tambour argenté couché.
    parts.insert(
        BuildingKind::Generator,
        vec![
            part(
                meshes.add(Cuboid::new(2.6, 1.5, 2.6)),
                &energy,
                Vec3::new(0.0, 0.75, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(2.0, 0.12, 1.4)),
                &energy_dark,
                Vec3::new(0.0, 1.56, 0.0),
                PartRole::Plain,
            ),
            lying(
                meshes.add(Cylinder::new(0.42, 1.9)),
                &silver,
                Vec3::new(0.0, 1.98, 0.0),
            ),
            lying(
                meshes.add(Cylinder::new(0.46, 0.12)),
                &energy_dark,
                Vec3::new(-0.6, 1.98, 0.0),
            ),
            lying(
                meshes.add(Cylinder::new(0.46, 0.12)),
                &energy_dark,
                Vec3::new(0.6, 1.98, 0.0),
            ),
            part(
                meshes.add(Cylinder::new(0.1, 0.5)),
                &steel,
                Vec3::new(0.95, 1.75, 0.95),
                PartRole::Plain,
            ),
            part(
                light_mesh.clone(),
                &light_active,
                Vec3::new(-0.95, 1.75, -0.95),
                PartRole::Light,
            ),
        ],
    );
    parts.insert(
        BuildingKind::Furnace,
        vec![
            part(
                meshes.add(Cuboid::new(2.4, 2.0, 2.4)),
                &brick,
                Vec3::new(0.0, 1.0, 0.0),
                PartRole::Plain,
            ),
            part(
                // Gueule sur le côté gauche : l'avant porte la sortie, l'arrière l'entrée.
                meshes.add(Cuboid::new(0.12, 0.7, 1.0)),
                &mouth,
                Vec3::new(-1.22, 0.7, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cylinder::new(0.3, 1.2)),
                &steel,
                Vec3::new(0.7, 2.6, 0.7),
                PartRole::Plain,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.7, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.7, -1.35),
                PartRole::OutputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-0.8, 2.15, -0.8),
                PartRole::Light,
            ),
        ],
    );
    // Assembleur : socle brique bas (famille transformation), plateau d'acier et portique
    // avec sa tête de presse, qui se distingue de loin du cube du four. Trois entrées
    // côte à côte à l'arrière ; les modules se posent devant le portique.
    let assembler_beam = meshes.add(Cuboid::new(2.1, 0.2, 0.3));
    let assembler_post = meshes.add(Cuboid::new(0.22, 1.0, 0.22));
    parts.insert(
        BuildingKind::Assembler,
        vec![
            part(
                meshes.add(Cuboid::new(2.6, 1.25, 2.6)),
                &brick,
                Vec3::new(0.0, 0.625, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(2.4, 0.15, 2.4)),
                &steel,
                Vec3::new(0.0, 1.325, 0.0),
                PartRole::Plain,
            ),
            part(
                assembler_post.clone(),
                &steel,
                Vec3::new(-0.95, 1.9, 0.45),
                PartRole::Plain,
            ),
            part(
                assembler_post,
                &steel,
                Vec3::new(0.95, 1.9, 0.45),
                PartRole::Plain,
            ),
            part(
                assembler_beam,
                &steel,
                Vec3::new(0.0, 2.5, 0.45),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.6, 0.45, 0.6)),
                &silver,
                Vec3::new(0.0, 2.15, 0.45),
                PartRole::Plain,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(-0.9, 0.6, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.6, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.9, 0.6, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.6, -1.35),
                PartRole::OutputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-0.95, 2.55, 0.45),
                PartRole::Light,
            ),
        ],
    );
    // Broyeur : socle brique (transformation), trémie d'acier à l'arrière où tombe le
    // minerai, volant sur le côté. Les modules se posent sur le plateau, devant.
    parts.insert(
        BuildingKind::Crusher,
        vec![
            part(
                meshes.add(Cuboid::new(2.6, 1.1, 2.6)),
                &brick,
                Vec3::new(0.0, 0.55, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(2.4, 0.12, 2.4)),
                &steel,
                Vec3::new(0.0, 1.16, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.1, 0.6, 0.9)),
                &steel,
                Vec3::new(0.0, 1.52, 0.55),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.8, 0.5, 1.4)),
                &steel,
                Vec3::new(0.0, 2.07, 0.55),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.5, 0.04, 1.1)),
                &mouth,
                Vec3::new(0.0, 2.33, 0.55),
                PartRole::Plain,
            ),
            lying(
                meshes.add(Cylinder::new(0.45, 0.12)),
                &silver,
                Vec3::new(1.36, 0.7, 0.3),
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.6, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.6, -1.35),
                PartRole::OutputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-0.75, 2.45, 1.05),
                PartRole::Light,
            ),
        ],
    );
    // Laminoir : socle brique bas, deux montants d'acier et deux cylindres argentés
    // superposés vers l'avant. Les modules se posent à l'arrière du capot.
    let mill_stand = meshes.add(Cuboid::new(0.25, 0.9, 0.5));
    let mill_roll = meshes.add(Cylinder::new(0.18, 1.8));
    parts.insert(
        BuildingKind::Mill,
        vec![
            part(
                meshes.add(Cuboid::new(2.6, 0.9, 2.6)),
                &brick,
                Vec3::new(0.0, 0.45, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(2.4, 0.12, 2.4)),
                &steel,
                Vec3::new(0.0, 0.96, 0.0),
                PartRole::Plain,
            ),
            part(
                mill_stand.clone(),
                &steel,
                Vec3::new(-1.0, 1.47, -0.35),
                PartRole::Plain,
            ),
            part(
                mill_stand,
                &steel,
                Vec3::new(1.0, 1.47, -0.35),
                PartRole::Plain,
            ),
            lying(mill_roll.clone(), &silver, Vec3::new(0.0, 1.25, -0.35)),
            lying(mill_roll, &silver, Vec3::new(0.0, 1.62, -0.35)),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.6, 1.35),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.6, -1.35),
                PartRole::OutputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(1.0, 2.04, -0.35),
                PartRole::Light,
            ),
        ],
    );
    // Ateliers génériques (presse, tour, fonderie, bobineuse, four de verrerie) : socle
    // brique (transformation), plateau d'acier, bloc de couleur propre à l'atelier à
    // l'arrière, une pièce distinctive. Les modules se posent devant (`module_sockets`).
    let workshop_base = meshes.add(Cuboid::new(2.6, 1.0, 2.6));
    let workshop_deck = meshes.add(Cuboid::new(2.4, 0.12, 2.4));
    for (kind, color) in [
        (BuildingKind::Press, Color::srgb(0.30, 0.42, 0.55)),
        (BuildingKind::Lathe, Color::srgb(0.25, 0.50, 0.45)),
        (BuildingKind::Foundry, Color::srgb(0.80, 0.32, 0.14)),
        (BuildingKind::Winder, Color::srgb(0.72, 0.45, 0.22)),
        (BuildingKind::Kiln, Color::srgb(0.85, 0.78, 0.60)),
        (BuildingKind::ProcessPlant, Color::srgb(0.20, 0.58, 0.55)),
        (BuildingKind::Refinery, Color::srgb(0.55, 0.50, 0.38)),
        (
            BuildingKind::ElectrolysisCell,
            Color::srgb(0.35, 0.40, 0.72),
        ),
        (BuildingKind::Bench, Color::srgb(0.45, 0.47, 0.50)),
        (BuildingKind::Autoclave, Color::srgb(0.62, 0.30, 0.30)),
        (BuildingKind::Cleanroom, Color::srgb(0.88, 0.90, 0.93)),
        (BuildingKind::Hangar, Color::srgb(0.22, 0.30, 0.44)),
    ] {
        let accent = plain(&mut materials, color);
        let top = placement::workshop_height(kind);
        // Bloc principal : du plateau (y = 1,12) au sommet moins la pièce distinctive.
        let block_h = match kind {
            BuildingKind::Press => 1.2,
            BuildingKind::Foundry => 1.4,
            BuildingKind::Kiln => 1.2,
            BuildingKind::Refinery => 0.9,
            BuildingKind::ElectrolysisCell => 0.6,
            BuildingKind::Bench => 0.5,
            BuildingKind::Autoclave => 0.5,
            BuildingKind::Cleanroom => 1.5,
            BuildingKind::Hangar => 1.5,
            _ => 1.2,
        };
        let mut list = vec![
            part(
                workshop_base.clone(),
                &brick,
                Vec3::new(0.0, 0.5, 0.0),
                PartRole::Plain,
            ),
            part(
                workshop_deck.clone(),
                &steel,
                Vec3::new(0.0, 1.06, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.8, block_h, 1.3)),
                &accent,
                Vec3::new(0.0, 1.12 + block_h / 2.0, 0.45),
                PartRole::Plain,
            ),
        ];
        let block_top = 1.12 + block_h;
        match kind {
            // Vérin : piston d'argent au-dessus du bloc.
            BuildingKind::Press => list.push(part(
                meshes.add(Cylinder::new(0.25, top - block_top)),
                &silver,
                Vec3::new(0.0, block_top + (top - block_top) / 2.0, 0.45),
                PartRole::Plain,
            )),
            // Cheminée d'acier.
            BuildingKind::Foundry => list.push(part(
                meshes.add(Cylinder::new(0.3, top - block_top)),
                &steel,
                Vec3::new(0.45, block_top + (top - block_top) / 2.0, 0.6),
                PartRole::Plain,
            )),
            // Dôme et porte du four.
            BuildingKind::Kiln => {
                list.push(part(
                    meshes.add(Cylinder::new(0.7, top - block_top)),
                    &steel,
                    Vec3::new(0.0, block_top + (top - block_top) / 2.0, 0.45),
                    PartRole::Plain,
                ));
                list.push(part(
                    meshes.add(Cuboid::new(0.8, 0.5, 0.06)),
                    &mouth,
                    Vec3::new(0.0, 1.5, -0.22),
                    PartRole::Plain,
                ));
            }
            // Cuve de réaction verticale.
            BuildingKind::ProcessPlant => list.push(part(
                meshes.add(Cylinder::new(0.55, top - block_top)),
                &tank_white,
                Vec3::new(0.3, block_top + (top - block_top) / 2.0, 0.45),
                PartRole::Plain,
            )),
            // Colonne de distillation, haute et fine.
            BuildingKind::Refinery => list.push(part(
                meshes.add(Cylinder::new(0.45, top - block_top)),
                &tank_white,
                Vec3::new(0.0, block_top + (top - block_top) / 2.0, 0.45),
                PartRole::Plain,
            )),
            // Électrodes plongées dans la cuve.
            BuildingKind::ElectrolysisCell => {
                for x in [-0.5, 0.0, 0.5] {
                    list.push(part(
                        meshes.add(Cuboid::new(0.12, top - block_top, 0.8)),
                        &silver,
                        Vec3::new(x, block_top + (top - block_top) / 2.0, 0.45),
                        PartRole::Plain,
                    ));
                }
            }
            // Marbre d'alignement et lunette de visée.
            BuildingKind::Bench => {
                list.push(part(
                    meshes.add(Cuboid::new(1.6, 0.12, 1.0)),
                    &silver,
                    Vec3::new(0.0, block_top + 0.06, 0.45),
                    PartRole::Plain,
                ));
                list.push(part(
                    meshes.add(Cylinder::new(0.12, top - block_top - 0.12)),
                    &steel,
                    Vec3::new(
                        0.55,
                        block_top + 0.12 + (top - block_top - 0.12) / 2.0,
                        0.45,
                    ),
                    PartRole::Plain,
                ));
            }
            // Cuve sous pression couchée.
            BuildingKind::Autoclave => list.push(lying(
                meshes.add(Cylinder::new((top - block_top) / 2.0, 1.9)),
                &tank_white,
                Vec3::new(0.0, block_top + (top - block_top) / 2.0, 0.45),
            )),
            // Hotte à flux laminaire au-dessus du bloc blanc.
            BuildingKind::Cleanroom => list.push(part(
                meshes.add(Cuboid::new(1.4, top - block_top, 1.0)),
                &steel,
                Vec3::new(0.0, block_top + (top - block_top) / 2.0, 0.45),
                PartRole::Plain,
            )),
            // Portique de levage aérospatial au-dessus du hall.
            BuildingKind::Hangar => {
                let gantry_h = top - block_top;
                for x in [-0.75, 0.75] {
                    list.push(part(
                        meshes.add(Cuboid::new(0.18, gantry_h, 0.22)),
                        &steel,
                        Vec3::new(x, block_top + gantry_h / 2.0, 0.45),
                        PartRole::Plain,
                    ));
                }
                list.push(part(
                    meshes.add(Cuboid::new(1.85, 0.22, 0.32)),
                    &silver,
                    Vec3::new(0.0, top - 0.11, 0.45),
                    PartRole::Plain,
                ));
                list.push(part(
                    meshes.add(Cuboid::new(0.45, 0.28, 0.4)),
                    &accent,
                    Vec3::new(0.0, top - 0.34, 0.45),
                    PartRole::Plain,
                ));
            }
            // Mandrin d'argent en travers, devant le bloc.
            BuildingKind::Lathe => list.push(lying(
                meshes.add(Cylinder::new(0.3, 1.9)),
                &silver,
                Vec3::new(0.0, 1.55, -0.3),
            )),
            // Bobine d'argent en travers, sur le bloc.
            _ => list.push(lying(
                meshes.add(Cylinder::new(0.4, 1.9)),
                &silver,
                Vec3::new(0.0, block_top + 0.2, 0.45),
            )),
        }
        for &position in placement::input_ports(kind) {
            list.push(part(
                port_z.clone(),
                &input,
                Vec3::new(position.x, position.y, 1.35),
                PartRole::InputPort,
            ));
        }
        if kind.output_ports() > 0 {
            list.push(part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.6, -1.35),
                PartRole::OutputPort,
            ));
        }
        list.extend(fluid_parts(kind));
        list.push(part(
            light_mesh.clone(),
            &light_waiting,
            Vec3::new(-1.0, 1.45, 0.45),
            PartRole::Light,
        ));
        parts.insert(kind, list);
    }
    // Pompe de captage : socle de béton, moteur, tuyau d'aspiration qui plonge à l'arrière.
    let mut intake = vec![
        part(
            meshes.add(Cuboid::new(1.8, 0.6, 1.8)),
            &concrete,
            Vec3::new(0.0, 0.3, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.45, 1.0)),
            &tank_white,
            Vec3::new(0.0, 1.1, 0.1),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cuboid::new(0.6, 0.3, 0.6)),
            &steel,
            Vec3::new(0.0, 1.75, 0.1),
            PartRole::Plain,
        ),
        Part {
            mesh: meshes.add(Cylinder::new(0.18, 1.4)),
            material: steel.clone(),
            offset: Vec3::new(0.0, 0.2, 1.3),
            rotation: Quat::from_rotation_x(FRAC_PI_2),
            role: PartRole::Plain,
        },
        part(
            light_mesh.clone(),
            &light_waiting,
            Vec3::new(-0.65, 0.85, -0.65),
            PartRole::Light,
        ),
    ];
    intake.extend(fluid_parts(BuildingKind::WaterIntake));
    parts.insert(BuildingKind::WaterIntake, intake);
    // Compresseur d'admission : caisson d'acier, grille d'aspiration ronde sur le dessus.
    let mut compressor = vec![
        part(
            meshes.add(Cuboid::new(1.7, 1.4, 1.7)),
            &steel,
            Vec3::new(0.0, 0.7, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.55, 0.8)),
            &tank_white,
            Vec3::new(0.0, 1.8, 0.2),
            PartRole::Plain,
        ),
        part(
            light_mesh.clone(),
            &light_waiting,
            Vec3::new(-0.6, 1.55, -0.6),
            PartRole::Light,
        ),
    ];
    compressor.extend(fluid_parts(BuildingKind::AirIntake));
    parts.insert(BuildingKind::AirIntake, compressor);
    // Puits de gaz hélié : dalle, dôme de tête de puits, colonne de captage et bague turquoise.
    let helium_accent = plain(&mut materials, Color::srgb(0.32, 0.78, 0.75));
    let mut well = vec![
        part(
            meshes.add(Cuboid::new(2.6, 0.4, 2.6)),
            &concrete,
            Vec3::new(0.0, 0.2, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.9, 1.0)),
            &steel,
            Vec3::new(0.0, 0.9, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.95, 0.22)),
            &helium_accent,
            Vec3::new(0.0, 1.51, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.42, 1.58)),
            &tank_white,
            Vec3::new(0.0, 2.41, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cuboid::new(1.2, 0.14, 1.2)),
            &silver,
            Vec3::new(0.0, 3.13, 0.0),
            PartRole::Plain,
        ),
        part(
            light_mesh.clone(),
            &light_waiting,
            Vec3::new(-0.95, 0.75, -0.95),
            PartRole::Light,
        ),
    ];
    well.extend(fluid_parts(BuildingKind::HeliumWell));
    parts.insert(BuildingKind::HeliumWell, well);
    // Réservoir tampon : grande cuve sur un socle, une prise de chaque côté.
    let mut reservoir = vec![
        part(
            meshes.add(Cuboid::new(2.6, 0.3, 2.6)),
            &concrete,
            Vec3::new(0.0, 0.15, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(1.25, 2.7)),
            &tank_white,
            Vec3::new(0.0, 1.65, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cylinder::new(0.9, 0.15)),
            &steel,
            Vec3::new(0.0, 3.07, 0.0),
            PartRole::Plain,
        ),
    ];
    reservoir.extend(fluid_parts(BuildingKind::FluidReservoir));
    parts.insert(BuildingKind::FluidReservoir, reservoir);
    // Brûleur à biomasse : petit caisson violet (énergie), porte de foyer à l'avant,
    // cheminée ; la biomasse entre à l'arrière.
    parts.insert(
        BuildingKind::BiomassBurner,
        vec![
            part(
                meshes.add(Cuboid::new(1.7, 1.2, 1.7)),
                &energy,
                Vec3::new(0.0, 0.6, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.8, 0.1, 1.8)),
                &energy_dark,
                Vec3::new(0.0, 1.25, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.7, 0.5, 0.06)),
                &mouth,
                Vec3::new(0.0, 0.55, -0.86),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cylinder::new(0.18, 1.3)),
                &steel,
                Vec3::new(0.45, 1.95, 0.4),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.6, 0.6, 0.3)),
                &input,
                Vec3::new(0.0, 0.5, 0.85),
                PartRole::InputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-0.5, 1.5, -0.5),
                PartRole::Light,
            ),
        ],
    );
    // Centrale à charbon : dalle violette, chaudière couchée, turbine, haute cheminée et
    // prise d'eau qui plonge à l'arrière. Le charbon entre à l'avant, côté terre.
    parts.insert(
        BuildingKind::CoalGenerator,
        vec![
            part(
                meshes.add(Cuboid::new(3.8, 0.5, 3.8)),
                &energy,
                Vec3::new(0.0, 0.25, 0.0),
                PartRole::Plain,
            ),
            lying(
                meshes.add(Cylinder::new(0.75, 2.8)),
                &silver,
                Vec3::new(0.0, 1.3, 0.6),
            ),
            part(
                meshes.add(Cuboid::new(2.0, 1.3, 1.3)),
                &energy_dark,
                Vec3::new(0.0, 1.15, -0.95),
                PartRole::Plain,
            ),
            lying(
                meshes.add(Cylinder::new(0.5, 2.2)),
                &energy,
                Vec3::new(0.0, 1.95, -0.95),
            ),
            part(
                meshes.add(Cylinder::new(0.3, 3.6)),
                &steel,
                Vec3::new(1.35, 2.3, 1.3),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.35, 0.35, 1.3)),
                &steel,
                Vec3::new(0.0, 0.7, 2.3),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cylinder::new(0.28, 2.6)),
                &steel,
                Vec3::new(0.0, -0.6, 2.9),
                PartRole::Plain,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.6, -1.85),
                PartRole::InputPort,
            ),
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-1.45, 0.75, -1.45),
                PartRole::Light,
            ),
        ],
    );
    // Fondation : la dalle est le socle (du sol au plateau) ; le dessus est en béton clair
    // avec des joints, pour lire la grille de 4 m.
    let joint = meshes.add(Cuboid::new(4.0, 0.03, 0.08));
    parts.insert(
        BuildingKind::Foundation,
        vec![
            part(
                meshes.add(Cuboid::new(3.96, 0.02, 3.96)),
                &concrete,
                Vec3::new(0.0, 0.0, 0.0),
                PartRole::Plain,
            ),
            part(
                joint.clone(),
                &steel,
                Vec3::new(0.0, 0.005, 1.96),
                PartRole::Plain,
            ),
            part(
                joint.clone(),
                &steel,
                Vec3::new(0.0, 0.005, -1.96),
                PartRole::Plain,
            ),
            Part {
                mesh: joint.clone(),
                material: steel.clone(),
                offset: Vec3::new(1.96, 0.005, 0.0),
                rotation: Quat::from_rotation_y(FRAC_PI_2),
                role: PartRole::Plain,
            },
            Part {
                mesh: joint,
                material: steel.clone(),
                offset: Vec3::new(-1.96, 0.005, 0.0),
                rotation: Quat::from_rotation_y(FRAC_PI_2),
                role: PartRole::Plain,
            },
        ],
    );
    // Répartiteur et fusionneur : petit caisson en bois (logistique), flèche au sommet ;
    // le répartiteur a trois sorties jaunes, le fusionneur trois entrées bleues.
    let port_x = meshes.add(Cuboid::new(0.3, 0.6, 0.6));
    let port_small = meshes.add(Cuboid::new(0.6, 0.6, 0.3));
    let router_body = meshes.add(Cuboid::new(1.6, 0.9, 1.6));
    let router_lid = meshes.add(Cuboid::new(1.7, 0.1, 1.7));
    let router_arrow = meshes.add(Cuboid::new(0.25, 0.06, 0.9));
    for (kind, many, one) in [
        (BuildingKind::Splitter, &output, &input),
        (BuildingKind::Merger, &input, &output),
    ] {
        let (many_role, one_role) = if kind == BuildingKind::Splitter {
            (PartRole::OutputPort, PartRole::InputPort)
        } else {
            (PartRole::InputPort, PartRole::OutputPort)
        };
        let (single_z, front_role, front_material) = if kind == BuildingKind::Splitter {
            (0.85, one_role, one)
        } else {
            (-0.85, one_role, one)
        };
        let multi_z = -single_z;
        parts.insert(
            kind,
            vec![
                part(
                    router_body.clone(),
                    &crate_wood,
                    Vec3::new(0.0, 0.45, 0.0),
                    PartRole::Plain,
                ),
                part(
                    router_lid.clone(),
                    &wood,
                    Vec3::new(0.0, 0.95, 0.0),
                    PartRole::Plain,
                ),
                part(
                    router_arrow.clone(),
                    &steel,
                    Vec3::new(0.0, 1.03, 0.0),
                    PartRole::Plain,
                ),
                part(
                    port_small.clone(),
                    front_material,
                    Vec3::new(0.0, 0.5, single_z),
                    front_role,
                ),
                part(
                    port_small.clone(),
                    many,
                    Vec3::new(0.0, 0.5, multi_z),
                    many_role,
                ),
                part(port_x.clone(), many, Vec3::new(-0.85, 0.5, 0.0), many_role),
                part(port_x.clone(), many, Vec3::new(0.85, 0.5, 0.0), many_role),
            ],
        );
    }
    // Répartiteur intelligent : châssis acier sombre + bandeau lumineux ambre/cyan pour le
    // distinguer immédiatement d'un répartiteur simple.
    let smart_band = glow(
        &mut materials,
        Color::srgb(0.25, 0.85, 0.98),
        LinearRgba::rgb(0.6, 2.8, 3.6),
    );
    parts.insert(
        BuildingKind::SmartSplitter,
        vec![
            part(
                router_body,
                &steel,
                Vec3::new(0.0, 0.45, 0.0),
                PartRole::Plain,
            ),
            part(
                router_lid,
                &silver,
                Vec3::new(0.0, 0.95, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.5, 0.08, 0.22)),
                &smart_band,
                Vec3::new(0.0, 1.04, 0.0),
                PartRole::Plain,
            ),
            part(
                router_arrow,
                &smart_band,
                Vec3::new(0.0, 1.04, -0.25),
                PartRole::Plain,
            ),
            part(
                port_small.clone(),
                &input,
                Vec3::new(0.0, 0.5, 0.85),
                PartRole::InputPort,
            ),
            part(
                port_small,
                &output,
                Vec3::new(0.0, 0.5, -0.85),
                PartRole::OutputPort,
            ),
            part(
                port_x.clone(),
                &output,
                Vec3::new(-0.85, 0.5, 0.0),
                PartRole::OutputPort,
            ),
            part(
                port_x,
                &output,
                Vec3::new(0.85, 0.5, 0.0),
                PartRole::OutputPort,
            ),
        ],
    );
    // Banc d'accumulateurs : dalle béton, châssis d'acier, trois cellules énergétiques
    // violettes/cuivre et barres collectrices supérieures.
    let bank_cell = plain(&mut materials, Color::srgb(0.42, 0.24, 0.56));
    let bank_band = plain(&mut materials, Color::srgb(0.85, 0.58, 0.24));
    let mut bank_parts = vec![
        part(
            meshes.add(Cuboid::new(2.6, 0.35, 2.6)),
            &concrete,
            Vec3::new(0.0, 0.175, 0.0),
            PartRole::Plain,
        ),
        part(
            meshes.add(Cuboid::new(2.3, 0.2, 2.0)),
            &steel,
            Vec3::new(0.0, 0.45, 0.0),
            PartRole::Plain,
        ),
        // Barre collectrice supérieure.
        part(
            meshes.add(Cuboid::new(2.2, 0.16, 0.35)),
            &silver,
            Vec3::new(0.0, 2.38, 0.0),
            PartRole::Plain,
        ),
        part(
            light_mesh.clone(),
            &light_waiting,
            Vec3::new(-0.95, 2.2, -0.85),
            PartRole::Light,
        ),
    ];
    for x in [-0.72, 0.0, 0.72] {
        bank_parts.push(part(
            meshes.add(Cylinder::new(0.28, 1.75)),
            &bank_cell,
            Vec3::new(x, 1.425, 0.0),
            PartRole::Plain,
        ));
        bank_parts.push(part(
            meshes.add(Cylinder::new(0.30, 0.16)),
            &bank_band,
            Vec3::new(x, 1.95, 0.0),
            PartRole::Plain,
        ));
    }
    parts.insert(BuildingKind::AccumulatorBank, bank_parts);
    // Station de prospection : socle béton, armoire de mesure, mât et parabole radar.
    let survey_accent = plain(&mut materials, Color::srgb(0.18, 0.62, 0.78));
    parts.insert(
        BuildingKind::SurveyStation,
        vec![
            part(
                meshes.add(Cuboid::new(1.8, 0.35, 1.8)),
                &concrete,
                Vec3::new(0.0, 0.175, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.2, 1.0, 1.0)),
                &steel,
                Vec3::new(0.0, 0.85, 0.15),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.24, 0.22, 1.04)),
                &survey_accent,
                Vec3::new(0.0, 1.15, 0.15),
                PartRole::Plain,
            ),
            // Mât radar.
            part(
                meshes.add(Cylinder::new(0.10, 1.5)),
                &silver,
                Vec3::new(0.0, 2.1, 0.15),
                PartRole::Plain,
            ),
            // Parabole inclinée vers l'avant.
            Part {
                mesh: meshes.add(Cylinder::new(0.68, 0.14)),
                material: tank_white.clone(),
                offset: Vec3::new(0.0, 2.85, 0.02),
                rotation: Quat::from_rotation_x(-0.65),
                role: PartRole::Plain,
            },
            // Antenne centrale de la parabole.
            Part {
                mesh: meshes.add(Cylinder::new(0.05, 0.55)),
                material: survey_accent.clone(),
                offset: Vec3::new(0.0, 3.05, -0.15),
                rotation: Quat::from_rotation_x(-0.65),
                role: PartRole::Plain,
            },
            part(
                light_mesh.clone(),
                &light_waiting,
                Vec3::new(-0.55, 1.48, -0.3),
                PartRole::Light,
            ),
        ],
    );
    // Établi : table de travail bois + pieds acier + étau + panneau d'outils et lampe ambre.
    let bench_leg = meshes.add(Cuboid::new(0.14, 0.85, 0.14));
    let bench_lamp = glow(
        &mut materials,
        Color::srgb(1.0, 0.78, 0.35),
        LinearRgba::rgb(3.2, 2.0, 0.5),
    );
    parts.insert(
        BuildingKind::Workbench,
        vec![
            part(
                bench_leg.clone(),
                &steel,
                Vec3::new(-0.78, 0.425, -0.58),
                PartRole::Plain,
            ),
            part(
                bench_leg.clone(),
                &steel,
                Vec3::new(0.78, 0.425, -0.58),
                PartRole::Plain,
            ),
            part(
                bench_leg.clone(),
                &steel,
                Vec3::new(-0.78, 0.425, 0.58),
                PartRole::Plain,
            ),
            part(
                bench_leg,
                &steel,
                Vec3::new(0.78, 0.425, 0.58),
                PartRole::Plain,
            ),
            // Plateau en bois.
            part(
                meshes.add(Cuboid::new(1.85, 0.12, 1.4)),
                &crate_wood,
                Vec3::new(0.0, 0.91, 0.0),
                PartRole::Plain,
            ),
            // Étagère basse.
            part(
                meshes.add(Cuboid::new(1.65, 0.06, 1.2)),
                &wood,
                Vec3::new(0.0, 0.25, 0.0),
                PartRole::Plain,
            ),
            // Étau / enclume en acier sur le plateau.
            part(
                meshes.add(Cuboid::new(0.42, 0.24, 0.26)),
                &silver,
                Vec3::new(-0.52, 1.09, -0.18),
                PartRole::Plain,
            ),
            // Panneau arrière porte-outils et petite lampe de travail.
            part(
                meshes.add(Cuboid::new(1.8, 0.52, 0.08)),
                &steel,
                Vec3::new(0.0, 1.23, 0.64),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.65, 0.07, 0.14)),
                &bench_lamp,
                Vec3::new(0.0, 1.48, 0.56),
                PartRole::Plain,
            ),
        ],
    );
    parts.insert(
        BuildingKind::Storage,
        vec![
            part(
                meshes.add(Cuboid::new(1.8, 1.1, 1.8)),
                &crate_wood,
                Vec3::new(0.0, 0.55, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(1.9, 0.15, 1.9)),
                &wood,
                Vec3::new(0.0, 1.15, 0.0),
                PartRole::Plain,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.5, 0.85),
                PartRole::InputPort,
            ),
            part(
                port_z.clone(),
                &output,
                Vec3::new(0.0, 0.5, -0.85),
                PartRole::OutputPort,
            ),
        ],
    );
    parts.insert(
        BuildingKind::Hub,
        vec![
            part(
                meshes.add(Cuboid::new(2.8, 0.6, 2.8)),
                &hub_white,
                Vec3::new(0.0, 0.3, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cylinder::new(0.45, 2.4)),
                &hub_white,
                Vec3::new(0.0, 1.8, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Torus::new(0.55, 0.75)),
                &hub_gold,
                Vec3::new(0.0, 2.6, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Sphere::new(0.3)),
                &light_waiting,
                Vec3::new(0.0, 3.15, 0.0),
                PartRole::Light,
            ),
            part(
                port_z.clone(),
                &input,
                Vec3::new(0.0, 0.6, 1.35),
                PartRole::InputPort,
            ),
        ],
    );
    parts.insert(
        BuildingKind::Pole,
        vec![
            part(
                meshes.add(Cylinder::new(0.12, 4.0)),
                &wood,
                Vec3::new(0.0, 2.0, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.9, 0.1, 0.1)),
                &wood,
                Vec3::new(0.0, 3.85, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Cuboid::new(0.14, 0.22, 0.14)),
                &energy,
                Vec3::new(0.0, 4.05, 0.0),
                PartRole::Plain,
            ),
            // Abat-jour et globe de la lampe de travail sous la traverse.
            part(
                meshes.add(Cylinder::new(0.22, 0.07)),
                &steel,
                Vec3::new(0.0, 3.76, 0.0),
                PartRole::Plain,
            ),
            part(
                meshes.add(Sphere::new(0.13)),
                &pole_lamp_off,
                Vec3::new(0.0, 3.65, 0.0),
                PartRole::PoleLamp,
            ),
        ],
    );

    let item_materials = [
        (ItemKind::IronOre, Color::srgb(0.50, 0.26, 0.18)),
        (ItemKind::CopperOre, Color::srgb(0.78, 0.46, 0.20)),
        (ItemKind::GoldOre, Color::srgb(0.92, 0.75, 0.24)),
        (ItemKind::Stone, Color::srgb(0.48, 0.49, 0.48)),
        (ItemKind::Coal, Color::srgb(0.17, 0.18, 0.19)),
        (ItemKind::CrudeOil, Color::srgb(0.11, 0.075, 0.055)),
        (ItemKind::UraniumOre, Color::srgb(0.32, 0.72, 0.28)),
        (ItemKind::IronPlate, Color::srgb(0.70, 0.72, 0.76)),
        (ItemKind::CopperPlate, Color::srgb(0.90, 0.55, 0.35)),
        (ItemKind::GoldPlate, Color::srgb(0.96, 0.79, 0.22)),
        (ItemKind::StoneBrick, Color::srgb(0.54, 0.54, 0.51)),
        (ItemKind::Carbon, Color::srgb(0.22, 0.23, 0.25)),
        (ItemKind::SteelPlate, Color::srgb(0.47, 0.53, 0.60)),
        (ItemKind::Plastic, Color::srgb(0.82, 0.80, 0.69)),
        (ItemKind::UraniumPlate, Color::srgb(0.49, 0.78, 0.35)),
        (ItemKind::UraniumFuelRod, Color::srgb(0.42, 0.68, 0.27)),
        (ItemKind::NuclearCore, Color::srgb(0.22, 0.85, 0.45)),
        (ItemKind::FusionCore, Color::srgb(0.26, 0.72, 0.88)),
        (ItemKind::QuantumProcessor, Color::srgb(0.56, 0.42, 0.91)),
        (ItemKind::IronGear, Color::srgb(0.32, 0.34, 0.38)),
        (ItemKind::CopperWire, Color::srgb(0.95, 0.68, 0.25)),
        (ItemKind::Circuit, Color::srgb(0.15, 0.55, 0.30)),
        (ItemKind::AdvancedCircuit, Color::srgb(0.19, 0.68, 0.61)),
        (ItemKind::Battery, Color::srgb(0.42, 0.62, 0.82)),
        (ItemKind::PowerCell, Color::srgb(0.40, 0.82, 0.93)),
        (ItemKind::CrushedIronOre, Color::srgb(0.62, 0.40, 0.32)),
        (ItemKind::CrushedCopperOre, Color::srgb(0.88, 0.62, 0.36)),
        (ItemKind::IronRod, Color::srgb(0.66, 0.68, 0.72)),
        (ItemKind::ElectricMotor, Color::srgb(0.28, 0.40, 0.56)),
        (ItemKind::Biomass, Color::srgb(0.38, 0.55, 0.22)),
        (ItemKind::Quartz, Color::srgb(0.88, 0.86, 0.94)),
        (ItemKind::Limestone, Color::srgb(0.84, 0.79, 0.64)),
        (ItemKind::Clay, Color::srgb(0.60, 0.50, 0.44)),
        (ItemKind::Bauxite, Color::srgb(0.76, 0.27, 0.22)),
        (ItemKind::Cassiterite, Color::srgb(0.30, 0.20, 0.15)),
        (ItemKind::RockSalt, Color::srgb(0.95, 0.72, 0.70)),
        (ItemKind::FlakeGraphite, Color::srgb(0.33, 0.35, 0.42)),
        (ItemKind::Magnesite, Color::srgb(0.76, 0.88, 0.74)),
    ]
    .into_iter()
    .collect::<HashMap<_, _>>();
    // Un matériau pour chaque objet du jeu : tous peuvent passer sur un tapis.
    // Les métaux ouvrés prennent un fini métallique ; minerais et poudres restent mats.
    let item_materials = ItemKind::all()
        .map(|kind| {
            let color = item_materials.get(&kind).copied().unwrap_or_else(|| {
                let [r, g, b] = kind.generated_rgb();
                Color::srgb(r, g, b)
            });
            let mat = match ItemShape::of(kind) {
                ItemShape::Plate
                | ItemShape::Ingot
                | ItemShape::Rod
                | ItemShape::Beam
                | ItemShape::Gear
                | ItemShape::Wire
                | ItemShape::Motor => materials.add(StandardMaterial {
                    base_color: color,
                    metallic: 0.65,
                    perceptual_roughness: 0.36,
                    ..default()
                }),
                ItemShape::Crystal => materials.add(StandardMaterial {
                    base_color: color,
                    metallic: 0.15,
                    perceptual_roughness: 0.18,
                    ..default()
                }),
                ItemShape::Quantum => materials.add(StandardMaterial {
                    base_color: color,
                    metallic: 0.55,
                    perceptual_roughness: 0.25,
                    emissive: color.to_linear() * (0.18 * GLOW),
                    ..default()
                }),
                ItemShape::Ore | ItemShape::CrushedOre | ItemShape::Brick => {
                    materials.add(StandardMaterial {
                        base_color: color,
                        perceptual_roughness: 0.82,
                        ..default()
                    })
                }
                _ => plain(&mut materials, color),
            };
            (kind, mat)
        })
        .collect();

    let item_meshes: HashMap<ItemShape, Handle<Mesh>> = ItemShape::ALL
        .into_iter()
        .map(|shape| {
            (
                shape,
                asset_server.load(
                    GltfAssetLabel::Primitive {
                        mesh: 0,
                        primitive: 0,
                    }
                    .from_asset(shape.asset_path()),
                ),
            )
        })
        .collect();

    let mut load_model = |path: &'static str| {
        let (graph, clips) = AnimationGraph::from_clips([
            asset_server.load(GltfAssetLabel::Animation(MODEL_IDLE_CLIP).from_asset(path)),
            asset_server.load(GltfAssetLabel::Animation(MODEL_WORKING_CLIP).from_asset(path)),
        ]);
        BuildingModel {
            scene: asset_server.load(GltfAssetLabel::Scene(0).from_asset(path)),
            graph: graphs.add(graph),
            idle: clips[0],
            working: clips[1],
        }
    };
    let models: HashMap<BuildingKind, BuildingModel> = BUILDING_MODELS
        .iter()
        .map(|&(kind, path)| (kind, load_model(path)))
        .collect();

    commands.insert_resource(BuildingAssets {
        unit_cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cable: meshes.add(Cuboid::new(0.05, 0.05, 1.0)),
        belt: meshes.add(Cuboid::new(0.6, 0.08, 1.0)),
        belt_rail: meshes.add(Cuboid::new(0.06, 0.14, 1.0)),
        pipe: meshes
            .add(Mesh::from(Cylinder::new(0.16, 1.0)).rotated_by(Quat::from_rotation_x(FRAC_PI_2))),
        pipe_empty: metal(&mut materials, Color::srgb(0.55, 0.57, 0.60)),
        pipe_materials: FluidKind::all()
            .map(|kind| {
                let [r, g, b] = kind.rgb();
                (kind, metal(&mut materials, Color::srgb(r, g, b)))
            })
            .collect(),
        chevron: meshes.add(Triangle3d::new(
            Vec3::new(0.0, 0.0, -0.17),
            Vec3::new(-0.2, 0.0, 0.11),
            Vec3::new(0.2, 0.0, 0.11),
        )),
        item_meshes,
        parts,
        models,
        foundation_material: plain(&mut materials, Color::srgb(0.52, 0.52, 0.50)),
        // Câbles mats : sinon le reflet du ciel les rend beiges.
        cable_material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.05, 0.05, 0.05),
            perceptual_roughness: 0.95,
            reflectance: 0.1,
            ..default()
        }),
        belt_material: plain(&mut materials, Color::srgb(0.16, 0.16, 0.18)),
        rail_material: plain(&mut materials, Color::srgb(0.40, 0.41, 0.44)),
        chevron_material: plain(&mut materials, Color::srgb(0.85, 0.68, 0.18)),
        item_materials,
        light_active,
        light_waiting,
        light_no_power,
        light_off,
        pole_lamp_on,
        pole_lamp_off,
        ghost_valid: ghost(&mut materials, Color::srgba(0.3, 0.95, 0.45, 0.40)),
        ghost_invalid: ghost(&mut materials, Color::srgba(1.0, 0.25, 0.2, 0.40)),
        ghost_input: ghost(&mut materials, Color::srgba(0.25, 0.55, 1.0, 0.9)),
        ghost_output: ghost(&mut materials, Color::srgba(1.0, 0.85, 0.15, 0.9)),
        ghost_fluid: ghost(&mut materials, Color::srgba(0.15, 0.85, 0.55, 0.9)),
        module_body: meshes.add(Cuboid::new(
            2.0 * MODULE_HALF.x,
            2.0 * MODULE_HALF.y - 0.1,
            2.0 * MODULE_HALF.z,
        )),
        module_cap: meshes.add(Cuboid::new(0.35, 0.1, 0.35)),
        module_materials: [
            (ModuleKind::Speed, Color::srgb(0.12, 0.50, 0.62)),
            (ModuleKind::Efficiency, Color::srgb(0.22, 0.55, 0.28)),
        ]
        .into_iter()
        .map(|(kind, color)| (kind, plain(&mut materials, color)))
        .collect(),
        module_glow: [
            (ModuleKind::Speed, EMISSIVE_MODULE_SPEED),
            (ModuleKind::Efficiency, EMISSIVE_MODULE_EFF),
        ]
        .into_iter()
        .map(|(kind, emissive)| (kind, glow(&mut materials, Color::WHITE, emissive)))
        .collect(),
        module_idle: plain(&mut materials, Color::srgb(0.15, 0.15, 0.17)),
    });
}

fn building_transform(b: &PlacedBuilding) -> Transform {
    Transform::from_xyz(b.x, b.base_y, b.z)
        .with_rotation(Quat::from_rotation_y(f32::from(b.rotation) * FRAC_PI_2))
}

fn foundation_transform(b: &PlacedBuilding) -> Transform {
    let height = (b.base_y - b.foundation_bottom).max(0.01);
    let side = 2.0 * b.dims().half;
    Transform::from_xyz(0.0, -height / 2.0, 0.0).with_scale(Vec3::new(side, height, side))
}

/// Segment droit de `from` à `to` pour un maillage de longueur 1 le long de Z.
fn segment_transform(from: Vec3, to: Vec3) -> Transform {
    let length = from.distance(to).max(0.01);
    Transform::from_translation((from + to) / 2.0)
        .looking_at(to, Vec3::Y)
        .with_scale(Vec3::new(1.0, 1.0, length))
}

/// Un fantôme par type de bâtiment ; seul celui de l'outil choisi est affiché.
fn spawn_ghosts(mut commands: Commands, assets: Res<BuildingAssets>) {
    for kind in BuildingKind::ALL {
        commands
            .spawn((
                Name::new(format!("Fantôme : {}", kind.name())),
                Ghost(kind),
                Transform::default(),
                Visibility::Hidden,
            ))
            .with_children(|ghost| {
                ghost.spawn((
                    GhostPart,
                    Foundation,
                    NotShadowCaster,
                    Mesh3d(assets.unit_cube.clone()),
                    MeshMaterial3d(assets.ghost_valid.clone()),
                    Transform::default(),
                ));
                for part in &assets.parts[&kind] {
                    let material = match part.role {
                        PartRole::InputPort => &assets.ghost_input,
                        PartRole::OutputPort => &assets.ghost_output,
                        PartRole::FluidPort => &assets.ghost_fluid,
                        _ => &assets.ghost_valid,
                    };
                    let mut entity = ghost.spawn((
                        GhostPart,
                        NotShadowCaster,
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_translation(part.offset).with_rotation(part.rotation),
                    ));
                    if matches!(
                        part.role,
                        PartRole::InputPort | PartRole::OutputPort | PartRole::FluidPort
                    ) {
                        entity.insert(GhostPort);
                    }
                }
            });
    }
    commands.spawn((
        Name::new("Fantôme : module"),
        ModuleGhost,
        NotShadowCaster,
        Mesh3d(assets.module_body.clone()),
        MeshMaterial3d(assets.ghost_valid.clone()),
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        Name::new("Fantôme : conduite"),
        PipeGhost,
        NotShadowCaster,
        Mesh3d(assets.pipe.clone()),
        MeshMaterial3d(assets.ghost_valid.clone()),
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        Name::new("Fantôme : convoyeur"),
        ConveyorGhost,
        NotShadowCaster,
        Mesh3d(assets.belt.clone()),
        MeshMaterial3d(assets.ghost_valid.clone()),
        Transform::default(),
        Visibility::Hidden,
    ));
}

fn spawn_hud(mut commands: Commands) {
    use crate::ui::theme::{
        ACCENT, FONT_BODY, FONT_HEAD, FONT_SMALL, MUTED, PRICE_TEXT, panel_node, spawn_hints,
    };
    let undo_key = if cfg!(target_os = "macos") {
        "⌘Z"
    } else {
        "Ctrl+Z"
    };
    commands
        .spawn((
            HudRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexEnd,
                padding: UiRect::bottom(Val::Px(16.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                BuildHud,
                panel_node(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(5.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(9.0)),
                    max_width: Val::Percent(82.0),
                    ..default()
                }),
                Pickable::IGNORE,
                Visibility::Hidden,
            ))
            .with_children(|bar| {
                bar.spawn((
                    BuildHudHeader,
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(18.0),
                        flex_wrap: FlexWrap::Wrap,
                        row_gap: Val::Px(2.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|header| {
                    header
                        .spawn((
                            Node {
                                align_items: AlignItems::Baseline,
                                column_gap: Val::Px(10.0),
                                flex_wrap: FlexWrap::Wrap,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|left| {
                            left.spawn((
                                BuildHudField::Title,
                                Text::new(""),
                                TextFont::from_font_size(FONT_HEAD),
                                TextColor(Color::WHITE),
                                Pickable::IGNORE,
                            ));
                            left.spawn((
                                BuildHudField::Meta,
                                Text::new(""),
                                TextFont::from_font_size(FONT_SMALL),
                                TextColor(MUTED),
                                Pickable::IGNORE,
                            ));
                        });
                    header.spawn((
                        BuildHudField::Cost,
                        Text::new(""),
                        TextFont::from_font_size(FONT_SMALL),
                        TextColor(PRICE_TEXT),
                        Pickable::IGNORE,
                    ));
                });
                bar.spawn((
                    BuildHudField::Recipe,
                    Text::new(""),
                    TextFont::from_font_size(FONT_SMALL),
                    TextColor(ACCENT),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                bar.spawn((
                    BuildHudField::Status,
                    Text::new(""),
                    TextFont::from_font_size(FONT_BODY),
                    TextColor(Color::WHITE),
                    Pickable::IGNORE,
                ));
                bar.spawn((
                    BuildHudField::Feedback,
                    Text::new(""),
                    TextFont::from_font_size(FONT_SMALL),
                    TextColor(ACCENT),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                bar.spawn((
                    BuildHudHints,
                    Node {
                        margin: UiRect::top(Val::Px(2.0)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|hints| {
                    spawn_hints(
                        hints,
                        &[
                            ("Clic G", "poser"),
                            ("R", "tourner"),
                            ("Clic D", "démonter"),
                            (undo_key, "annuler"),
                            ("A/Q", "pipette"),
                            ("B", "menu"),
                            ("Échap", "arrêter"),
                        ],
                    );
                });
            });
        });
}

/// Pipette (A en AZERTY, Q en QWERTY, ou clic molette) : reprend ce qui est visé —
/// bâtiment (avec son orientation et sa recette), tapis, conduite ou module.
#[allow(clippy::too_many_arguments)]
fn pipette(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    target: Res<Target>,
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    session: Res<GameSession>,
    mut build: ResMut<BuildMode>,
    mut feedback: ResMut<BuildFeedback>,
    time: Res<Time<Real>>,
) {
    if !keys.just_pressed(KeyCode::KeyQ) && !mouse.just_pressed(MouseButton::Middle) {
        return;
    }
    let mut rotation = None;
    let mut recipe = None;
    let tool = match target.0 {
        Aim::Building { id, .. } => {
            let Some(placed) = buildings.0.get(id) else {
                return;
            };
            rotation = Some(placed.rotation);
            if let Some(Machine::Crafter(a)) = sim.world.building(id).map(|b| &b.machine) {
                recipe = a.recipe();
            }
            BuildTool::Building(placed.kind)
        }
        Aim::Conveyor { .. } => BuildTool::Conveyor,
        Aim::Pipe { .. } => BuildTool::Pipe,
        Aim::Module { id, .. } => match sim.world.module(id) {
            Some(module) => BuildTool::Module(module.kind),
            None => return,
        },
        _ => {
            feedback.show(
                "Pipette : vise un bâtiment, un tapis, une conduite ou un module.",
                &time,
            );
            return;
        }
    };
    if let Some(reason) = tool.locked_reason(&sim, session.creative) {
        feedback.show(format!("Pipette : {} — {reason}", tool.name()), &time);
        return;
    }
    build.select(tool);
    if let Some(rotation) = rotation {
        build.rotation = rotation;
    }
    // Une recette encore verrouillée n'est pas reprise.
    build.recipe = recipe
        .filter(|&r| is_unlocked(Unlock::Recipe(r), sim.world.deliveries(), session.creative));
    let with_recipe = build
        .recipe
        .map(|r| format!(" · recette : {}", r.name()))
        .unwrap_or_default();
    feedback.show(format!("Pipette : {}{with_recipe}", tool.name()), &time);
}

fn rotate_key(keys: Res<ButtonInput<KeyCode>>, mut build: ResMut<BuildMode>) {
    if build.active && keys.just_pressed(KeyCode::KeyR) {
        build.rotation = (build.rotation + 1) % 4;
    }
}

fn update_preview(
    build: Res<BuildMode>,
    target: Res<Target>,
    terrain: Res<Terrain>,
    deposits: Res<Deposits>,
    rocks: Res<Rocks>,
    plants: Res<Plants>,
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    player: Single<&Transform, With<Player>>,
    mut current: ResMut<Preview>,
) {
    *current = Preview::default();
    if !build.active {
        return;
    }
    match build.tool {
        BuildTool::Building(kind) => {
            // Le terrain, ou une fondation (dessus pour construire ou empiler, côté pour
            // prolonger).
            let point = match target.0 {
                Aim::Ground { point, .. } => Some(point),
                Aim::Building { id, distance }
                    if buildings
                        .0
                        .get(id)
                        .is_some_and(|b| b.kind == BuildingKind::Foundation) =>
                {
                    Some(player.translation + player.forward().as_vec3() * distance)
                }
                _ => None,
            };
            if let Some(point) = point {
                let ctx = PlacementContext {
                    field: &terrain.0,
                    deposits: &deposits.0,
                    rocks: &rocks.0,
                    plants: &plants.0,
                    sim: &sim.world,
                    placed: &buildings.0,
                    player: (player.translation, PLAYER_RADIUS),
                };
                current.building = Some(preview(kind, point, build.rotation, &ctx));
            }
        }
        BuildTool::Module(kind) => {
            // Machine visée : directement, ou à travers un module déjà posé sur son toit.
            let (host, distance) = match target.0 {
                Aim::Building { id, distance } => (id, distance),
                Aim::Module { id, distance } => match sim.world.module(id) {
                    Some(m) => (m.host, distance),
                    None => return,
                },
                _ => return,
            };
            let hit = player.translation + player.forward().as_vec3() * distance;
            current.module = preview_module(kind, host, hit, &sim.world, &buildings.0);
        }
        BuildTool::Conveyor => {
            let Some(from) = build.conveyor_from else {
                return;
            };
            // Point visé : choisit l'entrée la plus proche sur un bâtiment (l'assembleur en
            // a deux), et sert d'extrémité à l'aperçu quand on ne vise pas de bâtiment.
            let forward = player.forward().as_vec3();
            let aim_point = match target.0 {
                Aim::Ground { point, .. } => point,
                Aim::Building { distance, .. } => player.translation + forward * distance,
                _ => player.translation + forward * 6.0,
            };
            current.conveyor = preview_conveyor(
                from,
                target.0.building(),
                aim_point,
                &sim.world,
                &buildings.0,
                &terrain.0,
            );
        }
        BuildTool::Pipe => {
            let forward = player.forward().as_vec3();
            let aim_point = match target.0 {
                Aim::Ground { point, .. } => point,
                Aim::Building { distance, .. } => player.translation + forward * distance,
                _ => player.translation + forward * 6.0,
            };
            let Some(from) = build.pipe_from else {
                current.pipe_hover = target.0.building().and_then(|id| {
                    let port = buildings.0.get(id)?.nearest_fluid_port(aim_point)?;
                    Some(FluidPort { building: id, port })
                });
                return;
            };
            current.pipe = preview_pipe(
                from,
                target.0.building(),
                aim_point,
                &sim.world,
                &buildings.0,
                &terrain.0,
            );
        }
    }
}

/// Verrou et prix de ce qui est visé : la pose est refusée s'il manque quelque chose.
fn check_cost(
    build: Res<BuildMode>,
    session: Res<GameSession>,
    sim: Res<Simulation>,
    inventory: Res<PlayerInventory>,
    mut preview: ResMut<Preview>,
) {
    if !build.active {
        return;
    }
    if let Some(reason) = build.tool.locked_reason(&sim, session.creative) {
        preview.blocked = Some(reason);
        return;
    }
    if session.creative {
        return;
    }
    let cost = match build.tool {
        BuildTool::Building(kind) => building_cost(kind),
        BuildTool::Module(kind) => module_cost(kind),
        // Le prix d'un convoyeur dépend de sa longueur : connu une fois l'arrivée visée.
        BuildTool::Conveyor => match &preview.conveyor {
            Some(c) if c.to.is_some() => conveyor_cost(c.start.distance(c.end)),
            _ => return,
        },
        BuildTool::Pipe => match &preview.pipe {
            Some(p) if p.to.is_some() => pipe_cost(p.start.distance(p.end)),
            _ => return,
        },
    };
    let missing = tech::missing(&inventory.0, &cost);
    if !missing.is_empty() {
        preview.blocked = Some(format!(
            "il manque {} (coût : {})",
            describe(&missing),
            describe(&cost)
        ));
    }
    preview.cost = cost;
}

/// Objets contenus dans une machine (rendus au joueur quand on la démonte).
fn machine_contents(machine: &Machine) -> Cost {
    let mut items = Vec::new();
    match machine {
        Machine::Extractor(e) => items.push((e.output().kind(), e.output().count())),
        Machine::Furnace(f) => {
            for stack in [f.input().stack(), f.output().stack()]
                .into_iter()
                .flatten()
            {
                items.push((stack.kind, stack.count));
            }
        }
        Machine::Crafter(a) => {
            let slots = (0..).map_while(|i| a.input(i)).chain([a.output()]);
            for stack in slots.filter_map(|slot| slot.stack()) {
                items.push((stack.kind, stack.count));
            }
        }
        Machine::Storage(inventory) => {
            for stack in inventory.slots().iter().flatten() {
                items.push((stack.kind, stack.count));
            }
        }
        Machine::FuelGenerator(g) => {
            if let Some(stack) = g.fuel().stack() {
                items.push((stack.kind, stack.count));
            }
        }
        Machine::Splitter(r) | Machine::Merger(r) => {
            for kind in r.queue() {
                items.push((kind, 1));
            }
        }
        Machine::SmartSplitter(r) => {
            for kind in r.queue() {
                items.push((kind, 1));
            }
        }
        // Les fluides ne vont pas dans l'inventaire : voir `fluid_lost`.
        Machine::Generator(_)
        | Machine::Pole
        | Machine::Hub
        | Machine::Foundation
        | Machine::FluidSource(_)
        | Machine::Reservoir(_)
        | Machine::Workbench
        | Machine::SurveyStation(_)
        | Machine::AccumulatorBank(_) => {}
    }
    items.retain(|&(_, count)| count > 0);
    items
}

/// Fluide perdu au démontage d'une machine : « 40 L d'eau douce ».
fn fluid_lost(machine: &Machine) -> Vec<String> {
    (0..machine.kind().fluid_ports())
        .filter_map(|port| machine.fluid_tank(port)?.stack())
        // Les deux côtés d'un réservoir partagent une cuve.
        .take(if machine.kind() == BuildingKind::FluidReservoir {
            1
        } else {
            usize::MAX
        })
        .map(|stack| stack.kind.quantity(stack.amount))
        .collect()
}

/// Prix d'une conduite, rendu à son démontage (hors mode créatif).
fn pipe_salvage(
    sim: &SimWorld,
    buildings: &PlacedBuildings,
    id: BuildingId,
    creative: bool,
) -> Cost {
    let Some(pipe) = sim.pipe(id) else {
        return Vec::new();
    };
    let [a, b] = pipe.ends();
    match buildings.pipe_ends(a, b) {
        Some((from, to)) if !creative => pipe_cost(from.distance(to)),
        _ => Vec::new(),
    }
}

/// Objets d'un convoyeur et, hors mode créatif, son prix : ce que rend son démontage.
fn conveyor_salvage(
    sim: &SimWorld,
    buildings: &PlacedBuildings,
    id: BuildingId,
    creative: bool,
) -> Cost {
    let Some(conveyor) = sim.conveyor(id) else {
        return Vec::new();
    };
    let mut items: Cost = conveyor.items().map(|(kind, _)| (kind, 1)).collect();
    if !creative
        && let Some((from, to)) = buildings.conveyor_ends(
            conveyor.from,
            conveyor.from_port,
            conveyor.to,
            conveyor.to_port,
        )
    {
        items.extend(conveyor_cost(from.distance(to)));
    }
    items
}

/// Rend `items` au joueur et prépare le message : « +10 plaques de fer ».
/// Vérifie sur une copie de l'inventaire que tous les objets à restituer tiennent sans
/// aucune perte. Retourne les quantités excédentaires si l'inventaire est trop plein.
fn check_refund_fits(inventory: &crate::inventory::Inventory, items: &[(ItemKind, u32)]) -> Result<(), Cost> {
    if items.is_empty() {
        return Ok(());
    }
    let mut merged: Cost = Vec::new();
    for &(kind, count) in items {
        if count == 0 {
            continue;
        }
        match merged.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += count,
            None => merged.push((kind, count)),
        }
    }
    let mut trial = inventory.clone();
    let overflow = tech::refund(&mut trial, &merged);
    if overflow.is_empty() {
        Ok(())
    } else {
        Err(overflow)
    }
}

fn give_back(inventory: &mut PlayerInventory, items: &[(ItemKind, u32)], what: &str) -> String {
    // Regroupe par type pour un message lisible.
    let mut merged: Cost = Vec::new();
    for &(kind, count) in items {
        match merged.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += count,
            None => merged.push((kind, count)),
        }
    }
    let lost = tech::refund(&mut inventory.0, &merged);
    let mut message = if merged.is_empty() {
        format!("{what} démonté")
    } else {
        format!("{what} démonté : +{}", describe(&merged))
    };
    if !lost.is_empty() {
        message.push_str(&format!(" · inventaire plein, perdu : {}", describe(&lost)));
    }
    message
}

fn update_ghosts(
    preview: Res<Preview>,
    assets: Res<BuildingAssets>,
    mut ghosts: Query<(&Ghost, &mut Transform, &mut Visibility, &Children)>,
    mut parts: Query<
        (
            &mut MeshMaterial3d<StandardMaterial>,
            Has<Foundation>,
            Has<GhostPort>,
            &mut Transform,
        ),
        (With<GhostPart>, Without<Ghost>),
    >,
    belt: Single<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<ConveyorGhost>, Without<Ghost>, Without<GhostPart>),
    >,
    module_ghost: Single<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (
            With<ModuleGhost>,
            Without<ConveyorGhost>,
            Without<Ghost>,
            Without<GhostPart>,
        ),
    >,
    pipe_ghost: Single<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (
            With<PipeGhost>,
            Without<ModuleGhost>,
            Without<ConveyorGhost>,
            Without<Ghost>,
            Without<GhostPart>,
        ),
    >,
) {
    let affordable = preview.blocked.is_none();
    let material_for = |ok: bool| {
        if ok && affordable {
            &assets.ghost_valid
        } else {
            &assets.ghost_invalid
        }
    };
    for (Ghost(kind), mut transform, mut visibility, children) in &mut ghosts {
        let Some(p) = preview
            .building
            .as_ref()
            .filter(|p| p.building.kind == *kind)
        else {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            continue;
        };
        *visibility = Visibility::Inherited;
        *transform = building_transform(&p.building);
        let material = material_for(p.result.is_ok());
        for child in children {
            if let Ok((mut part_material, is_foundation, is_port, mut part_transform)) =
                parts.get_mut(*child)
            {
                if !is_port && part_material.0 != *material {
                    part_material.0 = material.clone();
                }
                if is_foundation {
                    *part_transform = foundation_transform(&p.building);
                }
            }
        }
    }

    let (mut transform, mut visibility, mut material) = module_ghost.into_inner();
    match &preview.module {
        Some(m) => {
            *visibility = Visibility::Inherited;
            *transform = Transform::from_translation(m.position + Vec3::Y * MODULE_HALF.y);
            let wanted = material_for(m.result.is_ok());
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
        }
        None => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }

    let (mut transform, mut visibility, mut material) = pipe_ghost.into_inner();
    match &preview.pipe {
        Some(p) if p.start.distance(p.end) > 0.1 => {
            *visibility = Visibility::Inherited;
            *transform = segment_transform(p.start, p.end);
            let wanted = material_for(p.result.is_ok());
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
        }
        _ => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }

    let (mut transform, mut visibility, mut material) = belt.into_inner();
    match &preview.conveyor {
        Some(c) if c.start.distance(c.end) > 0.1 => {
            *visibility = Visibility::Inherited;
            *transform = segment_transform(c.start, c.end);
            let wanted = material_for(c.result.is_ok());
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
        }
        _ => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn place(
    (mouse, keys): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>),
    mut build: ResMut<BuildMode>,
    mut history: ResMut<PlacedHistory>,
    session: Res<GameSession>,
    preview: Res<Preview>,
    target: Res<Target>,
    (terrain, rocks, deposits, plants): (Res<Terrain>, Res<Rocks>, Res<Deposits>, Res<Plants>),
    player: Single<&Transform, With<Player>>,
    assets: Res<BuildingAssets>,
    mut commands: Commands,
    mut sim: ResMut<Simulation>,
    mut buildings: ResMut<Buildings>,
    mut entities: ResMut<BuildingEntities>,
    mut inventory: ResMut<PlayerInventory>,
    mut feedback: ResMut<BuildFeedback>,
    (time, mut sounds): (Res<Time<Real>>, MessageWriter<PlaySound>),
) {
    if !build.active || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if let Some(reason) = &preview.blocked {
        feedback.text = format!("Impossible : {reason}");
        feedback.until = time.elapsed_secs() + 3.0;
        sounds.write(PlaySound(SoundCue::Error));
        return;
    }
    let placed_before = history.total;
    let cost = preview.cost.clone();
    match build.tool {
        BuildTool::Conveyor => {
            if let Some(id) =
                place_conveyor(&mut build, &preview, &target, &mut sim, &mut inventory)
            {
                history.push(Aim::Conveyor { id, distance: 0.0 });
            }
        }
        BuildTool::Pipe => {
            let placed = place_pipe(
                &mut build,
                &preview,
                &target,
                &mut sim,
                &buildings,
                &mut inventory,
            );
            let message = match placed {
                Ok(id) => {
                    history.push(Aim::Pipe { id, distance: 0.0 });
                    None
                }
                Err(message) => message,
            };
            if let Some(message) = message {
                feedback.text = message;
                feedback.until = time.elapsed_secs() + 3.0;
            }
        }
        BuildTool::Module(kind) => {
            let Some(p) = &preview.module else {
                return;
            };
            match p
                .result
                .and_then(|()| sim.world.attach_module(p.host, p.socket, kind))
            {
                Ok(id) => {
                    tech::pay(&mut inventory.0, &cost);
                    history.push(Aim::Module { id, distance: 0.0 });
                    info!(
                        "{} #{} fixé sur #{} (emplacement {})",
                        kind.name(),
                        id.0,
                        p.host.0,
                        p.socket + 1
                    );
                }
                Err(error) => info!("Module refusé : {}", error.message()),
            }
        }
        BuildTool::Building(_) => {
            let Some(preview) = &preview.building else {
                return;
            };
            if let Err(error) = preview.result {
                info!("Pose refusée : {}", error.message());
                sounds.write(PlaySound(SoundCue::Error));
                return;
            }
            let building = preview.building.clone();
            let id = match building.kind {
                BuildingKind::Extractor => {
                    let Some(deposit) = preview.deposit.and_then(|id| deposits.0.get(id)) else {
                        return;
                    };
                    sim.world.add_extractor(deposit)
                }
                BuildingKind::HeliumWell => {
                    let Some(deposit) = preview.deposit.and_then(|id| deposits.0.get(id)) else {
                        return;
                    };
                    sim.world.add_helium_well(deposit)
                }
                kind => match sim.world.add_building(kind, building.x, building.z) {
                    Some(id) => id,
                    None => return,
                },
            };
            tech::pay(&mut inventory.0, &cost);
            history.push(Aim::Building { id, distance: 0.0 });
            // Recette reprise à la pipette, si c'est la même machine.
            if let Some(recipe) = build.recipe
                && building.kind.crafter() == Some(recipe.machine())
                && is_unlocked(
                    Unlock::Recipe(recipe),
                    sim.world.deliveries(),
                    session.creative,
                )
                && let Some(Machine::Crafter(a)) =
                    sim.world.building_mut(id).map(|b| &mut b.machine)
            {
                a.set_recipe(recipe);
            }
            let entity = spawn_building(&mut commands, &assets, id, &building);
            entities.0.insert(id, entity);
            let center_kind = building.kind;
            let (cx, cz, base_y, rot) = (building.x, building.z, building.base_y, building.rotation);
            info!(
                "{} #{} posé en ({:.0}, {:.0}) · relié à {} bâtiment(s)",
                building.kind.name(),
                id.0,
                building.x,
                building.z,
                preview.connections
            );
            buildings.0.insert(id, building);

            // Maj+clic sur une fondation : étend une dalle 3×3 en un seul geste.
            let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
            if shift && center_kind == BuildingKind::Foundation {
                let unit = if session.creative {
                    Vec::new()
                } else {
                    building_cost(BuildingKind::Foundation)
                };
                let mut added = 1u32;
                let step = placement::FOUNDATION_CELL_M;
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dz == 0 {
                            continue;
                        }
                        if !session.creative && !tech::missing(&inventory.0, &unit).is_empty() {
                            break;
                        }
                        let (nx, nz) = (cx + dx as f32 * step, cz + dz as f32 * step);
                        let ctx = PlacementContext {
                            field: &terrain.0,
                            rocks: &rocks.0,
                            deposits: &deposits.0,
                            sim: &sim.world,
                            placed: &buildings.0,
                            plants: &plants.0,
                            player: (player.translation, PLAYER_RADIUS),
                        };
                        let neighbor = placement::preview(
                            BuildingKind::Foundation,
                            Vec3::new(nx, base_y, nz),
                            rot,
                            &ctx,
                        );
                        if neighbor.result.is_ok()
                            && (neighbor.building.base_y - base_y).abs() < 0.01
                            && let Some(nid) =
                                sim.world.add_building(BuildingKind::Foundation, nx, nz)
                        {
                            if !session.creative {
                                tech::pay(&mut inventory.0, &unit);
                            }
                            history.push(Aim::Building {
                                id: nid,
                                distance: 0.0,
                            });
                            let nent = spawn_building(&mut commands, &assets, nid, &neighbor.building);
                            entities.0.insert(nid, nent);
                            buildings.0.insert(nid, neighbor.building);
                            added += 1;
                        }
                    }
                }
                feedback.show(format!("Grille de fondations : {added} dalles posées"), &time);
            }
        }
    }
    if history.total != placed_before {
        sounds.write(PlaySound(SoundCue::Place));
    }
}

/// Premier clic : choisir la sortie de départ. Second clic : choisir l'entrée d'arrivée.
fn place_conveyor(
    build: &mut BuildMode,
    preview: &Preview,
    target: &Target,
    sim: &mut Simulation,
    inventory: &mut PlayerInventory,
) -> Option<BuildingId> {
    match build.conveyor_from {
        None => {
            let id = target.0.building()?;
            match sim.world.output_free(id) {
                Ok(()) => build.conveyor_from = Some(id),
                Err(error) => info!("Convoyeur : {}", error.message()),
            }
            None
        }
        Some(from) => {
            let p = preview.conveyor.as_ref()?;
            if let Err(issue) = p.result {
                info!("Convoyeur refusé : {}", issue.message());
                return None;
            }
            let to = p.to?;
            match sim
                .world
                .add_conveyor(from, p.from_port, to, p.to_port, p.start.distance(p.end))
            {
                Ok(id) => {
                    tech::pay(&mut inventory.0, &preview.cost);
                    info!(
                        "Convoyeur #{} posé de #{} vers #{} ({:.1} m)",
                        id.0,
                        from.0,
                        to.0,
                        p.start.distance(p.end)
                    );
                    build.conveyor_from = None;
                    Some(id)
                }
                Err(error) => {
                    info!("Convoyeur refusé : {}", error.message());
                    None
                }
            }
        }
    }
}

/// Premier clic : choisir la prise de départ (la plus proche du point visé). Second clic :
/// relier la prise d'arrivée. Retourne la conduite posée, sinon un éventuel message de
/// refus à afficher.
fn place_pipe(
    build: &mut BuildMode,
    preview: &Preview,
    target: &Target,
    sim: &mut Simulation,
    buildings: &Buildings,
    inventory: &mut PlayerInventory,
) -> Result<BuildingId, Option<String>> {
    match build.pipe_from {
        None => {
            let id = target.0.building().ok_or(None)?;
            match preview.pipe_hover {
                Some(port) => {
                    build.pipe_from = Some(port);
                    Err(None)
                }
                None => Err(buildings
                    .0
                    .get(id)
                    .map(|b| format!("Conduite : {} n'a pas de prise de fluide", b.kind.name()))),
            }
        }
        Some(from) => {
            let p = preview.pipe.as_ref().ok_or(None)?;
            if let Err(issue) = p.result {
                return Err(Some(format!("Conduite refusée : {}", issue.message())));
            }
            let to = p.to.ok_or(None)?;
            match sim.world.add_pipe(from, to, p.start.distance(p.end)) {
                Ok(id) => {
                    tech::pay(&mut inventory.0, &preview.cost);
                    info!(
                        "Conduite #{} posée de #{} vers #{} ({:.1} m)",
                        id.0,
                        from.building.0,
                        to.building.0,
                        p.start.distance(p.end)
                    );
                    build.pipe_from = None;
                    Ok(id)
                }
                Err(error) => Err(Some(format!("Conduite refusée : {}", error.message()))),
            }
        }
    }
}

fn spawn_building(
    commands: &mut Commands,
    assets: &BuildingAssets,
    id: BuildingId,
    building: &PlacedBuilding,
) -> Entity {
    commands
        .spawn((
            Name::new(format!("{} #{}", building.kind.name(), id.0)),
            building_transform(building),
            Visibility::default(),
        ))
        .with_children(|root| {
            root.spawn((
                Mesh3d(assets.unit_cube.clone()),
                MeshMaterial3d(assets.foundation_material.clone()),
                foundation_transform(building),
            ));
            let model = assets.models.get(&building.kind);
            if let Some(model) = model {
                root.spawn((
                    ModelRoot(id, building.kind),
                    WorldAssetRoot(model.scene.clone()),
                    // Blender : façade vers -Y, exportée vers +Z (glTF) ; on la tourne vers -Z,
                    // l'avant du bâtiment (côté sortie).
                    Transform::from_rotation(Quat::from_rotation_y(PI)),
                ));
            }
            for part in &assets.parts[&building.kind] {
                if model.is_some() && part.role == PartRole::Plain {
                    continue;
                }
                let mut entity = root.spawn((
                    Mesh3d(part.mesh.clone()),
                    MeshMaterial3d(part.material.clone()),
                    Transform::from_translation(part.offset).with_rotation(part.rotation),
                ));
                match part.role {
                    PartRole::Light => {
                        entity.insert(StatusLight(id));
                    }
                    PartRole::PoleLamp => {
                        entity.insert(PoleLamp(id));
                    }
                    PartRole::Plain
                    | PartRole::InputPort
                    | PartRole::OutputPort
                    | PartRole::FluidPort => {}
                }
            }
            if let Some((kind, offset, color, range, nominal_lumens)) =
                factory_light_spec(building.kind)
            {
                root.spawn((
                    FactoryLight {
                        id,
                        kind,
                        nominal_lumens,
                    },
                    PointLight {
                        color,
                        intensity: 0.0,
                        range,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(offset),
                    Visibility::Hidden,
                ));
            }
        })
        .id()
}

/// Caractéristiques de la lumière locale d'un bâtiment (`None` s'il n'éclaire pas).
fn factory_light_spec(kind: BuildingKind) -> Option<(FactoryLightKind, Vec3, Color, f32, f32)> {
    match kind {
        BuildingKind::Pole => Some((
            FactoryLightKind::Pole,
            Vec3::new(0.0, 3.50, 0.0),
            Color::srgb(1.0, 0.80, 0.48),
            19.0,
            1_300_000.0,
        )),
        BuildingKind::Furnace => Some((
            FactoryLightKind::Forge,
            Vec3::new(0.0, 0.95, -1.65),
            Color::srgb(1.0, 0.44, 0.12),
            10.0,
            380_000.0,
        )),
        BuildingKind::BiomassBurner | BuildingKind::CoalGenerator => Some((
            FactoryLightKind::Forge,
            Vec3::new(0.0, 1.0, -1.3),
            Color::srgb(1.0, 0.48, 0.16),
            11.0,
            360_000.0,
        )),
        BuildingKind::Extractor => Some((
            FactoryLightKind::Laser,
            Vec3::new(0.0, 1.35, -0.45),
            Color::srgb(0.28, 0.86, 1.0),
            10.0,
            320_000.0,
        )),
        BuildingKind::Hub => Some((
            FactoryLightKind::Hub,
            Vec3::new(0.0, 3.4, 0.0),
            Color::srgb(1.0, 0.82, 0.40),
            18.0,
            750_000.0,
        )),
        _ => None,
    }
}

/// Clic droit : annule un convoyeur en cours, sinon démonte ce qui est visé.
/// Le contenu revient dans l'inventaire et, hors mode créatif, le prix est remboursé
/// (y compris les convoyeurs et modules qui partent avec un bâtiment).
#[allow(clippy::too_many_arguments)]
fn remove(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    letters: Res<ButtonInput<Key>>,
    mut history: ResMut<PlacedHistory>,
    mut sounds: MessageWriter<PlaySound>,
    mut build: ResMut<BuildMode>,
    mut target: ResMut<Target>,
    mut commands: Commands,
    mut sim: ResMut<Simulation>,
    mut buildings: ResMut<Buildings>,
    mut entities: ResMut<BuildingEntities>,
    mut inventory: ResMut<PlayerInventory>,
    mut feedback: ResMut<BuildFeedback>,
    session: Res<GameSession>,
    time: Res<Time<Real>>,
) {
    // Ctrl+Z (⌘Z sur Mac) : la lettre tapée, pas la touche physique, pour l'AZERTY.
    let undo = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]) && letters
        .any_just_pressed([Key::Character("z".into()), Key::Character("Z".into())]);
    let aim = if build.active && mouse.just_pressed(MouseButton::Right) {
        if build.conveyor_from.take().is_some() {
            info!("Convoyeur annulé");
            return;
        }
        if build.pipe_from.take().is_some() {
            info!("Conduite annulée");
            return;
        }
        target.0
    } else if undo {
        // La dernière pose encore debout (une pose déjà démontée est oubliée).
        let world = &sim.world;
        let still_there = |aim: &Aim| match *aim {
            Aim::Building { id, .. } => world.building(id).is_some(),
            Aim::Conveyor { id, .. } => world.conveyor(id).is_some(),
            Aim::Pipe { id, .. } => world.pipe(id).is_some(),
            Aim::Module { id, .. } => world.module(id).is_some(),
            _ => false,
        };
        while history.recent.last().is_some_and(|aim| !still_there(aim)) {
            history.recent.pop();
        }
        match history.recent.pop() {
            Some(aim) => aim,
            None => {
                feedback.show("Rien à annuler.", &time);
                return;
            }
        }
    } else {
        return;
    };
    let creative = session.creative;
    let reject_full = |overflow: Cost,
                       history: &mut PlacedHistory,
                       feedback: &mut BuildFeedback,
                       sounds: &mut MessageWriter<PlaySound>| {
        if undo {
            history.push(aim);
        }
        sounds.write(PlaySound(SoundCue::Error));
        feedback.show(
            format!(
                "Démontage bloqué : inventaire trop plein (manque de place pour {}).",
                describe(&overflow)
            ),
            &time,
        );
    };
    let message = match aim {
        Aim::Module { id, .. } => {
            let Some(module) = sim.world.module(id) else {
                return;
            };
            let refund = if creative {
                Vec::new()
            } else {
                module_cost(module.kind)
            };
            if let Err(overflow) = check_refund_fits(&inventory.0, &refund) {
                reject_full(overflow, &mut history, &mut feedback, &mut sounds);
                return;
            }
            let Some(module) = sim.world.detach_module(id) else {
                return;
            };
            give_back(&mut inventory, &refund, module.kind.name())
        }
        Aim::Conveyor { id, .. } => {
            let salvage = conveyor_salvage(&sim.world, &buildings.0, id, creative);
            if let Err(overflow) = check_refund_fits(&inventory.0, &salvage) {
                reject_full(overflow, &mut history, &mut feedback, &mut sounds);
                return;
            }
            if sim.world.remove_conveyor(id).is_none() {
                return;
            }
            give_back(&mut inventory, &salvage, "Convoyeur")
        }
        Aim::Pipe { id, .. } => {
            let salvage = pipe_salvage(&sim.world, &buildings.0, id, creative);
            if let Err(overflow) = check_refund_fits(&inventory.0, &salvage) {
                reject_full(overflow, &mut history, &mut feedback, &mut sounds);
                return;
            }
            if sim.world.remove_pipe(id).is_none() {
                return;
            }
            give_back(&mut inventory, &salvage, "Conduite")
        }
        Aim::Building { id, .. } => {
            let Some(building) = sim.world.building(id) else {
                return;
            };
            let kind = building.machine.kind();
            let resting = buildings.0.resting_on(id);
            if resting > 0 {
                let message = format!(
                    "Fondation occupée : démonte d'abord ce qui est posé dessus ({resting})."
                );
                feedback.text = message;
                feedback.until = time.elapsed_secs() + 3.0;
                sounds.write(PlaySound(SoundCue::Error));
                return;
            }
            let mut salvage = machine_contents(&building.machine);
            if !creative {
                salvage.extend(building_cost(kind));
                for (_, module) in sim.world.modules_of(id) {
                    salvage.extend(module_cost(module.kind));
                }
            }
            let attached: Vec<BuildingId> = sim
                .world
                .conveyors()
                .filter(|(_, c)| c.from == id || c.to == id)
                .map(|(cid, _)| cid)
                .collect();
            for conveyor in attached {
                salvage.extend(conveyor_salvage(
                    &sim.world,
                    &buildings.0,
                    conveyor,
                    creative,
                ));
            }
            let pipes: Vec<BuildingId> = sim
                .world
                .pipes()
                .filter(|(_, p)| p.touches(id))
                .map(|(pid, _)| pid)
                .collect();
            for pipe in pipes {
                salvage.extend(pipe_salvage(&sim.world, &buildings.0, pipe, creative));
            }
            // Sécurise le démontage d'un coffre ou d'une machine pleine : aucune perte silencieuse.
            if let Err(overflow) = check_refund_fits(&inventory.0, &salvage) {
                reject_full(overflow, &mut history, &mut feedback, &mut sounds);
                return;
            }
            let lost = fluid_lost(&building.machine);
            sim.world.remove(id);
            buildings.0.remove(id);
            if let Some(entity) = entities.0.remove(&id) {
                commands.entity(entity).despawn();
            }
            let mut message = give_back(&mut inventory, &salvage, kind.name());
            if !lost.is_empty() {
                message.push_str(&format!(" · fluide perdu : {}", lost.join(", ")));
            }
            message
        }
        _ => return,
    };
    let message = if undo {
        format!("Annulé · {message}")
    } else {
        message
    };
    sounds.write(PlaySound(SoundCue::Remove));
    info!("{message}");
    feedback.show(message, &time);
    target.0 = Aim::Nothing;
}

/// Facteur appliqué aux émissions des voyants selon la nuit : la caméra ouvre son
/// exposition la nuit (2,4 stops), sans quoi les voyants deviennent des boules blanches.
fn night_emissive_scale(night: f32) -> f32 {
    2.0_f32.powf(-2.05 * night.clamp(0.0, 1.0))
}

/// Vrai si le poteau `id` appartient à un réseau électrique qui produit actuellement de la puissance.
fn is_pole_powered(world: &SimWorld, id: BuildingId) -> bool {
    world
        .grid()
        .network_of(id)
        .and_then(|net| world.grid().network(net))
        .is_some_and(|stats| stats.produced_w > 0)
}

/// Facteur d'allumage des lumières d'usine (0 en plein jour, monte au crépuscule, 1 la nuit).
fn factory_night_factor(daylight: &Daylight) -> f32 {
    (daylight.night + daylight.twilight * 0.55).clamp(0.0, 1.0)
}

/// Ajuste l'éclat des matériaux émissifs partagés (voyants, modules, lampes de poteau)
/// selon l'exposition nocturne. Ne touche aux matériaux que lorsque la nuit bouge.
fn adapt_emissives_to_night(
    daylight: Res<Daylight>,
    assets: Res<BuildingAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut last_night: Local<Option<f32>>,
) {
    if last_night.is_some_and(|prev| (prev - daylight.night).abs() < 0.005) {
        return;
    }
    *last_night = Some(daylight.night);
    let factor = GLOW * night_emissive_scale(daylight.night);
    for (handle, base) in [
        (&assets.light_active, EMISSIVE_ACTIVE),
        (&assets.light_waiting, EMISSIVE_WAITING),
        (&assets.light_no_power, EMISSIVE_NO_POWER),
        (&assets.pole_lamp_on, EMISSIVE_POLE_LAMP),
    ] {
        if let Some(mut mat) = materials.get_mut(handle) {
            mat.emissive = base * factor;
        }
    }
    for (kind, base) in [
        (ModuleKind::Speed, EMISSIVE_MODULE_SPEED),
        (ModuleKind::Efficiency, EMISSIVE_MODULE_EFF),
    ] {
        if let Some(handle) = assets.module_glow.get(&kind)
            && let Some(mut mat) = materials.get_mut(handle)
        {
            mat.emissive = base * factor;
        }
    }
}

/// Pilote les lampes de poteaux et les lumières locales des machines (fours, extracteurs,
/// hub, générateurs à combustible) selon l'heure, l'alimentation et la distance au joueur.
#[allow(clippy::too_many_arguments)]
fn update_factory_lights(
    sim: Res<Simulation>,
    daylight: Res<Daylight>,
    assets: Res<BuildingAssets>,
    time: Res<Time<Real>>,
    player: Single<&Transform, With<Player>>,
    mut lamps: Query<(&PoleLamp, &mut MeshMaterial3d<StandardMaterial>)>,
    mut lights: Query<(
        &FactoryLight,
        &GlobalTransform,
        &mut PointLight,
        &mut Visibility,
    )>,
) {
    let night_factor = factory_night_factor(&daylight);
    let lamps_wanted = night_factor > 0.05;
    for (PoleLamp(id), mut material) in &mut lamps {
        let on = lamps_wanted && is_pole_powered(&sim.world, *id);
        let wanted = if on {
            &assets.pole_lamp_on
        } else {
            &assets.pole_lamp_off
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }

    let now = time.elapsed_secs();
    let eye = player.translation;
    for (spec, global, mut point, mut visibility) in &mut lights {
        if !lamps_wanted {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
                point.intensity = 0.0;
            }
            continue;
        }
        let dist = global.translation().distance(eye);
        if dist >= FACTORY_LIGHT_FADE_END_M {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
                point.intensity = 0.0;
            }
            continue;
        }
        let active = match spec.kind {
            FactoryLightKind::Pole => is_pole_powered(&sim.world, spec.id),
            FactoryLightKind::Hub => true,
            FactoryLightKind::Forge | FactoryLightKind::Laser => {
                sim.world.building(spec.id).and_then(|b| b.machine.state())
                    == Some(MachineState::Active)
            }
        };
        if !active {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
                point.intensity = 0.0;
            }
            continue;
        }
        let dist_fade = ((FACTORY_LIGHT_FADE_END_M - dist)
            / (FACTORY_LIGHT_FADE_END_M - FACTORY_LIGHT_FADE_START_M))
            .clamp(0.0, 1.0);
        let phase = (spec.id.0 as f32) * 1.73;
        let pulse = match spec.kind {
            FactoryLightKind::Forge => {
                0.88 + 0.12 * (now * 7.3 + phase).sin() * (now * 11.1 + phase * 0.7).cos()
            }
            FactoryLightKind::Laser => 0.94 + 0.06 * (now * 14.0 + phase).sin(),
            FactoryLightKind::Pole | FactoryLightKind::Hub => 1.0,
        };
        point.intensity = spec.nominal_lumens * night_factor * dist_fade * pulse;
        if *visibility != Visibility::Inherited {
            *visibility = Visibility::Inherited;
        }
    }
}

/// Voyants d'état, d'après la simulation.
fn update_status_parts(
    sim: Res<Simulation>,
    assets: Res<BuildingAssets>,
    time: Res<Time<Real>>,
    mut lights: Query<(&StatusLight, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let blink_on = (time.elapsed_secs() * 1.5).fract() < 0.6;
    let state_light = |state: MachineState| match state {
        MachineState::Active => &assets.light_active,
        MachineState::WaitingInput | MachineState::NoRecipe | MachineState::OutputFull => {
            &assets.light_waiting
        }
        // Clignote : une panne de courant doit se repérer de loin.
        MachineState::NoPower if blink_on => &assets.light_no_power,
        MachineState::NoPower => &assets.light_off,
        MachineState::Off => &assets.light_off,
    };
    for (StatusLight(id), mut material) in &mut lights {
        let machine = sim.world.building(*id).map(|b| &b.machine);
        let wanted = match machine {
            Some(m) if let Some(state) = m.state() => state_light(state),
            Some(Machine::Generator(g)) if g.enabled => &assets.light_active,
            // Hub : vert quand un convoyeur lui apporte quelque chose.
            Some(Machine::Hub) => {
                let receiving = sim
                    .world
                    .conveyors()
                    .any(|(_, c)| c.to == *id && c.len() > 0);
                if receiving {
                    &assets.light_active
                } else {
                    &assets.light_waiting
                }
            }
            _ => &assets.light_off,
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

/// Branche le graphe d'animation sur le modèle d'un bâtiment dès que sa scène est créée,
/// en pose fixe (`update_model_animations` lance la boucle si la machine travaille).
fn attach_model_animation(
    ready: On<WorldInstanceReady>,
    roots: Query<&ModelRoot>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
    assets: Res<BuildingAssets>,
    mut commands: Commands,
) {
    let Ok(&ModelRoot(id, kind)) = roots.get(ready.entity) else {
        return;
    };
    let Some(model) = assets.models.get(&kind) else {
        return;
    };
    for entity in children.iter_descendants(ready.entity) {
        let Ok(mut player) = players.get_mut(entity) else {
            continue;
        };
        let mut transitions = AnimationTransitions::new();
        transitions
            .play(&mut player, model.idle, Duration::ZERO)
            .repeat();
        commands.entity(entity).insert((
            AnimationGraphHandle(model.graph.clone()),
            transitions,
            ModelAnimator {
                id,
                kind,
                working: false,
                last_active: f32::NEG_INFINITY,
            },
        ));
    }
}

/// Anime les modèles des machines qui travaillent, fige les autres.
fn update_model_animations(
    sim: Res<Simulation>,
    assets: Res<BuildingAssets>,
    time: Res<Time<Real>>,
    mut animators: Query<(
        &mut ModelAnimator,
        &mut AnimationPlayer,
        &mut AnimationTransitions,
    )>,
) {
    let now = time.elapsed_secs();
    for (mut animator, mut player, mut transitions) in &mut animators {
        let active = match sim.world.building(animator.id).map(|b| &b.machine) {
            Some(m) if let Some(state) = m.state() => state == MachineState::Active,
            Some(Machine::Generator(g)) => g.enabled,
            Some(Machine::Hub) => sim
                .world
                .conveyors()
                .any(|(_, c)| c.to == animator.id && c.len() > 0),
            Some(Machine::Pole) => is_pole_powered(&sim.world, animator.id),
            Some(Machine::Storage(inv)) => inv.slots().iter().any(|s| s.is_some()),
            Some(Machine::Reservoir(tank)) => tank.amount() > 0,
            Some(Machine::Splitter(_) | Machine::SmartSplitter(_) | Machine::Merger(_)) => sim
                .world
                .conveyors()
                .any(|(_, c)| (c.from == animator.id || c.to == animator.id) && c.len() > 0),
            _ => false,
        };
        if active {
            animator.last_active = now;
        }
        let working = now - animator.last_active < MODEL_IDLE_DELAY_S;
        if working == animator.working {
            continue;
        }
        animator.working = working;
        let Some(model) = assets.models.get(&animator.kind) else {
            continue;
        };
        let clip = if working { model.working } else { model.idle };
        transitions
            .play(&mut player, clip, MODEL_TRANSITION)
            .repeat();
    }
}

/// Redessine les câbles quand le réseau électrique a été recalculé.
fn update_cables(
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    entities: Res<BuildingEntities>,
    stream: Res<StreamStats>,
    assets: Res<BuildingAssets>,
    mut drawn_version: Local<(u64, u64)>,
    cables: Query<Entity, With<Cable>>,
    mut commands: Commands,
) {
    let version = (sim.world.grid_version(), stream.version);
    if version == *drawn_version {
        return;
    }
    *drawn_version = version;
    for cable in &cables {
        commands.entity(cable).despawn();
    }
    for (a, b) in sim.world.grid().edges() {
        // Seulement entre deux bâtiments affichés.
        if !entities.0.contains_key(a) || !entities.0.contains_key(b) {
            continue;
        }
        let (Some(a), Some(b)) = (buildings.0.get(*a), buildings.0.get(*b)) else {
            continue;
        };
        commands.spawn((
            Name::new("Câble"),
            Cable,
            NotShadowCaster,
            Mesh3d(assets.cable.clone()),
            MeshMaterial3d(assets.cable_material.clone()),
            segment_transform(a.cable_anchor(), b.cable_anchor()),
        ));
    }
}

/// Crée l'affichage des nouveaux convoyeurs et retire celui des convoyeurs disparus
/// (démontés, ou retirés avec un bâtiment).
fn sync_conveyors(
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    entities: Res<BuildingEntities>,
    assets: Res<BuildingAssets>,
    visuals: Query<(Entity, &ConveyorVisual)>,
    mut commands: Commands,
) {
    // Un tapis est affiché si ses deux bâtiments le sont.
    let shown = |from: &BuildingId, to: &BuildingId| {
        entities.0.contains_key(from) && entities.0.contains_key(to)
    };
    for (entity, visual) in &visuals {
        let keep = sim
            .world
            .conveyor(visual.id)
            .is_some_and(|c| shown(&c.from, &c.to));
        if !keep {
            for item in &visual.pool {
                commands.entity(*item).despawn();
            }
            commands.entity(entity).despawn();
        }
    }
    for (id, conveyor) in sim.world.conveyors() {
        if !shown(&conveyor.from, &conveyor.to) || visuals.iter().any(|(_, v)| v.id == id) {
            continue;
        }
        let Some((from, to)) = buildings.0.conveyor_ends(
            conveyor.from,
            conveyor.from_port,
            conveyor.to,
            conveyor.to_port,
        ) else {
            continue;
        };
        let pool = (0..conveyor.capacity())
            .map(|_| {
                commands
                    .spawn((
                        NotShadowCaster,
                        Mesh3d(assets.item_meshes[&ItemShape::Ore].clone()),
                        MeshMaterial3d(assets.item_materials[&ItemKind::IronOre].clone()),
                        Transform::default(),
                        Visibility::Hidden,
                    ))
                    .id()
            })
            .collect();
        let length = from.distance(to);
        commands
            .spawn((
                Name::new(format!("Convoyeur #{}", id.0)),
                ConveyorVisual { id, length, pool },
                Transform::from_translation((from + to) / 2.0).looking_at(to, Vec3::Y),
                Visibility::default(),
            ))
            .with_children(|belt| {
                belt.spawn((
                    Mesh3d(assets.belt.clone()),
                    MeshMaterial3d(assets.belt_material.clone()),
                    Transform::from_scale(Vec3::new(1.0, 1.0, length)),
                ));
                for side in [-0.33, 0.33] {
                    belt.spawn((
                        Mesh3d(assets.belt_rail.clone()),
                        MeshMaterial3d(assets.rail_material.clone()),
                        Transform::from_xyz(side, 0.03, 0.0)
                            .with_scale(Vec3::new(1.0, 1.0, length)),
                    ));
                }
                // Flèches peintes : le sens du tapis se lit même quand il est vide.
                for z in chevron_offsets(length) {
                    belt.spawn((
                        NotShadowCaster,
                        Mesh3d(assets.chevron.clone()),
                        MeshMaterial3d(assets.chevron_material.clone()),
                        Transform::from_xyz(0.0, 0.045, z),
                    ));
                }
            });
    }
}

/// Crée l'affichage des nouvelles conduites et retire celui des conduites disparues.
fn sync_pipes(
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    entities: Res<BuildingEntities>,
    assets: Res<BuildingAssets>,
    visuals: Query<(Entity, &PipeVisual)>,
    mut commands: Commands,
) {
    // Une conduite est affichée si ses deux bâtiments le sont.
    let shown =
        |a: &BuildingId, b: &BuildingId| entities.0.contains_key(a) && entities.0.contains_key(b);
    for (entity, PipeVisual(id)) in &visuals {
        let keep = sim.world.pipe(*id).is_some_and(|p| shown(&p.a, &p.b));
        if !keep {
            commands.entity(entity).despawn();
        }
    }
    for (id, pipe) in sim.world.pipes() {
        if !shown(&pipe.a, &pipe.b) || visuals.iter().any(|(_, v)| v.0 == id) {
            continue;
        }
        let [a, b] = pipe.ends();
        let Some((from, to)) = buildings.0.pipe_ends(a, b) else {
            continue;
        };
        commands.spawn((
            Name::new(format!("Conduite #{}", id.0)),
            PipeVisual(id),
            Mesh3d(assets.pipe.clone()),
            MeshMaterial3d(assets.pipe_empty.clone()),
            segment_transform(from, to),
        ));
    }
}

/// Couleur des conduites : celle du fluide de leur réseau, acier quand il est vide.
fn update_pipe_colors(
    sim: Res<Simulation>,
    assets: Res<BuildingAssets>,
    mut visuals: Query<(&PipeVisual, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (PipeVisual(id), mut material) in &mut visuals {
        let Some(pipe) = sim.world.pipe(*id) else {
            continue;
        };
        let wanted = sim
            .world
            .network_fluid(pipe.ends()[0])
            .and_then(|fluid| assets.pipe_materials.get(&fluid))
            .unwrap_or(&assets.pipe_empty);
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

/// Espacement des flèches peintes sur les tapis, en mètres.
const CHEVRON_SPACING_M: f32 = 1.5;

/// Positions (z local, la racine regarde vers -Z) des flèches d'un tapis de `length` m :
/// régulières, centrées, à distance des deux extrémités.
fn chevron_offsets(length: f32) -> Vec<f32> {
    let usable = length - 1.0;
    if usable <= 0.0 {
        return Vec::new();
    }
    let count = (usable / CHEVRON_SPACING_M).floor() as usize + 1;
    let span = (count - 1) as f32 * CHEVRON_SPACING_M;
    (0..count)
        .map(|i| span / 2.0 - i as f32 * CHEVRON_SPACING_M)
        .collect()
}

/// Place les cubes d'objets le long des tapis, d'après leur avancement dans la simulation.
fn update_conveyor_items(
    sim: Res<Simulation>,
    assets: Res<BuildingAssets>,
    visuals: Query<(&ConveyorVisual, &Transform)>,
    mut items: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<ConveyorVisual>,
    >,
) {
    for (visual, root) in &visuals {
        let Some(conveyor) = sim.world.conveyor(visual.id) else {
            continue;
        };
        let mut on_belt = conveyor.items();
        for entity in &visual.pool {
            let Ok((mut transform, mut visibility, mut mesh, mut material)) = items.get_mut(*entity)
            else {
                continue;
            };
            match on_belt.next() {
                Some((kind, progress)) => {
                    // La racine regarde vers l'arrivée (-Z local) : départ à +Z/2, arrivée à -Z/2.
                    // Les maillages d'objets reposent sur Z = 0 → posés juste sur le dessus du tapis (y = 0,04).
                    let local = Vec3::new(0.0, 0.04, visual.length * (0.5 - progress));
                    transform.translation = root.transform_point(local);
                    transform.rotation = root.rotation;
                    *visibility = Visibility::Inherited;
                    let wanted_mesh = &assets.item_meshes[&ItemShape::of(kind)];
                    if mesh.0 != *wanted_mesh {
                        mesh.0 = wanted_mesh.clone();
                    }
                    let wanted_mat = &assets.item_materials[&kind];
                    if material.0 != *wanted_mat {
                        material.0 = wanted_mat.clone();
                    }
                }
                None => {
                    if *visibility != Visibility::Hidden {
                        *visibility = Visibility::Hidden;
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_hud(
    play: Res<State<PlayState>>,
    build: Res<BuildMode>,
    preview: Res<Preview>,
    deposits: Res<Deposits>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    inventory: Res<PlayerInventory>,
    feedback: Res<BuildFeedback>,
    time: Res<Time<Real>>,
    mut hud: Single<&mut Visibility, With<BuildHud>>,
    mut chrome: Query<
        &mut Node,
        (
            Or<(With<BuildHudHeader>, With<BuildHudHints>)>,
            Without<BuildHudField>,
        ),
    >,
    mut fields: Query<(&BuildHudField, &mut Text, &mut TextColor, &mut Node)>,
) {
    use crate::ui::theme::{ACCENT, LOCKED_TEXT, MUTED, OK, PRICE_TEXT};

    if *play.get() != PlayState::Running {
        if **hud != Visibility::Hidden {
            **hud = Visibility::Hidden;
        }
        return;
    }

    let fresh = time.elapsed_secs() < feedback.until;
    if !build.active {
        // Hors construction, seul un message récent (Ctrl+Z, pipette refusée) s'affiche.
        let wanted = if fresh {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if **hud != wanted {
            **hud = wanted;
        }
        if !fresh {
            return;
        }
        for mut node in &mut chrome {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        for (field, mut text, mut color, mut node) in &mut fields {
            match field {
                BuildHudField::Feedback => {
                    if node.display != Display::Flex {
                        node.display = Display::Flex;
                    }
                    if text.0 != feedback.text {
                        text.0.clone_from(&feedback.text);
                    }
                    if color.0 != ACCENT {
                        color.0 = ACCENT;
                    }
                }
                _ => {
                    if node.display != Display::None {
                        node.display = Display::None;
                    }
                }
            }
        }
        return;
    }

    if **hud != Visibility::Inherited {
        **hud = Visibility::Inherited;
    }
    for mut node in &mut chrome {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }

    let facing = ["nord (-Z)", "ouest (-X)", "sud (+Z)", "est (+X)"][usize::from(build.rotation)];
    let mut recipe_line = String::new();

    // (titre, méta, statut, ton du statut)
    enum Tone {
        Ok,
        Err,
        Neutral,
    }
    let (title, meta, status, tone) = match build.tool {
        BuildTool::Module(kind) => {
            let title = kind.name().to_string();
            let meta = format!(
                "vitesse {:+} % · conso {:+} %",
                kind.speed_bonus(),
                kind.power_bonus()
            );
            let (status, tone) = match &preview.module {
                None => (
                    "Vise une machine (2 emplacements sur le toit)".to_string(),
                    Tone::Neutral,
                ),
                Some(p) => match p.result {
                    Ok(()) => (
                        format!("OK · emplacement {} sur #{}", p.socket + 1, p.host.0),
                        Tone::Ok,
                    ),
                    Err(error) => (format!("Impossible : {}", error.message()), Tone::Err),
                },
            };
            (title, meta, status, tone)
        }
        BuildTool::Conveyor => {
            let title = "Convoyeur".to_string();
            let meta = "60/min · 40 m max".to_string();
            let (status, tone) = match (build.conveyor_from, &preview.conveyor) {
                (None, _) => (
                    "Clic sur un bâtiment pour partir de sa sortie (bloc jaune)".to_string(),
                    Tone::Neutral,
                ),
                (Some(from), p) => {
                    let name = sim
                        .world
                        .building(from)
                        .map_or("?", |b| b.machine.kind().name());
                    match p {
                        Some(p) if p.result.is_ok() => {
                            let length = p.start.distance(p.end);
                            let port_info = match sim.world.building(from).map(|b| &b.machine) {
                                Some(Machine::SmartSplitter(r)) => {
                                    let side = ["Avant", "Gauche", "Droite"]
                                        .get(usize::from(p.from_port))
                                        .copied()
                                        .unwrap_or("?");
                                    format!(" · sortie {side} ({})", r.rule(p.from_port).label())
                                }
                                _ => String::new(),
                            };
                            (
                                format!(
                                    "OK depuis {name} #{} · {length:.1} m, {:.0} s de trajet{port_info}",
                                    from.0,
                                    length / CONVEYOR_SPEED_MPS
                                ),
                                Tone::Ok,
                            )
                        }
                        Some(p) => (
                            format!(
                                "Depuis {name} #{} · impossible : {}",
                                from.0,
                                p.result.err().map_or("", |issue| issue.message())
                            ),
                            Tone::Err,
                        ),
                        None => (
                            format!(
                                "Depuis {name} #{} · vise une entrée (bloc bleu) · clic droit : annuler",
                                from.0
                            ),
                            Tone::Neutral,
                        ),
                    }
                }
            };
            (title, meta, status, tone)
        }
        BuildTool::Pipe => {
            let title = "Conduite".to_string();
            let meta = "1 fluide par réseau · 40 m max".to_string();
            let (status, tone) = match (build.pipe_from, &preview.pipe) {
                (None, _) => match preview.pipe_hover {
                    Some(port) => (
                        format!(
                            "Clic : partir de la prise {} de ce bâtiment (bloc vert)",
                            port.port + 1
                        ),
                        Tone::Ok,
                    ),
                    None => (
                        "Vise la prise de fluide (bloc vert) d'un bâtiment".to_string(),
                        Tone::Neutral,
                    ),
                },
                (Some(from), p) => {
                    let name = sim
                        .world
                        .building(from.building)
                        .map_or("?", |b| b.machine.kind().name());
                    let fluid = sim
                        .world
                        .network_fluid(from)
                        .map_or("réseau vide".to_string(), |f| {
                            format!("réseau : {}", f.name())
                        });
                    match p {
                        Some(p) if p.result.is_ok() => (
                            format!(
                                "OK depuis {name} #{} ({fluid}) · {:.1} m",
                                from.building.0,
                                p.start.distance(p.end)
                            ),
                            Tone::Ok,
                        ),
                        Some(p) => (
                            format!(
                                "Depuis {name} #{} ({fluid}) · impossible : {}",
                                from.building.0,
                                p.result
                                    .err()
                                    .map_or(String::new(), |issue| issue.message())
                            ),
                            Tone::Err,
                        ),
                        None => (
                            format!(
                                "Depuis {name} #{} ({fluid}) · vise une autre prise verte · clic droit : annuler",
                                from.building.0
                            ),
                            Tone::Neutral,
                        ),
                    }
                }
            };
            (title, meta, status, tone)
        }
        BuildTool::Building(kind) => {
            let footprint = 2.0 * dims(kind).half;
            let mut ports = match (kind.has_input(), kind.has_output()) {
                (true, true) => " · bleu : entrée, jaune : sortie",
                (false, true) => " · jaune : sortie",
                (true, false) => " · bleu : entrée",
                _ => "",
            }
            .to_string();
            if kind.fluid_ports() > 0 {
                ports.push_str(" · vert : fluide");
            }
            if let Some(r) = build.recipe.filter(|r| kind.crafter() == Some(r.machine())) {
                recipe_line = format!("Recette reprise : {}", r.describe());
            }
            let title = kind.name().to_string();
            let meta = format!("{footprint:.1} × {footprint:.1} m · {facing}{ports}");
            let (status, tone) = match &preview.building {
                None => (
                    "Vise le sol pour placer le bâtiment".to_string(),
                    Tone::Neutral,
                ),
                Some(p) => match p.result {
                    Err(error) => (format!("Impossible : {}", error.message()), Tone::Err),
                    Ok(()) => {
                        let deposit = p
                            .deposit
                            .and_then(|id| deposits.0.get(id))
                            .filter(|_| kind == BuildingKind::Extractor)
                            .map(|d| {
                                format!(
                                    "gisement de {} {} ({}/min) · ",
                                    d.kind.name(),
                                    d.purity.name(),
                                    extractor_rate_per_min(d.purity)
                                )
                            })
                            .unwrap_or_default();
                        let link = match (kind, p.connections) {
                            (BuildingKind::Storage | BuildingKind::FluidReservoir, _) => {
                                String::new()
                            }
                            (BuildingKind::Pole, 0) => "aucun bâtiment à portée".to_string(),
                            (BuildingKind::Pole, n) => format!("reliera {n} bâtiment(s)"),
                            (_, 0) => "aucun poteau à portée : pense à en poser un".to_string(),
                            (_, n) => format!("relié à {n} poteau(x)"),
                        };
                        (format!("OK · {deposit}{link}"), Tone::Ok)
                    }
                },
            };
            (title, meta, status, tone)
        }
    };

    // Verrou ou pièces manquantes : prime sur le reste.
    let (status, tone) = match &preview.blocked {
        Some(reason) => (format!("Impossible : {reason}"), Tone::Err),
        None => (status, tone),
    };
    let status_color = match tone {
        Tone::Ok => OK,
        Tone::Err => LOCKED_TEXT,
        Tone::Neutral => MUTED,
    };

    let (cost_text, cost_color) = if session.creative {
        ("Gratuit (créatif)".to_string(), PRICE_TEXT)
    } else {
        let active_cost = if !preview.cost.is_empty() {
            preview.cost.clone()
        } else {
            build.tool.unit_cost()
        };
        if active_cost.is_empty() {
            (build.tool.cost_label(), PRICE_TEXT)
        } else {
            let missing = !tech::missing(&inventory.0, &active_cost).is_empty();
            let parts: Vec<String> = active_cost
                .iter()
                .map(|&(kind, count)| {
                    format!("{} ({})", kind.quantity(count), inventory.0.count(kind))
                })
                .collect();
            (
                parts.join(" + "),
                if missing { LOCKED_TEXT } else { PRICE_TEXT },
            )
        }
    };

    for (field, mut text, mut color, mut node) in &mut fields {
        let (wanted, wanted_color, visible) = match field {
            BuildHudField::Title => (title.as_str(), Color::WHITE, true),
            BuildHudField::Meta => (meta.as_str(), MUTED, true),
            BuildHudField::Cost => (cost_text.as_str(), cost_color, true),
            BuildHudField::Recipe => (recipe_line.as_str(), ACCENT, !recipe_line.is_empty()),
            BuildHudField::Status => (status.as_str(), status_color, true),
            BuildHudField::Feedback => (feedback.text.as_str(), ACCENT, fresh),
        };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if visible {
            if text.0 != wanted {
                text.0.clear();
                text.0.push_str(wanted);
            }
            if color.0 != wanted_color {
                color.0 = wanted_color;
            }
        }
    }
}

/// Crée l'affichage des nouveaux modules et retire celui des modules disparus.
fn sync_modules(
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    entities: Res<BuildingEntities>,
    assets: Res<BuildingAssets>,
    visuals: Query<(Entity, &ModuleVisual)>,
    mut commands: Commands,
) {
    // Un module est affiché si sa machine l'est.
    for (entity, ModuleVisual(id)) in &visuals {
        let keep = sim
            .world
            .module(*id)
            .is_some_and(|m| entities.0.contains_key(&m.host));
        if !keep {
            commands.entity(entity).despawn();
        }
    }
    for (id, module) in sim.world.modules() {
        if !entities.0.contains_key(&module.host)
            || visuals.iter().any(|(_, ModuleVisual(v))| *v == id)
        {
            continue;
        }
        let Some(host) = buildings.0.get(module.host) else {
            continue;
        };
        let Some(base) = host.socket_world(module.socket) else {
            continue;
        };
        let body_height = 2.0 * MODULE_HALF.y - 0.1;
        commands
            .spawn((
                Name::new(format!("{} #{}", module.kind.name(), id.0)),
                ModuleVisual(id),
                Transform::from_translation(base)
                    .with_rotation(Quat::from_rotation_y(f32::from(host.rotation) * FRAC_PI_2)),
                Visibility::default(),
            ))
            .with_children(|root| {
                root.spawn((
                    Mesh3d(assets.module_body.clone()),
                    MeshMaterial3d(assets.module_materials[&module.kind].clone()),
                    Transform::from_xyz(0.0, body_height / 2.0, 0.0),
                ));
                root.spawn((
                    ModuleIndicator(id),
                    Mesh3d(assets.module_cap.clone()),
                    MeshMaterial3d(assets.module_idle.clone()),
                    Transform::from_xyz(0.0, body_height + 0.05, 0.0),
                ));
            });
    }
}

/// Pastille allumée quand la machine du module travaille, éteinte sinon.
fn update_module_indicators(
    sim: Res<Simulation>,
    assets: Res<BuildingAssets>,
    mut indicators: Query<(&ModuleIndicator, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (ModuleIndicator(id), mut material) in &mut indicators {
        let Some(module) = sim.world.module(*id) else {
            continue;
        };
        let active = sim
            .world
            .building(module.host)
            .and_then(|b| b.machine.state())
            == Some(MachineState::Active);
        let wanted = if active {
            &assets.module_glow[&module.kind]
        } else {
            &assets.module_idle
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

/// M6 : charge l'affichage des bâtiments proches du joueur et décharge celui des
/// bâtiments lointains. **La simulation n'est jamais touchée** : une usine déchargée
/// continue de produire, et son affichage est recréé à l'identique au retour du joueur.
fn stream_buildings(
    player: Single<&Transform, With<Player>>,
    settings: Res<Settings>,
    buildings: Res<Buildings>,
    assets: Res<BuildingAssets>,
    mut entities: ResMut<BuildingEntities>,
    mut stats: ResMut<StreamStats>,
    mut commands: Commands,
) {
    let p = player.translation;
    let mut changed = false;
    for (id, building) in buildings.0.iter() {
        let distance = (building.x - p.x).hypot(building.z - p.z);
        match visibility_change(
            distance,
            entities.0.contains_key(&id),
            settings.view_distance_m as f32,
            settings.view_unload_m(),
        ) {
            Some(true) => {
                let entity = spawn_building(&mut commands, &assets, id, building);
                entities.0.insert(id, entity);
                changed = true;
            }
            Some(false) => {
                if let Some(entity) = entities.0.remove(&id) {
                    commands.entity(entity).despawn();
                }
                changed = true;
            }
            None => {}
        }
    }
    let (loaded, total) = (entities.0.len(), buildings.0.iter().count());
    if changed || stats.loaded != loaded || stats.total != total {
        stats.loaded = loaded;
        stats.total = total;
        stats.version += 1;
    }
}

/// Construit la scène de démonstration au lancement si `--demo` est passé.
/// L'affichage suit tout seul : `stream_buildings` crée les entités des bâtiments proches.
fn build_demo_scene(
    mut demo: ResMut<DemoRequested>,
    terrain: Res<Terrain>,
    deposits: Res<Deposits>,
    rocks: Res<Rocks>,
    mut plants: ResMut<Plants>,
    mut sim: ResMut<Simulation>,
    mut buildings: ResMut<Buildings>,
) {
    // Une seule fois : un monde créé ensuite depuis l'écran titre reste vide.
    if !std::mem::take(&mut demo.0) {
        return;
    }
    match crate::scene::build_demo(
        &terrain.0,
        &deposits.0,
        &rocks.0,
        &mut sim.world,
        &mut buildings.0,
    ) {
        Ok(scene) => {
            let cleared = buildings.0.clear_plants(&mut plants.0);
            info!(
                "Scène de démo construite : {} bâtiments, {} convoyeurs, {} modules ({cleared} plantes dégagées)",
                scene.buildings, scene.conveyors, scene.modules
            );
        }
        Err(error) => warn!("Scène de démo impossible : {error}"),
    }
}

/// Construit l'usine vitrine au lancement si `--showcase` est passé.
#[allow(clippy::too_many_arguments)]
fn build_showcase_scene(
    mut request: ResMut<ShowcaseRequested>,
    terrain: Res<Terrain>,
    deposits: Res<Deposits>,
    mut rocks: ResMut<Rocks>,
    mut plants: ResMut<Plants>,
    mut sim: ResMut<Simulation>,
    mut buildings: ResMut<Buildings>,
    mut view: ResMut<ShowcaseView>,
    mut gate: ResMut<crate::stargate::GateSiteRes>,
) {
    // Une seule fois : un monde créé ensuite depuis l'écran titre reste vide.
    let Some(supply) = request.0.take() else {
        return;
    };
    match crate::showcase::build_showcase(
        &terrain.0,
        &deposits.0,
        &mut rocks.0,
        &mut sim.world,
        &mut buildings.0,
        supply,
    ) {
        Ok(showcase) => {
            let cleared = crate::showcase::clear_plants(&sim.world, &buildings.0, &mut plants.0);
            view.0 = Some((showcase.eye, showcase.center));
            if let Some(site) = showcase.gate {
                // Plantes sous le socle de la porte des étoiles (décor posé par-dessus).
                let (hw, hd) = crate::showcase::GATE_PLINTH_HALF;
                let reach = hw.max(hd) + 1.0;
                plants.0.clear_rect(
                    site.base.x - reach,
                    site.base.x + reach,
                    site.base.z - reach,
                    site.base.z + reach,
                );
                gate.0 = Some(site);
            }
            info!(
                "Usine vitrine construite : {} bâtiments, {} convoyeurs dont {} relais, {:.0} m de lignes ({cleared} plantes dégagées)",
                showcase.buildings, showcase.conveyors, showcase.relays, showcase.line_m
            );
        }
        Err(error) => warn!("Usine vitrine impossible : {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le jeu prend les animations des .glb par indice : `Idle` puis `Working`.
    #[test]
    fn models_have_idle_then_working_animations() {
        assert_eq!((MODEL_IDLE_CLIP, MODEL_WORKING_CLIP), (0, 1));
        for kind in BuildingKind::ALL {
            if kind == BuildingKind::Foundation {
                continue;
            }
            assert!(
                BUILDING_MODELS.iter().any(|(k, _)| *k == kind),
                "{kind:?} : modèle 3D manquant dans BUILDING_MODELS"
            );
        }
        for (_, model) in BUILDING_MODELS {
            let path = model.strip_prefix("embedded://").expect("modèle embarqué");
            let (_, glb) = EMBEDDED_MODELS
                .iter()
                .find(|(embedded, _)| *embedded == path)
                .expect("modèle présent dans EMBEDDED_MODELS");
            let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
            let animations = &json[json.find("\"animations\"").expect("animations exportées")..];
            let names: Vec<_> = ["Idle", "Working"]
                .iter()
                .map(|name| animations.find(&format!("\"name\":\"{name}\"")))
                .collect();
            assert!(
                matches!(names[..], [Some(idle), Some(working)] if idle < working),
                "{model} : animations Idle puis Working attendues"
            );
        }
    }

    #[test]
    fn item_shapes_cover_genesis_line_and_embedded_glbs() {
        // Critère Genesis : minerai, plaque et fil ont trois formes distinctes.
        assert_ne!(
            ItemShape::of(ItemKind::CopperOre),
            ItemShape::of(ItemKind::CopperPlate)
        );
        assert_ne!(
            ItemShape::of(ItemKind::CopperPlate),
            ItemShape::of(ItemKind::CopperWire)
        );
        assert_ne!(
            ItemShape::of(ItemKind::CopperOre),
            ItemShape::of(ItemKind::CopperWire)
        );
        for shape in ItemShape::ALL {
            let path = shape
                .asset_path()
                .strip_prefix("embedded://")
                .expect("objet embarqué");
            let (_, glb) = EMBEDDED_ITEM_MODELS
                .iter()
                .find(|(embedded, _)| *embedded == path)
                .expect("maillage d'objet présent dans EMBEDDED_ITEM_MODELS");
            let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
            assert!(
                json.contains("\"meshes\"") && json.contains("\"COLOR_0\""),
                "{path} : maillage avec couleurs de sommets attendu"
            );
        }
    }

    #[test]
    fn dismantling_full_chest_is_blocked_when_inventory_lacks_space() {
        let mut inv = crate::inventory::Inventory::new(2);
        inv.add(ItemKind::IronPlate, 100);
        inv.add(ItemKind::CopperPlate, 100);
        // Inventaire plein : le démontage d'un coffre contenant du fil doit être refusé.
        let overflow = check_refund_fits(&inv, &[(ItemKind::CopperWire, 50), (ItemKind::IronPlate, 10)])
            .expect_err("le remboursement ne tient pas");
        assert!(overflow.iter().any(|&(k, _)| k == ItemKind::CopperWire));

        // En libérant de la place, la vérification passe et rien ne sera perdu.
        let mut roomy = crate::inventory::Inventory::new(4);
        roomy.add(ItemKind::IronPlate, 50);
        assert!(
            check_refund_fits(&roomy, &[(ItemKind::CopperWire, 50), (ItemKind::IronPlate, 50)])
                .is_ok()
        );
    }

    #[test]
    fn chevrons_are_centred_and_stay_away_from_the_ends() {
        assert!(chevron_offsets(0.8).is_empty());
        assert_eq!(chevron_offsets(1.2), vec![0.0]);
        let offsets = chevron_offsets(10.0);
        assert_eq!(offsets.len(), 7);
        assert!((offsets[0] + offsets[6]).abs() < 1e-5, "centrées");
        assert!(offsets.iter().all(|z| z.abs() <= 10.0 / 2.0 - 0.5));
    }

    #[test]
    fn night_emissive_scale_dims_indicators_under_night_exposure() {
        assert!((night_emissive_scale(0.0) - 1.0).abs() < 1e-5);
        let night = night_emissive_scale(1.0);
        assert!(night > 0.15 && night < 0.35, "facteur nuit : {night}");
        assert!(night_emissive_scale(0.5) > night && night_emissive_scale(0.5) < 1.0);
    }

    #[test]
    fn pole_lamp_lights_only_when_connected_to_power() {
        let mut world = SimWorld::default();
        let pole = world.add_building(BuildingKind::Pole, 0.0, 0.0).unwrap();
        world.step();
        assert!(!is_pole_powered(&world, pole));

        let generator = world
            .add_building(BuildingKind::Generator, 4.0, 0.0)
            .unwrap();
        world.step();
        assert!(is_pole_powered(&world, pole));

        // Couper le générateur éteint les lampes du réseau.
        if let Some(b) = world.building_mut(generator)
            && let Machine::Generator(g) = &mut b.machine
        {
            g.enabled = false;
        }
        world.step();
        assert!(!is_pole_powered(&world, pole));
    }

    #[test]
    fn display_loads_near_and_unloads_far_with_hysteresis() {
        // Distances par défaut des options : 150 m pour charger, 170 m pour décharger.
        let defaults = Settings::default();
        let (load, unload) = (defaults.view_distance_m as f32, defaults.view_unload_m());
        assert_eq!(visibility_change(100.0, false, load, unload), Some(true));
        assert_eq!(
            visibility_change(160.0, false, load, unload),
            None,
            "entre les deux : pas encore"
        );
        assert_eq!(
            visibility_change(160.0, true, load, unload),
            None,
            "entre les deux : on garde"
        );
        assert_eq!(visibility_change(200.0, true, load, unload), Some(false));
        assert_eq!(visibility_change(100.0, true, load, unload), None);
    }
}
