//! Résolution des identifiants texte en index typés.
//!
//! Chaque référence inconnue, doublon ou quantité nulle est consignée avec son fichier et
//! l'identifiant en cause ; la résolution continue sur le reste pour tout signaler d'un coup.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::schema::{self, Amounts, NamedRef};
use super::*;

const R: &str = RECIPES_FILE;
const T: &str = TECHNOLOGIES_FILE;

/// Résout les deux fichiers. Le catalogue rendu n'a de sens que si `issues` reste vide.
pub(super) fn resolve(
    recipes: schema::RecipesFile,
    technologies: schema::TechnologiesFile,
    issues: &mut Issues,
) -> Catalog {
    let mut r = Resolver {
        issues,
        index: Index::default(),
    };

    // Versions et conventions.
    if recipes.conventions.schema_version != SCHEMA_VERSION {
        r.issues.push(
            R,
            "conventions",
            format!(
                "schema_version {} non prise en charge (attendu {SCHEMA_VERSION})",
                recipes.conventions.schema_version
            ),
        );
    }
    if technologies.schema_version != SCHEMA_VERSION {
        r.issues.push(
            T,
            "schema_version",
            format!(
                "{} non prise en charge (attendu {SCHEMA_VERSION})",
                technologies.schema_version
            ),
        );
    }
    let tick_rate = crate::simulation::clock::TICK_RATE_HZ;
    if recipes.conventions.tick_rate_hz != tick_rate {
        r.issues.push(
            R,
            "conventions",
            format!(
                "tick_rate_hz {} alors que la simulation tourne à {tick_rate} Hz",
                recipes.conventions.tick_rate_hz
            ),
        );
    }
    if technologies.catalog != RECIPES_FILE {
        r.issues.push(
            T,
            "catalog",
            format!("« {} » au lieu de « {RECIPES_FILE} »", technologies.catalog),
        );
    }

    let mut items = r.items(&recipes);
    let buildings = r.buildings(&recipes.buildings);
    let recipe_defs = r.recipes(&recipes.recipes);
    let routes = r.routes(&recipes.mining_platform.routes);
    r.raw_sources(&recipes.raw_materials, &mut items);
    let starting_inventory = r.amounts(
        R,
        "conventions.starting_inventory",
        &recipes.conventions.starting_inventory,
    );
    let (chapters, techs) =
        r.technologies(&technologies.chapters, &recipe_defs, &buildings, &routes);

    // Tout se fabrique sur l'île de départ : chapitre 1, plateforme et chantier y sont.
    let home = &recipes.conventions.starting_world;
    let elsewhere = [
        (
            "conventions.processing_world",
            &recipes.conventions.processing_world,
        ),
        ("mining_platform.world", &recipes.mining_platform.world),
        ("stargate.world", &recipes.stargate.world),
    ];
    for (field, world) in elsewhere {
        if world != home {
            r.issues.push(
                R,
                field,
                format!("{world} au lieu du monde de départ {home}"),
            );
        }
    }
    if let Some(first) = technologies.chapters.first()
        && first.world != *home
    {
        r.issues.push(
            T,
            format!("chapitre {} ({})", first.tier, first.name),
            format!(
                "situé sur {} au lieu du monde de départ {home}",
                first.world
            ),
        );
    }

    let victory = &technologies.victory;
    if victory.building != recipes.stargate.building
        || victory.completion_event != recipes.stargate.completion_event
    {
        r.issues.push(
            T,
            "victory",
            format!(
                "{} / {} ne correspond pas au chantier de {RECIPES_FILE} ({} / {})",
                victory.building,
                victory.completion_event,
                recipes.stargate.building,
                recipes.stargate.completion_event
            ),
        );
    }

    let schema::RecipesFile {
        mining_platform,
        stargate,
        ..
    } = recipes;
    Catalog {
        items,
        recipes: recipe_defs,
        buildings,
        technologies: techs,
        chapters,
        routes,
        starting_inventory,
        mining_platform,
        stargate,
        source: "copie embarquée".to_string(),
        index: r.index,
    }
}

struct Resolver<'a> {
    issues: &'a mut Issues,
    index: Index,
}

/// Enregistre `id` dans un espace de noms ; signale un doublon.
fn register<I: Copy>(
    map: &mut HashMap<String, I>,
    issues: &mut Issues,
    file: &'static str,
    family: &str,
    id: &str,
    next: impl FnOnce(usize) -> I,
) -> Option<I> {
    let len = map.len();
    match map.entry(id.to_string()) {
        Entry::Occupied(_) => {
            issues.push(file, format!("{family} {id}"), "identifiant en double");
            None
        }
        Entry::Vacant(slot) => {
            if len >= u16::MAX as usize {
                issues.push(file, format!("{family} {id}"), "trop d'entrées");
                return None;
            }
            Some(*slot.insert(next(len)))
        }
    }
}

