use serde_json::{Value, json};

use super::*;

/// Les fichiers livrés avec le jeu sont valides.
#[test]
fn shipped_catalog_is_valid() {
    let catalog = Catalog::embedded().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(catalog.recipes.len(), 347, "{}", catalog.summary());
    assert_eq!(catalog.buildings.len(), 42);
    assert_eq!(catalog.technologies.len(), 49);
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
