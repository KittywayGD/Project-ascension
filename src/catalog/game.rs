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
//! Les **fluides** en conduite ont leur propre type, [`FluidKind`] : ils ne vont ni sur un
//! tapis, ni dans un inventaire. Les recettes qui en emploient sont en jeu dès que leur
//! machine existe dans le code. Le reste du catalogue (ateliers sans bâtiment, gabarits)
//! est ignoré ici.
//!
//! Attention : `Bindings::new` tourne aussi **avant** l'installation du catalogue. Il ne doit
//! rien appeler qui lise le catalogue global, comme afficher un objet que le code ne nomme pas.

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::OnceLock;

use super::{BuildingIx, Catalog, Issues, ItemIx, Qty, RECIPES_FILE, Transport, Unit};
use crate::inventory::ItemKind;
use crate::simulation::fluids::{FluidKind, MACHINE_TANK_CAPACITY};
use crate::simulation::generators::{GeneratorKind, fuel_value_j};
use crate::simulation::production::{
    CRAFTER_MAX_FLUID_INPUTS, CRAFTER_MAX_INPUTS, CRAFTER_SLOT_CAPACITY, CraftRecipe, CrafterKind,
    Product, Recipe, RecipeDef,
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

/// Un fluide en jeu, au numéro de son [`FluidKind`].
struct FluidBinding {
    id: String,
    name: String,
    gas: bool,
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
    fluids: Vec<FluidBinding>,
    fluid_order: Vec<FluidKind>,
    fluid_names: HashMap<String, FluidKind>,
    /// Prix d'un tronçon de conduite et sa longueur en mètres.
    pipe_cost: Vec<(ItemKind, u32)>,
    pipe_segment_m: u32,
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

        // Fluides en conduite : ceux que le code nomme d'abord, puis le reste du catalogue.
        let mut fluid_kinds: Vec<Option<FluidKind>> = vec![None; c.items.len()];
        let mut fluids: Vec<FluidBinding> = Vec::new();
        let bind_fluid = |ix: usize| {
            let def = &c.items[ix];
            FluidBinding {
                id: def.id.clone(),
                name: sentence_name(&def.name),
                gas: def.unit == Unit::NormalCubicMetre,
            }
        };
        for id in FluidKind::CORE_IDS {
            match c.item_ix(id) {
                Some(ix) if c.item(ix).transport == Transport::Pipe => {
                    fluid_kinds[ix.index()] = Some(FluidKind(fluids.len() as u16));
                    fluids.push(bind_fluid(ix.index()));
                }
                _ => {
                    issues.push(
                        R,
                        format!("fluide {id}"),
                        "utilisé par le jeu mais absent du catalogue (ou pas en conduite)",
                    );
                    fluids.push(FluidBinding {
                        id: id.to_string(),
                        name: id.to_string(),
                        gas: false,
                    });
                }
            }
        }
        for (i, def) in c.items.iter().enumerate() {
            if fluid_kinds[i].is_none() && def.transport == Transport::Pipe {
                fluid_kinds[i] = Some(FluidKind(fluids.len() as u16));
                fluids.push(bind_fluid(i));
            }
        }
        let fluid_order: Vec<FluidKind> = (0..fluids.len() as u16).map(FluidKind).collect();
        let fluid_names = fluids
            .iter()
            .enumerate()
            .map(|(number, f)| (f.id.clone(), FluidKind(number as u16)))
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
            let consumer = matches!(
                kind,
                BuildingKind::Extractor | BuildingKind::Furnace | BuildingKind::SurveyStation
            ) || kind.crafter().is_some();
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
            if kind.fluid_source().is_some() && def.fluid_per_min.is_none_or(|r| r == 0) {
                issues.push(
                    R,
                    &subject,
                    "litres_per_min ou normal_cubic_metres_per_min manquant",
                );
            }
            if kind == BuildingKind::FluidReservoir && def.capacity_units.is_none_or(|c| c == 0) {
                issues.push(R, &subject, "capacity_units manquant");
            }
            if kind == BuildingKind::SurveyStation {
                if def.scan_ticks.is_none_or(|t| t == 0) {
                    issues.push(R, &subject, "scan_ticks manquant");
                }
                if def.radius_m.is_none_or(|r| r == 0) {
                    issues.push(R, &subject, "radius_m manquant");
                }
            }
            if kind == BuildingKind::AccumulatorBank {
                if def.capacity_j.is_none_or(|c| c == 0) {
                    issues.push(R, &subject, "capacity_j manquant");
                }
                if def.charge_limit_w.is_none_or(|w| w == 0) {
                    issues.push(R, &subject, "charge_limit_w manquant");
                }
                if def.discharge_limit_w.is_none_or(|w| w == 0) {
                    issues.push(R, &subject, "discharge_limit_w manquant");
                }
            }
        }
        // Conduite : un outil de construction, payé par tronçon.
        let (pipe_cost, pipe_segment_m) = match c.building_ix("FluidPipe") {
            Some(ix) => {
                let def = c.building(ix);
                let cost = def
                    .cost
                    .iter()
                    .filter_map(|q| bind(issues, "bâtiment FluidPipe", q))
                    .collect();
                let segment = def.segment_length_m.unwrap_or(0);
                if segment == 0 {
                    issues.push(R, "bâtiment FluidPipe", "segment_length_m manquant");
                }
                (cost, segment.max(1))
            }
            None => {
                issues.push(
                    R,
                    "bâtiment FluidPipe",
                    "utilisé par le jeu mais absent du catalogue",
                );
                (Vec::new(), 1)
            }
        };

        // Recettes des machines à recettes : celles que le code nomme, puis toutes les
        // autres recettes de ces machines dont les objets sont en jeu.
        let crafter_of = |machine: BuildingIx| {
            let id = &c.building(machine).id;
            BuildingKind::ALL
                .into_iter()
                .filter(|k| id_of(k) == *id)
                .find_map(BuildingKind::crafter)
        };
        let all_bound =
            |def: &super::RecipeDef| {
                def.inputs.iter().chain([&def.output]).all(|q| {
                    kinds[q.item.index()].is_some() || fluid_kinds[q.item.index()].is_some()
                }) && def.tool.iter().all(|q| kinds[q.item.index()].is_some())
            };
        let all_solid = |def: &super::RecipeDef| {
            def.inputs
                .iter()
                .chain([&def.output])
                .all(|q| kinds[q.item.index()].is_some())
        };
        let bind_recipe = |issues: &mut Issues, def: &super::RecipeDef, machine: CrafterKind| {
            let subject = format!("recette {}", def.id);
            // Les entrées du catalogue mêlent solides et fluides : chacun garde son ordre.
            let fluid_of = |q: &Qty| fluid_kinds[q.item.index()].map(|k| (k, q.amount));
            let mut inputs: Vec<(ItemKind, u32)> = Vec::new();
            let mut fluid_inputs: Vec<(FluidKind, u32)> = Vec::new();
            for q in &def.inputs {
                match fluid_of(q) {
                    Some(fluid) => fluid_inputs.push(fluid),
                    None => inputs.extend(bind(issues, &subject, q)),
                }
            }
            if inputs.len() > CRAFTER_MAX_INPUTS {
                issues.push(
                    R,
                    &subject,
                    format!("{} entrées, {CRAFTER_MAX_INPUTS} au plus", inputs.len()),
                );
            }
            if fluid_inputs.len() > CRAFTER_MAX_FLUID_INPUTS {
                issues.push(
                    R,
                    &subject,
                    format!(
                        "{} fluides, {CRAFTER_MAX_FLUID_INPUTS} au plus",
                        fluid_inputs.len()
                    ),
                );
            }
            // Gabarit : un objet posé dans son logement, jamais consommé.
            let tool = def
                .tool
                .as_ref()
                .and_then(|q| bind(issues, &subject, q))
                .map(|(kind, _)| kind);
            if let Some(tool) = tool
                && inputs.iter().any(|&(kind, _)| kind == tool)
            {
                issues.push(R, &subject, "le gabarit est aussi un ingrédient");
            }
            let output = match fluid_of(&def.output) {
                Some((kind, amount)) => Some(Product::Fluid(kind, amount)),
                None => bind(issues, &subject, &def.output).map(|(k, n)| Product::Item(k, n)),
            };
            let too_many_items = inputs
                .iter()
                .map(|&(_, n)| n)
                .chain(output.and_then(Product::item).map(|(_, n)| n))
                .any(|n| n > CRAFTER_SLOT_CAPACITY);
            if too_many_items {
                issues.push(
                    R,
                    &subject,
                    format!("plus de {CRAFTER_SLOT_CAPACITY} objets par emplacement"),
                );
            }
            let fluid_output = match output {
                Some(Product::Fluid(_, n)) => Some(n),
                _ => None,
            };
            if fluid_inputs
                .iter()
                .map(|&(_, n)| n)
                .chain(fluid_output)
                .any(|n| n > MACHINE_TANK_CAPACITY)
            {
                issues.push(
                    R,
                    &subject,
                    format!("plus de {MACHINE_TANK_CAPACITY} par cuve de fluide"),
                );
            }
            CraftBinding {
                id: def.id.clone(),
                def: RecipeDef {
                    machine,
                    name: def.name.clone(),
                    inputs,
                    fluid_inputs,
                    tool,
                    output: output.unwrap_or(Product::Item(ItemKind::IronOre, 1)),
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
                                "{} n'est pas une machine à recettes connue du jeu",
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
                            fluid_inputs: Vec::new(),
                            tool: None,
                            output: Product::Item(ItemKind::IronOre, 1),
                            duration_ticks: 1,
                        },
                    });
                }
            }
        }
        let mut craft_order = CraftRecipe::CORE_DISPLAY.to_vec();
        for def in &c.recipes {
            if CraftRecipe::CORE_IDS.contains(&def.id.as_str()) || !all_bound(def) {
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
            if !all_solid(def) {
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
        // Objets et fluides partagent un index : les fluides viennent après les objets.
        let item_slot = |kind: ItemKind| usize::from(kind.0);
        let fluid_slot = |kind: FluidKind| items.len() + usize::from(kind.0);
        let product_slot = |p: Product| match p {
            Product::Item(kind, _) => item_slot(kind),
            Product::Fluid(kind, _) => fluid_slot(kind),
        };
        let mut reached = vec![false; items.len() + fluids.len()];
        for kind in ResourceKind::ALL
            .into_iter()
            .filter_map(ItemKind::ore_of)
            .chain([ItemKind::Biomass])
        {
            reached[item_slot(kind)] = true;
        }
        // Pompe de captage, compresseur d'admission et puits de gaz hélié.
        for kind in [
            FluidKind::FreshWater,
            FluidKind::CompressedAir,
            FluidKind::WellGas,
        ] {
            reached[fluid_slot(kind)] = true;
        }
        let steps: Vec<(Vec<usize>, usize)> = furnace
            .iter()
            .map(|r| (vec![item_slot(r.input)], item_slot(r.output)))
            .chain(craft.iter().map(|r| {
                let inputs = r
                    .def
                    .inputs
                    .iter()
                    .map(|&(kind, _)| item_slot(kind))
                    .chain(r.def.fluid_inputs.iter().map(|&(kind, _)| fluid_slot(kind)))
                    // Le gabarit n'est pas consommé, mais il faut l'avoir fabriqué.
                    .chain(r.def.tool.map(item_slot))
                    .collect();
                (inputs, product_slot(r.def.output))
            }))
            .collect();
        loop {
            let mut changed = false;
            for (inputs, output) in &steps {
                if !reached[*output] && inputs.iter().all(|&i| reached[i]) {
                    reached[*output] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        reached.truncate(items.len());
        let obtainable = reached;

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
            fluids,
            fluid_order,
            fluid_names,
            pipe_cost,
            pipe_segment_m,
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

/// Rôle du bâtiment, tel que l'écrit le catalogue (vide hors catalogue).
pub fn building_role(kind: BuildingKind) -> &'static str {
    building_ix(kind).map_or("", |ix| super::get().building(ix).role.as_str())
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

fn fluid_binding(kind: FluidKind) -> &'static FluidBinding {
    &bindings().fluids[usize::from(kind.0)]
}

/// Identifiant du catalogue d'un fluide, celui des sauvegardes.
pub fn fluid_id(kind: FluidKind) -> &'static str {
    &fluid_binding(kind).id
}

pub fn fluid_name(kind: FluidKind) -> &'static str {
    &fluid_binding(kind).name
}

/// Le fluide est-il un gaz (compté en mètres cubes normaux) ?
pub fn fluid_is_gas(kind: FluidKind) -> bool {
    fluid_binding(kind).gas
}

pub fn fluid_by_id(id: &str) -> Option<FluidKind> {
    bindings().fluid_names.get(id).copied()
}

/// Tous les fluides en jeu, dans l'ordre du catalogue.
pub fn all_fluids() -> &'static [FluidKind] {
    &bindings().fluid_order
}

/// Tous les identifiants de fluides, à leur numéro.
pub fn fluid_ids() -> &'static [&'static str] {
    static IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    IDS.get_or_init(|| bindings().fluids.iter().map(|f| f.id.as_str()).collect())
}

/// Débit d'une pompe ou d'un compresseur, par minute (0 hors catalogue).
pub fn fluid_per_min(kind: BuildingKind) -> u32 {
    building_ix(kind)
        .and_then(|ix| super::get().building(ix).fluid_per_min)
        .unwrap_or(0)
}

/// Contenance d'un réservoir.
pub fn reservoir_capacity() -> u32 {
    building_ix(BuildingKind::FluidReservoir)
        .and_then(|ix| super::get().building(ix).capacity_units)
        .unwrap_or(0)
}

/// Prix d'un tronçon de conduite.
pub fn pipe_cost() -> &'static [(ItemKind, u32)] {
    &bindings().pipe_cost
}

