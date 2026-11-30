//! Liens entre le catalogue et les types que le code du jeu nomme : objets (`ItemKind`),
//! recettes des machines (`CraftRecipe`) et bâtiments (`BuildingKind`).
//!
//! Ces noms Rust sont aussi ceux des sauvegardes : ils restent, mais leurs valeurs (coûts,
//! durées, ingrédients, puissances, kit de départ) viennent du catalogue. Au chargement,
//! `check` vérifie que tout ce que le code attend existe et a la forme attendue ; ensuite,
//! les accès ci-dessous ne peuvent plus échouer.
//!
//! Les recettes et bâtiments du catalogue qui n'ont pas encore d'équivalent dans le code
//! (objets des chapitres suivants, nouveaux ateliers) sont simplement ignorés ici.

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::OnceLock;

use super::{BuildingIx, Catalog, Issues, ItemIx, Qty, RECIPES_FILE};
use crate::inventory::ItemKind;
use crate::simulation::generators::{GeneratorKind, fuel_value_j};
use crate::simulation::production::{
    CRAFTER_MAX_INPUTS, CraftRecipe, CrafterKind, Recipe, RecipeDef,
};
use crate::simulation::sim_world::BuildingKind;

const R: &str = RECIPES_FILE;

/// Identifiant du catalogue d'une variante Rust : son nom.
fn id_of(value: impl Debug) -> String {
    format!("{value:?}")
}

/// Bâtiments du code absents du catalogue, à dessein.
fn code_only(kind: BuildingKind) -> bool {
    // Générateur sans combustible du mode créatif.
    kind == BuildingKind::Generator
}

pub(crate) struct Bindings {
    /// Index du catalogue, par discriminant d'`ItemKind`.
    items: Vec<ItemIx>,
    /// Variante Rust, par index du catalogue (`None` : pas encore en jeu).
    kinds: Vec<Option<ItemKind>>,
    /// Index du catalogue, par discriminant de `BuildingKind`.
    buildings: Vec<Option<BuildingIx>>,
    costs: Vec<Vec<(ItemKind, u32)>>,
    craft: Vec<RecipeDef>,
    furnace: Vec<Recipe>,
    starting_inventory: Vec<(ItemKind, u32)>,
}

impl Bindings {
    /// Relie `catalog` au code ; consigne tout ce qui manque.
    fn new(c: &Catalog, issues: &mut Issues) -> Bindings {
        let mut items = vec![ItemIx(0); ItemKind::ALL.len()];
        let mut kinds = vec![None; c.items.len()];
        for kind in ItemKind::ALL {
            match c.item_ix(&id_of(kind)) {
                Some(ix) => {
                    items[kind as usize] = ix;
                    kinds[ix.index()] = Some(kind);
                }
                None => issues.push(
                    R,
                    format!("objet {kind:?}"),
                    "utilisé par le jeu mais absent du catalogue",
                ),
            }
        }
        let bind = |issues: &mut Issues, subject: &str, q: &Qty| -> Option<(ItemKind, u32)> {
            let kind = kinds[q.item.index()];
            if kind.is_none() {
                issues.push(
                    R,
                    subject,
                    format!("objet {} pas encore en jeu", c.item(q.item).id),
                );
            }
            kind.map(|k| (k, q.amount))
        };

        // Bâtiments : coût, puissance.
        let mut buildings = vec![None; BuildingKind::ALL.len()];
        let mut costs = vec![Vec::new(); BuildingKind::ALL.len()];
        for kind in BuildingKind::ALL {
            if code_only(kind) {
                continue;
            }
            let subject = format!("bâtiment {kind:?}");
            let Some(ix) = c.building_ix(&id_of(kind)) else {
                issues.push(R, &subject, "utilisé par le jeu mais absent du catalogue");
                continue;
            };
            buildings[kind as usize] = Some(ix);
            let def = c.building(ix);
            costs[kind as usize] = def
                .cost
                .iter()
                .filter_map(|q| bind(issues, &subject, q))
                .collect();
            let consumer = matches!(kind, BuildingKind::Extractor | BuildingKind::Furnace)
                || kind.crafter().is_some();
            if consumer && def.active_power_w == 0 {
                issues.push(R, &subject, "active_power_w manquant");
            }
            if let Some(generator) = kind.fuel_generator() {
                if def.generation_w == 0 {
                    issues.push(R, &subject, "generation_w manquant");
                }
                match def.fuel.map(|f| kinds[f.index()]) {
                    Some(Some(fuel)) if fuel_value_j(fuel).is_some() => {}
                    _ => issues.push(
                        R,
                        &subject,
                        format!(
                            "combustible absent ou inconnu du jeu (le {generator:?} sait brûler la biomasse ou le charbon)"
                        ),
                    ),
                }
            }
            if kind == BuildingKind::Extractor && def.normal_units_per_min.is_none_or(|r| r == 0) {
                issues.push(R, &subject, "normal_units_per_min manquant");
            }
        }

        // Recettes des machines à recettes.
        let mut craft: Vec<Option<RecipeDef>> = vec![None; CraftRecipe::ALL.len()];
        for recipe in CraftRecipe::ALL {
            let subject = format!("recette {recipe:?}");
            let Some(ix) = c.recipe_ix(&id_of(recipe)) else {
                issues.push(R, &subject, "utilisée par le jeu mais absente du catalogue");
                continue;
            };
            let def = c.recipe(ix);
            let machine_id = &c.building(def.machine).id;
            let Some(machine) = BuildingKind::ALL
                .into_iter()
                .filter(|k| id_of(k) == *machine_id)
                .find_map(BuildingKind::crafter)
            else {
                issues.push(
                    R,
                    &subject,
                    format!("{machine_id} n'est pas un assembleur, un broyeur ni un laminoir"),
                );
                continue;
            };
            if def.inputs.len() > CRAFTER_MAX_INPUTS {
                issues.push(
                    R,
                    &subject,
                    format!("{} entrées, {CRAFTER_MAX_INPUTS} au plus", def.inputs.len()),
                );
            }
            let inputs: Vec<(ItemKind, u32)> = def
                .inputs
                .iter()
                .filter_map(|q| bind(issues, &subject, q))
                .collect();
            let output = bind(issues, &subject, &def.output);
            craft[recipe as usize] = Some(RecipeDef {
                machine,
                name: def.name.clone(),
                inputs,
                output: output.unwrap_or((ItemKind::IronOre, 1)),
                duration_ticks: def.duration_ticks,
            });
        }
        let craft = craft
            .into_iter()
            .map(|d| {
                d.unwrap_or_else(|| RecipeDef {
                    machine: CrafterKind::Assembler,
                    name: String::new(),
                    inputs: Vec::new(),
                    output: (ItemKind::IronOre, 1),
                    duration_ticks: 1,
                })
            })
            .collect();

        // Four : la recette se choisit par le minerai déposé, une par entrée, 1 → 1.
        let mut furnace: Vec<Recipe> = Vec::new();
        let mut by_input: HashMap<ItemKind, &str> = HashMap::new();
        for def in c
            .recipes
            .iter()
            .filter(|r| c.building(r.machine).id == "Furnace")
        {
            let all_bound = def
                .inputs
                .iter()
                .chain([&def.output])
                .all(|q| kinds[q.item.index()].is_some());
            if !all_bound {
                continue; // Recette d'un chapitre suivant.
            }
            let subject = format!("recette {}", def.id);
            if def.inputs.len() != 1 || def.inputs[0].amount != 1 || def.output.amount != 1 {
                issues.push(R, &subject, "le four fond exactement 1 objet en 1 objet");
                continue;
            }
            let input = kinds[def.inputs[0].item.index()].expect("relié");
            if let Some(other) = by_input.insert(input, &def.id) {
                issues.push(
                    R,
                    &subject,
                    format!("le four a déjà une recette pour {input:?} ({other})"),
                );
            }
            furnace.push(Recipe {
                input,
                output: kinds[def.output.item.index()].expect("relié"),
                duration_ticks: def.duration_ticks,
            });
        }

        let starting_inventory = c
            .starting_inventory
            .iter()
            .filter_map(|q| bind(issues, "conventions.starting_inventory", q))
            .collect();

        Bindings {
            items,
            kinds,
            buildings,
            costs,
            craft,
            furnace,
            starting_inventory,
        }
    }
}

