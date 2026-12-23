//! Registre des icônes 2D précalculées depuis Blender (`assets/icons/`).
//!
//! Chaque bâtiment et outil possède sa propre vignette PNG studio (fond transparent, vue
//! orthographique trois quarts). Les 323+ objets transportables partagent 18 vignettes
//! neutres (une par `ItemShape`), teintées à l'affichage via `ImageNode::color` : aucun
//! rendu 3D n'est lancé à l'ouverture d'un menu.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::prelude::*;

use crate::building::{BuildTool, ItemShape};
use crate::inventory::ItemKind;
use crate::simulation::modules::ModuleKind;
use crate::simulation::production::Product;
use crate::simulation::sim_world::BuildingKind;
use crate::simulation::tech::Unlock;

const EMBEDDED_BUILDING_ICONS: [(BuildingKind, &str, &[u8]); 34] = [
    (
        BuildingKind::Extractor,
        "icons/buildings/extractor.png",
        include_bytes!("../../assets/icons/buildings/extractor.png"),
    ),
    (
        BuildingKind::Furnace,
        "icons/buildings/furnace.png",
        include_bytes!("../../assets/icons/buildings/furnace.png"),
    ),
    (
        BuildingKind::Mill,
        "icons/buildings/mill.png",
        include_bytes!("../../assets/icons/buildings/mill.png"),
    ),
    (
        BuildingKind::Assembler,
        "icons/buildings/assembler.png",
        include_bytes!("../../assets/icons/buildings/assembler.png"),
    ),
    (
        BuildingKind::Crusher,
        "icons/buildings/crusher.png",
        include_bytes!("../../assets/icons/buildings/crusher.png"),
    ),
    (
        BuildingKind::Press,
        "icons/buildings/press.png",
        include_bytes!("../../assets/icons/buildings/press.png"),
    ),
    (
        BuildingKind::Lathe,
        "icons/buildings/lathe.png",
        include_bytes!("../../assets/icons/buildings/lathe.png"),
    ),
    (
        BuildingKind::Foundry,
        "icons/buildings/foundry.png",
        include_bytes!("../../assets/icons/buildings/foundry.png"),
    ),
    (
        BuildingKind::Winder,
        "icons/buildings/winder.png",
        include_bytes!("../../assets/icons/buildings/winder.png"),
    ),
    (
        BuildingKind::Kiln,
        "icons/buildings/kiln.png",
        include_bytes!("../../assets/icons/buildings/kiln.png"),
    ),
    (
        BuildingKind::ProcessPlant,
        "icons/buildings/process_plant.png",
        include_bytes!("../../assets/icons/buildings/process_plant.png"),
    ),
    (
        BuildingKind::Refinery,
        "icons/buildings/refinery.png",
        include_bytes!("../../assets/icons/buildings/refinery.png"),
    ),
    (
        BuildingKind::ElectrolysisCell,
        "icons/buildings/electrolysis_cell.png",
        include_bytes!("../../assets/icons/buildings/electrolysis_cell.png"),
    ),
    (
        BuildingKind::Bench,
        "icons/buildings/bench.png",
        include_bytes!("../../assets/icons/buildings/bench.png"),
    ),
    (
        BuildingKind::Autoclave,
        "icons/buildings/autoclave.png",
        include_bytes!("../../assets/icons/buildings/autoclave.png"),
    ),
    (
        BuildingKind::Cleanroom,
        "icons/buildings/cleanroom.png",
        include_bytes!("../../assets/icons/buildings/cleanroom.png"),
    ),
    (
        BuildingKind::Hangar,
        "icons/buildings/hangar.png",
        include_bytes!("../../assets/icons/buildings/hangar.png"),
    ),
    (
        BuildingKind::Generator,
        "icons/buildings/generator.png",
        include_bytes!("../../assets/icons/buildings/generator.png"),
    ),
    (
        BuildingKind::BiomassBurner,
        "icons/buildings/biomass_burner.png",
        include_bytes!("../../assets/icons/buildings/biomass_burner.png"),
    ),
    (
        BuildingKind::CoalGenerator,
        "icons/buildings/coal_generator.png",
        include_bytes!("../../assets/icons/buildings/coal_generator.png"),
    ),
    (
        BuildingKind::AccumulatorBank,
        "icons/buildings/accumulator_bank.png",
        include_bytes!("../../assets/icons/buildings/accumulator_bank.png"),
    ),
    (
        BuildingKind::Pole,
        "icons/buildings/pole.png",
        include_bytes!("../../assets/icons/buildings/pole.png"),
    ),
    (
        BuildingKind::SurveyStation,
        "icons/buildings/survey_station.png",
        include_bytes!("../../assets/icons/buildings/survey_station.png"),
    ),
    (
        BuildingKind::Workbench,
        "icons/buildings/workbench.png",
        include_bytes!("../../assets/icons/buildings/workbench.png"),
    ),
    (
        BuildingKind::Storage,
        "icons/buildings/storage.png",
        include_bytes!("../../assets/icons/buildings/storage.png"),
    ),
    (
        BuildingKind::Hub,
        "icons/buildings/hub.png",
        include_bytes!("../../assets/icons/buildings/hub.png"),
    ),
    (
        BuildingKind::Splitter,
        "icons/buildings/splitter.png",
        include_bytes!("../../assets/icons/buildings/splitter.png"),
    ),
    (
        BuildingKind::SmartSplitter,
        "icons/buildings/smart_splitter.png",
        include_bytes!("../../assets/icons/buildings/smart_splitter.png"),
    ),
    (
        BuildingKind::Merger,
        "icons/buildings/merger.png",
        include_bytes!("../../assets/icons/buildings/merger.png"),
    ),
    (
        BuildingKind::WaterIntake,
        "icons/buildings/water_intake.png",
        include_bytes!("../../assets/icons/buildings/water_intake.png"),
    ),
    (
        BuildingKind::AirIntake,
        "icons/buildings/air_intake.png",
        include_bytes!("../../assets/icons/buildings/air_intake.png"),
    ),
    (
        BuildingKind::HeliumWell,
        "icons/buildings/helium_well.png",
        include_bytes!("../../assets/icons/buildings/helium_well.png"),
    ),
    (
        BuildingKind::FluidReservoir,
        "icons/buildings/fluid_reservoir.png",
        include_bytes!("../../assets/icons/buildings/fluid_reservoir.png"),
    ),
    (
        BuildingKind::Foundation,
        "icons/tools/foundation.png",
        include_bytes!("../../assets/icons/tools/foundation.png"),
    ),
];