fn parse_unit(s: &str) -> Option<Unit> {
    match s {
        "unit" => Some(Unit::Piece),
        "L" => Some(Unit::Litre),
        "Nm3" => Some(Unit::NormalCubicMetre),
        _ => None,
    }
}

fn parse_transport(s: &str) -> Option<Transport> {
    match s {
        "belt" => Some(Transport::Belt),
        "pipe" => Some(Transport::Pipe),
        _ => None,
    }
}

fn parse_phase(s: &str) -> Option<Phase> {
    match s {
        "solid" => Some(Phase::Solid),
        "liquid" => Some(Phase::Liquid),
        "gas" => Some(Phase::Gas),
        _ => None,
    }
}

impl Resolver<'_> {
    // -- Objets ------------------------------------------------------------------

    /// Matières premières, composants puis fluides. Un fluide peut redéclarer une matière
    /// première (eau douce, air…) pour préciser sa phase, à condition d'être cohérent.
    fn items(&mut self, file: &schema::RecipesFile) -> Vec<ItemDef> {
        let mut items: Vec<ItemDef> = Vec::new();

        for raw in &file.raw_materials {
            let subject = format!("matière première {}", raw.id);
            let unit = parse_unit(&raw.unit);
            let transport = parse_transport(&raw.transport);
            if unit.is_none() {
                self.issues
                    .push(R, &subject, format!("unité « {} » inconnue", raw.unit));
            }
            if transport.is_none() {
                self.issues.push(
                    R,
                    &subject,
                    format!("transport « {} » inconnu", raw.transport),
                );
            }
            let unit = unit.unwrap_or(Unit::Piece);
            let phase = match unit {
                Unit::Piece => Phase::Solid,
                Unit::Litre => Phase::Liquid,
                Unit::NormalCubicMetre => Phase::Gas,
            };
            let def = ItemDef {
                id: raw.id.clone(),
                name: raw.name.clone(),
                phase,
                unit,
                transport: transport.unwrap_or(Transport::Belt),
                // Renseigné par `raw_sources`, une fois bâtiments et routes connus.
                raw: None,
            };
            self.push_item(&mut items, def, "matière première");
        }

        for component in &file.components {
            let def = ItemDef {
                id: component.id.clone(),
                name: component.name.clone(),
                phase: Phase::Solid,
                unit: Unit::Piece,
                transport: Transport::Belt,
                raw: None,
            };
            self.push_item(&mut items, def, "composant");
        }

        let raw_ids: Vec<&str> = file.raw_materials.iter().map(|r| r.id.as_str()).collect();
        let mut seen_fluids: HashMap<&str, ()> = HashMap::new();
        for fluid in &file.fluids_and_chemicals {
            let subject = format!("fluide {}", fluid.item);
            if seen_fluids.insert(&fluid.item, ()).is_some() {
                self.issues.push(R, &subject, "identifiant en double");
                continue;
            }
            let phase = parse_phase(&fluid.phase);
            let unit = parse_unit(&fluid.unit);
            let transport = parse_transport(&fluid.transport);
            if phase.is_none() {
                self.issues
                    .push(R, &subject, format!("phase « {} » inconnue", fluid.phase));
            }
            if unit.is_none() {
                self.issues
                    .push(R, &subject, format!("unité « {} » inconnue", fluid.unit));
            }
            if transport.is_none() {
                self.issues.push(
                    R,
                    &subject,
                    format!("transport « {} » inconnu", fluid.transport),
                );
            }
            let (Some(phase), Some(unit), Some(transport)) = (phase, unit, transport) else {
                continue;
            };
            if raw_ids.contains(&fluid.item.as_str()) {
                // Redéclaration d'une matière première : unités et transport identiques.
                let Some(ix) = self.index.items.get(&fluid.item).copied() else {
                    continue;
                };
                let def = &mut items[ix.index()];
                if def.unit != unit || def.transport != transport {
                    self.issues.push(
                        R,
                        &subject,
                        format!(
                            "unité ou transport ({}, {}) différents de la matière première",
                            fluid.unit, fluid.transport
                        ),
                    );
                }
                def.phase = phase;
            } else {
                let def = ItemDef {
                    id: fluid.item.clone(),
                    name: fluid.name.clone(),
                    phase,
                    unit,
                    transport,
                    raw: None,
                };
                self.push_item(&mut items, def, "fluide");
            }
        }
        items
    }

    fn push_item(&mut self, items: &mut Vec<ItemDef>, def: ItemDef, family: &str) {
        if register(
            &mut self.index.items,
            self.issues,
            R,
            family,
            &def.id,
            |i| ItemIx(i as u16),
        )
        .is_some()
        {
            items.push(def);
        }
    }

    fn item(&mut self, file: &'static str, subject: &str, id: &str) -> Option<ItemIx> {
        let found = self.index.items.get(id).copied();
        if found.is_none() {
            self.issues
                .push(file, subject, format!("objet « {id} » inconnu"));
        }
        found
    }

    fn qty(&mut self, file: &'static str, subject: &str, id: &str, amount: u32) -> Option<Qty> {
        let item = self.item(file, subject, id)?;
        if amount == 0 {
            self.issues
                .push(file, subject, format!("quantité nulle pour « {id} »"));
            return None;
        }
        Some(Qty { item, amount })
    }

    fn amounts(&mut self, file: &'static str, subject: &str, amounts: &Amounts) -> Vec<Qty> {
        amounts
            .iter()
            .filter_map(|(id, &amount)| self.qty(file, subject, id, amount))
            .collect()
    }

    // -- Bâtiments -----------------------------------------------------------------

    fn buildings(&mut self, list: &[schema::Building]) -> Vec<BuildingDef> {
        let mut out = Vec::with_capacity(list.len());
        for b in list {
            let subject = format!("bâtiment {}", b.id);
            if register(
                &mut self.index.buildings,
                self.issues,
                R,
                "bâtiment",
                &b.id,
                |i| BuildingIx(i as u16),
            )
            .is_none()
            {
                continue;
            }
            let cost = self.amounts(R, &subject, &b.construction_cost);
            let fuel = b.fuel.as_deref().and_then(|f| self.item(R, &subject, f));
            out.push(BuildingDef {
                id: b.id.clone(),
                name: b.name.clone(),
                role: b.role.clone(),
                cost,
                active_power_w: b.active_power_w.unwrap_or(0),
                generation_w: b.generation_w.unwrap_or(0),
                fuel,
                solid_inputs: b.solid_inputs,
                pipe_inputs: b.pipe_inputs,
                tool_slots: b.tool_slots.unwrap_or(0),
                normal_units_per_min: b.normal_units_per_min,
                fluid_per_min: b.litres_per_min.or(b.normal_cubic_metres_per_min),
                capacity_units: b.capacity_units,
                segment_length_m: b.segment_length_m,
                scan_ticks: b.scan_ticks,
                radius_m: b.radius_m,
                capacity_j: b.capacity_j,
                charge_limit_w: b.charge_limit_w,
                discharge_limit_w: b.discharge_limit_w,
            });
        }
        out
    }

    fn building(&mut self, file: &'static str, subject: &str, id: &str) -> Option<BuildingIx> {
        let found = self.index.buildings.get(id).copied();
        if found.is_none() {
            self.issues
                .push(file, subject, format!("bâtiment « {id} » inconnu"));
        }
        found
    }

    // -- Recettes ------------------------------------------------------------------

    fn recipes(&mut self, list: &[schema::Recipe]) -> Vec<RecipeDef> {
        let mut out = Vec::with_capacity(list.len());
        for recipe in list {
            let subject = format!("recette {}", recipe.id);
            if register(
                &mut self.index.recipes,
                self.issues,
                R,
                "recette",
                &recipe.id,
                |i| RecipeIx(i as u16),
            )
            .is_none()
            {
                continue;
            }
            let machine = self.building(R, &subject, &recipe.machine);
            let inputs: Vec<Qty> = recipe
                .inputs
                .iter()
                .filter_map(|s| self.qty(R, &subject, &s.item, s.amount))
                .collect();
            let tool = match &recipe.reusable_tool {
                None => None,
                Some(tools) => {
                    if tools.len() != 1 {
                        self.issues.push(
                            R,
                            &subject,
                            "reusable_tool doit contenir un seul gabarit",
                        );
                    }
                    self.amounts(R, &subject, tools).into_iter().next()
                }
            };
            let output = self.qty(R, &subject, &recipe.output.item, recipe.output.amount);
            if recipe.duration_ticks == 0 {
                self.issues.push(R, &subject, "durée nulle");
            }
            // Toujours une entrée par recette, même invalide, pour garder les index alignés.
            out.push(RecipeDef {
                id: recipe.id.clone(),
                name: recipe.name.clone(),
                machine: machine.unwrap_or(BuildingIx(0)),
                duration_ticks: recipe.duration_ticks,
                inputs,
                tool,
                output: output.unwrap_or(Qty {
                    item: ItemIx(0),
                    amount: 0,
                }),
            });
        }
        out
    }

    fn recipe(&mut self, file: &'static str, subject: &str, id: &str) -> Option<RecipeIx> {
        let found = self.index.recipes.get(id).copied();
        if found.is_none() {
            self.issues
                .push(file, subject, format!("recette « {id} » inconnue"));
        }
        found
    }

    // -- Routes --------------------------------------------------------------------

    fn routes(&mut self, list: &[schema::Route]) -> Vec<RouteDef> {
        let mut out = Vec::with_capacity(list.len());
        for route in list {
            let subject = format!("route {}", route.id);
            if register(
                &mut self.index.routes,
                self.issues,
                R,
                "route",
                &route.id,
                |i| RouteIx(i as u16),
            )
            .is_none()
            {
                continue;
            }
            let cargo = self.item(R, &subject, &route.cargo);
            let compatible_drills = route
                .compatible_drills
                .iter()
                .filter_map(|d| self.item(R, &subject, d))
                .collect();
            let round_trip_consumables = self.amounts(R, &subject, &route.round_trip_consumables);
            let first_refining_recipe = self.recipe(R, &subject, &route.first_refining_recipe);
            let refined_material = self.item(R, &subject, &route.refined_material);
            self.recipe(R, &subject, &route.first_equipment_use);
            let processing_recipes = route
                .processing_recipes_on_island
                .iter()
                .filter_map(|id| self.recipe(R, &subject, id))
                .collect();
            out.push(RouteDef {
                id: route.id.clone(),
                name: route.name.clone(),
                min_platform_tier: route.min_platform_tier,
                required_range_units: route.required_range_units,
                cargo: cargo.unwrap_or(ItemIx(0)),
                compatible_drills,
                round_trip_consumables,
                mining_s_per_unit: route.mining_s_per_unit,
                first_refining_recipe: first_refining_recipe.unwrap_or(RecipeIx(0)),
                refined_material: refined_material.unwrap_or(ItemIx(0)),
                processing_recipes,
            });
        }
        out
    }

    fn route(&mut self, file: &'static str, subject: &str, id: &str) -> Option<RouteIx> {
        let found = self.index.routes.get(id).copied();
        if found.is_none() {
            self.issues
                .push(file, subject, format!("route « {id} » inconnue"));
        }
        found
    }

    // -- Sources des matières premières ------------------------------------------------

    fn raw_sources(&mut self, list: &[schema::RawMaterial], items: &mut [ItemDef]) {
        for raw in list {
            let subject = format!("matière première {}", raw.id);
            let acquisition = match raw.source.as_str() {
                "HandHarvest" => Some(Acquisition::HandHarvest),
                "RocketMission" => self
                    .route(R, &subject, &raw.world)
                    .map(Acquisition::RocketMission),
                building => self
                    .building(R, &subject, building)
                    .map(Acquisition::Building),
            };
            let (Some(acquisition), Some(&ix)) = (acquisition, self.index.items.get(&raw.id))
            else {
                continue;
            };
            items[ix.index()].raw = Some(RawSource {
                world: raw.world.clone(),
                acquisition,
                site: raw.site.clone(),
            });
        }
    }

    // -- Recherches et chapitres ---------------------------------------------------------

    fn technologies(
        &mut self,
        chapters: &[schema::Chapter],
        recipes: &[RecipeDef],
        buildings: &[BuildingDef],
        routes: &[RouteDef],
    ) -> (Vec<ChapterDef>, Vec<TechDef>) {
        // Premier passage : tous les identifiants, pour accepter un parent déclaré plus loin
        // (le contrôle d'ordre des chapitres vient ensuite).
        let mut slots: Vec<Option<TechIx>> = Vec::new();
        for chapter in chapters {
            for tech in &chapter.technologies {
                slots.push(register(
                    &mut self.index.technologies,
                    self.issues,
                    T,
                    "recherche",
                    &tech.id,
                    |i| TechIx(i as u16),
                ));
            }
        }

        let mut slot = slots.into_iter();
        let mut techs = Vec::new();
        let mut defs = Vec::new();
        for (c, chapter) in chapters.iter().enumerate() {
            let chapter_ix = ChapterIx(c as u16);
            let subject = format!("chapitre {} ({})", chapter.tier, chapter.name);
            let opens = match (chapter.opens_when.event.as_str(), &chapter.opens_when.route) {
                ("new_game", None) => ChapterOpening::NewGame,
                ("route_unlocked", Some(route)) => self
                    .route(T, &subject, route)
                    .map(ChapterOpening::Route)
                    .unwrap_or(ChapterOpening::NewGame),
                (event, _) => {
                    self.issues.push(
                        T,
                        &subject,
                        format!(
                            "opens_when « {event} » invalide (new_game sans route, ou route_unlocked avec route)"
                        ),
                    );
                    ChapterOpening::NewGame
                }
            };
            let mut members = Vec::new();
            for tech in &chapter.technologies {
                let Some(Some(_)) = slot.next() else {
                    continue;
                };
                members.push(TechIx(techs.len() as u16));
                techs.push(self.technology(tech, chapter_ix, recipes, buildings, routes));
            }
            defs.push(ChapterDef {
                tier: chapter.tier,
                world: chapter.world.clone(),
                name: chapter.name.clone(),
                objective: chapter.objective.clone(),
                opens,
                technologies: members,
            });
        }
        (defs, techs)
    }

    fn technology(
        &mut self,
        tech: &schema::Technology,
        chapter: ChapterIx,
        recipes: &[RecipeDef],
        buildings: &[BuildingDef],
        routes: &[RouteDef],
    ) -> TechDef {
        let subject = format!("recherche {}", tech.id);
        let parents = tech
            .requires
            .technologies
            .iter()
            .filter_map(|id| {
                let found = self.index.technologies.get(id).copied();
                if found.is_none() {
                    self.issues
                        .push(T, &subject, format!("recherche parente « {id} » inconnue"));
                }
                found
            })
            .collect();
        let hub_deliveries = self.amounts(T, &subject, &tech.requires.hub_deliveries);
        let first_returns = tech
            .requires
            .first_returns
            .iter()
            .filter_map(|id| self.route(T, &subject, id))
            .collect();

        let u = &tech.unlocks;
        let mut unlocks = TechUnlocks::default();
        for named in &u.buildings {
            if let Some(ix) = self.building(T, &subject, &named.id) {
                self.check_name(&subject, named, &buildings[ix.index()].name);
                unlocks.buildings.push(ix);
            }
        }
        for named in &u.recipes {
            if let Some(ix) = self.recipe(T, &subject, &named.id) {
                self.check_name(&subject, named, &recipes[ix.index()].name);
                unlocks.recipes.push(ix);
            }
        }
        for named in &u.routes {
            if let Some(ix) = self.route(T, &subject, &named.id) {
                self.check_name(&subject, named, &routes[ix.index()].name);
                unlocks.routes.push(ix);
            }
        }
        let known = |list: &[&str], named: &NamedRef| list.contains(&named.id.as_str());
        for (family, list, out, known_ids) in [
            (
                "module",
                &u.modules,
                &mut unlocks.modules,
                &KNOWN_MODULES[..],
            ),
            (
                "fonction",
                &u.features,
                &mut unlocks.features,
                &KNOWN_FEATURES[..],
            ),
            (
                "outil de construction",
                &u.construction_tools,
                &mut unlocks.construction_tools,
                &KNOWN_CONSTRUCTION_TOOLS[..],
            ),
        ] {
            for named in list {
                if known(known_ids, named) {
                    out.push(named.id.clone());
                } else {
                    self.issues.push(
                        T,
                        &subject,
                        format!("{family} « {} » inconnu du jeu", named.id),
                    );
                }
            }
        }
        unlocks.platform_tiers = u.platform_tiers.clone();
        unlocks.stargate_stages = u.stargate_stages.clone();

        TechDef {
            id: tech.id.clone(),
            name: tech.name.clone(),
            chapter,
            granted_at_start: tech.granted_at_start,
            optional: tech.optional,
            parents,
            hub_deliveries,
            first_returns,
            unlocks,
        }
    }

    /// Le nom recopié dans l'arbre doit rester celui du catalogue.
    fn check_name(&mut self, subject: &str, named: &NamedRef, catalog_name: &str) {
        if named.name != catalog_name {
            self.issues.push(
                T,
                subject,
                format!(
                    "« {} » s'appelle « {catalog_name} » dans {RECIPES_FILE}, pas « {} »",
                    named.id, named.name
                ),
            );
        }
    }
}
