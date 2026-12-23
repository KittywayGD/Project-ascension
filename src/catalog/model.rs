//! Modèle résolu du catalogue : index typés, définitions et accès par identifiant.

// Certaines données ne sont pas encore lues par le jeu : elles le seront quand la
// simulation, les menus et le placement passeront au catalogue (étape suivante du chapitre 1).
#![allow(dead_code)]

use std::collections::HashMap;

use super::schema;

// ---------------------------------------------------------------------------
// Index typés
// ---------------------------------------------------------------------------

macro_rules! index_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u16);

        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

index_type!(
    /// Index d'un objet dans `Catalog::items`. Propre à un chargement : ne pas le sauvegarder,
    /// sauvegarder l'identifiant texte.
    ItemIx
);
index_type!(
    /// Index d'une recette dans `Catalog::recipes`.
    RecipeIx
);
index_type!(
    /// Index d'un type de bâtiment dans `Catalog::buildings`.
    BuildingIx
);
index_type!(
    /// Index d'une recherche dans `Catalog::technologies`.
    TechIx
);
index_type!(
    /// Index d'une route spatiale dans `Catalog::routes`.
    RouteIx
);
index_type!(
    /// Index d'un chapitre dans `Catalog::chapters` (chapitre 1 = index 0).
    ChapterIx
);

/// Une quantité d'un objet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Qty {
    pub item: ItemIx,
    pub amount: u32,
}

// ---------------------------------------------------------------------------
// Modèle résolu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Solid,
    Liquid,
    Gas,
}

/// Unité de compte d'un objet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Pièce ou lot de solide, `unit` dans le JSON (le pétrole brut historique compte aussi
    /// en unités).
    Piece,
    /// Litre de liquide.
    Litre,
    /// Mètre cube de gaz aux conditions normales.
    NormalCubicMetre,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Belt,
    Pipe,
}

/// Mode d'acquisition d'une matière première.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquisition {
    /// Produite par un bâtiment de captage ou d'extraction.
    Building(BuildingIx),
    /// Récoltée à la main (biomasse).
    HandHarvest,
    /// Rapportée par les fusées depuis une autre planète.
    RocketMission(RouteIx),
}

#[derive(Debug, Clone)]
pub struct RawSource {
    pub world: String,
    pub acquisition: Acquisition,
    pub site: String,
}

#[derive(Debug, Clone)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    pub phase: Phase,
    pub unit: Unit,
    pub transport: Transport,
    /// `Some` pour les matières premières (`raw_materials`).
    pub raw: Option<RawSource>,
}

#[derive(Debug, Clone)]
pub struct RecipeDef {
    pub id: String,
    pub name: String,
    pub machine: BuildingIx,
    /// Durée d'un lot en ticks à pleine alimentation, sans module.
    pub duration_ticks: u32,
    /// Entrées consommées, dans l'ordre des prises.
    pub inputs: Vec<Qty>,
    /// Gabarit réutilisable installé dans son logement (jamais consommé).
    pub tool: Option<Qty>,
    /// Le seul produit du lot.
    pub output: Qty,
}

#[derive(Debug, Clone)]
pub struct BuildingDef {
    pub id: String,
    pub name: String,
    /// Rôle du bâtiment, en une phrase.
    pub role: String,
    pub cost: Vec<Qty>,
    /// Puissance consommée en marche (0 si le bâtiment ne consomme rien).
    pub active_power_w: u64,
    /// Puissance produite (générateurs).
    pub generation_w: u64,
    pub fuel: Option<ItemIx>,
    /// Prises de solides (tapis) et de fluides (conduites) : `Some` pour les ateliers.
    pub solid_inputs: Option<u32>,
    pub pipe_inputs: Option<u32>,
    /// Logements de gabarit réutilisable.
    pub tool_slots: u32,
    /// Débit d'un extracteur sur un gisement normal, en unités/minute.
    pub normal_units_per_min: Option<u32>,
    /// Débit d'une pompe ou d'un compresseur, en litres ou mètres cubes normaux par minute.
    pub fluid_per_min: Option<u32>,
    /// Contenance d'un réservoir, dans l'unité de son fluide.
    pub capacity_units: Option<u32>,
    /// Longueur d'un tronçon de conduite payé par une pièce, en mètres.
    pub segment_length_m: Option<u32>,
    /// Durée d'un relevé de prospection à pleine alimentation, en ticks.
    pub scan_ticks: Option<u32>,
    /// Rayon d'un relevé de prospection, en mètres.
    pub radius_m: Option<u32>,
    /// Capacité d'un banc d'accumulateurs, en joules.
    pub capacity_j: Option<u64>,
    /// Puissance maximale en charge d'un banc d'accumulateurs, en watts.
    pub charge_limit_w: Option<u64>,
    /// Puissance maximale en décharge d'un banc d'accumulateurs, en watts.
    pub discharge_limit_w: Option<u64>,
}