const EMBEDDED_TOOL_ICONS: [(&str, &[u8]); 4] = [
    (
        "icons/tools/conveyor.png",
        include_bytes!("../../assets/icons/tools/conveyor.png"),
    ),
    (
        "icons/tools/pipe.png",
        include_bytes!("../../assets/icons/tools/pipe.png"),
    ),
    (
        "icons/tools/module_speed.png",
        include_bytes!("../../assets/icons/tools/module_speed.png"),
    ),
    (
        "icons/tools/module_efficiency.png",
        include_bytes!("../../assets/icons/tools/module_efficiency.png"),
    ),
];

const EMBEDDED_ITEM_ICONS: [(ItemShape, &str, &[u8]); 18] = [
    (
        ItemShape::Ore,
        "icons/items/ore.png",
        include_bytes!("../../assets/icons/items/ore.png"),
    ),
    (
        ItemShape::Crystal,
        "icons/items/crystal.png",
        include_bytes!("../../assets/icons/items/crystal.png"),
    ),
    (
        ItemShape::CrushedOre,
        "icons/items/crushed_ore.png",
        include_bytes!("../../assets/icons/items/crushed_ore.png"),
    ),
    (
        ItemShape::Ingot,
        "icons/items/ingot.png",
        include_bytes!("../../assets/icons/items/ingot.png"),
    ),
    (
        ItemShape::Plate,
        "icons/items/plate.png",
        include_bytes!("../../assets/icons/items/plate.png"),
    ),
    (
        ItemShape::Brick,
        "icons/items/brick.png",
        include_bytes!("../../assets/icons/items/brick.png"),
    ),
    (
        ItemShape::Rod,
        "icons/items/rod.png",
        include_bytes!("../../assets/icons/items/rod.png"),
    ),
    (
        ItemShape::Beam,
        "icons/items/beam.png",
        include_bytes!("../../assets/icons/items/beam.png"),
    ),
    (
        ItemShape::Wire,
        "icons/items/wire.png",
        include_bytes!("../../assets/icons/items/wire.png"),
    ),
    (
        ItemShape::Cable,
        "icons/items/cable.png",
        include_bytes!("../../assets/icons/items/cable.png"),
    ),
    (
        ItemShape::Gear,
        "icons/items/gear.png",
        include_bytes!("../../assets/icons/items/gear.png"),
    ),
    (
        ItemShape::Circuit,
        "icons/items/circuit.png",
        include_bytes!("../../assets/icons/items/circuit.png"),
    ),
    (
        ItemShape::Processor,
        "icons/items/processor.png",
        include_bytes!("../../assets/icons/items/processor.png"),
    ),
    (
        ItemShape::Motor,
        "icons/items/motor.png",
        include_bytes!("../../assets/icons/items/motor.png"),
    ),
    (
        ItemShape::Battery,
        "icons/items/battery.png",
        include_bytes!("../../assets/icons/items/battery.png"),
    ),
    (
        ItemShape::Canister,
        "icons/items/canister.png",
        include_bytes!("../../assets/icons/items/canister.png"),
    ),
    (
        ItemShape::Quantum,
        "icons/items/quantum.png",
        include_bytes!("../../assets/icons/items/quantum.png"),
    ),
    (
        ItemShape::Component,
        "icons/items/component.png",
        include_bytes!("../../assets/icons/items/component.png"),
    ),
];