/// Longueur d'un tronçon de conduite payé, en mètres.
pub fn pipe_segment_m() -> u32 {
    bindings().pipe_segment_m
}

/// Durée d'un relevé de la station de prospection, en ticks.
pub fn survey_scan_ticks() -> u32 {
    building_ix(BuildingKind::SurveyStation)
        .and_then(|ix| super::get().building(ix).scan_ticks)
        .expect("vérifié au chargement")
}

/// Rayon d'un relevé de la station de prospection, en mètres.
pub fn survey_radius_m() -> u32 {
    building_ix(BuildingKind::SurveyStation)
        .and_then(|ix| super::get().building(ix).radius_m)
        .expect("vérifié au chargement")
}

/// Capacité d'un banc d'accumulateurs, en joules.
pub fn accumulator_capacity_j() -> u64 {
    building_ix(BuildingKind::AccumulatorBank)
        .and_then(|ix| super::get().building(ix).capacity_j)
        .expect("vérifié au chargement")
}

/// Puissance maximale de charge d'un banc d'accumulateurs, en watts.
pub fn accumulator_charge_limit_w() -> u64 {
    building_ix(BuildingKind::AccumulatorBank)
        .and_then(|ix| super::get().building(ix).charge_limit_w)
        .expect("vérifié au chargement")
}

/// Puissance maximale de décharge d'un banc d'accumulateurs, en watts.
pub fn accumulator_discharge_limit_w() -> u64 {
    building_ix(BuildingKind::AccumulatorBank)
        .and_then(|ix| super::get().building(ix).discharge_limit_w)
        .expect("vérifié au chargement")
}