impl BuildingDef {
    /// Un atelier accepte des recettes.
    pub fn is_workshop(&self) -> bool {
        self.solid_inputs.is_some() || self.pipe_inputs.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChapterOpening {
    NewGame,
    Route(RouteIx),
}

#[derive(Debug, Clone)]
pub struct ChapterDef {
    pub tier: u32,
    pub world: String,
    pub name: String,
    pub objective: String,
    pub opens: ChapterOpening,
    pub technologies: Vec<TechIx>,
}

#[derive(Debug, Clone, Default)]
pub struct TechUnlocks {
    pub buildings: Vec<BuildingIx>,
    pub recipes: Vec<RecipeIx>,
    pub modules: Vec<String>,
    pub features: Vec<String>,
    pub construction_tools: Vec<String>,
    pub routes: Vec<RouteIx>,
    pub platform_tiers: Vec<u32>,
    pub stargate_stages: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TechDef {
    pub id: String,
    pub name: String,
    pub chapter: ChapterIx,
    pub granted_at_start: bool,
    pub optional: bool,
    pub parents: Vec<TechIx>,
    /// Livraisons cumulées au hub.
    pub hub_deliveries: Vec<Qty>,
    /// Premiers retours de fusée à quai exigés.
    pub first_returns: Vec<RouteIx>,
    pub unlocks: TechUnlocks,
}

#[derive(Debug, Clone)]
pub struct RouteDef {
    pub id: String,
    pub name: String,
    pub min_platform_tier: u32,
    pub required_range_units: u32,
    pub cargo: ItemIx,
    pub compatible_drills: Vec<ItemIx>,
    /// Consommables débités au départ pour l'aller-retour.
    pub round_trip_consumables: Vec<Qty>,
    pub mining_s_per_unit: u32,
    pub first_refining_recipe: RecipeIx,
    pub refined_material: ItemIx,
    pub processing_recipes: Vec<RecipeIx>,
}

/// Catalogue résolu et validé, partagé par la simulation, les menus et le placement.
#[derive(Debug)]
pub struct Catalog {
    pub items: Vec<ItemDef>,
    pub recipes: Vec<RecipeDef>,
    pub buildings: Vec<BuildingDef>,
    pub technologies: Vec<TechDef>,
    pub chapters: Vec<ChapterDef>,
    pub routes: Vec<RouteDef>,
    /// Inventaire de départ d'une partie normale.
    pub starting_inventory: Vec<Qty>,
    /// Plateforme minière et chantier du Stargate, tels que lus : validés ici, résolus quand
    /// leurs mécaniques arriveront.
    pub mining_platform: schema::MiningPlatform,
    pub stargate: schema::Stargate,
    /// D'où viennent les données (dossier lu ou copie embarquée), pour le journal.
    pub source: String,
    pub(super) index: Index,
}

#[derive(Debug, Default)]
pub(super) struct Index {
    pub(super) items: HashMap<String, ItemIx>,
    pub(super) recipes: HashMap<String, RecipeIx>,
    pub(super) buildings: HashMap<String, BuildingIx>,
    pub(super) technologies: HashMap<String, TechIx>,
    pub(super) routes: HashMap<String, RouteIx>,
}

impl Catalog {
    pub fn item_ix(&self, id: &str) -> Option<ItemIx> {
        self.index.items.get(id).copied()
    }
    pub fn recipe_ix(&self, id: &str) -> Option<RecipeIx> {
        self.index.recipes.get(id).copied()
    }
    pub fn building_ix(&self, id: &str) -> Option<BuildingIx> {
        self.index.buildings.get(id).copied()
    }
    pub fn tech_ix(&self, id: &str) -> Option<TechIx> {
        self.index.technologies.get(id).copied()
    }
    pub fn route_ix(&self, id: &str) -> Option<RouteIx> {
        self.index.routes.get(id).copied()
    }

    pub fn item(&self, ix: ItemIx) -> &ItemDef {
        &self.items[ix.index()]
    }
    pub fn recipe(&self, ix: RecipeIx) -> &RecipeDef {
        &self.recipes[ix.index()]
    }
    pub fn building(&self, ix: BuildingIx) -> &BuildingDef {
        &self.buildings[ix.index()]
    }
    pub fn tech(&self, ix: TechIx) -> &TechDef {
        &self.technologies[ix.index()]
    }
    pub fn route(&self, ix: RouteIx) -> &RouteDef {
        &self.routes[ix.index()]
    }

    /// Résumé d'une ligne pour le journal de démarrage.
    pub fn summary(&self) -> String {
        format!(
            "{} objets, {} recettes, {} bâtiments, {} recherches en {} chapitres, {} routes",
            self.items.len(),
            self.recipes.len(),
            self.buildings.len(),
            self.technologies.len(),
            self.chapters.len(),
            self.routes.len(),
        )
    }
}