/// Handles d'icônes préchargés au démarrage pour toute l'interface.
#[derive(Resource)]
pub(super) struct UiIcons {
    buildings: HashMap<BuildingKind, Handle<Image>>,
    conveyor: Handle<Image>,
    pipe: Handle<Image>,
    modules: HashMap<ModuleKind, Handle<Image>>,
    items: HashMap<ItemShape, Handle<Image>>,
}

impl UiIcons {
    pub(super) fn building(&self, kind: BuildingKind) -> Handle<Image> {
        self.buildings[&kind].clone()
    }

    pub(super) fn tool(&self, tool: BuildTool) -> Handle<Image> {
        match tool {
            BuildTool::Building(kind) => self.building(kind),
            BuildTool::Conveyor => self.conveyor.clone(),
            BuildTool::Pipe => self.pipe.clone(),
            BuildTool::Module(kind) => self.modules[&kind].clone(),
        }
    }

    pub(super) fn item_shape(&self, shape: ItemShape) -> Handle<Image> {
        self.items[&shape].clone()
    }

    pub(super) fn item(&self, kind: ItemKind) -> (Handle<Image>, Color) {
        (self.item_shape(ItemShape::of(kind)), item_tint(kind))
    }

    /// Icône représentative d'un déblocage technologique (bâtiment, outil ou objet produit).
    pub(super) fn unlock(&self, unlock: Unlock) -> Option<(Handle<Image>, Color)> {
        match unlock {
            Unlock::Building(kind) => Some((self.building(kind), Color::WHITE)),
            Unlock::Conveyor => Some((self.conveyor.clone(), Color::WHITE)),
            Unlock::Pipe => Some((self.pipe.clone(), Color::WHITE)),
            Unlock::Module(kind) => Some((self.modules[&kind].clone(), Color::WHITE)),
            Unlock::Recipe(recipe) => match recipe.def().output {
                Product::Item(kind, _) => Some(self.item(kind)),
                Product::Fluid(fluid, _) => {
                    let [r, g, b] = fluid.rgb();
                    Some((
                        self.item_shape(ItemShape::Canister),
                        Color::srgb(r, g, b),
                    ))
                }
            },
        }
    }
}

/// Enregistre les PNG dans la source `embedded://` et charge `UiIcons` au démarrage.
pub(super) fn register(app: &mut App) {
    let embedded = app.world().resource::<EmbeddedAssetRegistry>();
    for (_, path, bytes) in EMBEDDED_BUILDING_ICONS {
        embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
    }
    for (path, bytes) in EMBEDDED_TOOL_ICONS {
        embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
    }
    for (_, path, bytes) in EMBEDDED_ITEM_ICONS {
        embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
    }
    app.add_systems(Startup, setup_icons);
}

fn setup_icons(mut commands: Commands, asset_server: Res<AssetServer>) {
    let buildings = EMBEDDED_BUILDING_ICONS
        .iter()
        .map(|&(kind, path, _)| (kind, asset_server.load(format!("embedded://{path}"))))
        .collect();
    let items = EMBEDDED_ITEM_ICONS
        .iter()
        .map(|&(shape, path, _)| (shape, asset_server.load(format!("embedded://{path}"))))
        .collect();
    let modules = HashMap::from([
        (
            ModuleKind::Speed,
            asset_server.load("embedded://icons/tools/module_speed.png"),
        ),
        (
            ModuleKind::Efficiency,
            asset_server.load("embedded://icons/tools/module_efficiency.png"),
        ),
    ]);
    commands.insert_resource(UiIcons {
        buildings,
        conveyor: asset_server.load("embedded://icons/tools/conveyor.png"),
        pipe: asset_server.load("embedded://icons/tools/pipe.png"),
        modules,
        items,
    });
}

