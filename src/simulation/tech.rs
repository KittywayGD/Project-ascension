//! Arbre technologique à branches et coûts de construction, en Rust pur.
//!
//! Les recherches se valident en livrant des objets aux hubs. Les quantités sont cumulées
//! depuis le début de la partie et les prérequis viennent des livraisons déjà sauvegardées.
//! La progression ne porte donc pas d'état séparé à sauvegarder.
//!
//! En mode normal, chaque bâtiment, convoyeur ou module se **paie en plaques** prises dans
//! l'inventaire du joueur, et le démontage les **rembourse** intégralement.
//! En mode créatif, tout est débloqué et gratuit.

use super::hub::Deliveries;
use super::modules::ModuleKind;
use super::production::CraftRecipe;
use super::sim_world::BuildingKind;
use crate::inventory::{Inventory, ItemKind};

/// Ce qu'une recherche rend disponible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlock {
    Building(BuildingKind),
    Conveyor,
    Module(ModuleKind),
    Recipe(CraftRecipe),
}

impl Unlock {
    pub fn name(self) -> &'static str {
        match self {
            Unlock::Building(kind) => kind.name(),
            Unlock::Conveyor => "Convoyeur",
            Unlock::Module(kind) => kind.name(),
            Unlock::Recipe(recipe) => recipe.name(),
        }
    }
}

/// Identifiant d'une technologie de l'arbre industriel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TechId {
    Foundation,
    Logistics,
    CopperWorks,
    Stoneworks,
    Assembly,
    Mechanical,
    Crushing,
    CoalPower,
    Electronics,
    CarbonChemistry,
    Steelworks,
    GoldMetallurgy,
    AdvancedElectronics,
    OilProspecting,
    PolymerChemistry,
    EnergyStorage,
    UraniumEnrichment,
    NuclearEngineering,
    FusionEngineering,
    QuantumComputing,
}

/// Un nœud de recherche : les livraisons sont cumulées et les parents doivent être
/// terminés avant que les ressources du nœud comptent.
#[derive(Debug, Clone, Copy)]
pub struct Technology {
    pub id: TechId,
    pub name: &'static str,
    pub branch: &'static str,
    pub requires: &'static [(ItemKind, u64)],
    pub parents: &'static [TechId],
    pub unlocks: &'static [Unlock],
}

