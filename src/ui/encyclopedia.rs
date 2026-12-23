//! Encyclopédie intégrée inspirée de JEI (docs/genesis.md §5).
//!
//! Depuis n'importe quel objet (inventaire, coffre, machine, arbre technologique ou
//! recherche textuelle), permet de remonter sa chaîne de fabrication (`R`) ou de voir
//! toutes ses utilisations (`U`), d'épingler des favoris (`A`) et de revenir en arrière
//! sans perdre sa position.

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};

use super::icons::UiIcons;
use super::theme::*;
use super::{OpenMenu, RebuildMenu, Scrollable, capitalize, spawn_hints, text};
use crate::catalog;
use crate::inventory::{Inventory, ItemKind};
use crate::simulation::Simulation;
use crate::simulation::clock::TICK_RATE_HZ;
use crate::simulation::fluids::FluidKind;
use crate::simulation::production::{
    CraftRecipe, Product, extractor_rate_per_min, furnace_recipes,
};
use crate::simulation::sim_world::BuildingKind;
use crate::simulation::tech::{self, TechId, Unlock};
use crate::world::deposits::{Purity, ResourceKind};

/// Onglet actif dans l'encyclopédie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ViewTab {
    #[default]
    Production,
    Uses,
}

/// Destination de retour lorsqu'on quitte la fiche courante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReturnTarget {
    Item(ItemKind, ViewTab),
    Menu(OpenMenu),
    Technology(TechId),
}

/// État persistant de l'encyclopédie (objet affiché, onglet, historique, favoris, recherche).
#[derive(Resource, Debug)]
pub(super) struct EncyclopediaState {
    pub current: ItemKind,
    pub tab: ViewTab,
    pub history: Vec<ReturnTarget>,
    pub favorites: Vec<ItemKind>,
    pub search: String,
    pub search_focused: bool,
    pub show_favorites_only: bool,
    /// Technologie à rouvrir lors d'un retour depuis l'encyclopédie vers l'arbre tech.
    pub restore_tech: Option<TechId>,
}

impl Default for EncyclopediaState {
    fn default() -> Self {
        Self {
            current: ItemKind::CopperWire,
            tab: ViewTab::Production,
            history: Vec::new(),
            favorites: Vec::new(),
            search: String::new(),
            search_focused: false,
            show_favorites_only: false,
            restore_tech: None,
        }
    }
}

impl EncyclopediaState {
    /// Ouvre la fiche d'un objet, en empilant la position courante pour le bouton Retour.
    pub fn open_item(&mut self, from_menu: OpenMenu, kind: ItemKind, tab: ViewTab) {
        self.search_focused = false;
        let entry = match from_menu {
            OpenMenu::Encyclopedia => {
                if self.current == kind && self.tab == tab {
                    return;
                }
                Some(ReturnTarget::Item(self.current, self.tab))
            }
            OpenMenu::None => None,
            other => Some(ReturnTarget::Menu(other)),
        };
        if let Some(entry) = entry {
            self.history.push(entry);
        }
        self.current = kind;
        self.tab = tab;
    }

    /// Ouvre la fiche d'un objet depuis une technologie précise de l'arbre.
    pub fn open_from_tech(&mut self, tech_id: TechId, kind: ItemKind, tab: ViewTab) {
        self.search_focused = false;
        self.history.push(ReturnTarget::Technology(tech_id));
        self.current = kind;
        self.tab = tab;
    }

    /// Revient à l'étape précédente ; retourne le menu à réafficher si on quitte l'encyclopédie.
    pub fn go_back(&mut self) -> Option<OpenMenu> {
        self.search_focused = false;
        match self.history.pop()? {
            ReturnTarget::Item(kind, tab) => {
                self.current = kind;
                self.tab = tab;
                Some(OpenMenu::Encyclopedia)
            }
            ReturnTarget::Menu(menu) => Some(menu),
            ReturnTarget::Technology(id) => {
                self.restore_tech = Some(id);
                Some(OpenMenu::Technology)
            }
        }
    }

    pub fn toggle_favorite(&mut self, kind: ItemKind) -> bool {
        if let Some(pos) = self.favorites.iter().position(|&k| k == kind) {
            self.favorites.remove(pos);
            false
        } else {
            self.favorites.push(kind);
            true
        }
    }

    pub fn is_favorite(&self, kind: ItemKind) -> bool {
        self.favorites.contains(&kind)
    }