/// Teinte lumineuse appliquée à l'icône neutre d'un objet (lisible sur fond de case sombre).
pub(super) fn item_tint(kind: ItemKind) -> Color {
    match kind {
        ItemKind::IronOre => Color::srgb(0.80, 0.48, 0.34),
        ItemKind::CopperOre => Color::srgb(0.95, 0.56, 0.24),
        ItemKind::GoldOre => Color::srgb(0.98, 0.82, 0.28),
        ItemKind::Stone => Color::srgb(0.70, 0.71, 0.70),
        ItemKind::Coal => Color::srgb(0.42, 0.44, 0.48),
        ItemKind::CrudeOil => Color::srgb(0.46, 0.38, 0.32),
        ItemKind::UraniumOre => Color::srgb(0.42, 0.90, 0.36),
        ItemKind::IronPlate => Color::srgb(0.84, 0.86, 0.90),
        ItemKind::CopperPlate => Color::srgb(0.98, 0.60, 0.34),
        ItemKind::GoldPlate => Color::srgb(1.00, 0.84, 0.26),
        ItemKind::StoneBrick => Color::srgb(0.76, 0.74, 0.68),
        ItemKind::Carbon => Color::srgb(0.48, 0.50, 0.54),
        ItemKind::SteelPlate => Color::srgb(0.64, 0.72, 0.82),
        ItemKind::Plastic => Color::srgb(0.94, 0.90, 0.76),
        ItemKind::UraniumPlate => Color::srgb(0.56, 0.92, 0.42),
        ItemKind::UraniumFuelRod => Color::srgb(0.52, 0.98, 0.38),
        ItemKind::NuclearCore => Color::srgb(0.36, 0.96, 0.64),
        ItemKind::FusionCore => Color::srgb(0.46, 0.86, 1.00),
        ItemKind::QuantumProcessor => Color::srgb(0.74, 0.52, 1.00),
        ItemKind::IronGear => Color::srgb(0.78, 0.80, 0.84),
        ItemKind::CopperWire => Color::srgb(0.98, 0.56, 0.26),
        ItemKind::Circuit => Color::srgb(0.28, 0.82, 0.44),
        ItemKind::AdvancedCircuit => Color::srgb(0.94, 0.38, 0.34),
        ItemKind::Battery => Color::srgb(0.36, 0.80, 0.88),
        ItemKind::PowerCell => Color::srgb(0.44, 0.92, 0.98),
        ItemKind::CrushedIronOre => Color::srgb(0.84, 0.52, 0.36),
        ItemKind::CrushedCopperOre => Color::srgb(0.98, 0.60, 0.26),
        ItemKind::IronRod => Color::srgb(0.82, 0.84, 0.88),
        ItemKind::ElectricMotor => Color::srgb(0.44, 0.66, 0.90),
        ItemKind::Biomass => Color::srgb(0.50, 0.78, 0.30),
        ItemKind::Quartz => Color::srgb(0.94, 0.92, 1.00),
        ItemKind::Limestone => Color::srgb(0.92, 0.86, 0.70),
        ItemKind::Clay => Color::srgb(0.80, 0.66, 0.56),
        ItemKind::Bauxite => Color::srgb(0.92, 0.42, 0.34),
        ItemKind::Cassiterite => Color::srgb(0.62, 0.48, 0.38),
        ItemKind::RockSalt => Color::srgb(1.00, 0.82, 0.80),
        ItemKind::FlakeGraphite => Color::srgb(0.56, 0.60, 0.70),
        ItemKind::Magnesite => Color::srgb(0.84, 0.96, 0.82),
        _ => {
            let [r, g, b] = kind.generated_rgb();
            // Remonte légèrement la luminosité pour rester lisible sur fond sombre.
            Color::srgb(
                (r * 1.18).min(1.0),
                (g * 1.18).min(1.0),
                (b * 1.18).min(1.0),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn every_building_tool_and_item_shape_has_an_embedded_png() {
        for kind in BuildingKind::ALL {
            let (_, _, bytes) = EMBEDDED_BUILDING_ICONS
                .iter()
                .find(|(k, _, _)| *k == kind)
                .unwrap_or_else(|| panic!("{kind:?} : icône manquante"));
            assert!(bytes.starts_with(PNG_MAGIC), "{kind:?} : PNG invalide");
        }
        for (path, bytes) in EMBEDDED_TOOL_ICONS {
            assert!(bytes.starts_with(PNG_MAGIC), "{path} : PNG invalide");
        }
        for shape in ItemShape::ALL {
            let (_, _, bytes) = EMBEDDED_ITEM_ICONS
                .iter()
                .find(|(s, _, _)| *s == shape)
                .unwrap_or_else(|| panic!("{shape:?} : icône manquante"));
            assert!(bytes.starts_with(PNG_MAGIC), "{shape:?} : PNG invalide");
        }
    }
}
