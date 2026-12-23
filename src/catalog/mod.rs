//! Catalogue de jeu chargé depuis `assets/data/` : objets, recettes, bâtiments, recherches,
//! chapitres et routes spatiales.
//!
//! Le chargement se fait **au démarrage, avant de créer ou de restaurer un monde**, en trois
//! temps :
//! 1. lecture des deux fichiers JSON (`schema`), qui refuse les clés inconnues ;
//! 2. résolution des identifiants en index typés (`resolve`), un espace de noms par famille :
//!    `Foundation` est à la fois une recherche et un bâtiment ;
//! 3. contrôles de cohérence (`checks`) : prises des machines, cycle de prérequis, plan
//!    accordé deux fois, chapitres, routes, chantier du Stargate.
//!
//! Les problèmes d'une même étape sont rassemblés avant d'abandonner, chacun avec son fichier
//! et l'identifiant en cause. Les contrôles de cohérence ne tournent qu'une fois toutes les
//! références valides, pour ne pas noyer la vraie erreur sous ses conséquences.
//!
//! Les fichiers sont lus sur le disque quand ils existent (modifier une quantité prend effet au
//! prochain lancement, sans recompiler), sinon depuis la copie embarquée dans l'exécutable.

mod checks;
pub mod game;
mod model;
pub(crate) mod named;
mod resolve;
pub mod schema;

pub use model::*;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use bevy::prelude::{App, Plugin, Startup, info};

pub const RECIPES_FILE: &str = "recipes.json";
pub const TECHNOLOGIES_FILE: &str = "technologies.json";

/// Version de schéma comprise par ce code, pour les deux fichiers.
pub const SCHEMA_VERSION: u32 = 1;

const EMBEDDED_RECIPES: &str = include_str!("../../assets/data/recipes.json");
const EMBEDDED_TECHNOLOGIES: &str = include_str!("../../assets/data/technologies.json");

/// Modules de machine que le jeu sait poser (`unlocks.modules`).
pub const KNOWN_MODULES: [&str; 2] = ["Speed", "Efficiency"];
/// Outils de construction hors bâtiments (`unlocks.construction_tools`).
pub const KNOWN_CONSTRUCTION_TOOLS: [&str; 1] = ["Conveyor"];
/// Fonctions du jeu débloquées par une recherche (`unlocks.features`).
pub const KNOWN_FEATURES: [&str; 5] = [
    "island_map",
    "inventory_slots_1",
    "inventory_slots_2",
    "exo_boots_1",
    "exo_boots_2",
];
/// Emplacements d'équipement d'une fusée.
pub const EQUIPMENT_SLOTS: [&str; 5] = ["vehicle", "hold", "tank", "drill", "navigation"];

/// Catalogue de la partie, figé après le lancement. Global plutôt que ressource Bevy :
/// la simulation, les inventaires et les recettes sont en Rust pur.
static GLOBAL: OnceLock<Catalog> = OnceLock::new();

/// Installe le catalogue chargé par `main`. À faire avant toute lecture ; renvoie le
/// catalogue s'il y en avait déjà un.
pub fn install(catalog: Catalog) -> Result<(), Box<Catalog>> {
    GLOBAL.set(catalog).map_err(Box::new)
}

/// Le catalogue de la partie. Sans `install` (tests), la copie embarquée.
pub fn get() -> &'static Catalog {
    GLOBAL.get_or_init(|| Catalog::embedded().unwrap_or_else(|e| panic!("{e}")))
}

/// Journalise le catalogue installé par `main`.
pub struct CatalogPlugin;

impl Plugin for CatalogPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, log_catalog);
    }
}

fn log_catalog() {
    let catalog = get();
    info!("Catalogue ({}) : {}", catalog.source, catalog.summary());
}

