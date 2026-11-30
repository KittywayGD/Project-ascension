//! Contrôles de cohérence sur un catalogue dont toutes les références sont résolues.

use std::collections::{HashMap, HashSet};

use super::*;

const R: &str = RECIPES_FILE;
const T: &str = TECHNOLOGIES_FILE;

pub(super) fn check(catalog: &Catalog, issues: &mut Issues) {
    recipes(catalog, issues);
    items(catalog, issues);
    buildings(catalog, issues);
    chapters(catalog, issues);
    technologies(catalog, issues);
    grants(catalog, issues);
    platform(catalog, issues);
    routes(catalog, issues);
    stargate(catalog, issues);
}

/// Prises de la machine, entrées uniques, gabarit.
fn recipes(c: &Catalog, issues: &mut Issues) {
    for recipe in &c.recipes {
        let subject = format!("recette {}", recipe.id);
        let machine = c.building(recipe.machine);
        if !machine.is_workshop() {
            issues.push(
                R,
                &subject,
                format!(
                    "{} n'est pas un atelier (aucune prise d'entrée)",
                    machine.id
                ),
            );
            continue;
        }
        let mut seen = HashSet::new();
        for input in &recipe.inputs {
            if !seen.insert(input.item) {
                issues.push(
                    R,
                    &subject,
                    format!("entrée « {} » en double", c.item(input.item).id),
                );
            }
        }
        let count = |transport| {
            recipe
                .inputs
                .iter()
                .filter(|q| c.item(q.item).transport == transport)
                .count() as u32
        };
        let (solids, pipes) = (count(Transport::Belt), count(Transport::Pipe));
        let (max_solids, max_pipes) = (
            machine.solid_inputs.unwrap_or(0),
            machine.pipe_inputs.unwrap_or(0),
        );
        if solids > max_solids {
            issues.push(
                R,
                &subject,
                format!(
                    "{solids} entrées par tapis pour {max_solids} prise(s) sur {}",
                    machine.id
                ),
            );
        }
        if pipes > max_pipes {
            issues.push(
                R,
                &subject,
                format!(
                    "{pipes} entrées par conduite pour {max_pipes} prise(s) sur {}",
                    machine.id
                ),
            );
        }
        if let Some(tool) = recipe.tool {
            if machine.tool_slots == 0 {
                issues.push(
                    R,
                    &subject,
                    format!("gabarit sur {}, qui n'a aucun logement", machine.id),
                );
            }
            if recipe.inputs.iter().any(|q| q.item == tool.item) {
                issues.push(R, &subject, "le gabarit figure aussi parmi les entrées");
            }
        }
        if recipe.inputs.iter().any(|q| q.item == recipe.output.item) {
            issues.push(R, &subject, "le produit figure aussi parmi les entrées");
        }
    }
}

/// Tout objet qui n'est pas une matière première doit être fabricable.
fn items(c: &Catalog, issues: &mut Issues) {
    let produced: HashSet<ItemIx> = c.recipes.iter().map(|r| r.output.item).collect();
    for (i, item) in c.items.iter().enumerate() {
        if item.raw.is_none() && !produced.contains(&ItemIx(i as u16)) {
            issues.push(
                R,
                format!("objet {}", item.id),
                "ni matière première, ni produit d'une recette",
            );
        }
    }
}

fn buildings(c: &Catalog, issues: &mut Issues) {
    for b in &c.buildings {
        if b.fuel.is_some() && b.generation_w == 0 {
            issues.push(
                R,
                format!("bâtiment {}", b.id),
                "combustible sans puissance produite",
            );
        }
    }
}

