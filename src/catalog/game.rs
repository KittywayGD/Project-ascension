//! Liens entre le catalogue et le jeu : objets (`ItemKind`), recettes des machines
//! (`CraftRecipe`) et bâtiments (`BuildingKind`).
//!
//! Les **objets** et les **recettes** viennent du catalogue : en jeu, tous les objets qui
//! voyagent sur tapis et toutes les recettes des machines existantes qui n'emploient qu'eux.
//! Le code en nomme quelques-uns, qui doivent exister. Les **bâtiments** restent des types du
//! code, dont le catalogue donne les valeurs. Au chargement, `check` vérifie que tout ce que
//! le code attend existe et a la forme attendue ; ensuite, les accès ci-dessous ne peuvent
//! plus échouer.
//!
//! Le reste du catalogue (fluides en conduite, nouveaux ateliers) est ignoré ici.
//!
//! Attention : `Bindings::new` tourne aussi **avant** l'installation du catalogue. Il ne doit
//! rien appeler qui lise le catalogue global, comme afficher un objet que le code ne nomme pas.

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::OnceLock;

use super::{BuildingIx, Catalog, Issues, ItemIx, Qty, RECIPES_FILE, Transport};
use crate::inventory::ItemKind;
use crate::simulation::generators::{GeneratorKind, fuel_value_j};
use crate::simulation::production::{
    CRAFTER_MAX_INPUTS, CRAFTER_SLOT_CAPACITY, CraftRecipe, CrafterKind, Recipe, RecipeDef,
};
use crate::simulation::sim_world::BuildingKind;
use crate::world::deposits::ResourceKind;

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

/// Un objet en jeu, au numéro de son [`ItemKind`].
struct ItemBinding {
    ix: ItemIx,
    id: String,
    /// Nom et abréviation des objets que le code ne nomme pas.
    name: String,
    symbol: String,
}

/// Une recette en jeu, au numéro de son [`CraftRecipe`].
struct CraftBinding {
    id: String,
    def: RecipeDef,
}

pub(crate) struct Bindings {
    items: Vec<ItemBinding>,
    /// Tous les objets, dans l'ordre d'affichage.
    item_order: Vec<ItemKind>,
    item_names: HashMap<String, ItemKind>,
    /// Objet en jeu, par index du catalogue (`None` : pas en jeu).
    kinds: Vec<Option<ItemKind>>,
    /// Index du catalogue, par discriminant de `BuildingKind`.
    buildings: Vec<Option<BuildingIx>>,
    costs: Vec<Vec<(ItemKind, u32)>>,
    craft: Vec<CraftBinding>,
    /// Toutes les recettes, dans l'ordre d'affichage.
    craft_order: Vec<CraftRecipe>,
    craft_names: HashMap<String, CraftRecipe>,
    furnace: Vec<Recipe>,
    /// Objets qu'on peut se procurer en jouant, au numéro de leur [`ItemKind`].
    obtainable: Vec<bool>,
    starting_inventory: Vec<(ItemKind, u32)>,
}

/// Nom en cours de phrase : « Calcaire » devient « calcaire », les sigles restent.
fn sentence_name(name: &str) -> String {
    let mut chars = name.chars();
    match (chars.next(), chars.clone().next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            first.to_lowercase().chain(chars).collect()
        }
        _ => name.to_string(),
    }
}

/// Abréviation d'une case d'inventaire : le début du premier mot, et du dernier qui compte.
fn short_symbol(name: &str) -> String {
    const SMALL: [&str; 9] = ["de", "des", "du", "à", "au", "en", "et", "la", "le"];
    let words: Vec<&str> = name
        .split([' ', '-'])
        .map(|w| w.trim_start_matches("d'").trim_start_matches("d’"))
        .map(|w| w.trim_start_matches("l'").trim_start_matches("l’"))
        .filter(|w| !w.is_empty() && !SMALL.contains(w))
        .collect();
    let head = |word: &str, n: usize| word.chars().take(n).collect::<String>();
    let capital = |word: String| {
        let mut chars = word.chars();
        chars
            .next()
            .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
    };
    match words.as_slice() {
        [] => "?".into(),
        [one] => capital(head(one, 5)),
        [first, .., last] => format!("{}.{}", capital(head(first, 3)), head(last, 2)),
    }
}