impl Catalog {
    /// Lit, résout et valide les deux fichiers (texte JSON déjà chargé).
    pub fn from_json(recipes: &str, technologies: &str) -> Result<Catalog, CatalogError> {
        let recipes: schema::RecipesFile =
            serde_json::from_str(recipes).map_err(|error| CatalogError::Parse {
                file: RECIPES_FILE,
                error,
            })?;
        let technologies: schema::TechnologiesFile =
            serde_json::from_str(technologies).map_err(|error| CatalogError::Parse {
                file: TECHNOLOGIES_FILE,
                error,
            })?;
        let mut issues = Issues::default();
        let catalog = resolve::resolve(recipes, technologies, &mut issues);
        // Les contrôles supposent des références valides : sur un catalogue mal résolu, ils
        // ne produiraient que des échos des erreurs déjà signalées.
        if issues.0.is_empty() {
            checks::check(&catalog, &mut issues);
        }
        if issues.0.is_empty() {
            game::check(&catalog, &mut issues);
        }
        if issues.0.is_empty() {
            Ok(catalog)
        } else {
            Err(CatalogError::Invalid(issues.0))
        }
    }

    /// Copie embarquée dans l'exécutable (tests, et repli si les fichiers sont introuvables).
    pub fn embedded() -> Result<Catalog, CatalogError> {
        Catalog::from_json(EMBEDDED_RECIPES, EMBEDDED_TECHNOLOGIES)
    }

    /// Charge le catalogue du disque s'il existe, sinon la copie embarquée.
    pub fn load() -> Result<Catalog, CatalogError> {
        match data_dir() {
            Some(dir) => {
                let read = |name: &'static str| {
                    std::fs::read_to_string(dir.join(name))
                        .map_err(|error| CatalogError::Read { file: name, error })
                };
                let mut catalog =
                    Catalog::from_json(&read(RECIPES_FILE)?, &read(TECHNOLOGIES_FILE)?)?;
                catalog.source = dir.display().to_string();
                Ok(catalog)
            }
            None => Catalog::embedded(),
        }
    }
}

/// Dossier `assets/data` à lire : celui du projet (lancement par `cargo`), sinon celui posé à
/// côté de l'exécutable. `None` : on se rabat sur la copie embarquée.
fn data_dir() -> Option<PathBuf> {
    let has_files =
        |dir: &Path| dir.join(RECIPES_FILE).is_file() && dir.join(TECHNOLOGIES_FILE).is_file();
    let from_cargo = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(|root| PathBuf::from(root).join("assets").join("data"));
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("assets").join("data")));
    [from_cargo, beside_exe]
        .into_iter()
        .flatten()
        .find(|dir| has_files(dir))
}

// ---------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------

/// Un problème de contenu, localisé par fichier et par identifiant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogIssue {
    pub file: &'static str,
    /// Ce qui est en cause, par exemple « recette SmeltIronOre ».
    pub subject: String,
    pub message: String,
}

impl fmt::Display for CatalogIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} · {} : {}", self.file, self.subject, self.message)
    }
}

/// Collecteur de problèmes, partagé par la résolution et les contrôles.
#[derive(Debug, Default)]
pub(crate) struct Issues(Vec<CatalogIssue>);

impl Issues {
    pub(crate) fn push(
        &mut self,
        file: &'static str,
        subject: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.0.push(CatalogIssue {
            file,
            subject: subject.into(),
            message: message.into(),
        });
    }
}

#[derive(Debug)]
pub enum CatalogError {
    Read {
        file: &'static str,
        error: std::io::Error,
    },
    /// JSON mal formé, clé inconnue, type inattendu ou quantité négative.
    Parse {
        file: &'static str,
        error: serde_json::Error,
    },
    /// Fichiers lisibles mais contenu incohérent.
    Invalid(Vec<CatalogIssue>),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogError::Read { file, error } => write!(f, "{file} illisible : {error}"),
            CatalogError::Parse { file, error } => write!(f, "{file} : {error}"),
            CatalogError::Invalid(issues) => {
                write!(f, "{} problème(s) dans le catalogue :", issues.len())?;
                for issue in issues {
                    write!(f, "\n  - {issue}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for CatalogError {}

#[cfg(test)]
mod tests;
