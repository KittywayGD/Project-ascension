use serde_json::{Value, json};

use super::*;
use crate::inventory::ItemKind;
use crate::simulation::fluids::FluidKind;
use crate::simulation::production::{CraftRecipe, Crafter, CrafterKind, FULL_POWER};

/// Les fichiers livrés avec le jeu sont valides.
#[test]
fn shipped_catalog_is_valid() {
    let catalog = Catalog::embedded().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(catalog.recipes.len(), 347, "{}", catalog.summary());
    assert_eq!(catalog.buildings.len(), 43);
    assert_eq!(catalog.technologies.len(), 53);
    assert_eq!(catalog.chapters.len(), 5);
    assert_eq!(catalog.routes.len(), 4);
}

/// Lancé par `cargo`, le jeu lit les fichiers du projet plutôt que la copie embarquée.
#[test]
fn load_reads_the_project_files() {
    let catalog = Catalog::load().unwrap_or_else(|e| panic!("{e}"));
    assert!(
        Path::new(&catalog.source).ends_with("assets/data"),
        "{}",
        catalog.source
    );
}

#[test]
fn identifiers_are_resolved() {
    let c = Catalog::embedded().unwrap();
    let smelt = c.recipe(c.recipe_ix("SmeltIronOre").unwrap());
    assert_eq!(c.building(smelt.machine).id, "Furnace");
    assert_eq!(smelt.duration_ticks, 40);
    assert_eq!(c.item(smelt.inputs[0].item).id, "IronOre");
    assert_eq!(c.item(smelt.output.item).id, "IronPlate");
    assert_eq!(
        c.starting_inventory,
        vec![Qty {
            item: c.item_ix("IronPlate").unwrap(),
            amount: 50
        }]
    );
    // Un espace de noms par famille : `Foundation` est une recherche et un bâtiment.
    assert!(c.tech_ix("Foundation").is_some() && c.building_ix("Foundation").is_some());
    // Les fluides redéclarant une matière première gardent un seul objet.
    let water = c.item(c.item_ix("FreshWater").unwrap());
    assert_eq!(
        (water.phase, water.unit, water.transport),
        (Phase::Liquid, Unit::Litre, Transport::Pipe)
    );
    assert!(water.raw.is_some());
    // Les matières des autres planètes sont rapportées par leur route.
    let rutile = c.item(c.item_ix("Rutile").unwrap());
    let aster = c.route_ix("Aster").unwrap();
    assert_eq!(
        rutile.raw.as_ref().map(|r| r.acquisition),
        Some(Acquisition::RocketMission(aster))
    );
    assert_eq!(c.chapters[1].opens, ChapterOpening::Route(aster));
}

// ---------------------------------------------------------------------------
// Catalogues abîmés : chaque contrôle se déclenche et désigne le coupable.
// ---------------------------------------------------------------------------

fn shipped() -> (Value, Value) {
    (
        serde_json::from_str(EMBEDDED_RECIPES).unwrap(),
        serde_json::from_str(EMBEDDED_TECHNOLOGIES).unwrap(),
    )
}

/// Messages d'erreur après modification des fichiers livrés.
fn issues_after(edit: impl FnOnce(&mut Value, &mut Value)) -> Vec<String> {
    let (mut recipes, mut techs) = shipped();
    edit(&mut recipes, &mut techs);
    match Catalog::from_json(&recipes.to_string(), &techs.to_string()) {
        Ok(_) => Vec::new(),
        Err(CatalogError::Invalid(issues)) => issues.iter().map(ToString::to_string).collect(),
        Err(error) => vec![error.to_string()],
    }
}

#[track_caller]
fn assert_issue(issues: &[String], needle: &str) {
    assert!(
        issues.iter().any(|i| i.contains(needle)),
        "« {needle} » absent de {issues:#?}"
    );
}

fn by_id<'a>(list: &'a mut Value, key: &str, id: &str) -> &'a mut Value {
    list.as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|x| x[key] == id)
        .unwrap_or_else(|| panic!("{id} introuvable"))
}

fn recipe<'a>(recipes: &'a mut Value, id: &str) -> &'a mut Value {
    by_id(&mut recipes["recipes"], "id", id)
}

fn tech<'a>(techs: &'a mut Value, id: &str) -> &'a mut Value {
    techs["chapters"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|c| c["technologies"].as_array_mut().unwrap().iter_mut())
        .find(|t| t["id"] == id)
        .unwrap_or_else(|| panic!("{id} introuvable"))
}

