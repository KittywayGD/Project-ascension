//! Forme brute des deux fichiers JSON, telle que serde la lit.
//!
//! Les objets du catalogue refusent les champs inconnus : une faute de frappe dans une clé
//! (`duraton_ticks`) arrête le chargement au lieu d'être ignorée en silence. Seuls les textes
//! de règles (`conventions`, `rules`) acceptent librement de nouvelles clés.
//!
//! Les quantités sont des entiers non signés : une valeur négative est refusée par serde,
//! une valeur nulle par la validation.

// Miroir complet des fichiers : serde lit tous les champs (et refuse les inconnus), même ceux
// que le jeu n'exploite pas encore (textes, références, paramètres des mécaniques à venir).
#![allow(dead_code)]

use std::collections::BTreeMap;

use serde::Deserialize;

/// Quantités par identifiant d'objet (`{"IronPlate": 8}`), **dans l'ordre du fichier** :
/// c'est l'ordre d'affichage des prix. Un objet répété est refusé.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Amounts(pub Vec<(String, u32)>);

impl Amounts {
    pub fn iter(&self) -> impl Iterator<Item = (&String, &u32)> {
        self.0.iter().map(|(id, amount)| (id, amount))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> Deserialize<'de> for Amounts {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Amounts;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "des quantités par objet")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Amounts, A::Error> {
                let mut out: Vec<(String, u32)> = Vec::new();
                while let Some((id, amount)) = map.next_entry::<String, u32>()? {
                    if out.iter().any(|(seen, _)| *seen == id) {
                        return Err(serde::de::Error::custom(format!(
                            "objet « {id} » en double"
                        )));
                    }
                    out.push((id, amount));
                }
                Ok(Amounts(out))
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

// ---------------------------------------------------------------------------
// recipes.json
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipesFile {
    pub conventions: Conventions,
    pub raw_materials: Vec<RawMaterial>,
    pub fluids_and_chemicals: Vec<Fluid>,
    pub components: Vec<Component>,
    pub recipes: Vec<Recipe>,
    pub buildings: Vec<Building>,
    pub mining_platform: MiningPlatform,
    pub stargate: Stargate,
    pub industrial_references: Vec<Reference>,
}

#[derive(Debug, Deserialize)]
pub struct Conventions {
    pub schema_version: u32,
    pub tick_rate_hz: u32,
    pub starting_inventory: Amounts,
    pub starting_world: String,
    pub processing_world: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawMaterial {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub world: String,
    pub source: String,
    pub site: String,
    pub unit: String,
    pub transport: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fluid {
    pub item: String,
    pub name: String,
    pub origin: String,
    pub phase: String,
    pub unit: String,
    pub transport: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub item: String,
    pub amount: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub machine: String,
    pub duration_ticks: u32,
    pub origin: String,
    pub inputs: Vec<Stack>,
    #[serde(default)]
    pub reusable_tool: Option<Amounts>,
    pub output: Stack,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub role: String,
    pub construction_cost: Amounts,
    #[serde(default)]
    pub active_power_w: Option<u64>,
    #[serde(default)]
    pub solid_inputs: Option<u32>,
    #[serde(default)]
    pub pipe_inputs: Option<u32>,
    #[serde(default)]
    pub tool_slots: Option<u32>,
    #[serde(default)]
    pub generation_w: Option<u64>,
    #[serde(default)]
    pub fuel: Option<String>,
    #[serde(default)]
    pub fuel_energy_j: Option<u64>,
    #[serde(default)]
    pub normal_units_per_min: Option<u32>,
    #[serde(default)]
    pub litres_per_min: Option<u32>,
    #[serde(default)]
    pub normal_cubic_metres_per_min: Option<u32>,
    #[serde(default)]
    pub scan_ticks: Option<u32>,
    #[serde(default)]
    pub radius_m: Option<u32>,
    #[serde(default)]
    pub capacity_j: Option<u64>,
    #[serde(default)]
    pub charge_limit_w: Option<u64>,
    #[serde(default)]
    pub discharge_limit_w: Option<u64>,
    #[serde(default)]
    pub segment_length_m: Option<u32>,
    #[serde(default)]
    pub capacity_units: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MiningPlatform {
    pub building: String,
    pub world: String,
    pub vehicle: String,
    pub refuel_arm: String,
    pub base_range_units: u32,
    pub cargo_unload_units_per_min: u32,
    pub mission_clock: String,
    pub consume_round_trip_at_departure: bool,
    pub repeat_when: String,
    pub tiers: Vec<PlatformTier>,
    pub equipment: Vec<Equipment>,
    pub routes: Vec<Route>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformTier {
    pub tier: u32,
    pub mode: String,
    pub berths: u32,
    pub upgrade_cost: Amounts,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equipment {
    pub item: String,
    pub slot: String,
    #[serde(default)]
    pub cargo_units: Option<u32>,
    #[serde(default)]
    pub capacity_l: Option<u32>,
    #[serde(default)]
    pub range_units: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub id: String,
    pub name: String,
    pub min_platform_tier: u32,
    pub required_range_units: u32,
    pub reference_loadout: BTreeMap<String, String>,
    pub compatible_drills: Vec<String>,
    pub cargo: String,
    pub first_refining_recipe: String,
    pub refined_material: String,
    pub first_equipment_use: String,
    pub round_trip_consumables: Amounts,
    pub mining_s_per_unit: u32,
    pub yield_examples: Vec<YieldExample>,
    pub processing_recipes_on_island: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YieldExample {
    pub hold: String,
    pub cargo_units: u32,
    pub outbound_s: u32,
    pub mining_s: u32,
    pub return_s: u32,
    pub unload_s: u32,
    pub cycle_s: u32,
    pub average_units_per_hour: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stargate {
    pub building: String,
    pub world: String,
    pub visible_from: String,
    pub completion_event: String,
    pub stages: Vec<StargateStage>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StargateStage {
    pub id: String,
    pub action: String,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub building: Option<String>,
    #[serde(default)]
    pub sockets: Vec<Socket>,
    #[serde(default)]
    pub delivery: Amounts,
    #[serde(default)]
    pub material_origins: BTreeMap<String, String>,
    #[serde(default)]
    pub energy_j: Option<u64>,
    #[serde(default)]
    pub max_input_w: Option<u64>,
    #[serde(default)]
    pub preserve_on_outage: Option<bool>,
    #[serde(default)]
    pub once: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Socket {
    pub socket: u32,
    pub delivery: Amounts,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub topic: String,
    pub publisher: String,
    pub url: String,
}

// ---------------------------------------------------------------------------
// technologies.json
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechnologiesFile {
    pub schema_version: u32,
    pub name: String,
    pub catalog: String,
    pub rules: BTreeMap<String, String>,
    pub chapters: Vec<Chapter>,
    pub victory: Victory,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chapter {
    pub tier: u32,
    pub world: String,
    pub name: String,
    pub opens_when: OpensWhen,
    pub objective: String,
    pub technologies: Vec<Technology>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpensWhen {
    pub event: String,
    #[serde(default)]
    pub route: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Technology {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub granted_at_start: bool,
    #[serde(default)]
    pub optional: bool,
    pub requires: Requires,
    pub unlocks: Unlocks,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requires {
    pub technologies: Vec<String>,
    pub hub_deliveries: Amounts,
    #[serde(default)]
    pub first_returns: Vec<String>,
}

/// Plan accordé, avec le nom affiché dans l'arbre (doit égaler celui du catalogue).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unlocks {
    #[serde(default)]
    pub buildings: Vec<NamedRef>,
    #[serde(default)]
    pub recipes: Vec<NamedRef>,
    #[serde(default)]
    pub modules: Vec<NamedRef>,
    #[serde(default)]
    pub features: Vec<NamedRef>,
    #[serde(default)]
    pub construction_tools: Vec<NamedRef>,
    #[serde(default)]
    pub routes: Vec<NamedRef>,
    #[serde(default)]
    pub platform_tiers: Vec<u32>,
    #[serde(default)]
    pub stargate_stages: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Victory {
    pub world: String,
    pub building: String,
    pub completion_event: String,
}
