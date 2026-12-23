//! Arbre technologique et coûts de construction, en Rust pur.
//!
//! L'arbre vient de `technologies.json` (voir `crate::catalog`) : chapitres, parents,
//! livraisons et plans accordés. Les plans que le code ne sait pas encore construire sont
//! affichés « à venir ». Les recherches se valident en livrant des objets aux hubs. Les quantités sont cumulées
//! depuis le début de la partie et les prérequis viennent des livraisons déjà sauvegardées.
//! La progression ne porte donc pas d'état séparé à sauvegarder.
//!
//! En mode normal, chaque bâtiment, convoyeur ou module se **paie en plaques** prises dans
//! l'inventaire du joueur, et le démontage les **rembourse** intégralement.
//! En mode créatif, tout est débloqué et gratuit.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::hub::Deliveries;
use super::modules::ModuleKind;
use super::production::CraftRecipe;
use super::sim_world::BuildingKind;
use crate::catalog;
use crate::inventory::{Inventory, ItemKind};

/// Ce qu'une recherche rend disponible, parmi ce que le jeu sait déjà faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unlock {
    Building(BuildingKind),
    Conveyor,
    /// Conduite de fluide (bâtiment `FluidPipe` du catalogue, un outil de pose en jeu).
    Pipe,
    Module(ModuleKind),
    Recipe(CraftRecipe),
}

/// Identifiant d'une recherche : son index dans le catalogue (`technologies.json`).
pub type TechId = catalog::TechIx;

/// Une recherche du catalogue : nom, chapitre, parents, livraisons et plans accordés.
pub type Technology = catalog::TechDef;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchState {
    Locked,
    Available,
    Complete,
}

pub fn technology(id: TechId) -> &'static Technology {
    catalog::get().tech(id)
}

/// Toutes les recherches, chapitre par chapitre, dans l'ordre du catalogue.
pub fn technologies() -> impl Iterator<Item = TechId> {
    (0..catalog::get().technologies.len()).map(|i| catalog::TechIx(i as u16))
}

pub fn technology_count() -> usize {
    catalog::get().technologies.len()
}

/// Chapitre d'une recherche : « 1 · Île ».
pub fn chapter_label(id: TechId) -> String {
    let chapter = &catalog::get().chapters[technology(id).chapter.index()];
    format!("{} · {}", chapter.tier, chapter.name)
}

/// Recherche qui accorde chaque plan que le jeu sait construire ou fabriquer.
fn grants() -> &'static HashMap<Unlock, TechId> {
    static GRANTS: OnceLock<HashMap<Unlock, TechId>> = OnceLock::new();
    GRANTS.get_or_init(|| {
        let c = catalog::get();
        let mut map = HashMap::new();
        for id in technologies() {
            let u = &technology(id).unlocks;
            for &b in &u.buildings {
                if let Some(kind) = BuildingKind::ALL
                    .into_iter()
                    .find(|&k| catalog::game::building_ix(k) == Some(b))
                {
                    map.insert(Unlock::Building(kind), id);
                }
                if c.building(b).id == "FluidPipe" {
                    map.insert(Unlock::Pipe, id);
                }
            }
            for &r in &u.recipes {
                let rid = &c.recipe(r).id;
                if let Some(recipe) = catalog::game::craft_by_id(rid) {
                    map.insert(Unlock::Recipe(recipe), id);
                }
            }
            for module in &u.modules {
                for kind in [ModuleKind::Speed, ModuleKind::Efficiency] {
                    if format!("{kind:?}") == *module {
                        map.insert(Unlock::Module(kind), id);
                    }
                }
            }
            if u.construction_tools.iter().any(|t| t == "Conveyor") {
                map.insert(Unlock::Conveyor, id);
            }
        }
        map
    })
}

pub fn technology_for_unlock(unlock: Unlock) -> Option<TechId> {
    grants().get(&unlock).copied()
}

/// Livraison cumulée au hub demandée par une recherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delivery {
    pub item: catalog::ItemIx,
    pub amount: u64,
}

impl Delivery {
    /// L'objet du jeu (`None` : objet absent du jeu, comme un fluide).
    pub fn kind(self) -> Option<ItemKind> {
        catalog::game::item_kind(self.item)
    }

    pub fn delivered(self, deliveries: &Deliveries) -> u64 {
        self.kind().map_or(0, |kind| deliveries.total(kind))
    }

    /// L'objet demandé peut-il être produit aujourd'hui ?
    pub fn obtainable(self) -> bool {
        self.kind().is_some_and(catalog::game::obtainable)
    }

