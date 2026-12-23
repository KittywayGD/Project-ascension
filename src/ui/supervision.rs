//! Terminal de supervision de l'usine (touche `P`, docs/genesis.md §8).
//!
//! Agrège en temps réel :
//! - le **bilan des ressources** (production réelle/min, capacité théorique/min,
//!   consommation/min, solde/min, stock coffres + inventaire) — sans jamais compter les
//!   transferts sur tapis ;
//! - le **diagnostic des machines** (actives, sans courant, manque d'entrée, sortie pleine,
//!   sans recette, éteintes) avec localisation directe sur la carte ;
//! - le **bilan électrique et fluides** (réseaux, charge, satisfaction, charge et autonomie
//!   des accumulateurs, débits et stocks de fluides).

use std::collections::BTreeMap;

use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};

use super::encyclopedia::{EncyclopediaState, HoveredItem, ViewTab};
use super::icons::UiIcons;
use super::map::MapView;
use super::theme::*;
use super::{OpenMenu, RebuildMenu, Scrollable, capitalize, spawn_hints, text};
use crate::inventory::{Inventory, ItemKind};
use crate::simulation::Simulation;
use crate::simulation::clock::TICK_RATE_HZ;
use crate::simulation::fluids::FluidKind;
use crate::simulation::generators::fuel_value_j;
use crate::simulation::production::{MachineState, Product};
use crate::simulation::sim_world::{BuildingId, BuildingKind, Machine, SimWorld};

/// Onglet affiché dans le terminal de supervision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SupervisionTab {
    #[default]
    Resources,
    Machines,
    EnergyFluids,
}

#[derive(Resource, Debug, Default)]
pub(super) struct SupervisionState {
    pub tab: SupervisionTab,
}

/// Ligne agrégée pour une ressource solide (jamais de comptage par transfert de tapis).
#[derive(Debug, Clone, Default)]
pub(super) struct ResourceRow {
    pub production_per_min: f32,
    pub capacity_per_min: f32,
    pub consumption_per_min: f32,
    pub stock_chests: u64,
    pub stock_player: u64,
}

impl ResourceRow {
    pub fn balance_per_min(&self) -> f32 {
        self.production_per_min - self.consumption_per_min
    }

    pub fn total_stock(&self) -> u64 {
        self.stock_chests + self.stock_player
    }
}

/// Ligne agrégée pour un fluide.
#[derive(Debug, Clone, Default)]
pub(super) struct FluidRow {
    pub production_per_min: f32,
    pub consumption_per_min: f32,
    pub stored: u64,
    pub capacity: u64,
}

/// Résumé d'un réseau électrique (production, demande, accumulateurs).
#[derive(Debug, Clone)]
pub(super) struct NetworkSummary {
    pub index: usize,
    pub members: usize,
    pub produced_w: u64,
    pub demanded_w: u64,
    pub satisfaction_pct: u32,
    pub battery_stored_j: u64,
    pub battery_capacity_j: u64,
    pub battery_flow_w: i64,
}

impl NetworkSummary {
    /// Autonomie restante (s) en décharge, ou temps de charge complète (s) en charge.
    pub fn battery_eta_label(&self) -> String {
        if self.battery_capacity_j == 0 {
            return "Aucun accumulateur".into();
        }
        let pct = (self.battery_stored_j as f64 / self.battery_capacity_j as f64 * 100.0).round() as u32;
        let stored_mj = self.battery_stored_j as f64 / 1_000_000.0;
        let cap_mj = self.battery_capacity_j as f64 / 1_000_000.0;
        if self.battery_flow_w < 0 {
            let drain = (-self.battery_flow_w) as u64;
            let secs = self.battery_stored_j / drain.max(1);
            format!(
                "{stored_mj:.1}/{cap_mj:.1} MJ ({pct} %) · décharge −{} kW · autonomie {}",
                drain / 1000,
                format_eta(secs)
            )
        } else if self.battery_flow_w > 0 {
            let charge = self.battery_flow_w as u64;
            let rem = self.battery_capacity_j.saturating_sub(self.battery_stored_j);
            let secs = rem / charge.max(1);
            format!(
                "{stored_mj:.1}/{cap_mj:.1} MJ ({pct} %) · charge +{} kW · plein dans {}",
                charge / 1000,
                format_eta(secs)
            )
        } else {
            format!("{stored_mj:.1}/{cap_mj:.1} MJ ({pct} %) · stable")
        }
    }
}