/// Paliers 1, 2, 3… ; le premier s'ouvre en début de partie, les suivants par une route
/// accordée au chapitre précédent, vers le monde du chapitre.
fn chapters(c: &Catalog, issues: &mut Issues) {
    let mut opened_by: HashMap<RouteIx, usize> = HashMap::new();
    for (i, chapter) in c.chapters.iter().enumerate() {
        let subject = format!("chapitre {} ({})", chapter.tier, chapter.name);
        if chapter.tier != i as u32 + 1 {
            issues.push(T, &subject, format!("palier attendu : {}", i + 1));
        }
        match (i, chapter.opens) {
            (0, ChapterOpening::NewGame) => {}
            (0, _) => issues.push(
                T,
                &subject,
                "le premier chapitre s'ouvre en début de partie",
            ),
            (_, ChapterOpening::NewGame) => issues.push(
                T,
                &subject,
                "seul le premier chapitre s'ouvre en début de partie",
            ),
            (_, ChapterOpening::Route(route)) => {
                if let Some(other) = opened_by.insert(route, i) {
                    issues.push(
                        T,
                        &subject,
                        format!(
                            "la route {} ouvre déjà le chapitre {}",
                            c.route(route).id,
                            other + 1
                        ),
                    );
                }
                if c.route(route).id != chapter.world {
                    issues.push(
                        T,
                        &subject,
                        format!(
                            "ouvert par la route {} mais situé sur {}",
                            c.route(route).id,
                            chapter.world
                        ),
                    );
                }
                // La route doit être accordée par une recherche du chapitre précédent.
                let grantors: Vec<&TechDef> = c
                    .technologies
                    .iter()
                    .filter(|t| t.unlocks.routes.contains(&route))
                    .collect();
                if !grantors.is_empty() && grantors.iter().all(|t| t.chapter.index() != i - 1) {
                    issues.push(
                        T,
                        &subject,
                        format!(
                            "la route {} est accordée par {}, hors du chapitre {}",
                            c.route(route).id,
                            grantors[0].id,
                            i
                        ),
                    );
                }
            }
        }
    }
}

/// Recherches de départ, ordre des chapitres, cycle de prérequis, livraisons possibles.
fn technologies(c: &Catalog, issues: &mut Issues) {
    let produced: HashSet<ItemIx> = c.recipes.iter().map(|r| r.output.item).collect();
    let route_chapter: HashMap<RouteIx, usize> = c
        .chapters
        .iter()
        .enumerate()
        .filter_map(|(i, ch)| match ch.opens {
            ChapterOpening::Route(r) => Some((r, i)),
            ChapterOpening::NewGame => None,
        })
        .collect();

    if !c.technologies.iter().any(|t| t.granted_at_start) {
        issues.push(
            T,
            "chapitres",
            "aucune recherche acquise en début de partie",
        );
    }
    for tech in &c.technologies {
        let subject = format!("recherche {}", tech.id);
        if tech.granted_at_start
            && (tech.chapter.index() != 0
                || !tech.parents.is_empty()
                || !tech.hub_deliveries.is_empty()
                || !tech.first_returns.is_empty())
        {
            issues.push(
                T,
                &subject,
                "acquise au départ : chapitre 1, sans parent, livraison ni retour",
            );
        }
        if !tech.granted_at_start && tech.parents.is_empty() {
            issues.push(T, &subject, "aucune recherche parente");
        }
        for &parent in &tech.parents {
            if c.tech(parent).chapter > tech.chapter {
                issues.push(
                    T,
                    &subject,
                    format!(
                        "parent {} situé dans un chapitre ultérieur",
                        c.tech(parent).id
                    ),
                );
            }
        }
        for q in &tech.hub_deliveries {
            let item = c.item(q.item);
            if item.raw.is_none() && !produced.contains(&q.item) {
                issues.push(
                    T,
                    &subject,
                    format!("livraison de {} impossible à obtenir", item.id),
                );
            }
            if item.transport == Transport::Pipe {
                issues.push(
                    T,
                    &subject,
                    format!("{} circule en conduite et ne se livre pas au hub", item.id),
                );
            }
        }
        for &route in &tech.first_returns {
            if route_chapter
                .get(&route)
                .is_some_and(|&ch| ch > tech.chapter.index())
            {
                issues.push(
                    T,
                    &subject,
                    format!(
                        "retour de {} exigé avant l'ouverture de son chapitre",
                        c.route(route).id
                    ),
                );
            }
        }
    }

    // Cycle de prérequis : parcours en profondeur, trois couleurs.
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    let mut marks = vec![Mark::New; c.technologies.len()];
    let mut reported = false;
    for start in 0..c.technologies.len() {
        if marks[start] != Mark::New || reported {
            continue;
        }
        // Pile de (recherche, prochain parent à visiter).
        let mut stack = vec![(start, 0usize)];
        marks[start] = Mark::Open;
        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            let parents = &c.technologies[node].parents;
            if *next == parents.len() {
                marks[node] = Mark::Done;
                stack.pop();
                continue;
            }
            let parent = parents[*next].index();
            *next += 1;
            match marks[parent] {
                Mark::New => {
                    marks[parent] = Mark::Open;
                    stack.push((parent, 0));
                }
                Mark::Open => {
                    let from = stack.iter().position(|&(n, _)| n == parent).unwrap_or(0);
                    let path: Vec<&str> = stack[from..]
                        .iter()
                        .map(|&(n, _)| c.technologies[n].id.as_str())
                        .chain([c.technologies[parent].id.as_str()])
                        .collect();
                    issues.push(
                        T,
                        format!("recherche {}", c.technologies[parent].id),
                        format!("cycle de prérequis : {}", path.join(" → ")),
                    );
                    reported = true;
                    break;
                }
                Mark::Done => {}
            }
        }
    }
}