    /// « 40 plaques de cuivre », ou le nom du catalogue pour un objet à venir.
    pub fn quantity(self, count: u64) -> String {
        match self.kind().filter(|_| self.obtainable()) {
            Some(kind) => kind.quantity(count.min(u64::from(u32::MAX)) as u32),
            None => format!(
                "{count} × {} (pas encore en jeu)",
                catalog::get().item(self.item).name
            ),
        }
    }
}

pub fn requirements(id: TechId) -> Vec<Delivery> {
    technology(id)
        .hub_deliveries
        .iter()
        .map(|q| Delivery {
            item: q.item,
            amount: u64::from(q.amount),
        })
        .collect()
}

/// Premiers retours de fusée exigés, par nom de planète (pas encore en jeu).
pub fn required_returns(id: TechId) -> Vec<&'static str> {
    let c = catalog::get();
    technology(id)
        .first_returns
        .iter()
        .map(|&r| c.route(r).name.as_str())
        .collect()
}

/// Plans effectivement présents en jeu débloqués par cette technologie (bâtiments, outils,
/// modules, recettes d'atelier), pour afficher leurs icônes dans l'arbre technologique.
pub fn in_game_unlocks(id: TechId) -> Vec<Unlock> {
    let c = catalog::get();
    let u = &technology(id).unlocks;
    let mut out = Vec::new();
    for &b in &u.buildings {
        if let Some(kind) = BuildingKind::ALL
            .into_iter()
            .find(|&k| catalog::game::building_ix(k) == Some(b))
        {
            out.push(Unlock::Building(kind));
        } else if c.building(b).id == "FluidPipe" {
            out.push(Unlock::Pipe);
        }
    }
    for tool in &u.construction_tools {
        if tool == "Conveyor" {
            out.push(Unlock::Conveyor);
        }
    }
    for module in &u.modules {
        if let Some(kind) = [ModuleKind::Speed, ModuleKind::Efficiency]
            .into_iter()
            .find(|k| format!("{k:?}") == *module)
        {
            out.push(Unlock::Module(kind));
        }
    }
    for &r in &u.recipes {
        if let Some(recipe) = catalog::game::craft_by_id(&c.recipe(r).id) {
            out.push(Unlock::Recipe(recipe));
        }
    }
    out
}

/// Noms des plans accordés, ceux qui ne sont pas encore en jeu marqués « à venir ».
pub fn unlock_names(id: TechId) -> Vec<String> {
    let c = catalog::get();
    let u = &technology(id).unlocks;
    let later = |name: &str| format!("{name} (à venir)");
    let mut names = Vec::new();
    for &b in &u.buildings {
        let name = &c.building(b).name;
        let in_game = BuildingKind::ALL
            .into_iter()
            .any(|k| catalog::game::building_ix(k) == Some(b))
            || c.building(b).id == "FluidPipe";
        names.push(if in_game { name.clone() } else { later(name) });
    }
    for tool in &u.construction_tools {
        names.push(if tool == "Conveyor" {
            "Convoyeur".into()
        } else {
            later(tool)
        });
    }
    for module in &u.modules {
        let kind = [ModuleKind::Speed, ModuleKind::Efficiency]
            .into_iter()
            .find(|k| format!("{k:?}") == *module);
        names.push(kind.map_or_else(|| later(module), |k| k.name().to_string()));
    }
    for &r in &u.recipes {
        let recipe = c.recipe(r);
        let in_game = catalog::game::craft_by_id(&recipe.id).is_some()
            || catalog::game::furnace_recipes().iter().any(|f| {
                recipe
                    .inputs
                    .first()
                    .is_some_and(|q| catalog::game::item_ix(f.input) == q.item)
                    && c.building(recipe.machine).id == "Furnace"
            });
        names.push(if in_game {
            format!("recette {}", recipe.name)
        } else {
            later(&format!("recette {}", recipe.name))
        });
    }
    for feature in &u.features {
        // La carte existe déjà ; son verrouillage viendra avec la station de prospection.
        names.push(match feature.as_str() {
            "island_map" => "Carte de l'île".into(),
            "inventory_slots_1" => "Inventaire étendu (+9 cases)".into(),
            "inventory_slots_2" => "Sac d'expédition (+9 cases)".into(),
            "exo_boots_1" => "Bottes renforcées (+35 % vitesse et saut)".into(),
            "exo_boots_2" => "Exosquelette motorisé (+75 % vitesse et saut)".into(),
            other => later(other),
        });
    }
    for &route in &u.routes {
        names.push(later(&format!("route vers {}", c.route(route).name)));
    }
    for tier in &u.platform_tiers {
        names.push(later(&format!("plateforme de lancement, niveau {tier}")));
    }
    for stage in &u.stargate_stages {
        names.push(later(&format!("Stargate : étape « {stage} »")));
    }
    names
}