    pub fn back_label(&self) -> Option<String> {
        match self.history.last()? {
            ReturnTarget::Item(kind, _) => Some(format!("← {}", capitalize(kind.name()))),
            ReturnTarget::Technology(id) => {
                Some(format!("← {}", tech::technology(*id).name))
            }
            ReturnTarget::Menu(OpenMenu::Inventory) => Some("← Inventaire".into()),
            ReturnTarget::Menu(OpenMenu::Machine(_)) => Some("← Machine".into()),
            ReturnTarget::Menu(OpenMenu::Build) => Some("← Construction".into()),
            ReturnTarget::Menu(OpenMenu::Supervision) => Some("← Supervision".into()),
            ReturnTarget::Menu(_) => Some("← Retour".into()),
        }
    }
}

// --- Index résolu ingrédients ↔ produits ↔ recherches -----------------------------------

/// Source de fabrication ou d'utilisation résolue depuis le catalogue.
#[derive(Debug, Clone)]
pub(super) enum RecipeEntry {
    /// Extraction minière sur un gisement de l'île.
    Extraction { resource: ResourceKind, output: ItemKind },
    /// Récolte manuelle de la végétation de l'île.
    Harvest { output: ItemKind },
    /// Fonte au four.
    Smelt {
        input: ItemKind,
        output: ItemKind,
        duration_ticks: u32,
    },
    /// Recette d'atelier.
    Craft(CraftRecipe),
}

impl RecipeEntry {
    pub fn machine_kind(&self) -> Option<BuildingKind> {
        match self {
            RecipeEntry::Extraction { .. } => Some(BuildingKind::Extractor),
            RecipeEntry::Harvest { .. } => None,
            RecipeEntry::Smelt { .. } => Some(BuildingKind::Furnace),
            RecipeEntry::Craft(r) => Some(r.machine().building()),
        }
    }

    pub fn machine_name(&self) -> &'static str {
        match self {
            RecipeEntry::Extraction { .. } => "Extracteur",
            RecipeEntry::Harvest { .. } => "Récolte (flore de l'île)",
            RecipeEntry::Smelt { .. } => "Four",
            RecipeEntry::Craft(r) => r.machine().name(),
        }
    }

    pub fn duration_s(&self) -> Option<f32> {
        match self {
            RecipeEntry::Extraction { .. } | RecipeEntry::Harvest { .. } => None,
            RecipeEntry::Smelt { duration_ticks, .. } => {
                Some(*duration_ticks as f32 / TICK_RATE_HZ as f32)
            }
            RecipeEntry::Craft(r) => Some(r.duration_ticks() as f32 / TICK_RATE_HZ as f32),
        }
    }

    pub fn power_kw(&self) -> Option<u64> {
        self.machine_kind()
            .map(|k| catalog::game::active_power_w(k) / 1000)
    }

    pub fn unlock_tech(&self) -> Option<TechId> {
        match self {
            RecipeEntry::Craft(r) => tech::technology_for_unlock(Unlock::Recipe(*r)),
            RecipeEntry::Extraction { .. } => {
                tech::technology_for_unlock(Unlock::Building(BuildingKind::Extractor))
            }
            RecipeEntry::Smelt { .. } => {
                tech::technology_for_unlock(Unlock::Building(BuildingKind::Furnace))
            }
            RecipeEntry::Harvest { .. } => None,
        }
    }

    pub fn is_unlocked(&self, deliveries: &crate::simulation::hub::Deliveries, creative: bool) -> bool {
        match self {
            RecipeEntry::Craft(r) => tech::is_unlocked(Unlock::Recipe(*r), deliveries, creative),
            RecipeEntry::Extraction { .. } => {
                tech::is_unlocked(Unlock::Building(BuildingKind::Extractor), deliveries, creative)
            }
            RecipeEntry::Smelt { .. } => {
                tech::is_unlocked(Unlock::Building(BuildingKind::Furnace), deliveries, creative)
            }
            RecipeEntry::Harvest { .. } => true,
        }
    }

    pub fn solid_inputs(&self) -> Vec<(ItemKind, u32)> {
        match self {
            RecipeEntry::Extraction { .. } | RecipeEntry::Harvest { .. } => Vec::new(),
            RecipeEntry::Smelt { input, .. } => vec![(*input, 1)],
            RecipeEntry::Craft(r) => r.inputs().to_vec(),
        }
    }

    pub fn fluid_inputs(&self) -> &'static [(FluidKind, u32)] {
        match self {
            RecipeEntry::Craft(r) => r.fluid_inputs(),
            _ => &[],
        }
    }

    pub fn output_product(&self) -> Product {
        match self {
            RecipeEntry::Extraction { output, .. }
            | RecipeEntry::Harvest { output }
            | RecipeEntry::Smelt { output, .. } => Product::Item(*output, 1),
            RecipeEntry::Craft(r) => r.output(),
        }
    }
}