/// Chaque plan est accordé par une seule recherche, et toute recette ou tout bâtiment l'est.
fn grants(c: &Catalog, issues: &mut Issues) {
    fn once<K: std::hash::Hash + Eq + Copy>(
        issues: &mut Issues,
        seen: &mut HashMap<K, usize>,
        key: K,
        tech: usize,
        c: &Catalog,
        label: impl Fn() -> String,
    ) {
        if let Some(&first) = seen.get(&key) {
            issues.push(
                T,
                format!("recherche {}", c.technologies[tech].id),
                format!("{} déjà accordé par {}", label(), c.technologies[first].id),
            );
        } else {
            seen.insert(key, tech);
        }
    }

    let mut recipes = HashMap::new();
    let mut buildings = HashMap::new();
    let mut named: HashMap<(&str, &str), usize> = HashMap::new();
    let mut routes = HashMap::new();
    let mut tiers = HashMap::new();
    let mut stages: HashMap<&str, usize> = HashMap::new();
    let tier_ids: HashSet<u32> = c.mining_platform.tiers.iter().map(|t| t.tier).collect();
    let stage_ids: HashSet<&str> = c.stargate.stages.iter().map(|s| s.id.as_str()).collect();

    for (t, tech) in c.technologies.iter().enumerate() {
        let u = &tech.unlocks;
        for &r in &u.recipes {
            once(issues, &mut recipes, r, t, c, || {
                format!("recette {}", c.recipe(r).id)
            });
        }
        for &b in &u.buildings {
            once(issues, &mut buildings, b, t, c, || {
                format!("bâtiment {}", c.building(b).id)
            });
        }
        for (family, list) in [
            ("module", &u.modules),
            ("fonction", &u.features),
            ("outil", &u.construction_tools),
        ] {
            for id in list {
                once(issues, &mut named, (family, id.as_str()), t, c, || {
                    format!("{family} {id}")
                });
            }
        }
        for &r in &u.routes {
            once(issues, &mut routes, r, t, c, || {
                format!("route {}", c.route(r).id)
            });
        }
        for &tier in &u.platform_tiers {
            if !tier_ids.contains(&tier) {
                issues.push(
                    T,
                    format!("recherche {}", tech.id),
                    format!("niveau de plateforme {tier} inexistant"),
                );
            }
            once(issues, &mut tiers, tier, t, c, || {
                format!("niveau de plateforme {tier}")
            });
        }
        for stage in &u.stargate_stages {
            if !stage_ids.contains(stage.as_str()) {
                issues.push(
                    T,
                    format!("recherche {}", tech.id),
                    format!("étape du Stargate « {stage} » inexistante"),
                );
            }
            once(issues, &mut stages, stage.as_str(), t, c, || {
                format!("étape du Stargate {stage}")
            });
        }
    }

    for (i, recipe) in c.recipes.iter().enumerate() {
        if !recipes.contains_key(&RecipeIx(i as u16)) {
            issues.push(
                R,
                format!("recette {}", recipe.id),
                format!("accordée par aucune recherche de {TECHNOLOGIES_FILE}"),
            );
        }
    }
    for (i, building) in c.buildings.iter().enumerate() {
        if !buildings.contains_key(&BuildingIx(i as u16)) {
            issues.push(
                R,
                format!("bâtiment {}", building.id),
                format!("accordé par aucune recherche de {TECHNOLOGIES_FILE}"),
            );
        }
    }
    for (i, route) in c.routes.iter().enumerate() {
        if !routes.contains_key(&RouteIx(i as u16)) {
            issues.push(
                R,
                format!("route {}", route.id),
                format!("accordée par aucune recherche de {TECHNOLOGIES_FILE}"),
            );
        }
    }
}