/// État de toutes les recherches pour ces livraisons, indexé par `TechId`.
///
/// Une recherche est acquise quand son chapitre est ouvert, que ses parents sont acquis,
/// que les livraisons cumulées au hub suffisent et que ses premiers retours de fusée ont eu
/// lieu (les fusées n'existent pas encore : ces recherches restent verrouillées).
fn researched_all(deliveries: &Deliveries) -> Vec<bool> {
    fn visit(id: TechId, deliveries: &Deliveries, memo: &mut Vec<Option<bool>>) -> bool {
        if let Some(done) = memo[id.index()] {
            return done;
        }
        // Garde contre une boucle : le catalogue est validé sans cycle.
        memo[id.index()] = Some(false);
        let c = catalog::get();
        let t = technology(id);
        let chapter_open = match c.chapters[t.chapter.index()].opens {
            catalog::ChapterOpening::NewGame => true,
            catalog::ChapterOpening::Route(route) => technologies()
                .filter(|&other| technology(other).unlocks.routes.contains(&route))
                .collect::<Vec<_>>()
                .into_iter()
                .any(|other| visit(other, deliveries, memo)),
        };
        let done = chapter_open
            && t.first_returns.is_empty()
            && requirements(id)
                .iter()
                .all(|r| r.delivered(deliveries) >= r.amount)
            && t.parents
                .clone()
                .into_iter()
                .all(|p| visit(p, deliveries, memo));
        memo[id.index()] = Some(done);
        done
    }
    let mut memo = vec![None; technology_count()];
    technologies()
        .map(|id| visit(id, deliveries, &mut memo))
        .collect()
}

pub fn is_researched(id: TechId, deliveries: &Deliveries, creative: bool) -> bool {
    creative || researched_all(deliveries)[id.index()]
}

/// États de toutes les recherches d'un coup, indexés par `TechId` (affichage).
pub fn research_states(deliveries: &Deliveries, creative: bool) -> Vec<ResearchState> {
    let done = researched_all(deliveries);
    technologies()
        .map(|id| {
            if creative || done[id.index()] {
                ResearchState::Complete
            } else if technology(id).parents.iter().all(|p| done[p.index()]) {
                ResearchState::Available
            } else {
                ResearchState::Locked
            }
        })
        .collect()
}

/// Recherche à proposer comme prochain objectif : disponible, réalisable aujourd'hui (pas
/// d'objet à venir ni de retour de fusée, pas facultative), de préférence une qui accorde
/// quelque chose de jouable. `None` : plus rien d'accessible.
pub fn next_goal(deliveries: &Deliveries) -> Option<TechId> {
    let states = research_states(deliveries, false);
    let feasible = |id: TechId| {
        let t = technology(id);
        states[id.index()] == ResearchState::Available
            && !t.optional
            && t.first_returns.is_empty()
            && requirements(id).iter().all(|r| r.obtainable())
    };
    let playable = |id: TechId| unlock_names(id).iter().any(|n| !n.ends_with("(à venir)"));
    technologies()
        .filter(|&id| feasible(id))
        .find(|&id| playable(id))
        .or_else(|| technologies().find(|&id| feasible(id)))
}

pub fn technologies_completed(deliveries: &Deliveries, creative: bool) -> usize {
    if creative {
        return technology_count();
    }
    researched_all(deliveries)
        .into_iter()
        .filter(|&d| d)
        .count()
}

/// Disponible seulement en mode créatif, quelle que soit la progression.
pub fn creative_only(unlock: Unlock) -> bool {
    unlock == Unlock::Building(BuildingKind::Generator)
}

/// `feature` (dans `technologies.json` → `unlocks.features`) est-elle acquise ?
pub fn has_feature(feature: &str, deliveries: &Deliveries, creative: bool) -> bool {
    if creative {
        return true;
    }
    let done = researched_all(deliveries);
    technologies()
        .any(|id| done[id.index()] && technology(id).unlocks.features.iter().any(|f| f == feature))
}

/// La carte de l'île (touche M) est-elle débloquée ? (Cartographie et prospection, ou créatif).
pub fn map_unlocked(deliveries: &Deliveries, creative: bool) -> bool {
    has_feature("island_map", deliveries, creative)
}

