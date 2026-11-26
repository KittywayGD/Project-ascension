//! Générateurs à combustible : brûleur à biomasse et centrale à charbon, en Rust pur.
//!
//! Un générateur **offre** sa puissance au réseau tant qu'il a du combustible, mais ne
//! brûle que ce que le réseau consomme vraiment : chaque tick, il dépense
//! `puissance × charge` (la charge, en millièmes, est la part de l'offre du réseau qui est
//! demandée). Sans machine qui travaille, le combustible ne s'use pas.
//!
//! Le combustible est compté en joules entiers : une unité entamée garde son reste
//! (`burning_j`) d'un tick à l'autre et au fil des sauvegardes.

use super::clock::TICK_RATE_HZ;
use super::production::{FULL_POWER, MachineState};
use crate::inventory::{Inventory, ItemKind, MachineSlot};
use serde::{Deserialize, Serialize};

/// Capacité de la réserve de combustible.
pub const FUEL_SLOT_CAPACITY: u32 = 50;
/// Puissance d'un brûleur à biomasse, en watts : de quoi faire tourner un extracteur et
/// un four.
pub const BIOMASS_BURNER_POWER_W: u64 = 80_000;
/// Puissance d'une centrale à charbon, en watts.
pub const COAL_GENERATOR_POWER_W: u64 = 200_000;

/// Énergie d'une unité de combustible, en joules (`None` si ça ne brûle pas).
pub fn fuel_value_j(kind: ItemKind) -> Option<u64> {
    match kind {
        // 20 s d'un brûleur à pleine charge.
        ItemKind::Biomass => Some(1_600_000),
        // 20 s d'une centrale à pleine charge.
        ItemKind::Coal => Some(4_000_000),
        _ => None,
    }
}

/// Type de générateur à combustible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeneratorKind {
    /// Brûle la biomasse récoltée sur la végétation. Le tout premier générateur.
    Biomass,
    /// Brûle du charbon et pompe son eau sur place : se pose au bord de l'eau.
    Coal,
}

impl GeneratorKind {
    pub fn power_w(self) -> u64 {
        match self {
            GeneratorKind::Biomass => BIOMASS_BURNER_POWER_W,
            GeneratorKind::Coal => COAL_GENERATOR_POWER_W,
        }
    }

    /// Le seul combustible accepté.
    pub fn fuel(self) -> ItemKind {
        match self {
            GeneratorKind::Biomass => ItemKind::Biomass,
            GeneratorKind::Coal => ItemKind::Coal,
        }
    }
}

/// Générateur à combustible.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FuelGenerator {
    kind: GeneratorKind,
    pub enabled: bool,
    fuel: MachineSlot,
    /// Énergie restante de l'unité en cours de combustion, en joules.
    burning_j: u64,
    /// Puissance réellement fournie au dernier tick, en watts (affichage).
    output_w: u64,
    state: MachineState,
    /// Unités de combustible entamées depuis la pose.
    burned_total: u64,
}

impl FuelGenerator {
    pub fn new(kind: GeneratorKind) -> Self {
        Self {
            kind,
            enabled: true,
            fuel: MachineSlot::new(FUEL_SLOT_CAPACITY),
            burning_j: 0,
            output_w: 0,
            state: MachineState::WaitingInput,
            burned_total: 0,
        }
    }

    pub fn kind(&self) -> GeneratorKind {
        self.kind
    }

    pub fn fuel(&self) -> &MachineSlot {
        &self.fuel
    }

    pub fn fuel_mut(&mut self) -> &mut MachineSlot {
        &mut self.fuel
    }

    pub fn state(&self) -> MachineState {
        self.state
    }

    pub fn output_w(&self) -> u64 {
        self.output_w
    }

    pub fn burned_total(&self) -> u64 {
        self.burned_total
    }

    /// Reste de l'unité en cours, entre 0 et 1.
    pub fn burn_fraction(&self) -> f32 {
        let full = fuel_value_j(self.kind.fuel()).unwrap_or(1);
        self.burning_j as f32 / full as f32
    }

    /// Autonomie à pleine charge, en secondes (réserve comprise).
    pub fn autonomy_s(&self) -> u64 {
        let per_unit = fuel_value_j(self.kind.fuel()).unwrap_or(0);
        (self.burning_j + u64::from(self.fuel.count()) * per_unit) / self.kind.power_w()
    }

    fn has_fuel(&self) -> bool {
        self.burning_j > 0 || self.fuel.count() > 0
    }

    /// Puissance offerte au réseau ce tick, en watts.
    pub fn offer_w(&self) -> u64 {
        if self.enabled && self.has_fuel() {
            self.kind.power_w()
        } else {
            0
        }
    }

    /// Place pour ce combustible (0 si ce n'est pas le sien).
    pub fn input_space_for(&self, kind: ItemKind) -> u32 {
        if kind == self.kind.fuel() {
            self.fuel.space_for(kind)
        } else {
            0
        }
    }

    /// Ajoute du combustible ; retourne le nombre accepté.
    pub fn insert(&mut self, kind: ItemKind, amount: u32) -> u32 {
        if kind == self.kind.fuel() {
            self.fuel.insert(kind, amount)
        } else {
            0
        }
    }