/// Machine arrêtée, bloquée ou en panne à afficher dans les diagnostics.
#[derive(Debug, Clone)]
pub(super) struct MachineIssue {
    pub id: BuildingId,
    pub kind: BuildingKind,
    pub state: MachineState,
    pub x: f32,
    pub z: f32,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct StateCounts {
    pub active: usize,
    pub no_power: usize,
    pub waiting_input: usize,
    pub output_full: usize,
    pub no_recipe: usize,
    pub off: usize,
}

/// Instantané complet calculé depuis `SimWorld` et l'inventaire du joueur.
#[derive(Debug, Clone, Default)]
pub(super) struct FactoryReport {
    pub resources: BTreeMap<ItemKind, ResourceRow>,
    pub fluids: BTreeMap<FluidKind, FluidRow>,
    pub networks: Vec<NetworkSummary>,
    pub counts: StateCounts,
    pub issues: Vec<MachineIssue>,
    pub total_buildings: usize,
}

impl FactoryReport {
    pub fn collect(world: &SimWorld, player_inventory: &Inventory) -> Self {
        let mut report = Self::default();
        let grid = world.grid();

        for (id, b) in world.buildings() {
            report.total_buildings += 1;
            let stats = world.stats_of(id);
            let sat = grid.satisfaction_of(id) as f32 / 1000.0;

            if let Some(state) = b.machine.state() {
                match state {
                    MachineState::Active => report.counts.active += 1,
                    MachineState::NoPower => report.counts.no_power += 1,
                    MachineState::WaitingInput => report.counts.waiting_input += 1,
                    MachineState::OutputFull => report.counts.output_full += 1,
                    MachineState::NoRecipe => report.counts.no_recipe += 1,
                    MachineState::Off => report.counts.off += 1,
                }
                if state != MachineState::Active {
                    report.issues.push(MachineIssue {
                        id,
                        kind: b.machine.kind(),
                        state,
                        x: b.x,
                        z: b.z,
                        detail: machine_detail(&b.machine),
                    });
                }
            }

            match &b.machine {
                Machine::Extractor(e) => {
                    let kind = e.output().kind();
                    let cap = e.rate_per_min() as f32 * (stats.speed_percent as f32 / 100.0);
                    let row = report.resources.entry(kind).or_default();
                    if e.enabled {
                        row.capacity_per_min += cap;
                    }
                    if e.state() == MachineState::Active {
                        row.production_per_min += cap * sat;
                    }
                }
                Machine::Furnace(f) => {
                    if let Some(recipe) = f.recipe() {
                        let cycles_per_min =
                            60.0 * TICK_RATE_HZ as f32 / recipe.duration_ticks.max(1) as f32
                                * (stats.speed_percent as f32 / 100.0);
                        if f.enabled {
                            report
                                .resources
                                .entry(recipe.output)
                                .or_default()
                                .capacity_per_min += cycles_per_min;
                        }
                        if f.state() == MachineState::Active {
                            let actual = cycles_per_min * sat;
                            report
                                .resources
                                .entry(recipe.output)
                                .or_default()
                                .production_per_min += actual;
                            report
                                .resources
                                .entry(recipe.input)
                                .or_default()
                                .consumption_per_min += actual;
                        }
                    }
                }
                Machine::Crafter(a) => {
                    if let Some(recipe) = a.recipe() {
                        let cycles_per_min =
                            60.0 * TICK_RATE_HZ as f32 / recipe.duration_ticks().max(1) as f32
                                * (stats.speed_percent as f32 / 100.0);
                        let active = a.state() == MachineState::Active;
                        let actual = if active { cycles_per_min * sat } else { 0.0 };
                        match recipe.output() {
                            Product::Item(out, qty) => {
                                let row = report.resources.entry(out).or_default();
                                if a.enabled {
                                    row.capacity_per_min += cycles_per_min * qty as f32;
                                }
                                if active {
                                    row.production_per_min += actual * qty as f32;
                                }
                            }
                            Product::Fluid(fl, qty) => {
                                if active {
                                    report.fluids.entry(fl).or_default().production_per_min +=
                                        actual * qty as f32;
                                }
                            }
                        }
                        if active {
                            for &(inp, qty) in recipe.inputs() {
                                report
                                    .resources
                                    .entry(inp)
                                    .or_default()
                                    .consumption_per_min += actual * qty as f32;
                            }
                            for &(fl, qty) in recipe.fluid_inputs() {
                                report.fluids.entry(fl).or_default().consumption_per_min +=
                                    actual * qty as f32;
                            }
                        }
                    }
                }
                Machine::FuelGenerator(g) => {
                    if g.state() == MachineState::Active {
                        let fuel = g.kind().fuel();
                        if let Some(energy_j) = fuel_value_j(fuel) {
                            let load_frac = grid.load_of(id) as f32 / 1000.0;
                            let per_min =
                                (g.kind().power_w() as f32 * load_frac * 60.0) / energy_j as f32;
                            report
                                .resources
                                .entry(fuel)
                                .or_default()
                                .consumption_per_min += per_min;
                        }
                    }
                }
                Machine::Storage(inv) => {
                    for stack in inv.slots().iter().flatten() {
                        report.resources.entry(stack.kind).or_default().stock_chests +=
                            u64::from(stack.count);
                    }
                }
                Machine::FluidSource(src) => {
                    let fl = src.kind().fluid();
                    let row = report.fluids.entry(fl).or_default();
                    if src.state() == MachineState::Active {
                        row.production_per_min += src.kind().rate_per_min() as f32 * sat;
                    }
                    row.stored += u64::from(src.tank().amount());
                    row.capacity += u64::from(src.tank().capacity());
                }
                Machine::Reservoir(tank) => {
                    if let Some(fl) = tank.kind() {
                        let row = report.fluids.entry(fl).or_default();
                        row.stored += u64::from(tank.amount());
                        row.capacity += u64::from(tank.capacity());
                    }
                }
                _ => {}
            }
        }

        for stack in player_inventory.slots().iter().flatten() {
            report.resources.entry(stack.kind).or_default().stock_player += u64::from(stack.count);
        }

        // Réseaux électriques (uniquement ceux contenant au moins un producteur, consommateur ou accu).
        for (idx, net) in grid.networks().iter().enumerate() {
            if net.produced_w == 0 && net.demanded_w == 0 && net.battery_capacity_j == 0 {
                continue;
            }
            report.networks.push(NetworkSummary {
                index: idx + 1,
                members: net.members.len(),
                produced_w: net.produced_w,
                demanded_w: net.demanded_w,
                satisfaction_pct: net.satisfaction / 10,
                battery_stored_j: net.battery_stored_j,
                battery_capacity_j: net.battery_capacity_j,
                battery_flow_w: net.battery_flow_w,
            });
        }

        // Trie les diagnostics par gravité (Sans courant > Sortie pleine > Manque d'entrée > Sans recette > Éteint).
        report.issues.sort_by_key(|i| match i.state {
            MachineState::NoPower => 0,
            MachineState::OutputFull => 1,
            MachineState::WaitingInput => 2,
            MachineState::NoRecipe => 3,
            MachineState::Off => 4,
            MachineState::Active => 5,
        });

        report
    }
}

fn machine_detail(machine: &Machine) -> String {
    match machine {
        Machine::Extractor(e) => format!("Gisement : {}", e.output().kind().name()),
        Machine::Furnace(f) => f
            .recipe()
            .map_or_else(|| "En attente de minerai".into(), |r| capitalize(r.output.name())),
        Machine::Crafter(a) => a
            .recipe()
            .map_or_else(|| "Aucune recette choisie".into(), |r| r.name().to_string()),
        Machine::FuelGenerator(g) => format!("Combustible : {}", g.kind().fuel().name()),
        Machine::FluidSource(f) => format!("Fluide : {}", f.kind().fluid().name()),
        Machine::SurveyStation(_) => "Prospection radar".into(),
        Machine::AccumulatorBank(a) => a.state().name().to_string(),
        _ => String::new(),
    }
}

fn format_eta(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min {:02} s", seconds / 60, seconds % 60)
    } else {
        format!("{} h {:02} min", seconds / 3600, (seconds % 3600) / 60)
    }
}