pub(super) struct RecipeIndex {
    produced_by: HashMap<ItemKind, Vec<RecipeEntry>>,
    used_in: HashMap<ItemKind, Vec<RecipeEntry>>,
    deliveries_for: HashMap<ItemKind, Vec<(TechId, u64)>>,
}

impl RecipeIndex {
    pub fn get() -> &'static Self {
        static INDEX: OnceLock<RecipeIndex> = OnceLock::new();
        INDEX.get_or_init(Self::build)
    }

    fn build() -> Self {
        let mut produced_by: HashMap<ItemKind, Vec<RecipeEntry>> = HashMap::new();
        let mut used_in: HashMap<ItemKind, Vec<RecipeEntry>> = HashMap::new();
        let mut deliveries_for: HashMap<ItemKind, Vec<(TechId, u64)>> = HashMap::new();

        // 1. Extraction minière (gisements de l'île).
        for resource in ResourceKind::ALL {
            if let Some(ore) = ItemKind::ore_of(resource) {
                produced_by.entry(ore).or_default().push(RecipeEntry::Extraction {
                    resource,
                    output: ore,
                });
            }
        }
        // Biomasse : récolte sur la flore.
        produced_by
            .entry(ItemKind::Biomass)
            .or_default()
            .push(RecipeEntry::Harvest {
                output: ItemKind::Biomass,
            });

        // 2. Recettes de fonte au four.
        for r in furnace_recipes() {
            let entry = RecipeEntry::Smelt {
                input: r.input,
                output: r.output,
                duration_ticks: r.duration_ticks,
            };
            produced_by.entry(r.output).or_default().push(entry.clone());
            used_in.entry(r.input).or_default().push(entry);
        }

        // 3. Toutes les recettes d'ateliers du catalogue.
        for recipe in CraftRecipe::all() {
            let entry = RecipeEntry::Craft(recipe);
            if let Product::Item(out, _) = recipe.output() {
                produced_by.entry(out).or_default().push(entry.clone());
            }
            for &(inp, _) in recipe.inputs() {
                used_in.entry(inp).or_default().push(entry.clone());
            }
            if let Some(tool) = recipe.tool() {
                used_in.entry(tool).or_default().push(entry);
            }
        }

        // 4. Livraisons demandées par les recherches au Hub.
        for id in tech::technologies() {
            for req in tech::requirements(id) {
                if let Some(kind) = req.kind() {
                    deliveries_for.entry(kind).or_default().push((id, req.amount));
                }
            }
        }

        Self {
            produced_by,
            used_in,
            deliveries_for,
        }
    }

    pub fn produced_by(&self, kind: ItemKind) -> &[RecipeEntry] {
        self.produced_by.get(&kind).map_or(&[], Vec::as_slice)
    }

    pub fn used_in(&self, kind: ItemKind) -> &[RecipeEntry] {
        self.used_in.get(&kind).map_or(&[], Vec::as_slice)
    }

    pub fn deliveries_for(&self, kind: ItemKind) -> &[(TechId, u64)] {
        self.deliveries_for.get(&kind).map_or(&[], Vec::as_slice)
    }
}

/// Normalise une chaîne pour la recherche (minuscules sans accents courants).
pub(super) fn normalize_search(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'à' | 'â' | 'ä' => ['a', '\0'],
            'é' | 'è' | 'ê' | 'ë' => ['e', '\0'],
            'î' | 'ï' => ['i', '\0'],
            'ô' | 'ö' => ['o', '\0'],
            'ù' | 'û' | 'ü' => ['u', '\0'],
            'ç' => ['c', '\0'],
            'œ' => ['o', 'e'],
            other => [other, '\0'],
        })
        .filter(|&c| c != '\0')
        .collect()
}

/// Filtre les objets du catalogue selon la requête textuelle et le filtre favoris.
pub(super) fn filtered_items(state: &EncyclopediaState) -> Vec<ItemKind> {
    let query = normalize_search(state.search.trim());
    let base: Vec<ItemKind> = if state.show_favorites_only {
        state.favorites.clone()
    } else {
        ItemKind::all().collect()
    };
    if query.is_empty() {
        return base;
    }
    base.into_iter()
        .filter(|&kind| {
            normalize_search(kind.name()).contains(&query)
                || normalize_search(kind.id()).contains(&query)
                || normalize_search(kind.symbol()).contains(&query)
        })
        .collect()
}