/// Nombre de cases d'inventaire du joueur : 27 au départ, +9 par palier QoL (jusqu'à 45).
pub fn player_inventory_slots(deliveries: &Deliveries, creative: bool) -> usize {
    let mut slots = crate::player::INVENTORY_SLOTS;
    if has_feature("inventory_slots_1", deliveries, creative) {
        slots += 9;
    }
    if has_feature("inventory_slots_2", deliveries, creative) {
        slots += 9;
    }
    slots
}

/// Multiplicateur de vitesse de marche et de course accordé par les recherches QoL.
pub fn player_speed_multiplier(deliveries: &Deliveries, creative: bool) -> f32 {
    if has_feature("exo_boots_2", deliveries, creative) {
        1.75
    } else if has_feature("exo_boots_1", deliveries, creative) {
        1.35
    } else {
        1.0
    }
}

/// Multiplicateur de hauteur/vitesse de saut accordé par les recherches QoL.
pub fn player_jump_multiplier(deliveries: &Deliveries, creative: bool) -> f32 {
    if has_feature("exo_boots_2", deliveries, creative) {
        1.30
    } else if has_feature("exo_boots_1", deliveries, creative) {
        1.15
    } else {
        1.0
    }
}

/// `unlock` est-il disponible ?
pub fn is_unlocked(unlock: Unlock, deliveries: &Deliveries, creative: bool) -> bool {
    creative
        || !creative_only(unlock)
            && technology_for_unlock(unlock)
                .is_some_and(|technology| is_researched(technology, deliveries, false))
}

/// Prix d'une construction : objets et quantités.
pub type Cost = Vec<(ItemKind, u32)>;

pub fn building_cost(kind: BuildingKind) -> Cost {
    match kind {
        // Créatif seulement, hors catalogue : son prix ne sert qu'au remboursement des
        // anciennes parties.
        BuildingKind::Generator => vec![(ItemKind::IronPlate, 8)],
        _ => catalog::game::building_cost(kind).to_vec(),
    }
}

/// Mètres de convoyeur payés par plaque de fer.
pub const CONVEYOR_METERS_PER_PLATE: f32 = 2.0;

/// Une plaque de fer par tranche de 2 m commencée.
pub fn conveyor_cost(length_m: f32) -> Cost {
    let plates = (length_m / CONVEYOR_METERS_PER_PLATE).ceil().max(1.0) as u32;
    vec![(ItemKind::IronPlate, plates)]
}

/// Prix d'une conduite : un tronçon payé par segment entamé.
pub fn pipe_cost(length_m: f32) -> Cost {
    let segment = catalog::game::pipe_segment_m() as f32;
    let segments = (length_m / segment).ceil().max(1.0) as u32;
    catalog::game::pipe_cost()
        .iter()
        .map(|&(kind, count)| (kind, count * segments))
        .collect()
}

pub fn module_cost(kind: ModuleKind) -> Cost {
    match kind {
        ModuleKind::Speed => vec![(ItemKind::ElectricMotor, 2), (ItemKind::Circuit, 5)],
        ModuleKind::Efficiency => vec![(ItemKind::IronPlate, 5), (ItemKind::Circuit, 10)],
    }
}

/// Ce qui manque dans `inventory` pour payer `cost` (vide si c'est payable).
pub fn missing(inventory: &Inventory, cost: &[(ItemKind, u32)]) -> Cost {
    cost.iter()
        .filter_map(|&(kind, amount)| {
            let have = inventory.count(kind);
            (have < amount).then(|| (kind, amount - have))
        })
        .collect()
}

/// Paie `cost` en entier, ou rien du tout. `false` s'il manque quelque chose.
pub fn pay(inventory: &mut Inventory, cost: &[(ItemKind, u32)]) -> bool {
    if !missing(inventory, cost).is_empty() {
        return false;
    }
    for &(kind, amount) in cost {
        inventory.remove(kind, amount);
    }
    true
}

/// Rend des objets au joueur. Retourne ce qui n'a pas tenu dans l'inventaire.
pub fn refund(inventory: &mut Inventory, items: &[(ItemKind, u32)]) -> Cost {
    items
        .iter()
        .filter_map(|&(kind, amount)| {
            let lost = amount - inventory.add(kind, amount);
            (lost > 0).then_some((kind, lost))
        })
        .collect()
}