fn issue_color(state: MachineState) -> Color {
    match state {
        MachineState::Active => OK,
        MachineState::NoPower => LOCKED_TEXT,
        MachineState::WaitingInput | MachineState::OutputFull | MachineState::NoRecipe => ACCENT,
        MachineState::Off => MUTED,
    }
}

// --- Interface du terminal de supervision ----------------------------------------------

#[derive(Component, Clone, Copy)]
enum SupAction {
    SetTab(SupervisionTab),
    InspectItem(ItemKind),
    LocateOnMap(f32, f32),
}

fn on_sup_action(
    activate: On<Activate>,
    buttons: Query<&SupAction>,
    mut state: ResMut<SupervisionState>,
    mut enc: ResMut<EncyclopediaState>,
    mut map_view: ResMut<MapView>,
    mut menu: ResMut<OpenMenu>,
    mut rebuild: ResMut<RebuildMenu>,
) {
    let Ok(&action) = buttons.get(activate.entity) else {
        return;
    };
    match action {
        SupAction::SetTab(tab) => {
            if state.tab != tab {
                state.tab = tab;
                rebuild.0 = true;
            }
        }
        SupAction::InspectItem(kind) => {
            enc.open_item(OpenMenu::Supervision, kind, ViewTab::Production);
            *menu = OpenMenu::Encyclopedia;
            rebuild.0 = true;
        }
        SupAction::LocateOnMap(x, z) => {
            map_view.focus_on(x, z);
            *menu = OpenMenu::Map;
            rebuild.0 = true;
        }
    }
}