pub static TECHNOLOGIES: [Technology; 20] = [
    Technology {
        id: TechId::Foundation,
        name: "Fondations industrielles",
        branch: "Départ",
        requires: &[],
        parents: &[],
        unlocks: &[
            Unlock::Building(BuildingKind::Extractor),
            Unlock::Building(BuildingKind::BiomassBurner),
            Unlock::Building(BuildingKind::Pole),
            Unlock::Building(BuildingKind::Furnace),
            Unlock::Building(BuildingKind::Storage),
            Unlock::Building(BuildingKind::Hub),
        ],
    },
    Technology {
        id: TechId::Logistics,
        name: "Logistique mécanisée",
        branch: "Logistique",
        requires: &[(ItemKind::IronPlate, 50)],
        parents: &[TechId::Foundation],
        unlocks: &[
            Unlock::Conveyor,
            Unlock::Building(BuildingKind::Splitter),
            Unlock::Building(BuildingKind::Merger),
        ],
    },
    Technology {
        id: TechId::CopperWorks,
        name: "Laminage et tréfilage",
        branch: "Électricité",
        requires: &[(ItemKind::CopperPlate, 40)],
        parents: &[TechId::Foundation],
        unlocks: &[
            Unlock::Building(BuildingKind::Mill),
            Unlock::Recipe(CraftRecipe::Wire),
            Unlock::Recipe(CraftRecipe::IronRod),
        ],
    },
    Technology {
        id: TechId::Assembly,
        name: "Assemblage industriel",
        branch: "Mécanique",
        requires: &[
            (ItemKind::IronPlate, 100),
            (ItemKind::IronRod, 50),
            (ItemKind::CopperWire, 100),
        ],
        parents: &[TechId::Logistics, TechId::CopperWorks],
        unlocks: &[
            Unlock::Building(BuildingKind::Assembler),
            Unlock::Recipe(CraftRecipe::Gear),
        ],
    },
    Technology {
        id: TechId::Mechanical,
        name: "Composants mécaniques",
        branch: "Mécanique",
        requires: &[(ItemKind::IronGear, 40), (ItemKind::IronRod, 40)],
        parents: &[TechId::Assembly],
        unlocks: &[
            Unlock::Recipe(CraftRecipe::Motor),
            Unlock::Module(ModuleKind::Speed),
        ],
    },
    Technology {
        id: TechId::CoalPower,
        name: "Centrale à charbon",
        branch: "Énergie",
        requires: &[(ItemKind::Coal, 50), (ItemKind::CopperWire, 50)],
        parents: &[TechId::Logistics, TechId::CopperWorks],
        unlocks: &[Unlock::Building(BuildingKind::CoalGenerator)],
    },
    Technology {
        id: TechId::Crushing,
        name: "Broyage du minerai",
        branch: "Métallurgie",
        requires: &[(ItemKind::ElectricMotor, 10), (ItemKind::IronGear, 40)],
        parents: &[TechId::Mechanical],
        unlocks: &[
            Unlock::Building(BuildingKind::Crusher),
            Unlock::Recipe(CraftRecipe::CrushIron),
            Unlock::Recipe(CraftRecipe::CrushCopper),
        ],
    },
    Technology {
        id: TechId::Electronics,
        name: "Électronique de base",
        branch: "Électricité",
        requires: &[(ItemKind::CopperWire, 50), (ItemKind::IronPlate, 100)],
        parents: &[TechId::Assembly],
        unlocks: &[Unlock::Recipe(CraftRecipe::Circuit)],
    },
    Technology {
        id: TechId::Stoneworks,
        name: "Taille de la pierre",
        branch: "Matériaux",
        requires: &[(ItemKind::Stone, 100), (ItemKind::IronPlate, 80)],
        parents: &[TechId::Foundation],
        unlocks: &[
            Unlock::Building(BuildingKind::Foundation),
            Unlock::Recipe(CraftRecipe::StoneBrick),
        ],
    },
    Technology {
        id: TechId::CarbonChemistry,
        name: "Chimie du carbone",
        branch: "Chimie",
        requires: &[(ItemKind::Coal, 60), (ItemKind::StoneBrick, 30)],
        parents: &[TechId::Assembly, TechId::Stoneworks],
        unlocks: &[Unlock::Recipe(CraftRecipe::Carbon)],
    },
    Technology {
        id: TechId::Steelworks,
        name: "Sidérurgie",
        branch: "Métallurgie",
        requires: &[(ItemKind::Carbon, 80), (ItemKind::IronPlate, 300)],
        parents: &[TechId::Mechanical, TechId::CarbonChemistry],
        unlocks: &[Unlock::Recipe(CraftRecipe::SteelPlate)],
    },
    Technology {
        id: TechId::GoldMetallurgy,
        name: "Métallurgie de l'or",
        branch: "Métallurgie",
        requires: &[(ItemKind::GoldPlate, 50), (ItemKind::CopperPlate, 100)],
        parents: &[TechId::Assembly, TechId::CopperWorks],
        unlocks: &[Unlock::Recipe(CraftRecipe::AdvancedCircuit)],
    },
    Technology {
        id: TechId::AdvancedElectronics,
        name: "Électronique avancée",
        branch: "Électricité",
        requires: &[(ItemKind::AdvancedCircuit, 50), (ItemKind::Circuit, 100)],
        parents: &[TechId::GoldMetallurgy, TechId::Electronics],
        unlocks: &[Unlock::Module(ModuleKind::Efficiency)],
    },
    Technology {
        id: TechId::OilProspecting,
        name: "Prospection pétrolière",
        branch: "Pétrochimie",
        requires: &[(ItemKind::CrudeOil, 80), (ItemKind::SteelPlate, 50)],
        parents: &[TechId::Steelworks, TechId::AdvancedElectronics],
        unlocks: &[Unlock::Recipe(CraftRecipe::Plastic)],
    },
    Technology {
        id: TechId::PolymerChemistry,
        name: "Polymères industriels",
        branch: "Pétrochimie",
        requires: &[(ItemKind::Plastic, 50), (ItemKind::Carbon, 100)],
        parents: &[TechId::OilProspecting, TechId::CarbonChemistry],
        unlocks: &[Unlock::Recipe(CraftRecipe::Battery)],
    },
    Technology {
        id: TechId::EnergyStorage,
        name: "Stockage électrochimique",
        branch: "Électricité",
        requires: &[(ItemKind::Battery, 40), (ItemKind::AdvancedCircuit, 30)],
        parents: &[TechId::PolymerChemistry, TechId::AdvancedElectronics],
        unlocks: &[Unlock::Recipe(CraftRecipe::PowerCell)],
    },
    Technology {
        id: TechId::UraniumEnrichment,
        name: "Enrichissement de l'uranium",
        branch: "Nucléaire",
        requires: &[
            (ItemKind::UraniumPlate, 80),
            (ItemKind::AdvancedCircuit, 50),
        ],
        parents: &[TechId::Steelworks, TechId::AdvancedElectronics],
        unlocks: &[Unlock::Recipe(CraftRecipe::UraniumFuelRod)],
    },
    Technology {
        id: TechId::NuclearEngineering,
        name: "Ingénierie nucléaire",
        branch: "Nucléaire",
        requires: &[(ItemKind::UraniumFuelRod, 25), (ItemKind::SteelPlate, 200)],
        parents: &[TechId::UraniumEnrichment],
        unlocks: &[Unlock::Recipe(CraftRecipe::NuclearCore)],
    },
    Technology {
        id: TechId::FusionEngineering,
        name: "Ingénierie de fusion",
        branch: "Nucléaire",
        requires: &[(ItemKind::NuclearCore, 10), (ItemKind::PowerCell, 30)],
        parents: &[TechId::NuclearEngineering, TechId::EnergyStorage],
        unlocks: &[Unlock::Recipe(CraftRecipe::FusionCore)],
    },
    Technology {
        id: TechId::QuantumComputing,
        name: "Calcul quantique",
        branch: "Recherche avancée",
        requires: &[(ItemKind::FusionCore, 10), (ItemKind::AdvancedCircuit, 100)],
        parents: &[TechId::FusionEngineering, TechId::AdvancedElectronics],
        unlocks: &[Unlock::Recipe(CraftRecipe::QuantumProcessor)],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchState {
    Locked,
    Available,
    Complete,
}

pub fn technology(id: TechId) -> &'static Technology {
    TECHNOLOGIES
        .iter()
        .find(|technology| technology.id == id)
        .expect("chaque identifiant appartient à l'arbre")
}

pub fn technology_for_unlock(unlock: Unlock) -> Option<&'static Technology> {
    TECHNOLOGIES
        .iter()
        .find(|technology| technology.unlocks.contains(&unlock))
}