/// Plateforme, niveaux et équipements des fusées.
fn platform(c: &Catalog, issues: &mut Issues) {
    let p = &c.mining_platform;
    let subject = "mining_platform";
    for building in [&p.building, &p.refuel_arm] {
        if c.building_ix(building).is_none() {
            issues.push(R, subject, format!("bâtiment « {building} » inconnu"));
        }
    }
    if c.item_ix(&p.vehicle).is_none() {
        issues.push(R, subject, format!("véhicule « {} » inconnu", p.vehicle));
    }
    if p.cargo_unload_units_per_min == 0 {
        issues.push(R, subject, "débit de déchargement nul");
    }
    for (i, tier) in p.tiers.iter().enumerate() {
        let subject = format!("niveau de plateforme {}", tier.tier);
        if tier.tier != i as u32 + 1 {
            issues.push(R, &subject, format!("niveau attendu : {}", i + 1));
        }
        if tier.berths == 0 {
            issues.push(R, &subject, "aucun poste à quai");
        }
        check_amounts(c, issues, &subject, &tier.upgrade_cost);
    }
    let mut seen = HashSet::new();
    for eq in &p.equipment {
        let subject = format!("équipement {}", eq.item);
        if c.item_ix(&eq.item).is_none() {
            issues.push(R, &subject, "objet inconnu");
        }
        if !seen.insert(eq.item.as_str()) {
            issues.push(R, &subject, "déclaré deux fois");
        }
        if !EQUIPMENT_SLOTS.contains(&eq.slot.as_str()) {
            issues.push(R, &subject, format!("emplacement « {} » inconnu", eq.slot));
        }
        let needs = match eq.slot.as_str() {
            "hold" => eq.cargo_units.is_some(),
            "tank" => eq.capacity_l.is_some(),
            "navigation" => eq.range_units.is_some(),
            _ => true,
        };
        if !needs {
            issues.push(
                R,
                &subject,
                format!("capacité manquante pour l'emplacement {}", eq.slot),
            );
        }
    }
}

fn check_amounts(c: &Catalog, issues: &mut Issues, subject: &str, amounts: &schema::Amounts) {
    for (id, &amount) in amounts.iter() {
        if c.item_ix(id).is_none() {
            issues.push(R, subject, format!("objet « {id} » inconnu"));
        } else if amount == 0 {
            issues.push(R, subject, format!("quantité nulle pour « {id} »"));
        }
    }
}