/// Résumé concis d'un objet pour l'infobulle d'inventaire.
pub(super) fn tooltip_summary(
    kind: ItemKind,
    deliveries: &crate::simulation::hub::Deliveries,
    creative: bool,
) -> (String, String) {
    let idx = RecipeIndex::get();
    let prods = idx.produced_by(kind);
    let uses = idx.used_in(kind);
    let techs = idx.deliveries_for(kind);

    let origin = if prods.is_empty() {
        "Origine : contenu avancé / mission".to_string()
    } else {
        let mut machines: Vec<&str> = Vec::new();
        for p in prods {
            let m = p.machine_name();
            if !machines.contains(&m) {
                machines.push(m);
            }
        }
        let any_unlocked = prods.iter().any(|p| p.is_unlocked(deliveries, creative));
        let lock_hint = if any_unlocked {
            ""
        } else {
            " (verrouillé)"
        };
        format!(
            "Fabriqué dans : {}{}",
            machines.into_iter().take(3).collect::<Vec<_>>().join(", "),
            lock_hint
        )
    };

    let usage = match (uses.len(), techs.len()) {
        (0, 0) => "Aucune recette utilisatrice".to_string(),
        (u, 0) => format!("Utilisé dans {u} recette{}", if u > 1 { "s" } else { "" }),
        (0, t) => format!("Livraison pour {t} recherche{}", if t > 1 { "s" } else { "" }),
        (u, t) => format!(
            "Utilisé dans {u} recette{} · {t} recherche{}",
            if u > 1 { "s" } else { "" },
            if t > 1 { "s" } else { "" }
        ),
    };
    (origin, usage)
}

// --- Interface du panneau Encyclopédie --------------------------------------------------

#[derive(Component, Clone, Copy)]
enum EncAction {
    Back,
    SelectItem(ItemKind, ViewTab),
    SetTab(ViewTab),
    ToggleFavorite(ItemKind),
    ToggleSearchFocus,
    ClearSearch,
    ShowAll,
    ShowFavorites,
    OpenTech(TechId),
}

/// Marqueur permettant à `R` / `U` / `A` de cibler un objet survolé dans l'encyclopédie.
#[derive(Component, Clone, Copy)]
pub(super) struct HoveredItem(pub ItemKind);

fn on_enc_action(
    activate: On<Activate>,
    buttons: Query<&EncAction>,
    mut state: ResMut<EncyclopediaState>,
    mut menu: ResMut<OpenMenu>,
    mut rebuild: ResMut<RebuildMenu>,
) {
    let Ok(&action) = buttons.get(activate.entity) else {
        return;
    };
    match action {
        EncAction::Back => {
            if let Some(target_menu) = state.go_back() {
                *menu = target_menu;
                rebuild.0 = true;
            }
        }
        EncAction::SelectItem(kind, tab) => {
            state.open_item(OpenMenu::Encyclopedia, kind, tab);
            rebuild.0 = true;
        }
        EncAction::SetTab(tab) => {
            if state.tab != tab {
                state.tab = tab;
                state.search_focused = false;
                rebuild.0 = true;
            }
        }
        EncAction::ToggleFavorite(kind) => {
            state.toggle_favorite(kind);
            rebuild.0 = true;
        }
        EncAction::ToggleSearchFocus => {
            state.search_focused = !state.search_focused;
            rebuild.0 = true;
        }
        EncAction::ClearSearch => {
            state.search.clear();
            state.search_focused = false;
            rebuild.0 = true;
        }
        EncAction::ShowAll => {
            state.show_favorites_only = false;
            state.search_focused = false;
            rebuild.0 = true;
        }
        EncAction::ShowFavorites => {
            state.show_favorites_only = true;
            state.search_focused = false;
            rebuild.0 = true;
        }
        EncAction::OpenTech(id) => {
            state.restore_tech = Some(id);
            state.search_focused = false;
            *menu = OpenMenu::Technology;
            rebuild.0 = true;
        }
    }
}