/// « 10 plaques de fer + 5 plaques de cuivre ».
pub fn describe(cost: &[(ItemKind, u32)]) -> String {
    if cost.is_empty() {
        return "gratuit".into();
    }
    cost.iter()
        .map(|&(kind, amount)| kind.quantity(amount))
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::INVENTORY_SLOTS;

    fn delivered(items: &[(ItemKind, u64)]) -> Deliveries {
        let mut d = Deliveries::default();
        for &(kind, count) in items {
            d.record(kind, count, 0);
        }
        d
    }

    fn id(name: &str) -> TechId {
        catalog::get().tech_ix(name).expect(name)
    }

    #[test]
    fn technologies_require_deliveries_and_their_parent_branches() {
        let empty = Deliveries::default();
        assert!(is_researched(id("Foundation"), &empty, false));
        // La cartographie (5 minerais de fer) ouvre la logistique et le laminage.
        let ore = (ItemKind::IronOre, 5);
        assert!(!is_researched(
            id("Logistics"),
            &delivered(&[(ItemKind::IronPlate, 50)]),
            false
        ));
        assert!(!is_researched(
            id("Logistics"),
            &delivered(&[ore, (ItemKind::IronPlate, 49)]),
            false
        ));
        assert!(is_researched(
            id("Logistics"),
            &delivered(&[ore, (ItemKind::IronPlate, 50)]),
            false
        ));
        assert!(!is_researched(
            id("CopperWorks"),
            &delivered(&[ore, (ItemKind::CopperPlate, 39)]),
            false
        ));
        assert!(is_researched(
            id("CopperWorks"),
            &delivered(&[ore, (ItemKind::CopperPlate, 40)]),
            false
        ));

        let parts = [
            ore,
            (ItemKind::IronPlate, 100),
            (ItemKind::IronRod, 50),
            (ItemKind::CopperWire, 99),
            (ItemKind::CopperPlate, 40),
        ];
        assert!(!is_researched(id("Assembly"), &delivered(&parts), false));
        let mut enough = parts;
        enough[3].1 = 100;
        // Sans la logistique (50 plaques de fer, déjà livrées ici), pas d'assemblage.
        assert!(is_researched(id("Assembly"), &delivered(&enough), false));

        // Les engrenages seuls ne suffisent pas si la branche mécanique n'est pas ouverte.
        let orphaned_parts = delivered(&[(ItemKind::IronGear, 500)]);
        assert!(!is_researched(id("Mechanical"), &orphaned_parts, false));
        assert!(!is_unlocked(
            Unlock::Module(ModuleKind::Speed),
            &orphaned_parts,
            false
        ));
    }

    /// Des livraisons illimitées de tout ce qu'on peut produire.
    fn everything_obtainable() -> Vec<(ItemKind, u64)> {
        ItemKind::all()
            .filter(|&k| catalog::game::obtainable(k))
            .map(|k| (k, 1_000_000))
            .collect()
    }

    /// Un objet peut exister en jeu sans qu'aucune machine actuelle ne le produise : il
    /// reste annoncé « pas encore en jeu ».
    #[test]
    fn items_without_a_workshop_are_announced_as_later() {
        // Les alliages d'Aster attendent le retour des fusées et le four sous vide.
        let alloy = requirements(id("MiningRotations"))
            .into_iter()
            .find(|r| r.kind().is_some_and(|k| k.id() == "OrbitalTitanium"))
            .expect("les rotations minières demandent des alliages de titane orbital");
        assert!(
            !alloy.obtainable(),
            "le four sous vide et les fusées n'existent pas encore"
        );
        assert!(alloy.quantity(5).ends_with("(pas encore en jeu)"));
        // Le hall d'intégration a ouvert les baies avioniques, l'ancien mur.
        let rack = requirements(id("OrbitalExtraction"))
            .into_iter()
            .find(|r| r.kind().is_some_and(|k| k.id() == "AvionicsRack"))
            .expect("l'extraction orbitale demande des baies avioniques");
        assert!(rack.obtainable());
        // Les ateliers de précision (banc, autoclave, microfabrication) et les gabarits ont
        // ouvert les calculateurs de vol, l'ancien mur.
        let computer = requirements(id("LaunchEngineering"))
            .into_iter()
            .find(|r| r.kind().is_some_and(|k| k.id() == "FlightComputer"))
            .expect("la construction aérospatiale demande des calculateurs de vol");
        assert!(computer.obtainable());
        // Les fluides ont ouvert la cartouche d'huile de coupe, l'ancien mur.
        let cartridge = requirements(id("PrecisionEngineering"))
            .into_iter()
            .find(|r| r.kind().is_some_and(|k| k.id() == "CuttingOilCartridge"))
            .expect("l'ajustage de précision demande des cartouches d'huile de coupe");
        assert!(cartridge.obtainable());
    }

    /// Les ateliers de la recherche « Machines-outils » et leurs recettes restent verrouillés
    /// en mode normal tant que la recherche n'est pas faite, puis s'ouvrent ensemble.
    #[test]
    fn workshops_and_their_recipes_unlock_with_their_research() {
        let nothing = Deliveries::default();
        let everything = everything_obtainable();
        let d = delivered(&everything);
        for kind in [
            BuildingKind::Press,
            BuildingKind::Lathe,
            BuildingKind::Foundry,
            BuildingKind::Winder,
        ] {
            assert!(!is_unlocked(Unlock::Building(kind), &nothing, false));
            assert!(is_unlocked(Unlock::Building(kind), &d, false));
        }
        assert!(is_unlocked(Unlock::Building(BuildingKind::Kiln), &d, false));
        // Chaque recette d'une machine à recettes a sa recherche ; celles des deux ateliers
        // qui débloquent la chimie s'ouvrent dès que leur recherche est faite.
        for kind in crate::simulation::production::CrafterKind::ALL {
            for recipe in kind.recipes() {
                assert!(
                    technology_for_unlock(Unlock::Recipe(recipe)).is_some(),
                    "{recipe:?} : recette attribuée à aucune recherche"
                );
            }
        }
        for kind in [BuildingKind::Press, BuildingKind::Kiln] {
            let recipes: Vec<_> = kind.crafter().unwrap().recipes().collect();
            assert!(
                recipes
                    .iter()
                    .any(|&r| is_unlocked(Unlock::Recipe(r), &d, false)),
                "{kind:?} : aucune recette ne s'ouvre en mode normal"
            );
            assert!(
                recipes
                    .iter()
                    .all(|&r| !is_unlocked(Unlock::Recipe(r), &nothing, false))
            );
        }
    }

    /// Chaque machine à recettes se construit en mode normal : tout son coût se fabrique.
    #[test]
    fn every_workshop_can_be_built() {
        for kind in crate::simulation::production::CrafterKind::ALL {
            for &(item, _) in catalog::game::building_cost(kind.building()) {
                assert!(
                    catalog::game::obtainable(item),
                    "{kind:?} : {item:?} ne se fabrique pas"
                );
            }
        }
    }

    #[test]
    fn the_creative_generator_never_unlocks_in_normal_mode() {
        let everything = everything_obtainable();
        let generator = Unlock::Building(BuildingKind::Generator);
        assert!(!is_unlocked(generator, &delivered(&everything), false));
        assert!(is_unlocked(generator, &Deliveries::default(), true));
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::BiomassBurner),
            &Deliveries::default(),
            false
        ));
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::CoalGenerator),
            &delivered(&everything),
            false
        ));
    }

    #[test]
    fn conveyors_need_logistics_unless_creative() {
        let start = Deliveries::default();
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::Hub),
            &start,
            false
        ));
        assert!(!is_unlocked(Unlock::Conveyor, &start, false));
        assert!(is_unlocked(Unlock::Conveyor, &start, true));
        assert!(is_unlocked(
            Unlock::Conveyor,
            &delivered(&[(ItemKind::IronOre, 5), (ItemKind::IronPlate, 50)]),
            false
        ));
    }

    /// Les chapitres suivants attendent les fusées : rien ne s'y débloque en mode normal,
    /// même avec des livraisons illimitées ; le mode créatif ouvre tout.
    #[test]
    fn later_chapters_wait_for_rocket_returns() {
        let everything = everything_obtainable();
        let d = delivered(&everything);
        assert!(is_researched(id("QuantumComputing"), &d, false));
        assert!(!is_researched(id("OrbitalRefining"), &d, false));
        assert!(!is_researched(id("LongRange"), &d, false));
        assert!(is_researched(id("OrbitalRefining"), &d, true));
        // Le chapitre 1 entier (jusqu'à l'extraction orbitale) est faisable en mode normal ;
        // les chapitres suivants attendent les premiers retours de fusée.
        assert!(is_researched(id("OrbitalExtraction"), &d, false));
        assert!(is_researched(id("LaunchEngineering"), &d, false));
        assert!(is_researched(id("PrecisionEngineering"), &d, false));
        assert!(
            unlock_names(id("OrbitalExtraction"))
                .iter()
                .any(|n| n.contains("Aster") && n.ends_with("(à venir)"))
        );
    }

    /// L'objectif affiché ne reste jamais sur une recherche impossible : le joueur peut
    /// parcourir tout le chapitre 1 jusqu'à l'extraction orbitale, mais ne reçoit jamais
    /// de recherche d'un chapitre ultérieur (retours de fusée absents).
    #[test]
    fn the_next_goal_is_always_reachable() {
        let mut d = Deliveries::default();
        let mut guard = 0;
        while let Some(goal) = next_goal(&d) {
            assert_ne!(technology(goal).id, "OrbitalRefining");
            assert!(!technology(goal).optional);
            for r in requirements(goal) {
                d.record(r.kind().expect("objet en jeu"), r.amount, 0);
            }
            guard += 1;
            assert!(guard < 100);
        }
        assert!(is_researched(id("Glassworks"), &d, false));
        assert!(is_researched(id("QuantumComputing"), &d, false));
        assert!(is_researched(id("ProcessChemistry"), &d, false));
        assert!(is_researched(id("PrecisionEngineering"), &d, false));
        assert!(is_researched(id("Microfabrication"), &d, false));
        assert!(is_researched(id("LaunchEngineering"), &d, false));
        assert!(is_researched(id("OrbitalExtraction"), &d, false));
        assert!(!is_researched(id("OrbitalRefining"), &d, false));
    }

    #[test]
    fn every_buildable_thing_and_recipe_belongs_to_a_technology() {
        for kind in BuildingKind::ALL {
            let unlock = Unlock::Building(kind);
            assert_ne!(
                technology_for_unlock(unlock).is_some(),
                creative_only(unlock),
                "{kind:?}"
            );
        }
        assert!(technology_for_unlock(Unlock::Conveyor).is_some());
        for kind in ModuleKind::ALL {
            assert!(technology_for_unlock(Unlock::Module(kind)).is_some());
        }
        for recipe in CraftRecipe::all() {
            assert!(technology_for_unlock(Unlock::Recipe(recipe)).is_some());
        }
    }

    #[test]
    fn the_starter_kit_pays_for_a_first_factory() {
        let first_factory = [
            BuildingKind::Extractor,
            BuildingKind::Furnace,
            BuildingKind::BiomassBurner,
            BuildingKind::Pole,
            BuildingKind::Hub,
        ];
        let total: u32 = first_factory
            .iter()
            .flat_map(|&k| building_cost(k))
            .map(|(_, n)| n)
            .sum();
        let starter = catalog::game::starting_inventory()
            .iter()
            .filter(|(kind, _)| *kind == ItemKind::IronPlate)
            .map(|&(_, n)| n)
            .sum::<u32>();
        assert!(total <= starter, "{total} plaques nécessaires");
    }

    #[test]
    fn paying_is_all_or_nothing_and_refunds_overflow_is_reported() {
        let mut inventory = Inventory::new(INVENTORY_SLOTS);
        inventory.add(ItemKind::IronPlate, 12);
        inventory.add(ItemKind::ElectricMotor, 2);
        inventory.add(ItemKind::Circuit, 2);
        let cost = module_cost(ModuleKind::Speed);
        assert_eq!(missing(&inventory, &cost), vec![(ItemKind::Circuit, 3)]);
        assert!(!pay(&mut inventory, &cost));
        assert_eq!(
            inventory.count(ItemKind::IronPlate),
            12,
            "rien n'est prélevé"
        );
        assert!(pay(&mut inventory, &building_cost(BuildingKind::Extractor)));
        assert_eq!(inventory.count(ItemKind::IronPlate), 2);
        assert!(refund(&mut inventory, &[(ItemKind::IronPlate, 10)]).is_empty());

        let mut tiny = Inventory::new(1);
        let lost = refund(
            &mut tiny,
            &[(ItemKind::IronPlate, 5), (ItemKind::CopperPlate, 3)],
        );
        assert_eq!(lost, vec![(ItemKind::CopperPlate, 3)]);
    }

    /// Une machine ne coûte que des objets qu'on sait fabriquer avant de la débloquer.
    #[test]
    fn machines_cost_parts_made_before_them() {
        for kind in BuildingKind::ALL {
            let Some(tech) = technology_for_unlock(Unlock::Building(kind)) else {
                continue; // créatif seulement
            };
            for (item, _) in building_cost(kind) {
                let made_by = CraftRecipe::all()
                    .find(|r| r.output().item().is_some_and(|(k, _)| k == item))
                    .map(|r| technology_for_unlock(Unlock::Recipe(r)).unwrap());
                if let Some(source) = made_by {
                    assert!(
                        source != tech && is_ancestor(source, tech),
                        "{kind:?} coûte {item:?}, fabriqué par {source:?}"
                    );
                }
            }
        }
        assert_eq!(
            building_cost(BuildingKind::Crusher),
            vec![
                (ItemKind::IronPlate, 10),
                (ItemKind::IronGear, 10),
                (ItemKind::ElectricMotor, 4)
            ]
        );
    }

    fn is_ancestor(ancestor: TechId, of: TechId) -> bool {
        technology(of)
            .parents
            .iter()
            .any(|&p| p == ancestor || is_ancestor(ancestor, p))
    }

    #[test]
    fn conveyor_cost_grows_with_length() {
        assert_eq!(conveyor_cost(0.5), vec![(ItemKind::IronPlate, 1)]);
        assert_eq!(conveyor_cost(2.0), vec![(ItemKind::IronPlate, 1)]);
        assert_eq!(conveyor_cost(2.1), vec![(ItemKind::IronPlate, 2)]);
        assert_eq!(conveyor_cost(40.0), vec![(ItemKind::IronPlate, 20)]);
        assert_eq!(
            describe(&module_cost(ModuleKind::Speed)),
            "2 moteurs électriques + 5 circuits"
        );
    }

    #[test]
    fn qol_researches_expand_inventory_and_boost_movement() {
        let mut d = Deliveries::default();
        assert_eq!(player_inventory_slots(&d, false), INVENTORY_SLOTS);
        assert_eq!(player_speed_multiplier(&d, false), 1.0);
        assert_eq!(player_jump_multiplier(&d, false), 1.0);
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::Workbench),
            &d,
            false
        ));
        assert!(!is_unlocked(
            Unlock::Building(BuildingKind::SmartSplitter),
            &d,
            false
        ));

        // En créatif : tous les paliers QoL sont actifs.
        assert_eq!(player_inventory_slots(&d, true), INVENTORY_SLOTS + 18);
        assert!(player_speed_multiplier(&d, true) > 1.7);

        // Débloquer Poches industrielles (+9 cases).
        d.record(ItemKind::IronOre, 5, 0);
        d.record(ItemKind::IronPlate, 60, 0);
        d.record(ItemKind::CopperPlate, 40, 0);
        d.record(ItemKind::IronRod, 30, 0);
        assert_eq!(player_inventory_slots(&d, false), INVENTORY_SLOTS + 9);

        // Débloquer Assemblage + Électronique + Tri automatisé + Bottes renforcées.
        d.record(ItemKind::IronPlate, 100, 0);
        d.record(ItemKind::IronRod, 50, 0);
        d.record(ItemKind::CopperWire, 100, 0);
        d.record(ItemKind::IronGear, 40, 0);
        d.record(ItemKind::ElectricMotor, 10, 0);
        d.record(ItemKind::Circuit, 20, 0);
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::SmartSplitter),
            &d,
            false
        ));
        assert!((player_speed_multiplier(&d, false) - 1.35).abs() < 1e-4);
        assert!((player_jump_multiplier(&d, false) - 1.15).abs() < 1e-4);

        // Agrandissement d'inventaire conserve les objets sans rétrécir.
        let mut inv = Inventory::new(INVENTORY_SLOTS);
        inv.add(ItemKind::IronPlate, 25);
        assert!(inv.expand_to(INVENTORY_SLOTS + 9));
        assert_eq!(inv.slots().len(), INVENTORY_SLOTS + 9);
        assert_eq!(inv.count(ItemKind::IronPlate), 25);
        assert!(!inv.expand_to(INVENTORY_SLOTS));
        assert_eq!(inv.slots().len(), INVENTORY_SLOTS + 9);
    }

    #[test]
    fn cartography_unlocks_map_and_survey_station_before_conveyors() {
        let mut d = Deliveries::default();
        assert!(!map_unlocked(&d, false));
        assert!(map_unlocked(&d, true));
        assert!(!is_unlocked(
            Unlock::Building(BuildingKind::SurveyStation),
            &d,
            false
        ));
        // 5 minerais de fer au hub débloquent la carte et la station avant les convoyeurs.
        d.record(ItemKind::IronOre, 5, 0);
        assert!(map_unlocked(&d, false));
        assert!(is_unlocked(
            Unlock::Building(BuildingKind::SurveyStation),
            &d,
            false
        ));
        assert!(!is_unlocked(Unlock::Conveyor, &d, false));
    }
}