#[test]
fn unknown_keys_are_rejected_with_their_position() {
    let issues = issues_after(|r, _| {
        let smelt = recipe(r, "SmeltIronOre").as_object_mut().unwrap();
        let ticks = smelt.remove("duration_ticks").unwrap();
        smelt.insert("duraton_ticks".into(), ticks);
    });
    assert_issue(&issues, "recipes.json");
    assert_issue(&issues, "duraton_ticks");
    assert_issue(&issues, "line");
}

#[test]
fn negative_amounts_are_rejected() {
    let issues = issues_after(|r, _| recipe(r, "SmeltIronOre")["output"]["amount"] = json!(-1));
    assert_issue(&issues, "recipes.json");
}

#[test]
fn unknown_references_name_file_and_subject() {
    let issues = issues_after(|r, t| {
        recipe(r, "SmeltIronOre")["inputs"][0]["item"] = json!("Unobtainium");
        recipe(r, "SmeltCopperOre")["machine"] = json!("Smeltery");
        tech(t, "Cartography")["requires"]["technologies"] = json!(["Telepathy"]);
    });
    assert_issue(
        &issues,
        "recipes.json · recette SmeltIronOre : objet « Unobtainium » inconnu",
    );
    assert_issue(
        &issues,
        "recette SmeltCopperOre : bâtiment « Smeltery » inconnu",
    );
    assert_issue(
        &issues,
        "technologies.json · recherche Cartography : recherche parente « Telepathy » inconnue",
    );
}

#[test]
fn duplicates_and_null_quantities_are_reported() {
    let issues = issues_after(|r, _| {
        let copy = recipe(r, "SmeltIronOre").clone();
        r["recipes"].as_array_mut().unwrap().push(copy);
        recipe(r, "SmeltCopperOre")["duration_ticks"] = json!(0);
        recipe(r, "SmeltGoldOre")["inputs"][0]["amount"] = json!(0);
    });
    assert_issue(&issues, "recette SmeltIronOre : identifiant en double");
    assert_issue(&issues, "recette SmeltCopperOre : durée nulle");
    assert_issue(
        &issues,
        "recette SmeltGoldOre : quantité nulle pour « GoldOre »",
    );
}

#[test]
fn recipes_respect_machine_ports() {
    let issues = issues_after(|r, _| {
        recipe(r, "SmeltIronOre")["inputs"]
            .as_array_mut()
            .unwrap()
            .push(json!({"item": "Coal", "amount": 1}));
        recipe(r, "SmeltCopperOre")["inputs"]
            .as_array_mut()
            .unwrap()
            .push(json!({"item": "FreshWater", "amount": 10}));
        recipe(r, "SmeltGoldOre")["reusable_tool"] = json!({"CeramicCrucible": 1});
    });
    assert_issue(
        &issues,
        "recette SmeltIronOre : 2 entrées par tapis pour 1 prise(s) sur Furnace",
    );
    assert_issue(
        &issues,
        "recette SmeltCopperOre : 1 entrées par conduite pour 0 prise(s)",
    );
    assert_issue(&issues, "recette SmeltGoldOre : gabarit sur Furnace");
}

#[test]
fn prerequisite_cycles_are_reported() {
    let issues = issues_after(|_, t| {
        tech(t, "Cartography")["requires"]["technologies"] = json!(["Foundation", "Logistics"]);
    });
    assert_issue(&issues, "cycle de prérequis");
    assert_issue(&issues, "Cartography → Logistics → Cartography");
}

#[test]
fn each_plan_is_granted_exactly_once() {
    let issues = issues_after(|_, t| {
        tech(t, "Cartography")["unlocks"]["recipes"] =
            json!([{"id": "SmeltIronOre", "name": "Fonte du minerai de fer"}]);
        let foundation = &mut tech(t, "Foundation")["unlocks"]["recipes"];
        foundation
            .as_array_mut()
            .unwrap()
            .retain(|r| r["id"] != "SmeltCopperOre");
    });
    assert_issue(
        &issues,
        "recherche Cartography : recette SmeltIronOre déjà accordé par Foundation",
    );
    assert_issue(
        &issues,
        "recette SmeltCopperOre : accordée par aucune recherche",
    );
}

#[test]
fn unlock_names_must_match_the_catalog() {
    let issues = issues_after(|_, t| {
        tech(t, "Foundation")["unlocks"]["buildings"][0]["name"] = json!("Foreuse");
    });
    assert_issue(&issues, "« Extractor » s'appelle « Extracteur »");
}

#[test]
fn unknown_game_features_are_rejected() {
    let issues = issues_after(|_, t| {
        tech(t, "Cartography")["unlocks"]["features"] =
            json!([{"id": "minimap", "name": "Minicarte"}]);
    });
    assert_issue(&issues, "fonction « minimap » inconnu du jeu");
}