/// Contrôle du chargement : le code trouve dans `catalog` tout ce qu'il utilise.
pub(super) fn check(catalog: &Catalog, issues: &mut Issues) {
    Bindings::new(catalog, issues);
}

fn bindings() -> &'static Bindings {
    static BINDINGS: OnceLock<Bindings> = OnceLock::new();
    BINDINGS.get_or_init(|| Bindings::new(super::get(), &mut Issues::default()))
}

/// Index du catalogue d'un objet du jeu.
pub fn item_ix(kind: ItemKind) -> ItemIx {
    bindings().items[kind as usize]
}

/// Objet du jeu correspondant à un objet du catalogue (`None` : pas encore en jeu).
pub fn item_kind(ix: ItemIx) -> Option<ItemKind> {
    bindings().kinds.get(ix.index()).copied().flatten()
}

/// Index du catalogue d'un bâtiment (`None` : propre au code, comme le générateur créatif).
pub fn building_ix(kind: BuildingKind) -> Option<BuildingIx> {
    bindings().buildings[kind as usize]
}

/// Prix de construction (vide pour un bâtiment propre au code).
pub fn building_cost(kind: BuildingKind) -> &'static [(ItemKind, u32)] {
    &bindings().costs[kind as usize]
}

/// Puissance consommée en marche, sans module (0 hors catalogue).
pub fn active_power_w(kind: BuildingKind) -> u64 {
    building_ix(kind).map_or(0, |ix| super::get().building(ix).active_power_w)
}

fn generator_building(kind: GeneratorKind) -> BuildingKind {
    match kind {
        GeneratorKind::Biomass => BuildingKind::BiomassBurner,
        GeneratorKind::Coal => BuildingKind::CoalGenerator,
    }
}

/// Puissance produite par un générateur à combustible.
pub fn generation_w(kind: GeneratorKind) -> u64 {
    building_ix(generator_building(kind)).map_or(0, |ix| super::get().building(ix).generation_w)
}

/// Combustible d'un générateur.
pub fn fuel(kind: GeneratorKind) -> ItemKind {
    building_ix(generator_building(kind))
        .and_then(|ix| super::get().building(ix).fuel)
        .and_then(item_kind)
        .expect("vérifié au chargement")
}

/// Débit d'un extracteur sur un gisement normal, en unités/minute.
pub fn extractor_rate_per_min() -> u32 {
    building_ix(BuildingKind::Extractor)
        .and_then(|ix| super::get().building(ix).normal_units_per_min)
        .expect("vérifié au chargement")
}

/// Ingrédients, produit et durée d'une recette de machine.
pub fn craft_recipe(recipe: CraftRecipe) -> &'static RecipeDef {
    &bindings().craft[recipe as usize]
}

/// Recettes du four, dans l'ordre du catalogue.
pub fn furnace_recipes() -> &'static [Recipe] {
    &bindings().furnace
}

/// Inventaire de départ d'une partie normale.
pub fn starting_inventory() -> &'static [(ItemKind, u32)] {
    &bindings().starting_inventory
}