/// Routes : cargaison rapportée, chaîne de raffinage, équipement de référence et exemples
/// de rendement recalculés.
fn routes(c: &Catalog, issues: &mut Issues) {
    let p = &c.mining_platform;
    let equipment: HashMap<&str, &schema::Equipment> =
        p.equipment.iter().map(|e| (e.item.as_str(), e)).collect();
    let max_tier = p.tiers.len() as u32;

    for (i, route) in c.routes.iter().enumerate() {
        let subject = format!("route {}", route.id);
        let raw = &p.routes[i];
        let cargo = c.item(route.cargo);
        if cargo.raw.as_ref().map(|r| r.acquisition)
            != Some(Acquisition::RocketMission(RouteIx(i as u16)))
        {
            issues.push(
                R,
                &subject,
                format!(
                    "{} n'est pas une matière rapportée par cette route",
                    cargo.id
                ),
            );
        }
        if route.min_platform_tier == 0 || route.min_platform_tier > max_tier {
            issues.push(
                R,
                &subject,
                format!(
                    "niveau de plateforme {} inexistant",
                    route.min_platform_tier
                ),
            );
        }
        if route.mining_s_per_unit == 0 {
            issues.push(R, &subject, "temps d'extraction nul");
        }
        if !route
            .processing_recipes
            .contains(&route.first_refining_recipe)
        {
            issues.push(
                R,
                &subject,
                "first_refining_recipe absente de processing_recipes_on_island",
            );
        }
        if !c
            .recipe(route.first_refining_recipe)
            .inputs
            .iter()
            .any(|q| q.item == route.cargo)
        {
            issues.push(
                R,
                &subject,
                format!(
                    "{} ne consomme pas la cargaison {}",
                    c.recipe(route.first_refining_recipe).id,
                    cargo.id
                ),
            );
        }
        if !route
            .processing_recipes
            .iter()
            .any(|&r| c.recipe(r).output.item == route.refined_material)
        {
            issues.push(
                R,
                &subject,
                format!(
                    "aucune recette de traitement ne produit {}",
                    c.item(route.refined_material).id
                ),
            );
        }
        for &drill in &route.compatible_drills {
            let id = c.item(drill).id.as_str();
            if equipment.get(id).map(|e| e.slot.as_str()) != Some("drill") {
                issues.push(R, &subject, format!("{id} n'est pas une foreuse"));
            }
        }

        // Équipement de référence : bon emplacement, foreuse compatible, portée et plein.
        let mut range = p.base_range_units;
        let mut tank_l = None;
        for (slot, item) in &raw.reference_loadout {
            match equipment.get(item.as_str()) {
                None => issues.push(
                    R,
                    &subject,
                    format!("équipement de référence « {item} » inconnu"),
                ),
                Some(eq) if eq.slot != *slot => issues.push(
                    R,
                    &subject,
                    format!("{item} va en {}, pas en {slot}", eq.slot),
                ),
                Some(eq) => {
                    if let Some(r) = eq.range_units {
                        range = range.max(r);
                    }
                    if eq.capacity_l.is_some() {
                        tank_l = eq.capacity_l;
                    }
                    if slot == "drill"
                        && !route
                            .compatible_drills
                            .iter()
                            .any(|&d| c.item(d).id == *item)
                    {
                        issues.push(
                            R,
                            &subject,
                            format!("foreuse de référence {item} incompatible"),
                        );
                    }
                }
            }
        }
        for slot in ["vehicle", "hold", "tank", "drill"] {
            if !raw.reference_loadout.contains_key(slot) {
                issues.push(R, &subject, format!("équipement de référence sans {slot}"));
            }
        }
        if range < route.required_range_units {
            issues.push(
                R,
                &subject,
                format!(
                    "portée de référence {range} pour {} requise",
                    route.required_range_units
                ),
            );
        }
        let fluid_l: u32 = route
            .round_trip_consumables
            .iter()
            .filter(|q| c.item(q.item).unit == Unit::Litre)
            .map(|q| q.amount)
            .sum();
        if let Some(tank) = tank_l
            && fluid_l > tank
        {
            issues.push(
                R,
                &subject,
                format!("{fluid_l} L de consommables pour un réservoir de {tank} L"),
            );
        }

        for example in &raw.yield_examples {
            let subject = format!("route {} · exemple {}", route.id, example.hold);
            match equipment.get(example.hold.as_str()) {
                Some(eq) if eq.slot == "hold" => {
                    if eq.cargo_units != Some(example.cargo_units) {
                        issues.push(
                            R,
                            &subject,
                            format!(
                                "{} unités annoncées pour une soute de {}",
                                example.cargo_units,
                                eq.cargo_units.unwrap_or(0)
                            ),
                        );
                    }
                }
                _ => issues.push(R, &subject, "n'est pas une soute"),
            }
            let mining = example.cargo_units * route.mining_s_per_unit;
            let unload = (example.cargo_units * 60).div_ceil(p.cargo_unload_units_per_min.max(1));
            let cycle = example.outbound_s + example.mining_s + example.return_s + example.unload_s;
            if example.mining_s != mining {
                issues.push(
                    R,
                    &subject,
                    format!("extraction {} s, calculée {mining} s", example.mining_s),
                );
            }
            if example.unload_s != unload {
                issues.push(
                    R,
                    &subject,
                    format!("déchargement {} s, calculé {unload} s", example.unload_s),
                );
            }
            if example.cycle_s != cycle {
                issues.push(
                    R,
                    &subject,
                    format!("cycle {} s, somme des étapes {cycle} s", example.cycle_s),
                );
            }
            if example.cycle_s > 0 {
                let per_hour = f64::from(example.cargo_units) * 3600.0 / f64::from(example.cycle_s);
                if (per_hour - example.average_units_per_hour).abs() > 0.01 {
                    issues.push(
                        R,
                        &subject,
                        format!(
                            "{} unités/h annoncées, {per_hour:.2} calculées",
                            example.average_units_per_hour
                        ),
                    );
                }
            }
        }
    }
}