#[test]
fn routes_open_the_next_chapter_only() {
    // « Prospection longue portée » ouvre Nivéa depuis le chapitre 2. Accordée dès le
    // chapitre 1, la route sauterait un chapitre.
    let issues = issues_after(|_, t| {
        let routes = tech(t, "LongRange")["unlocks"]
            .as_object_mut()
            .unwrap()
            .remove("routes")
            .unwrap();
        tech(t, "OrbitalExtraction")["unlocks"]["routes"]
            .as_array_mut()
            .unwrap()
            .extend(routes.as_array().unwrap().iter().cloned());
    });
    assert_issue(
        &issues,
        "chapitre 3 (Nivéa) : la route Nivea est accordée par OrbitalExtraction, hors du chapitre 2",
    );
}

#[test]
fn route_yield_examples_are_recomputed() {
    let issues = issues_after(|r, _| {
        let aster = by_id(&mut r["mining_platform"]["routes"], "id", "Aster");
        aster["yield_examples"][0]["cycle_s"] = json!(170);
    });
    assert_issue(
        &issues,
        "route Aster · exemple ShortHold : cycle 170 s, somme des étapes 172 s",
    );
}

#[test]
fn schema_version_and_tick_rate_are_checked() {
    let issues = issues_after(|r, t| {
        t["schema_version"] = json!(2);
        r["conventions"]["tick_rate_hz"] = json!(30);
    });
    assert_issue(
        &issues,
        "technologies.json · schema_version : 2 non prise en charge",
    );
    assert_issue(
        &issues,
        "tick_rate_hz 30 alors que la simulation tourne à 20 Hz",
    );
}

// ---------------------------------------------------------------------------
// Objets et recettes tirés des données
// ---------------------------------------------------------------------------

#[test]
fn every_belt_item_and_workshop_recipe_is_in_game() {
    let c = Catalog::embedded().unwrap();
    let belt = c
        .items
        .iter()
        .filter(|i| i.transport == Transport::Belt)
        .count();
    assert_eq!(ItemKind::all().count(), belt);
    let workshop = c
        .recipes
        .iter()
        .filter(|r| {
            CrafterKind::ALL
                .iter()
                .any(|k| format!("{:?}", k.building()) == c.building(r.machine).id)
        })
        // Recettes à fluides et à gabarit comprises.
        .count();
    assert_eq!(CraftRecipe::all().count(), workshop);
    let pipe = c
        .items
        .iter()
        .filter(|i| i.transport == Transport::Pipe)
        .count();
    assert_eq!(FluidKind::all().count(), pipe);
    assert!(workshop > CraftRecipe::CORE_IDS.len());
}

/// Le format des sauvegardes : l'identifiant du catalogue, écrit sans guillemets.
#[test]
fn items_and_recipes_are_saved_under_their_catalog_id() {
    for kind in ItemKind::all() {
        let text = ron::to_string(&kind).unwrap();
        assert_eq!(text, kind.id());
        assert_eq!(ron::from_str::<ItemKind>(&text).unwrap(), kind);
    }
    for recipe in CraftRecipe::all() {
        let text = ron::to_string(&recipe).unwrap();
        assert_eq!(text, recipe.id());
        assert_eq!(ron::from_str::<CraftRecipe>(&text).unwrap(), recipe);
    }
    let error = ron::from_str::<ItemKind>("Unobtainium").unwrap_err();
    assert!(error.to_string().contains("Unobtainium"), "{error}");
    assert!(ron::from_str::<CraftRecipe>("Unobtainium").is_err());
}

/// Une recette que le code ne nomme pas tourne comme les autres, et se sauvegarde.
#[test]
fn a_recipe_only_known_from_the_data_can_be_crafted() {
    let recipe = CraftRecipe::all()
        .find(|r| {
            !CraftRecipe::CORE_IDS.contains(&r.id())
                && r.fluid_inputs().is_empty()
                && r.output().item().is_some()
        })
        .unwrap();
    let mut crafter = Crafter::new(recipe.machine());
    assert!(crafter.set_recipe(recipe));
    for &(kind, count) in recipe.inputs() {
        assert_eq!(crafter.insert(kind, count), count);
    }
    for _ in 0..recipe.duration_ticks() {
        crafter.step(FULL_POWER);
    }
    let (kind, count) = recipe.output().item().unwrap();
    assert_eq!(crafter.output().kind(), Some(kind));
    assert_eq!(crafter.output().count(), count);

    let saved = ron::to_string(&crafter).unwrap();
    let loaded: Crafter = ron::from_str(&saved).unwrap();
    assert_eq!(loaded.recipe(), Some(recipe));
    assert_eq!(loaded.output().kind(), Some(kind));
}