impl Bindings {
    /// Relie `catalog` au code ; consigne tout ce qui manque.
    fn new(c: &Catalog, issues: &mut Issues) -> Bindings {
        let mut kinds: Vec<Option<ItemKind>> = vec![None; c.items.len()];
        let mut items = Vec::new();
        let bind_item = |ix: ItemIx| {
            let def = c.item(ix);
            let name = sentence_name(&def.name);
            ItemBinding {
                ix,
                id: def.id.clone(),
                symbol: short_symbol(&name),
                name,
            }
        };
        // D'abord les objets nommés par le code, qui gardent leur numéro.
        for (number, id) in ItemKind::CORE_IDS.iter().enumerate() {
            match c.item_ix(id) {
                Some(ix) => {
                    kinds[ix.index()] = Some(ItemKind(number as u16));
                    items.push(bind_item(ix));
                }
                None => {
                    issues.push(
                        R,
                        format!("objet {id}"),
                        "utilisé par le jeu mais absent du catalogue",
                    );
                    items.push(ItemBinding {
                        ix: ItemIx(0),
                        id: id.to_string(),
                        name: id.to_string(),
                        symbol: id.to_string(),
                    });
                }
            }
        }
        let mut item_order = ItemKind::CORE_DISPLAY.to_vec();
        // Puis tous les autres solides du catalogue, qui voyagent sur tapis.
        for (i, def) in c.items.iter().enumerate() {
            if kinds[i].is_none() && def.transport == Transport::Belt {
                let kind = ItemKind(items.len() as u16);
                kinds[i] = Some(kind);
                items.push(bind_item(ItemIx(i as u16)));
                item_order.push(kind);
            }
        }
        let item_names = items
            .iter()
            .enumerate()
            .map(|(number, item)| (item.id.clone(), ItemKind(number as u16)))
            .collect();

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

        // Recettes des machines à recettes : celles que le code nomme, puis toutes les
        // autres recettes de ces machines dont les objets sont en jeu.
        let crafter_of = |machine: BuildingIx| {
            let id = &c.building(machine).id;
            BuildingKind::ALL
                .into_iter()
                .filter(|k| id_of(k) == *id)
                .find_map(BuildingKind::crafter)
        };
        let all_bound = |def: &super::RecipeDef| {
            def.inputs
                .iter()
                .chain([&def.output])
                .all(|q| kinds[q.item.index()].is_some())
        };
        let bind_recipe = |issues: &mut Issues, def: &super::RecipeDef, machine: CrafterKind| {
            let subject = format!("recette {}", def.id);
            if def.inputs.len() > CRAFTER_MAX_INPUTS {
                issues.push(
                    R,
                    &subject,
                    format!("{} entrées, {CRAFTER_MAX_INPUTS} au plus", def.inputs.len()),
                );
            }
            if def
                .inputs
                .iter()
                .chain([&def.output])
                .any(|q| q.amount > CRAFTER_SLOT_CAPACITY)
            {
                issues.push(
                    R,
                    &subject,
                    format!("plus de {CRAFTER_SLOT_CAPACITY} objets par emplacement"),
                );
            }
            let inputs: Vec<(ItemKind, u32)> = def
                .inputs
                .iter()
                .filter_map(|q| bind(issues, &subject, q))
                .collect();
            let output = bind(issues, &subject, &def.output);
            CraftBinding {
                id: def.id.clone(),
                def: RecipeDef {
                    machine,
                    name: def.name.clone(),
                    inputs,
                    output: output.unwrap_or((ItemKind::IronOre, 1)),
                    duration_ticks: def.duration_ticks,
                },
            }
        };
        let mut craft = Vec::new();
        for id in CraftRecipe::CORE_IDS {
            let subject = format!("recette {id}");
            let found = c.recipe_ix(id).map(|ix| c.recipe(ix));
            let machine = found.and_then(|def| crafter_of(def.machine));
            match (found, machine) {
                (Some(def), Some(machine)) => craft.push(bind_recipe(issues, def, machine)),
                _ => {
                    match found {
                        None => issues.push(
                            R,
                            &subject,
                            "utilisée par le jeu mais absente du catalogue",
                        ),
                        Some(def) => issues.push(
                            R,
                            &subject,
                            format!(
                                "{} n'est pas un assembleur, un broyeur ni un laminoir",
                                c.building(def.machine).id
                            ),
                        ),
                    }
                    // Garde les numéros alignés ; le catalogue est rejeté de toute façon.
                    craft.push(CraftBinding {
                        id: id.to_string(),
                        def: RecipeDef {
                            machine: CrafterKind::Assembler,
                            name: String::new(),
                            inputs: Vec::new(),
                            output: (ItemKind::IronOre, 1),
                            duration_ticks: 1,
                        },
                    });
                }
            }
        }
        let mut craft_order = CraftRecipe::CORE_DISPLAY.to_vec();
        for def in &c.recipes {
            if CraftRecipe::CORE_IDS.contains(&def.id.as_str())
                || def.tool.is_some()
                || !all_bound(def)
            {
                continue;
            }
            if let Some(machine) = crafter_of(def.machine) {
                craft_order.push(CraftRecipe(craft.len() as u16));
                craft.push(bind_recipe(issues, def, machine));
            }
        }
        let craft_names = craft
            .iter()
            .enumerate()
            .map(|(number, recipe)| (recipe.id.clone(), CraftRecipe(number as u16)))
            .collect();

        // Four : la recette se choisit par le minerai déposé, une par entrée, 1 → 1.
        let mut furnace: Vec<Recipe> = Vec::new();
        let mut by_input: HashMap<ItemKind, &str> = HashMap::new();
        for def in c
            .recipes
            .iter()
            .filter(|r| c.building(r.machine).id == "Furnace")
        {
            if !all_bound(def) {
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
                    format!(
                        "le four a déjà une recette pour {} ({other})",
                        c.item(def.inputs[0].item).id
                    ),
                );
            }
            furnace.push(Recipe {
                input,
                output: kinds[def.output.item.index()].expect("relié"),
                duration_ticks: def.duration_ticks,
            });
        }