fn requirements_met(technology: &Technology, deliveries: &Deliveries) -> bool {
    technology
        .requires
        .iter()
        .all(|&(kind, amount)| deliveries.total(kind) >= amount)
}

pub fn prerequisites_met(id: TechId, deliveries: &Deliveries, creative: bool) -> bool {
    creative
        || technology(id)
            .parents
            .iter()
            .all(|&parent| is_researched(parent, deliveries, false))
}

pub fn is_researched(id: TechId, deliveries: &Deliveries, creative: bool) -> bool {
    creative
        || (requirements_met(technology(id), deliveries)
            && prerequisites_met(id, deliveries, false))
}

pub fn research_state(id: TechId, deliveries: &Deliveries, creative: bool) -> ResearchState {
    if is_researched(id, deliveries, creative) {
        ResearchState::Complete
    } else if prerequisites_met(id, deliveries, creative) {
        ResearchState::Available
    } else {
        ResearchState::Locked
    }
}

pub fn technologies_completed(deliveries: &Deliveries, creative: bool) -> usize {
    TECHNOLOGIES
        .iter()
        .filter(|technology| is_researched(technology.id, deliveries, creative))
        .count()
}

/// Disponible seulement en mode créatif, quelle que soit la progression.
pub fn creative_only(unlock: Unlock) -> bool {
    unlock == Unlock::Building(BuildingKind::Generator)
}

/// `unlock` est-il disponible ?
pub fn is_unlocked(unlock: Unlock, deliveries: &Deliveries, creative: bool) -> bool {
    creative
        || !creative_only(unlock)
            && technology_for_unlock(unlock)
                .is_some_and(|technology| is_researched(technology.id, deliveries, false))
}

/// Prix d'une construction : objets et quantités.
pub type Cost = Vec<(ItemKind, u32)>;