fn sup_button(parent: &mut ChildSpawnerCommands, action: SupAction, label: &str, selected: bool) {
    parent
        .spawn((
            action,
            Button,
            Hovered::default(),
            Node {
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(if selected { SELECTED_BG } else { BUTTON_IDLE }),
            BorderColor::all(if selected { ACCENT } else { SLOT_BORDER }),
        ))
        .observe(on_sup_action)
        .with_child((text(label, FONT_BODY, Color::WHITE), Pickable::IGNORE));
}

fn kpi_pill(parent: &mut ChildSpawnerCommands, label: &str, value: String, color: Color) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_children(|pill| {
            pill.spawn(text(label, FONT_SMALL, MUTED));
            pill.spawn(text(value, FONT_HEAD, color));
        });
}

pub(super) fn spawn(
    panel: &mut ChildSpawnerCommands,
    state: &SupervisionState,
    sim: &Simulation,
    inventory: &Inventory,
    icons: &UiIcons,
) {
    let report = FactoryReport::collect(&sim.world, inventory);
    let total_prod_kw: u64 = report.networks.iter().map(|n| n.produced_w).sum::<u64>() / 1000;
    let total_dem_kw: u64 = report.networks.iter().map(|n| n.demanded_w).sum::<u64>() / 1000;
    let alerts = report.counts.no_power + report.counts.output_full + report.counts.waiting_input;

    // En-tête + indicateurs clés.
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|header| {
            header.spawn(text("Terminal de supervision", FONT_TITLE, Color::WHITE));
            header.spawn(text(
                format!(
                    "{} bâtiments · {} actifs · {} en alerte",
                    report.total_buildings, report.counts.active, alerts
                ),
                FONT_SMALL,
                if alerts > 0 { ACCENT } else { OK },
            ));
        });

    // Bandeau KPI synthétique.
    panel
        .spawn(Node {
            column_gap: Val::Px(8.0),
            flex_wrap: FlexWrap::Wrap,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|bar| {
            kpi_pill(
                bar,
                "ÉNERGIE",
                format!("{total_prod_kw} / {total_dem_kw} kW"),
                if total_prod_kw >= total_dem_kw {
                    OK
                } else {
                    LOCKED_TEXT
                },
            );
            kpi_pill(bar, "ACTIVES", report.counts.active.to_string(), OK);
            kpi_pill(
                bar,
                "SANS COURANT",
                report.counts.no_power.to_string(),
                if report.counts.no_power > 0 {
                    LOCKED_TEXT
                } else {
                    MUTED
                },
            );
            kpi_pill(
                bar,
                "ENTRÉE / SORTIE",
                format!(
                    "{} att. · {} sat.",
                    report.counts.waiting_input, report.counts.output_full
                ),
                if report.counts.waiting_input + report.counts.output_full > 0 {
                    ACCENT
                } else {
                    MUTED
                },
            );
            kpi_pill(
                bar,
                "LIVRÉ AU HUB",
                sim.world.deliveries().grand_total().to_string(),
                PRICE_TEXT,
            );
        });

    // Onglets.
    panel
        .spawn(Node {
            column_gap: Val::Px(8.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|tabs| {
            sup_button(
                tabs,
                SupAction::SetTab(SupervisionTab::Resources),
                &format!("Ressources ({})", report.resources.len()),
                state.tab == SupervisionTab::Resources,
            );
            sup_button(
                tabs,
                SupAction::SetTab(SupervisionTab::Machines),
                &format!("Machines & pannes ({})", report.issues.len()),
                state.tab == SupervisionTab::Machines,
            );
            sup_button(
                tabs,
                SupAction::SetTab(SupervisionTab::EnergyFluids),
                &format!(
                    "Énergie ({}) & fluides ({})",
                    report.networks.len(),
                    report.fluids.len()
                ),
                state.tab == SupervisionTab::EnergyFluids,
            );
        });

    // Contenu principal défilable.
    panel
        .spawn((
            Scrollable,
            Node {
                flex_grow: 1.0,
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                overflow: Overflow::scroll_y(),
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(SLOT_EMPTY),
            BorderColor::all(PANEL_EDGE),
        ))
        .with_children(|body| match state.tab {
            SupervisionTab::Resources => spawn_resources_table(body, &report, icons),
            SupervisionTab::Machines => spawn_machines_tab(body, &report, icons),
            SupervisionTab::EnergyFluids => spawn_energy_fluids_tab(body, &report, icons),
        });

    spawn_hints(
        panel,
        &[
            ("Clic ressource", "voir dans l'encyclopédie"),
            ("Localiser", "ouvrir la carte sur la machine"),
            ("P / Échap", "fermer"),
        ],
    );
}

fn spawn_resources_table(
    body: &mut ChildSpawnerCommands,
    report: &FactoryReport,
    icons: &UiIcons,
) {
    if report.resources.is_empty() {
        body.spawn(text(
            "Aucune production ni stock pour l'instant : pose un extracteur ou un four.",
            FONT_BODY,
            MUTED,
        ));
        return;
    }
    // En-tête de colonnes.
    body.spawn(Node {
        column_gap: Val::Px(10.0),
        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|hdr| {
        hdr.spawn((
            text("RESSOURCE", FONT_SMALL, ACCENT),
            Node {
                flex_grow: 1.0,
                ..default()
            },
        ));
        for col in ["PROD /MIN", "CAP. /MIN", "CONSO /MIN", "SOLDE /MIN", "STOCK"] {
            hdr.spawn((
                text(col, FONT_SMALL, ACCENT),
                Node {
                    width: Val::Px(96.0),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                },
            ));
        }
    });

    // Trie : ressources en mouvement (déficit ou production) d'abord, puis par stock décroissant.
    let mut rows: Vec<(ItemKind, &ResourceRow)> =
        report.resources.iter().map(|(&k, r)| (k, r)).collect();
    rows.sort_by(|(ka, a), (kb, b)| {
        let act_a = a.production_per_min + a.consumption_per_min + a.capacity_per_min;
        let act_b = b.production_per_min + b.consumption_per_min + b.capacity_per_min;
        act_b
            .total_cmp(&act_a)
            .then_with(|| b.total_stock().cmp(&a.total_stock()))
            .then_with(|| ka.name().cmp(kb.name()))
    });

    for (kind, r) in rows {
        let (img, tint) = icons.item(kind);
        let bal = r.balance_per_min();
        let (bal_str, bal_color) = if bal > 0.05 {
            (format!("+{bal:.1}"), OK)
        } else if bal < -0.05 {
            (format!("−{:.1}", -bal), LOCKED_TEXT)
        } else {
            ("0.0".into(), MUTED)
        };
        body.spawn((
            SupAction::InspectItem(kind),
            HoveredItem(kind),
            Button,
            Hovered::default(),
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(SLOT_BORDER),
        ))
        .observe(on_sup_action)
        .with_children(|row| {
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|name_box| {
                name_box.spawn((
                    ImageNode::new(img).with_color(tint),
                    Node {
                        width: Val::Px(24.0),
                        height: Val::Px(24.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                name_box.spawn((text(capitalize(kind.name()), FONT_BODY, Color::WHITE), Pickable::IGNORE));
            });

            for (val, col) in [
                (format!("{:.1}", r.production_per_min), Color::WHITE),
                (format!("{:.1}", r.capacity_per_min), MUTED),
                (format!("{:.1}", r.consumption_per_min), PRICE_TEXT),
                (bal_str, bal_color),
                (r.total_stock().to_string(), Color::WHITE),
            ] {
                row.spawn((
                    text(val, FONT_BODY, col),
                    Node {
                        width: Val::Px(96.0),
                        justify_content: JustifyContent::FlexEnd,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
    }
}

fn spawn_machines_tab(
    body: &mut ChildSpawnerCommands,
    report: &FactoryReport,
    icons: &UiIcons,
) {
    if report.issues.is_empty() {
        body.spawn(text(
            "Toutes les machines de l'usine tournent normalement !",
            FONT_BODY,
            OK,
        ));
        return;
    }
    for issue in &report.issues {
        body.spawn((
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_children(|row| {
            row.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|left| {
                left.spawn((
                    ImageNode::new(icons.building(issue.kind)),
                    Node {
                        width: Val::Px(30.0),
                        height: Val::Px(30.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                left.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(1.0),
                    ..default()
                })
                .with_children(|meta| {
                    meta.spawn(text(
                        format!(
                            "{} #{} · ({:.0}, {:.0})",
                            capitalize(issue.kind.name()),
                            issue.id.0,
                            issue.x,
                            issue.z
                        ),
                        FONT_BODY,
                        Color::WHITE,
                    ));
                    meta.spawn(text(
                        format!("{} — {}", capitalize(issue.state.name()), issue.detail),
                        FONT_SMALL,
                        issue_color(issue.state),
                    ));
                });
            });
            sup_button(
                row,
                SupAction::LocateOnMap(issue.x, issue.z),
                "Localiser",
                false,
            );
        });
    }
}

fn spawn_energy_fluids_tab(
    body: &mut ChildSpawnerCommands,
    report: &FactoryReport,
    icons: &UiIcons,
) {
    body.spawn(text("RÉSEAUX ÉLECTRIQUES & ACCUMULATEURS", FONT_SMALL, ACCENT));
    if report.networks.is_empty() {
        body.spawn(text("Aucun réseau électrique actif.", FONT_BODY, MUTED));
    }
    for net in &report.networks {
        let ok = net.satisfaction_pct >= 100;
        body.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(if ok { PANEL_EDGE } else { LOCKED_TEXT }),
        ))
        .with_children(|card| {
            card.spawn(text(
                format!(
                    "Réseau #{} ({} nœuds) · Production {} kW · Demande {} kW · Satisfaction {} %",
                    net.index,
                    net.members,
                    net.produced_w / 1000,
                    net.demanded_w / 1000,
                    net.satisfaction_pct
                ),
                FONT_BODY,
                if ok { Color::WHITE } else { LOCKED_TEXT },
            ));
            card.spawn(text(
                format!("Accumulateurs : {}", net.battery_eta_label()),
                FONT_SMALL,
                MUTED,
            ));
        });
    }

    body.spawn(text("FLUIDES (DÉBITS & RÉSERVOIRS)", FONT_SMALL, ACCENT));
    if report.fluids.is_empty() {
        body.spawn(text("Aucun réseau de fluides actif.", FONT_BODY, MUTED));
    }
    let canister = icons.item_shape(crate::building::ItemShape::Canister);
    for (&fluid, f) in &report.fluids {
        let [r, g, b] = fluid.rgb();
        let bal = f.production_per_min - f.consumption_per_min;
        let bal_color = if bal < -0.05 { LOCKED_TEXT } else { OK };
        body.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_children(|row| {
            row.spawn((
                ImageNode::new(canister.clone()).with_color(Color::srgb(r, g, b)),
                Node {
                    width: Val::Px(24.0),
                    height: Val::Px(24.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            row.spawn(text(
                format!(
                    "{} · +{:.1} / −{:.1} {}/min · stock {}/{} {}",
                    capitalize(fluid.name()),
                    f.production_per_min,
                    f.consumption_per_min,
                    fluid.unit(),
                    f.stored,
                    f.capacity,
                    fluid.unit()
                ),
                FONT_BODY,
                bal_color,
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::deposits::{Deposit, DepositId, Purity, ResourceKind};

    #[test]
    fn supervision_report_counts_production_and_consumption_without_belt_double_counting() {
        let mut world = SimWorld::default();
        let _gen = world.add_building(BuildingKind::Generator, 0.0, 0.0).unwrap();
        let _pole = world.add_building(BuildingKind::Pole, 6.0, 2.0).unwrap();
        let dep = Deposit {
            id: DepositId(1),
            kind: ResourceKind::Copper,
            purity: Purity::Normal,
            x: 6.0,
            z: 0.0,
            radius: 3.0,
        };
        let ext = world.add_extractor(&dep);
        let furnace = world.add_building(BuildingKind::Furnace, 12.0, 0.0).unwrap();
        let chest = world.add_building(BuildingKind::Storage, 18.0, 0.0).unwrap();
        world.add_conveyor(ext, 0, furnace, 0, 4.0).unwrap();
        world.add_conveyor(furnace, 0, chest, 0, 4.0).unwrap();

        // Charge du minerai dans le four pour qu'il soit actif au même tick que l'extracteur.
        world
            .furnace_mut(furnace)
            .unwrap()
            .insert(ItemKind::CopperOre, 10);
        for _ in 0..5 {
            world.step();
        }

        let inv = Inventory::new(9);
        let report = FactoryReport::collect(&world, &inv);
        let ore = &report.resources[&ItemKind::CopperOre];
        let plate = &report.resources[&ItemKind::CopperPlate];

        // Extracteur normal = 30/min ; four = 30/min (1 plaque / 2 s) → solde minerai = 0,
        // plaques = +30/min, les convoyeurs ne doublent jamais ces chiffres.
        assert!((ore.production_per_min - 30.0).abs() < 0.5);
        assert!((ore.consumption_per_min - 30.0).abs() < 0.5);
        assert!(ore.balance_per_min().abs() < 0.5);
        assert!((plate.production_per_min - 30.0).abs() < 0.5);
    }
}