    /// Charge le combustible de l'inventaire ; retourne la quantité déplacée.
    pub fn load_from(&mut self, inventory: &mut Inventory) -> u32 {
        let kind = self.kind.fuel();
        let wanted = inventory.count(kind).min(self.input_space_for(kind));
        let removed = inventory.remove(kind, wanted);
        let added = self.insert(kind, removed);
        debug_assert_eq!(removed, added, "conservation des objets");
        added
    }

    /// Avance d'un tick : `load` est la charge du réseau, en millièmes de l'offre.
    pub fn step(&mut self, load: u32) {
        self.output_w = 0;
        if !self.enabled {
            self.state = MachineState::Off;
            return;
        }
        if !self.has_fuel() {
            self.state = MachineState::WaitingInput;
            return;
        }
        self.state = MachineState::Active;
        let load = u64::from(load.min(FULL_POWER));
        let wanted_j = self.kind.power_w() * load / u64::from(FULL_POWER) / u64::from(TICK_RATE_HZ);
        let unit_j = fuel_value_j(self.kind.fuel()).expect("le combustible brûle");
        while self.burning_j < wanted_j && self.fuel.take(1) == 1 {
            self.burning_j += unit_j;
            self.burned_total += 1;
        }
        let used = wanted_j.min(self.burning_j);
        self.burning_j -= used;
        self.output_w = used * u64::from(TICK_RATE_HZ);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut FuelGenerator, ticks: u32, load: u32) {
        for _ in 0..ticks {
            g.step(load);
        }
    }

    #[test]
    fn a_biomass_unit_lasts_twenty_seconds_at_full_load() {
        let mut g = FuelGenerator::new(GeneratorKind::Biomass);
        assert_eq!(g.offer_w(), 0, "sans combustible, rien à offrir");
        assert_eq!(g.insert(ItemKind::Biomass, 2), 2);
        assert_eq!(g.offer_w(), BIOMASS_BURNER_POWER_W);
        run(&mut g, 20 * TICK_RATE_HZ, FULL_POWER);
        assert_eq!((g.burned_total(), g.fuel().count()), (1, 1));
        assert_eq!(g.output_w(), BIOMASS_BURNER_POWER_W);
        run(&mut g, 20 * TICK_RATE_HZ, FULL_POWER);
        assert_eq!((g.burned_total(), g.fuel().count()), (2, 0));
        assert_eq!(g.offer_w(), 0, "tout brûlé");
        run(&mut g, 1, FULL_POWER);
        assert_eq!(g.state(), MachineState::WaitingInput);
    }

    #[test]
    fn fuel_burns_in_proportion_to_the_load() {
        let mut g = FuelGenerator::new(GeneratorKind::Coal);
        g.insert(ItemKind::Coal, 1);
        // À quart de charge, une unité de charbon dure 4 × 20 s.
        run(&mut g, 79 * TICK_RATE_HZ, 250);
        assert!(g.offer_w() > 0);
        assert_eq!(g.output_w(), COAL_GENERATOR_POWER_W / 4);
        run(&mut g, TICK_RATE_HZ, 250);
        assert_eq!(g.offer_w(), 0);
        // Sans demande, rien ne brûle.
        g.insert(ItemKind::Coal, 1);
        run(&mut g, 600, 0);
        assert_eq!((g.fuel().count(), g.output_w()), (1, 0));
    }

    #[test]
    fn generators_only_take_their_own_fuel() {
        let mut biomass = FuelGenerator::new(GeneratorKind::Biomass);
        let mut coal = FuelGenerator::new(GeneratorKind::Coal);
        assert_eq!(biomass.insert(ItemKind::Coal, 5), 0);
        assert_eq!(coal.insert(ItemKind::Biomass, 5), 0);
        assert_eq!(coal.insert(ItemKind::Coal, 60), FUEL_SLOT_CAPACITY);
        let mut inventory = Inventory::new(3);
        inventory.add(ItemKind::Biomass, 70);
        assert_eq!(biomass.load_from(&mut inventory), FUEL_SLOT_CAPACITY);
        assert_eq!(inventory.count(ItemKind::Biomass), 20);
    }

    #[test]
    fn switched_off_generator_offers_nothing() {
        let mut g = FuelGenerator::new(GeneratorKind::Biomass);
        g.insert(ItemKind::Biomass, 3);
        g.enabled = false;
        assert_eq!(g.offer_w(), 0);
        run(&mut g, 100, FULL_POWER);
        assert_eq!((g.state(), g.fuel().count()), (MachineState::Off, 3));
    }

    #[test]
    fn a_save_keeps_the_unit_being_burnt() {
        let mut g = FuelGenerator::new(GeneratorKind::Coal);
        g.insert(ItemKind::Coal, 2);
        run(&mut g, 7 * TICK_RATE_HZ, FULL_POWER);
        let again: FuelGenerator = ron::from_str(&ron::ser::to_string(&g).unwrap()).unwrap();
        assert_eq!(again.burn_fraction(), g.burn_fraction());
        assert_eq!(again.autonomy_s(), g.autonomy_s());
        assert_eq!(
            g.autonomy_s(),
            33,
            "13 s de l'unité entamée + 20 s en réserve"
        );
    }
}