pub fn building_cost(kind: BuildingKind) -> Cost {
    use ItemKind::{CopperPlate, CopperWire, ElectricMotor, IronGear, IronPlate, IronRod};
    match kind {
        // Le kit de départ : tout se paie en plaques de fer.
        BuildingKind::Extractor => vec![(IronPlate, 10)],
        BuildingKind::BiomassBurner => vec![(IronPlate, 8)],
        // Créatif seulement : son prix ne sert qu'au remboursement des anciennes parties.
        BuildingKind::Generator => vec![(IronPlate, 8)],
        BuildingKind::Furnace => vec![(IronPlate, 8)],
        BuildingKind::Storage => vec![(IronPlate, 4)],
        BuildingKind::Pole => vec![(IronPlate, 2)],
        BuildingKind::Hub => vec![(IronPlate, 15)],
        // Ensuite, chaque machine se construit avec ce que la précédente fabrique.
        BuildingKind::Mill => vec![(IronPlate, 12), (CopperPlate, 6)],
        BuildingKind::Assembler => vec![(IronPlate, 10), (IronRod, 10), (CopperWire, 10)],
        BuildingKind::Crusher => vec![(IronPlate, 10), (IronGear, 10), (ElectricMotor, 4)],
        BuildingKind::CoalGenerator => vec![(IronPlate, 20), (IronRod, 10), (CopperWire, 20)],
        // Pierre brute, tirée d'un extracteur sur un gisement de pierre.
        BuildingKind::Foundation => vec![(ItemKind::Stone, 6)],
        BuildingKind::Splitter | BuildingKind::Merger => vec![(IronPlate, 6)],
    }
}

/// Mètres de convoyeur payés par plaque de fer.
pub const CONVEYOR_METERS_PER_PLATE: f32 = 2.0;

/// Une plaque de fer par tranche de 2 m commencée.
pub fn conveyor_cost(length_m: f32) -> Cost {
    let plates = (length_m / CONVEYOR_METERS_PER_PLATE).ceil().max(1.0) as u32;
    vec![(ItemKind::IronPlate, plates)]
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
    use crate::save::STARTER_IRON_PLATES;

    fn delivered(items: &[(ItemKind, u64)]) -> Deliveries {
        let mut d = Deliveries::default();
        for &(kind, count) in items {
            d.record(kind, count, 0);
        }
        d
    }

    #[test]
    fn technologies_require_deliveries_and_their_parent_branches() {
        let empty = Deliveries::default();
        assert!(is_researched(TechId::Foundation, &empty, false));
        assert!(!is_researched(
            TechId::Logistics,
            &delivered(&[(ItemKind::IronPlate, 49)]),
            false
        ));
        assert!(is_researched(
            TechId::Logistics,
            &delivered(&[(ItemKind::IronPlate, 50)]),
            false
        ));
        assert!(!is_researched(
            TechId::CopperWorks,
            &delivered(&[(ItemKind::CopperPlate, 39)]),
            false
        ));
        assert!(is_researched(
            TechId::CopperWorks,
            &delivered(&[(ItemKind::CopperPlate, 40)]),
            false
        ));

        let parts = [
            (ItemKind::IronPlate, 100),
            (ItemKind::IronRod, 50),
            (ItemKind::CopperWire, 99),
            (ItemKind::CopperPlate, 40),
        ];
        assert!(!is_researched(TechId::Assembly, &delivered(&parts), false));
        let mut enough = parts;
        enough[2].1 = 100;
        // Sans la logistique (50 plaques de fer, déjà livrées ici), pas d'assemblage.
        assert!(is_researched(TechId::Assembly, &delivered(&enough), false));

        // Les engrenages seuls ne suffisent pas si la branche mécanique n'est pas ouverte.
        let orphaned_parts = delivered(&[(ItemKind::IronGear, 500)]);
        assert!(!is_researched(TechId::Mechanical, &orphaned_parts, false));
        assert!(!is_unlocked(
            Unlock::Module(ModuleKind::Speed),
            &orphaned_parts,
            false
        ));
    }

    #[test]
    fn the_creative_generator_never_unlocks_in_normal_mode() {
        let everything: Vec<_> = ItemKind::ALL.iter().map(|&k| (k, 1_000_000)).collect();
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
            &delivered(&[(ItemKind::IronPlate, 50)]),
            false
        ));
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
        for recipe in CraftRecipe::ALL {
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
        assert!(total <= STARTER_IRON_PLATES, "{total} plaques nécessaires");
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
                let made_by = CraftRecipe::ALL
                    .into_iter()
                    .find(|r| r.output().0 == item)
                    .map(|r| technology_for_unlock(Unlock::Recipe(r)).unwrap().id);
                if let Some(source) = made_by {
                    assert!(
                        source != tech.id && is_ancestor(source, tech.id),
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
}