/// Chantier : bâtiment, ordre des étapes, emplacements et livraisons.
fn stargate(c: &Catalog, issues: &mut Issues) {
    let s = &c.stargate;
    if c.building_ix(&s.building).is_none() {
        issues.push(
            R,
            "stargate",
            format!("bâtiment « {} » inconnu", s.building),
        );
    }
    if c.tech_ix(&s.visible_from).is_none() {
        issues.push(
            R,
            "stargate",
            format!("visible_from : recherche « {} » inconnue", s.visible_from),
        );
    }
    let mut earlier: HashSet<&str> = HashSet::new();
    for (i, stage) in s.stages.iter().enumerate() {
        let subject = format!("étape du Stargate {}", stage.id);
        match (&stage.after, i) {
            (None, 0) => {}
            (None, _) => issues.push(R, &subject, "étape sans « after »"),
            (Some(after), _) if !earlier.contains(after.as_str()) => issues.push(
                R,
                &subject,
                format!("« after » {after} ne désigne pas une étape précédente"),
            ),
            _ => {}
        }
        if !earlier.insert(stage.id.as_str()) {
            issues.push(R, &subject, "identifiant en double");
        }
        let ok = match stage.action.as_str() {
            "place_building" => stage
                .building
                .as_deref()
                .is_some_and(|b| c.building_ix(b).is_some()),
            "deliver_each_socket" => !stage.sockets.is_empty(),
            "deliver_to_site" => !stage.delivery.is_empty(),
            "draw_grid_energy" => {
                stage.energy_j.is_some_and(|e| e > 0) && stage.max_input_w.is_some_and(|w| w > 0)
            }
            "manual_activation" => true,
            other => {
                issues.push(R, &subject, format!("action « {other} » inconnue"));
                true
            }
        };
        if !ok {
            issues.push(
                R,
                &subject,
                format!("paramètres manquants pour l'action {}", stage.action),
            );
        }
        check_amounts(c, issues, &subject, &stage.delivery);
        for (n, socket) in stage.sockets.iter().enumerate() {
            if socket.socket != n as u32 + 1 {
                issues.push(
                    R,
                    &subject,
                    format!("emplacement {} au rang {}", socket.socket, n + 1),
                );
            }
            check_amounts(c, issues, &subject, &socket.delivery);
        }
        for (route, item) in &stage.material_origins {
            if c.route_ix(route).is_none() {
                issues.push(R, &subject, format!("route « {route} » inconnue"));
            }
            if c.item_ix(item).is_none() {
                issues.push(R, &subject, format!("objet « {item} » inconnu"));
            }
        }
    }
}