        // Un objet en jeu n'est pas forcément à portée : certains ne sortent que d'ateliers
        // pas encore construits. On part de ce qui s'extrait ou se récolte, puis on suit les
        // recettes.
        let mut obtainable = vec![false; items.len()];
        for kind in ResourceKind::ALL
            .into_iter()
            .map(ItemKind::ore_of)
            .chain([ItemKind::Biomass])
        {
            obtainable[usize::from(kind.0)] = true;
        }
        let steps: Vec<(Vec<ItemKind>, ItemKind)> = furnace
            .iter()
            .map(|r| (vec![r.input], r.output))
            .chain(craft.iter().map(|r| {
                let inputs = r.def.inputs.iter().map(|&(kind, _)| kind).collect();
                (inputs, r.def.output.0)
            }))
            .collect();
        loop {
            let mut changed = false;
            for (inputs, output) in &steps {
                if !obtainable[usize::from(output.0)]
                    && inputs.iter().all(|k| obtainable[usize::from(k.0)])
                {
                    obtainable[usize::from(output.0)] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let starting_inventory = c
            .starting_inventory
            .iter()
            .filter_map(|q| bind(issues, "conventions.starting_inventory", q))
            .collect();

        Bindings {
            items,
            item_order,
            item_names,
            kinds,
            buildings,
            costs,
            craft,
            craft_order,
            craft_names,
            furnace,
            obtainable,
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

fn item_binding(kind: ItemKind) -> &'static ItemBinding {
    &bindings().items[usize::from(kind.0)]
}

/// Peut-on se procurer cet objet en jouant (extraction, récolte, recettes en jeu) ?
pub fn obtainable(kind: ItemKind) -> bool {
    bindings().obtainable[usize::from(kind.0)]
}

/// Index du catalogue d'un objet du jeu.
pub fn item_ix(kind: ItemKind) -> ItemIx {
    item_binding(kind).ix
}

/// Identifiant du catalogue d'un objet, celui des sauvegardes.
pub fn item_id(kind: ItemKind) -> &'static str {
    &item_binding(kind).id
}

pub fn item_name(kind: ItemKind) -> &'static str {
    &item_binding(kind).name
}

pub fn item_symbol(kind: ItemKind) -> &'static str {
    &item_binding(kind).symbol
}

pub fn item_by_id(id: &str) -> Option<ItemKind> {
    bindings().item_names.get(id).copied()
}

/// Tous les objets en jeu, dans l'ordre d'affichage.
pub fn all_items() -> &'static [ItemKind] {
    &bindings().item_order
}

/// Tous les identifiants d'objets, à leur numéro.
pub fn item_ids() -> &'static [&'static str] {
    static IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    IDS.get_or_init(|| bindings().items.iter().map(|i| i.id.as_str()).collect())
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
    &bindings().craft[usize::from(recipe.0)].def
}

pub fn craft_id(recipe: CraftRecipe) -> &'static str {
    &bindings().craft[usize::from(recipe.0)].id
}

pub fn craft_by_id(id: &str) -> Option<CraftRecipe> {
    bindings().craft_names.get(id).copied()
}

/// Toutes les recettes en jeu, dans l'ordre d'affichage.
pub fn all_recipes() -> &'static [CraftRecipe] {
    &bindings().craft_order
}

/// Tous les identifiants de recettes, à leur numéro.
pub fn craft_ids() -> &'static [&'static str] {
    static IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    IDS.get_or_init(|| bindings().craft.iter().map(|r| r.id.as_str()).collect())
}

/// Recettes du four, dans l'ordre du catalogue.
pub fn furnace_recipes() -> &'static [Recipe] {
    &bindings().furnace
}

/// Inventaire de départ d'une partie normale.
pub fn starting_inventory() -> &'static [(ItemKind, u32)] {
    &bindings().starting_inventory
}