/// Saisie clavier dans la barre de recherche de l'encyclopédie (AZERTY & QWERTY).
pub(super) fn handle_search_input(
    menu: Res<OpenMenu>,
    mut state: ResMut<EncyclopediaState>,
    mut rebuild: ResMut<RebuildMenu>,
    mut key_events: MessageReader<KeyboardInput>,
) {
    if *menu != OpenMenu::Encyclopedia || !state.search_focused {
        key_events.clear();
        return;
    }
    let mut changed = false;
    for ev in key_events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Backspace => {
                if state.search.pop().is_some() {
                    changed = true;
                }
            }
            Key::Enter | Key::Escape => {
                state.search_focused = false;
                changed = true;
            }
            Key::Space => {
                if state.search.len() < 32 {
                    state.search.push(' ');
                    changed = true;
                }
            }
            Key::Character(s) => {
                for ch in s.chars() {
                    if !ch.is_control() && state.search.len() < 32 {
                        state.search.push(ch);
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }
    if changed {
        rebuild.0 = true;
    }
}

fn spawn_enc_button(
    parent: &mut ChildSpawnerCommands,
    action: EncAction,
    label: &str,
    selected: bool,
) {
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
        .observe(on_enc_action)
        .with_child((text(label, FONT_BODY, Color::WHITE), Pickable::IGNORE));
}

/// Vignette cliquable d'un ingrédient ou produit (avec quantité et icône 3D).
fn spawn_item_chip(
    parent: &mut ChildSpawnerCommands,
    kind: ItemKind,
    amount: u32,
    icons: &UiIcons,
    target_tab: ViewTab,
    highlight: bool,
) {
    let (img, tint) = icons.item(kind);
    parent
        .spawn((
            EncAction::SelectItem(kind, target_tab),
            HoveredItem(kind),
            Button,
            Hovered::default(),
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(if highlight { SELECTED_BG } else { CARD_IDLE }),
            BorderColor::all(if highlight { ACCENT } else { SLOT_BORDER }),
        ))
        .observe(on_enc_action)
        .with_children(|chip| {
            chip.spawn((
                ImageNode::new(img).with_color(tint),
                Node {
                    width: Val::Px(26.0),
                    height: Val::Px(26.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            chip.spawn((
                text(format!("{amount} × {}", capitalize(kind.name())), FONT_SMALL, Color::WHITE),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_fluid_chip(
    parent: &mut ChildSpawnerCommands,
    fluid: FluidKind,
    amount: u32,
    icons: &UiIcons,
) {
    let [r, g, b] = fluid.rgb();
    let img = icons.item_shape(crate::building::ItemShape::Canister);
    parent
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(CARD_IDLE),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_children(|chip| {
            chip.spawn((
                ImageNode::new(img).with_color(Color::srgb(r, g, b)),
                Node {
                    width: Val::Px(24.0),
                    height: Val::Px(24.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            chip.spawn((
                text(fluid.quantity(amount), FONT_SMALL, Color::WHITE),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_recipe_card(
    parent: &mut ChildSpawnerCommands,
    entry: &RecipeEntry,
    focus: ItemKind,
    sim: &Simulation,
    creative: bool,
    icons: &UiIcons,
) {
    let deliveries = sim.world.deliveries();
    let unlocked = entry.is_unlocked(deliveries, creative);
    let tech_id = entry.unlock_tech();

    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(if unlocked { CARD_IDLE } else { LOCKED_CARD }),
            BorderColor::all(if unlocked { PANEL_EDGE } else { SLOT_BORDER }),
        ))
        .with_children(|card| {
            // Ligne 1 : machine (icône + nom + énergie + ports) et statut déblocage.
            card.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|top| {
                top.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|left| {
                    if let Some(mk) = entry.machine_kind() {
                        left.spawn((
                            ImageNode::new(icons.building(mk)),
                            Node {
                                width: Val::Px(30.0),
                                height: Val::Px(30.0),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                    }
                    let mut meta = capitalize(entry.machine_name());
                    if let Some(kw) = entry.power_kw()
                        && kw > 0
                    {
                        meta.push_str(&format!(" · {kw} kW"));
                    }
                    if let Some(secs) = entry.duration_s() {
                        let out_qty = match entry.output_product() {
                            Product::Item(_, n) | Product::Fluid(_, n) => n,
                        };
                        let rate = out_qty as f32 * 60.0 / secs.max(0.05);
                        meta.push_str(&format!(" · {secs:.1} s · {rate:.1}/min"));
                    } else if matches!(entry, RecipeEntry::Extraction { .. }) {
                        meta.push_str(&format!(
                            " · {}-{}/min selon pureté",
                            extractor_rate_per_min(Purity::Impure),
                            extractor_rate_per_min(Purity::Pure)
                        ));
                    }
                    if let Some(mk) = entry.machine_kind() {
                        let (ins, fls) = (mk.input_ports(), mk.fluid_ports());
                        if ins > 0 || fls > 0 {
                            let mut ports = Vec::new();
                            if ins > 0 {
                                ports.push(format!("{ins} ent."));
                            }
                            if fls > 0 {
                                ports.push(format!("{fls} fluide{}", if fls > 1 { "s" } else { "" }));
                            }
                            meta.push_str(&format!(" · {}", ports.join(", ")));
                        }
                    }
                    left.spawn(text(meta, FONT_BODY, if unlocked { Color::WHITE } else { MUTED }));
                });

                if unlocked {
                    top.spawn(text("Débloquée", FONT_SMALL, OK));
                } else if let Some(tid) = tech_id {
                    spawn_enc_button(
                        top,
                        EncAction::OpenTech(tid),
                        &format!("Verrouillée · {}", tech::technology(tid).name),
                        false,
                    );
                } else {
                    top.spawn(text("Verrouillée", FONT_SMALL, LOCKED_TEXT));
                }
            });

            // Ligne 2 : ingrédients → produit (tous cliquables !).
            card.spawn(Node {
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|flow| {
                let solids = entry.solid_inputs();
                let fluids = entry.fluid_inputs();
                if solids.is_empty() && fluids.is_empty() {
                    let source_label = match entry {
                        RecipeEntry::Extraction { resource, .. } => {
                            format!("Gisement de {}", resource.name())
                        }
                        RecipeEntry::Harvest { .. } => "Arbres et buissons de l'île".into(),
                        _ => "Source directe".into(),
                    };
                    flow.spawn(text(source_label, FONT_SMALL, MUTED));
                } else {
                    for &(k, n) in &solids {
                        spawn_item_chip(flow, k, n, icons, ViewTab::Production, k == focus);
                    }
                    for &(fl, n) in fluids {
                        spawn_fluid_chip(flow, fl, n, icons);
                    }
                    if let RecipeEntry::Craft(r) = entry
                        && let Some(tool) = r.tool()
                    {
                        flow.spawn(text("gabarit :", FONT_SMALL, MUTED));
                        spawn_item_chip(flow, tool, 1, icons, ViewTab::Production, tool == focus);
                    }
                }
                flow.spawn(text("→", FONT_HEAD, ACCENT));
                match entry.output_product() {
                    Product::Item(out, n) => {
                        spawn_item_chip(flow, out, n, icons, ViewTab::Production, out == focus);
                    }
                    Product::Fluid(fl, n) => {
                        spawn_fluid_chip(flow, fl, n, icons);
                    }
                }
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    panel: &mut ChildSpawnerCommands,
    state: &EncyclopediaState,
    sim: &Simulation,
    creative: bool,
    inventory: &Inventory,
    icons: &UiIcons,
) {
    let index = RecipeIndex::get();
    let current = state.current;
    let produced = index.produced_by(current);
    let used = index.used_in(current);
    let hub_techs = index.deliveries_for(current);
    let items = filtered_items(state);

    // En-tête global.
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|header| {
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|left| {
                    if let Some(back) = state.back_label() {
                        spawn_enc_button(left, EncAction::Back, &back, false);
                    }
                    left.spawn(text("Encyclopédie industrielle", FONT_TITLE, Color::WHITE));
                });
            header.spawn(text(
                format!(
                    "{} objets · {} favoris",
                    ItemKind::all().count(),
                    state.favorites.len()
                ),
                FONT_SMALL,
                MUTED,
            ));
        });

    // Corps : colonne catalogue/favoris à gauche + fiche de l'objet à droite.
    panel
        .spawn(Node {
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|body| {
            // Colonne gauche : recherche + filtre + liste cliquable.
            body.spawn(Node {
                width: Val::Px(280.0),
                flex_shrink: 0.0,
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|sidebar| {
                // Champ de recherche textuelle.
                sidebar
                    .spawn(Node {
                        column_gap: Val::Px(4.0),
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|bar| {
                        let search_label = if state.search.is_empty() {
                            if state.search_focused {
                                "Taper un nom… |".to_string()
                            } else {
                                "Rechercher un objet…".to_string()
                            }
                        } else if state.search_focused {
                            format!("{}|", state.search)
                        } else {
                            state.search.clone()
                        };
                        let search_color = if state.search.is_empty() && !state.search_focused {
                            MUTED
                        } else {
                            Color::WHITE
                        };
                        bar.spawn((
                            EncAction::ToggleSearchFocus,
                            Button,
                            Hovered::default(),
                            Node {
                                flex_grow: 1.0,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                                ..default()
                            },
                            BackgroundColor(SLOT_EMPTY),
                            BorderColor::all(if state.search_focused { ACCENT } else { SLOT_BORDER }),
                        ))
                        .observe(on_enc_action)
                        .with_child((text(search_label, FONT_BODY, search_color), Pickable::IGNORE));
                        if !state.search.is_empty() {
                            spawn_enc_button(bar, EncAction::ClearSearch, "×", false);
                        }
                    });

                // Filtres Catalogue / Favoris.
                sidebar
                    .spawn(Node {
                        column_gap: Val::Px(6.0),
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|tabs| {
                        spawn_enc_button(tabs, EncAction::ShowAll, "Tous", !state.show_favorites_only);
                        spawn_enc_button(
                            tabs,
                            EncAction::ShowFavorites,
                            &format!("★ Favoris ({})", state.favorites.len()),
                            state.show_favorites_only,
                        );
                    });

                // Liste défilable des objets.
                sidebar
                    .spawn((
                        Scrollable,
                        Node {
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(3.0),
                            overflow: Overflow::scroll_y(),
                            padding: UiRect::all(Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(RADIUS)),
                            ..default()
                        },
                        BackgroundColor(SLOT_EMPTY),
                        BorderColor::all(PANEL_EDGE),
                    ))
                    .with_children(|list| {
                        if items.is_empty() {
                            list.spawn(text(
                                if state.show_favorites_only {
                                    "Aucun favori : appuie sur A ou ★ pour épingler un objet."
                                } else {
                                    "Aucun objet ne correspond à cette recherche."
                                },
                                FONT_SMALL,
                                MUTED,
                            ));
                        }
                        for kind in items.into_iter().take(120) {
                            let is_cur = kind == current;
                            let fav = state.is_favorite(kind);
                            let (img, tint) = icons.item(kind);
                            let label = if fav {
                                format!("★ {}", capitalize(kind.name()))
                            } else {
                                capitalize(kind.name())
                            };
                            list.spawn((
                                EncAction::SelectItem(kind, ViewTab::Production),
                                HoveredItem(kind),
                                Button,
                                Hovered::default(),
                                Node {
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(7.0),
                                    padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(RADIUS)),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                BackgroundColor(if is_cur { SELECTED_BG } else { CARD_IDLE }),
                                BorderColor::all(if is_cur { ACCENT } else { SLOT_BORDER }),
                            ))
                            .observe(on_enc_action)
                            .with_children(|row| {
                                row.spawn((
                                    ImageNode::new(img).with_color(tint),
                                    Node {
                                        width: Val::Px(24.0),
                                        height: Val::Px(24.0),
                                        flex_shrink: 0.0,
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                row.spawn((
                                    text(label, FONT_SMALL, if is_cur { Color::WHITE } else { MUTED }),
                                    Pickable::IGNORE,
                                ));
                            });
                        }
                    });
            });

            // Colonne droite : fiche de l'objet courant.
            body.spawn(Node {
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                min_height: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                padding: UiRect::left(Val::Px(12.0)),
                border: UiRect::left(Val::Px(1.0)),
                ..default()
            })
            .insert(BorderColor::all(PANEL_EDGE))
            .with_children(|detail| {
                // Fiche d'identité : grande icône 3D + nom + stock + bouton Favori.
                let (img, tint) = icons.item(current);
                let in_bag = inventory.count(current);
                let is_fav = state.is_favorite(current);
                detail
                    .spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|top| {
                        top.spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|id_box| {
                            id_box
                                .spawn((
                                    Node {
                                        width: Val::Px(56.0),
                                        height: Val::Px(56.0),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(RADIUS)),
                                        flex_shrink: 0.0,
                                        ..default()
                                    },
                                    BackgroundColor(SLOT_EMPTY),
                                    BorderColor::all(ACCENT),
                                ))
                                .with_child((
                                    ImageNode::new(img).with_color(tint),
                                    Node {
                                        width: Val::Px(46.0),
                                        height: Val::Px(46.0),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                            id_box
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(2.0),
                                    ..default()
                                })
                                .with_children(|meta| {
                                    meta.spawn(text(
                                        capitalize(current.name()),
                                        FONT_TITLE,
                                        Color::WHITE,
                                    ));
                                    meta.spawn(text(
                                        format!(
                                            "{} en inventaire · pile max {} · id : {}",
                                            in_bag,
                                            current.stack_size(),
                                            current.id()
                                        ),
                                        FONT_SMALL,
                                        MUTED,
                                    ));
                                });
                        });
                        spawn_enc_button(
                            top,
                            EncAction::ToggleFavorite(current),
                            if is_fav {
                                "★ Dans les favoris (A)"
                            } else {
                                "☆ Ajouter aux favoris (A)"
                            },
                            is_fav,
                        );
                    });

                // Onglets Fabrication (R) / Utilisations (U).
                detail
                    .spawn(Node {
                        column_gap: Val::Px(8.0),
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|tabs| {
                        spawn_enc_button(
                            tabs,
                            EncAction::SetTab(ViewTab::Production),
                            &format!("Fabrication ({}) [R]", produced.len()),
                            state.tab == ViewTab::Production,
                        );
                        spawn_enc_button(
                            tabs,
                            EncAction::SetTab(ViewTab::Uses),
                            &format!(
                                "Utilisations ({}) [U]",
                                used.len() + hub_techs.len()
                            ),
                            state.tab == ViewTab::Uses,
                        );
                    });

                // Contenu défilable : recettes ou utilisations + livraisons Hub.
                detail
                    .spawn((
                        Scrollable,
                        Node {
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                    ))
                    .with_children(|list| {
                        let entries = match state.tab {
                            ViewTab::Production => produced,
                            ViewTab::Uses => used,
                        };
                        if entries.is_empty()
                            && (state.tab == ViewTab::Production || hub_techs.is_empty())
                        {
                            list.spawn(text(
                                match state.tab {
                                    ViewTab::Production => {
                                        "Aucune recette de fabrication en jeu (objet de mission ou contenu à venir)."
                                    }
                                    ViewTab::Uses => "Cet objet n'est utilisé dans aucune recette ni livraison.",
                                },
                                FONT_BODY,
                                MUTED,
                            ));
                        }
                        for entry in entries {
                            spawn_recipe_card(list, entry, current, sim, creative, icons);
                        }
                        if state.tab == ViewTab::Uses && !hub_techs.is_empty() {
                            list.spawn(text(
                                "LIVRAISONS POUR LA RECHERCHE (HUB)",
                                FONT_SMALL,
                                ACCENT,
                            ));
                            for &(tid, amount) in hub_techs {
                                let t = tech::technology(tid);
                                let delivered = sim.world.deliveries().total(current).min(amount);
                                spawn_enc_button(
                                    list,
                                    EncAction::OpenTech(tid),
                                    &format!(
                                        "{} · {} ({delivered}/{amount})",
                                        t.name,
                                        tech::chapter_label(tid)
                                    ),
                                    delivered >= amount,
                                );
                            }
                        }
                    });
            });
        });

    // Pied de page : rappels de commandes.
    spawn_hints(
        panel,
        &[
            ("Clic ingrédient", "voir sa fiche"),
            ("R / U", "fabrication / usages"),
            ("A", "favori"),
            ("J / Échap", "fermer"),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genesis_chain_traces_motor_to_copper_wire_plate_and_ore() {
        let index = RecipeIndex::get();

        // Moteur électrique consomme du fil de cuivre.
        let motor_recipes = index.produced_by(ItemKind::ElectricMotor);
        assert!(
            motor_recipes.iter().any(|r| r
                .solid_inputs()
                .iter()
                .any(|&(k, _)| k == ItemKind::CopperWire)),
            "le moteur électrique doit demander du fil de cuivre"
        );

        // Fil de cuivre est fabriqué dans le laminoir à partir de plaques de cuivre.
        let wire_recipes = index.produced_by(ItemKind::CopperWire);
        assert!(wire_recipes.iter().any(|r| {
            r.machine_kind() == Some(BuildingKind::Mill)
                && r.solid_inputs()
                    .iter()
                    .any(|&(k, _)| k == ItemKind::CopperPlate)
        }));

        // Plaque de cuivre fondue au four depuis le minerai de cuivre, extrait d'un gisement.
        assert!(index
            .produced_by(ItemKind::CopperPlate)
            .iter()
            .any(|r| r.machine_kind() == Some(BuildingKind::Furnace)));
        assert!(index
            .produced_by(ItemKind::CopperOre)
            .iter()
            .any(|r| r.machine_kind() == Some(BuildingKind::Extractor)));
    }

    #[test]
    fn search_ignores_case_and_accents_and_history_returns_to_tech() {
        let mut state = EncyclopediaState::default();
        state.search = "electrique".into();
        let found = filtered_items(&state);
        assert!(found.contains(&ItemKind::ElectricMotor));

        let first_tech = tech::technologies().next().unwrap();
        state.open_from_tech(first_tech, ItemKind::ElectricMotor, ViewTab::Production);
        state.open_item(
            OpenMenu::Encyclopedia,
            ItemKind::CopperWire,
            ViewTab::Production,
        );
        assert!(state.toggle_favorite(ItemKind::CopperWire));
        assert!(state.is_favorite(ItemKind::CopperWire));

        // Retour 1 : revient au moteur électrique.
        assert_eq!(state.go_back(), Some(OpenMenu::Encyclopedia));
        assert_eq!(state.current, ItemKind::ElectricMotor);

        // Retour 2 : revient à la technologie d'origine sans perdre sa position.
        assert_eq!(state.go_back(), Some(OpenMenu::Technology));
        assert_eq!(state.restore_tech, Some(first_tech));
    }
}
