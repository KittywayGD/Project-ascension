//! Menus en jeu : inventaire (Tab), panneau de machine (E en visant un bâtiment) et
//! menu de construction (B).
//!
//! Menu ouvert, la souris est libre et le joueur ne bouge plus, mais la simulation
//! continue : on voit les machines travailler en direct. Les cases se manipulent au
//! **glisser-déposer**. Une aide contextuelle s'affiche aussi sous le réticule.

pub(crate) mod map;
mod screens;
mod technology_tree;

pub use screens::ScreensPlugin;

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::Pickable;
use bevy::picking::events::{PointerDragDrop, PointerDragEnd, PointerDragStart};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::app::PlayState;
use crate::building::{BuildCategory, BuildMode, BuildTool};
use crate::game::GameSession;
use crate::game::{Screen, WorldSetup, reset};
use crate::interaction::{Aim, Target};
use crate::inventory::{Inventory, ItemKind, move_between, take_from_slot, transfer};
use crate::player::{INVENTORY_SLOTS, PlayerInventory};
use crate::simulation::Simulation;
use crate::simulation::clock::TICK_RATE_HZ;
use crate::simulation::energy::{GENERATOR_POWER_W, POLE_RANGE_M};
use crate::simulation::generators::GeneratorKind;
use crate::simulation::logistics::conveyor_max_rate_per_min;
use crate::simulation::modules::{MachineStats, Module};
use crate::simulation::production::{CRAFTER_MAX_INPUTS, CraftRecipe, MachineState};
use crate::simulation::sim_world::{BuildingId, BuildingKind, Machine, STORAGE_SLOTS, SimWorld};
use crate::simulation::tech::{self, ResearchState, TechId, Unlock};
use crate::world::{Deposits, Plants};

/// Police de l'interface : Fira Sans complète (accents, symboles), embarquée dans le
/// binaire. La police par défaut de Bevy n'est qu'un sous-ensemble ASCII de Fira Mono :
/// « électrique » s'y affichait « �lectrique ».
const UI_FONT: &[u8] = include_bytes!("../../assets/fonts/FiraSans-Regular.ttf");

/// Ombre portée discrète sous les textes posés sur la scène 3D.
pub fn text_shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::splat(1.5),
        color: Color::srgba(0.0, 0.0, 0.0, 0.8),
    }
}

/// Remplace la police par défaut (même identifiant d'asset) : tous les textes en héritent.
fn install_ui_font(mut fonts: ResMut<Assets<Font>>) {
    if let Err(error) = fonts.insert(AssetId::default(), Font::from_bytes(UI_FONT.to_vec())) {
        warn!("Police de l'interface non installée : {error:?}");
    }
}

const COLUMNS: usize = 9;
const SLOT_PX: f32 = 52.0;

const PANEL_BG: Color = Color::srgba(0.08, 0.09, 0.11, 0.96);
const SLOT_EMPTY: Color = Color::srgb(0.16, 0.17, 0.20);
const SLOT_BORDER: Color = Color::srgb(0.30, 0.31, 0.35);
const BUTTON_IDLE: Color = Color::srgb(0.22, 0.42, 0.28);
const BUTTON_HOVER: Color = Color::srgb(0.30, 0.56, 0.37);
const CARD_IDLE: Color = Color::srgb(0.14, 0.16, 0.20);
const CARD_HOVER: Color = Color::srgb(0.20, 0.24, 0.30);
const ACCENT: Color = Color::srgb(0.55, 0.85, 0.60);
const MUTED: Color = Color::srgb(0.70, 0.72, 0.76);
const LOCKED_CARD: Color = Color::srgb(0.10, 0.11, 0.13);
const LOCKED_TEXT: Color = Color::srgb(0.95, 0.65, 0.45);
const PRICE_TEXT: Color = Color::srgb(0.95, 0.85, 0.55);

/// Première lettre en majuscule.
fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Menu actuellement ouvert.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum OpenMenu {
    #[default]
    None,
    Inventory,
    Machine(BuildingId),
    Build,
    Technology,
    /// Carte de l'île (M).
    Map,
}

/// Dernier message d'action affiché dans le panneau (« 12 récupérés », « inventaire plein »…).
#[derive(Resource, Debug, Default)]
struct PanelMessage(String);

/// Case en cours de glisser-déposer (pour afficher l'objet sous la souris).
#[derive(Resource, Debug, Default)]
struct Dragging(Option<SlotRef>);

#[derive(Component)]
struct MenuRoot;

/// Case affichée : inventaire du joueur, case de coffre, ou entrée / sortie de la machine
/// (les machines à recettes ont une entrée par ingrédient ; les autres, l'entrée 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotRef {
    Inventory(usize),
    Storage(usize),
    Input(u8),
    Output,
}

#[derive(Component)]
struct SlotBox(SlotRef);

#[derive(Component)]
struct SlotText(SlotRef);

#[derive(Component)]
struct MachineInfo;

#[derive(Component)]
struct ProgressFill;

#[derive(Component)]
struct MessageText;

#[derive(Component)]
struct InventoryTitle;

/// Icône qui suit la souris pendant un glisser-déposer.
#[derive(Component)]
struct DragGhost;

#[derive(Component)]
struct DragGhostText;

/// Actions des boutons des menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    TakeAll,
    StoreAll,
    Deposit,
    Toggle,
    Select(BuildTool),
    StopBuilding,
    RemoveModule(BuildingId),
    DeliverAll,
    SetRecipe(CraftRecipe),
    /// Onglet du menu de construction.
    Tab(BuildCategory),
}

#[derive(Component)]
struct PanelButton(Action);

#[derive(Component)]
struct ToggleLabel;

/// Ligne « Modules » du panneau de machine.
#[derive(Component)]
struct ModulesInfo;

/// Prochaine recherche accessible, en haut à droite.
#[derive(Component)]
struct GoalTracker;

#[derive(Resource, Debug, Default)]
struct AnnouncedTechnologies(Vec<bool>);

/// Panneau d'aide (H) : contrôles, légende des couleurs, outils de test.
#[derive(Component)]
struct HelpPanel;

/// Notification temporaire (recherche débloquée).
#[derive(Component)]
struct Toast;

/// Fin d'affichage de la notification, en secondes depuis le lancement.
#[derive(Resource, Debug, Default)]
struct ToastUntil(f32);

/// Onglet ouvert du menu de construction (gardé d'une ouverture à l'autre).
#[derive(Resource, Debug, Default)]
struct BuildTab(BuildCategory);

/// Demande de reconstruction du menu ouvert (après un retrait de module).
#[derive(Resource, Debug, Default)]
struct RebuildMenu(bool);

/// Zone défilante des recettes d'une machine.
#[derive(Component)]
struct RecipeList;

/// Carte du menu de construction (fond différent des boutons).
#[derive(Component)]
pub(crate) struct Card;

#[derive(Component)]
struct Prompt;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OpenMenu>()
            .init_resource::<PanelMessage>()
            .init_resource::<Dragging>()
            .init_resource::<RebuildMenu>()
            .init_resource::<BuildTab>()
            .init_resource::<ToastUntil>()
            .init_resource::<map::MapView>()
            .add_systems(PreStartup, install_ui_font)
            .add_systems(
                OnEnter(Screen::InGame),
                (
                    spawn_prompt,
                    spawn_goal_hud,
                    spawn_help,
                    init_announced_technologies,
                    map::setup,
                )
                    .in_set(WorldSetup::Spawn),
            )
            .add_systems(
                OnExit(Screen::InGame),
                (
                    reset::<OpenMenu>,
                    reset::<map::MapView>,
                    reset::<PanelMessage>,
                    reset::<Dragging>,
                    reset::<RebuildMenu>,
                    reset::<BuildTab>,
                    reset::<ToastUntil>,
                ),
            )
            .add_systems(
                Update,
                (update_goal_hud, toggle_help, update_prompt).run_if(in_state(Screen::InGame)),
            )
            .add_systems(Update, open_menu.run_if(in_state(PlayState::Running)))
            .add_systems(
                Update,
                (
                    close_menu,
                    switch_build_tab,
                    rebuild_menu,
                    update_menu,
                    technology_tree::update,
                    technology_tree::scroll,
                    scroll_recipes,
                    map::update,
                    follow_cursor,
                )
                    .chain()
                    .run_if(in_state(PlayState::Menu)),
            )
            .add_systems(
                Update,
                style_buttons.run_if(
                    in_state(PlayState::Menu)
                        .or_else(in_state(PlayState::Paused))
                        .or_else(in_state(Screen::Title)),
                ),
            )
            .add_systems(OnEnter(PlayState::Menu), spawn_menu)
            .add_systems(OnExit(PlayState::Menu), despawn_menu);
    }
}

fn open_menu(
    keys: Res<ButtonInput<KeyCode>>,
    target: Res<Target>,
    sim: Res<Simulation>,
    build: Res<BuildMode>,
    mut tab: ResMut<BuildTab>,
    mut menu: ResMut<OpenMenu>,
    mut next: ResMut<NextState<PlayState>>,
) {
    if keys.just_pressed(KeyCode::KeyB) && build.active {
        // Rouvert pendant la construction : l'onglet de l'outil en main.
        tab.0 = build.tool.category();
    }
    let wanted = if keys.just_pressed(KeyCode::Tab) {
        Some(OpenMenu::Inventory)
    } else if keys.just_pressed(KeyCode::KeyB) {
        Some(OpenMenu::Build)
    } else if keys.just_pressed(KeyCode::KeyU) {
        Some(OpenMenu::Technology)
    } else if keys.just_pressed(KeyCode::KeyM) {
        Some(OpenMenu::Map)
    } else if keys.just_pressed(KeyCode::KeyE) {
        // Viser un module ouvre la machine qui le porte.
        let machine = match target.0 {
            Aim::Module { id, .. } => sim.world.module(id).map(|m| m.host),
            aim => aim.building(),
        };
        machine
            .filter(|id| sim.world.building(*id).is_some())
            .map(OpenMenu::Machine)
    } else {
        None
    };
    if let Some(wanted) = wanted {
        *menu = wanted;
        next.set(PlayState::Menu);
    }
}

/// Tab, E, B, U ou M referment le menu (Échap aussi, géré par `app.rs`).
fn close_menu(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<PlayState>>) {
    if keys.any_just_pressed([
        KeyCode::Tab,
        KeyCode::KeyE,
        KeyCode::KeyB,
        KeyCode::KeyU,
        KeyCode::KeyM,
    ]) {
        next.set(PlayState::Running);
    }
}

fn despawn_menu(
    mut commands: Commands,
    roots: Query<Entity, With<MenuRoot>>,
    mut menu: ResMut<OpenMenu>,
    mut message: ResMut<PanelMessage>,
    mut dragging: ResMut<Dragging>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    *menu = OpenMenu::None;
    message.0.clear();
    dragging.0 = None;
}

fn text(content: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

/// Une case : fond coloré selon l'objet, symbole et quantité ; se glisse-dépose.
fn spawn_slot(parent: &mut ChildSpawnerCommands, slot: SlotRef) {
    parent
        .spawn((
            SlotBox(slot),
            Node {
                width: Val::Px(SLOT_PX),
                height: Val::Px(SLOT_PX),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::FlexEnd,
                padding: UiRect::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(SLOT_EMPTY),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_child((
            SlotText(slot),
            text("", 13.0, Color::WHITE),
            TextLayout::justify(Justify::Right),
            Pickable::IGNORE,
        ))
        .observe(on_drag_start)
        .observe(on_drag_end)
        .observe(on_drop);
}

fn spawn_button(parent: &mut ChildSpawnerCommands, action: Action, label: &str) {
    spawn_choice(parent, action, label, false);
}

/// Bouton d'un choix (recette) : le choix en cours est entouré.
fn spawn_choice(parent: &mut ChildSpawnerCommands, action: Action, label: &str, selected: bool) {
    let mut button = parent.spawn((
        PanelButton(action),
        Button,
        Hovered::default(),
        Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(BUTTON_IDLE),
        BorderColor::all(if selected { ACCENT } else { Color::NONE }),
    ));
    button.observe(on_button);
    button.with_children(|b| {
        let mut label = b.spawn((text(label, 15.0, Color::WHITE), Pickable::IGNORE));
        if action == Action::Toggle {
            label.insert(ToggleLabel);
        }
    });
}

fn progress_bar(parent: &mut ChildSpawnerCommands, width: Val) {
    parent
        .spawn((
            Node {
                width,
                height: Val::Px(10.0),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(SLOT_EMPTY),
        ))
        .with_child((
            ProgressFill,
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.35, 0.80, 0.45)),
        ));
}

fn row() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: Val::Px(12.0),
        ..default()
    }
}

fn slot_grid(parent: &mut ChildSpawnerCommands, slots: impl IntoIterator<Item = SlotRef>) {
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(COLUMNS as u16, SLOT_PX),
            row_gap: Val::Px(4.0),
            column_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|grid| {
            for slot in slots {
                spawn_slot(grid, slot);
            }
        });
}

fn spawn_menu(
    mut commands: Commands,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    build: Res<BuildMode>,
    tab: Res<BuildTab>,
    session: Res<GameSession>,
) {
    spawn_menu_ui(
        &mut commands,
        *menu,
        &sim,
        &build,
        tab.0,
        session.creative,
        0.0,
    );
}

/// Reconstruit le menu ouvert (la liste des modules a changé).
fn rebuild_menu(
    mut rebuild: ResMut<RebuildMenu>,
    roots: Query<Entity, With<MenuRoot>>,
    recipe_list: Query<&ScrollPosition, With<RecipeList>>,
    mut commands: Commands,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    build: Res<BuildMode>,
    tab: Res<BuildTab>,
    session: Res<GameSession>,
) {
    if !std::mem::take(&mut rebuild.0) {
        return;
    }
    // La liste des recettes reste où le joueur l'a laissée.
    let recipe_scroll = recipe_list.iter().next().map_or(0.0, |p| p.0.y);
    for root in &roots {
        commands.entity(root).despawn();
    }
    spawn_menu_ui(
        &mut commands,
        *menu,
        &sim,
        &build,
        tab.0,
        session.creative,
        recipe_scroll,
    );
}

/// Molette sur la liste des recettes (l'assembleur en a plus que l'écran n'en montre).
fn scroll_recipes(
    mut wheel: MessageReader<MouseWheel>,
    mut view: Query<(&mut ScrollPosition, &ComputedNode), With<RecipeList>>,
) {
    let delta: f32 = wheel
        .read()
        .map(|e| {
            let step = if e.unit == MouseScrollUnit::Line {
                42.0
            } else {
                1.0
            };
            -e.y * step
        })
        .sum();
    let Ok((mut position, node)) = view.single_mut() else {
        return;
    };
    if delta != 0.0 {
        let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
        position.0.y = (position.0.y + delta).clamp(0.0, max);
    }
}

/// Touches 1 à 5 : onglets du menu de construction.
fn switch_build_tab(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<OpenMenu>,
    mut tab: ResMut<BuildTab>,
    mut rebuild: ResMut<RebuildMenu>,
) {
    if *menu != OpenMenu::Build {
        return;
    }
    const KEYS: [KeyCode; 5] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
    ];
    if let Some(category) = KEYS
        .iter()
        .zip(BuildCategory::ALL)
        .find(|(key, _)| keys.just_pressed(**key))
        .map(|(_, category)| category)
        && tab.0 != category
    {
        tab.0 = category;
        rebuild.0 = true;
    }
}

fn spawn_menu_ui(
    commands: &mut Commands,
    menu: OpenMenu,
    sim: &Simulation,
    build: &BuildMode,
    tab: BuildCategory,
    creative: bool,
    recipe_scroll: f32,
) {
    let kind = match menu {
        OpenMenu::Machine(id) => sim.world.building(id).map(|b| b.machine.kind()),
        _ => None,
    };
    let modules = match menu {
        OpenMenu::Machine(id) => sim.world.modules_of(id),
        _ => Vec::new(),
    };
    let recipe = match menu {
        OpenMenu::Machine(id) => match sim.world.building(id).map(|b| &b.machine) {
            Some(Machine::Crafter(a)) => a.recipe(),
            _ => None,
        },
        _ => None,
    };
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            GlobalZIndex(10),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                width: if matches!(menu, OpenMenu::Technology | OpenMenu::Map) {
                    Val::Percent(94.0)
                } else {
                    Val::Auto
                },
                height: if matches!(menu, OpenMenu::Technology | OpenMenu::Map) {
                    Val::Percent(92.0)
                } else {
                    Val::Auto
                },
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(18.0)),
                    row_gap: Val::Px(10.0),
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
            ))
            .with_children(|panel| {
                if menu == OpenMenu::Build {
                    spawn_build_menu(panel, build, sim, tab, creative);
                    return;
                }
                if menu == OpenMenu::Technology {
                    technology_tree::spawn(panel);
                    return;
                }
                if menu == OpenMenu::Map {
                    // Rempli par `map::update` (il a besoin de l'image et des bâtiments).
                    panel.spawn((
                        map::MapPanel,
                        Node {
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(10.0),
                            ..default()
                        },
                    ));
                    return;
                }
                if let Some(kind) = kind {
                    spawn_machine_section(
                        panel,
                        kind,
                        &modules,
                        recipe,
                        sim.world.deliveries(),
                        creative,
                        recipe_scroll,
                    );
                }
                panel.spawn((InventoryTitle, text("Inventaire", 18.0, Color::WHITE)));
                slot_grid(panel, (0..INVENTORY_SLOTS).map(SlotRef::Inventory));
                panel.spawn((MessageText, text("", 14.0, MUTED)));
                let close = if kind.is_some() {
                    "E ou Échap : fermer"
                } else if menu == OpenMenu::Technology {
                    "U ou Échap : fermer"
                } else {
                    "Tab ou Échap : fermer"
                };
                panel.spawn(text(
                    format!(
                        "Glisse une case vers une autre pour la déplacer · {close} · la simulation continue"
                    ),
                    13.0,
                    MUTED,
                ));
            });

            // Icône du glisser-déposer, au-dessus de tout, transparente aux clics.
            root.spawn((
                DragGhost,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(SLOT_PX),
                    height: Val::Px(SLOT_PX),
                    justify_content: JustifyContent::FlexEnd,
                    align_items: AlignItems::FlexEnd,
                    padding: UiRect::all(Val::Px(4.0)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    ..default()
                },
                BackgroundColor(SLOT_EMPTY),
                GlobalZIndex(20),
                Pickable::IGNORE,
                Visibility::Hidden,
            ))
            .with_child((
                DragGhostText,
                text("", 13.0, Color::WHITE),
                TextLayout::justify(Justify::Right),
                Pickable::IGNORE,
            ));
        });
}

fn technology_requirements(id: TechId, deliveries: &crate::simulation::hub::Deliveries) -> String {
    let mut parts: Vec<String> = tech::requirements(id)
        .into_iter()
        .map(|r| {
            format!(
                "{}/{}",
                r.delivered(deliveries).min(r.amount),
                r.quantity(r.amount)
            )
        })
        .collect();
    parts.extend(
        tech::required_returns(id)
            .into_iter()
            .map(|world| format!("premier retour de {world} (fusées à venir)")),
    );
    if parts.is_empty() {
        "Coût : aucun".to_string()
    } else {
        parts.join(" · ")
    }
}

fn technology_parents(id: TechId) -> String {
    let parents = &tech::technology(id).parents;
    if parents.is_empty() {
        return "Prérequis : aucun".to_string();
    }
    let parents = parents
        .iter()
        .map(|&p| tech::technology(p).name.as_str())
        .collect::<Vec<_>>()
        .join(" + ");
    format!("Prérequis : {parents}")
}

fn technology_unlocks(id: TechId) -> String {
    let unlocks = tech::unlock_names(id);
    if unlocks.is_empty() {
        "Débloque : —".to_string()
    } else {
        format!("Débloque : {}", unlocks.join(", "))
    }
}

/// Menu de construction : des onglets (Production, Énergie…), puis une carte par outil
/// de l'onglet, avec son prix ; les outils verrouillés indiquent la recherche à atteindre
/// et ne se sélectionnent pas.
fn spawn_build_menu(
    panel: &mut ChildSpawnerCommands,
    build: &BuildMode,
    sim: &Simulation,
    tab: BuildCategory,
    creative: bool,
) {
    panel.spawn(text("Construction", 20.0, Color::WHITE));
    // Le générateur créatif n'apparaît qu'en mode créatif.
    let shown = |tool: &BuildTool| creative || !tech::creative_only(tool.unlock());
    panel.spawn(row()).with_children(|tabs| {
        for (index, category) in BuildCategory::ALL.into_iter().enumerate() {
            let tools: Vec<BuildTool> = BuildTool::ALL
                .into_iter()
                .filter(|t| t.category() == category && shown(t))
                .collect();
            let available = tools
                .iter()
                .filter(|t| t.locked_reason(sim, creative).is_none())
                .count();
            let label = if tools.is_empty() {
                format!("{} · {} (bientôt)", index + 1, category.name())
            } else {
                format!(
                    "{} · {} ({available}/{})",
                    index + 1,
                    category.name(),
                    tools.len()
                )
            };
            spawn_choice(tabs, Action::Tab(category), &label, category == tab);
        }
    });
    let tools: Vec<BuildTool> = BuildTool::ALL
        .into_iter()
        .filter(|t| t.category() == tab && shown(t))
        .collect();
    panel
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(3, 230.0),
            row_gap: Val::Px(8.0),
            column_gap: Val::Px(8.0),
            min_height: Val::Px(380.0),
            align_content: AlignContent::Start,
            ..default()
        })
        .with_children(|grid| {
            if tools.is_empty() {
                grid.spawn(text(
                    "Rien pour l'instant : fondations, murs, escaliers et passerelles arriveront ici.",
                    14.0,
                    MUTED,
                ));
            }
            for tool in tools {
                let selected = build.active && build.tool == tool;
                let locked = tool.locked_reason(sim, creative);
                let mut card = grid.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(if locked.is_some() {
                        LOCKED_CARD
                    } else {
                        CARD_IDLE
                    }),
                    BorderColor::all(if selected { ACCENT } else { SLOT_BORDER }),
                ));
                if locked.is_none() {
                    card.insert((
                        PanelButton(Action::Select(tool)),
                        Card,
                        Button,
                        Hovered::default(),
                    ))
                    .observe(on_button);
                }
                card.with_children(|card| {
                    let name_color = if locked.is_some() {
                        MUTED
                    } else {
                        Color::WHITE
                    };
                    card.spawn((text(tool.name(), 17.0, name_color), Pickable::IGNORE));
                    match &locked {
                        Some(reason) => {
                            card.spawn((
                                text(capitalize(reason), 13.0, LOCKED_TEXT),
                                Pickable::IGNORE,
                            ));
                        }
                        None => {
                            card.spawn((text(tool.stats(), 14.0, ACCENT), Pickable::IGNORE));
                        }
                    }
                    let price = if creative {
                        "Gratuit (créatif)".to_string()
                    } else {
                        format!("Coût : {}", tool.cost_label())
                    };
                    card.spawn((text(price, 13.0, PRICE_TEXT), Pickable::IGNORE));
                    card.spawn((text(tool.description(), 13.0, MUTED), Pickable::IGNORE));
                });
            }
        });
    panel.spawn(row()).with_children(|r| {
        if build.active {
            spawn_button(r, Action::StopBuilding, "Arrêter de construire");
        }
        r.spawn(text(
            "Clic : choisir · 1 à 5 : onglets · B ou Échap : fermer · en construction, Échap arrête",
            13.0,
            MUTED,
        ));
    });
}

fn spawn_machine_section(
    panel: &mut ChildSpawnerCommands,
    kind: BuildingKind,
    modules: &[(BuildingId, Module)],
    recipe: Option<CraftRecipe>,
    deliveries: &crate::simulation::hub::Deliveries,
    creative: bool,
    recipe_scroll: f32,
) {
    panel.spawn((MachineInfo, text("", 16.0, Color::WHITE)));
    if kind.module_slots() > 0 {
        panel.spawn(row()).with_children(|r| {
            r.spawn((ModulesInfo, text("", 15.0, ACCENT)));
            for (id, module) in modules {
                spawn_button(
                    r,
                    Action::RemoveModule(*id),
                    &format!("Retirer {}", module.kind.short_name()),
                );
            }
        });
    }
    match kind {
        BuildingKind::Extractor => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                r.spawn(text("Sortie", 15.0, MUTED));
                spawn_slot(r, SlotRef::Output);
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Furnace => {
            panel.spawn(row()).with_children(|r| {
                r.spawn(text("Entrée", 15.0, MUTED));
                spawn_slot(r, SlotRef::Input(0));
                progress_bar(r, Val::Px(160.0));
                spawn_slot(r, SlotRef::Output);
                r.spawn(text("Sortie", 15.0, MUTED));
            });
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Deposit, "Déposer du minerai");
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Assembler | BuildingKind::Crusher | BuildingKind::Mill => {
            // Les recettes débloquées d'abord, chacun des deux groupes dans l'ordre du jeu.
            let mut choices: Vec<(CraftRecipe, bool)> = kind
                .crafter()
                .into_iter()
                .flat_map(|c| c.recipes())
                .map(|r| {
                    let unlocked = tech::is_unlocked(Unlock::Recipe(r), deliveries, creative);
                    (r, unlocked)
                })
                .collect();
            choices.sort_by_key(|&(_, unlocked)| !unlocked);
            panel
                .spawn((
                    RecipeList,
                    ScrollPosition(Vec2::new(0.0, recipe_scroll)),
                    Node {
                        flex_direction: FlexDirection::Column,
                        max_height: Val::Vh(24.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ))
                .with_children(|viewport| {
                    viewport
                        .spawn(Node {
                            display: Display::Grid,
                            grid_template_columns: RepeatedGridTrack::px(4, 142.0),
                            row_gap: Val::Px(5.0),
                            column_gap: Val::Px(5.0),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|r| {
                            // Au-delà de trois rangées, la liste défile.
                            let title = if choices.len() > 11 {
                                "Recette\n(molette : défiler)"
                            } else {
                                "Recette"
                            };
                            r.spawn(text(title, 15.0, MUTED));
                            for (choice, unlocked) in choices {
                                spawn_recipe_option(r, choice, recipe == Some(choice), unlocked);
                            }
                        });
                });
            panel.spawn(row()).with_children(|r| match recipe {
                None => {
                    r.spawn(text(
                        "Choisis une recette : ses entrées apparaîtront ici.",
                        15.0,
                        MUTED,
                    ));
                }
                Some(recipe) => {
                    let inputs = recipe.inputs().len();
                    r.spawn(text(
                        if inputs > 1 { "Entrées" } else { "Entrée" },
                        15.0,
                        MUTED,
                    ));
                    for port in 0..inputs {
                        spawn_slot(r, SlotRef::Input(port as u8));
                    }
                    progress_bar(r, Val::Px(160.0));
                    spawn_slot(r, SlotRef::Output);
                    r.spawn(text("Sortie", 15.0, MUTED));
                }
            });
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Deposit, "Déposer les ingrédients");
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Storage => {
            slot_grid(panel, (0..STORAGE_SLOTS).map(SlotRef::Storage));
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::StoreAll, "Tout ranger");
            });
        }
        BuildingKind::Generator => {
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::BiomassBurner | BuildingKind::CoalGenerator => {
            panel.spawn(row()).with_children(|r| {
                r.spawn(text("Combustible", 15.0, MUTED));
                spawn_slot(r, SlotRef::Input(0));
                r.spawn(text("en cours", 15.0, MUTED));
                progress_bar(r, Val::Px(160.0));
            });
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Deposit, "Déposer du combustible");
                spawn_button(r, Action::TakeAll, "Reprendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Hub => {
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::DeliverAll, "Livrer tout l'inventaire");
            });
        }
        BuildingKind::Pole
        | BuildingKind::Foundation
        | BuildingKind::Splitter
        | BuildingKind::Merger => {}
    }
    // Espace avant l'inventaire.
    panel.spawn(Node {
        height: Val::Px(6.0),
        ..default()
    });
}

fn spawn_recipe_option(
    parent: &mut ChildSpawnerCommands,
    recipe: CraftRecipe,
    selected: bool,
    unlocked: bool,
) {
    if unlocked {
        spawn_choice(parent, Action::SetRecipe(recipe), recipe.name(), selected);
        return;
    }
    let research = tech::technology_for_unlock(Unlock::Recipe(recipe))
        .map_or("recherche", |technology| {
            tech::technology(technology).name.as_str()
        });
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(LOCKED_CARD),
            BorderColor::all(SLOT_BORDER),
            Pickable::IGNORE,
        ))
        .with_children(|card| {
            card.spawn((text(recipe.name(), 14.0, MUTED), Pickable::IGNORE));
            card.spawn((
                text(format!("Verrouillée · {research}"), 11.0, LOCKED_TEXT),
                Pickable::IGNORE,
            ));
        });
}

/// Réagit à un clic sur un bouton ou une carte d'un menu.
fn on_button(
    activate: On<Activate>,
    buttons: Query<&PanelButton>,
    menu: Res<OpenMenu>,
    mut build: ResMut<BuildMode>,
    mut sim: ResMut<Simulation>,
    mut inventory: ResMut<PlayerInventory>,
    session: Res<GameSession>,
    mut message: ResMut<PanelMessage>,
    mut rebuild: ResMut<RebuildMenu>,
    mut tab: ResMut<BuildTab>,
    mut next: ResMut<NextState<PlayState>>,
) {
    let Ok(PanelButton(action)) = buttons.get(activate.entity) else {
        return;
    };
    if let Action::Tab(category) = *action {
        if tab.0 != category {
            tab.0 = category;
            rebuild.0 = true;
        }
        return;
    }
    if let Action::SetRecipe(recipe) = *action
        && !tech::is_unlocked(
            Unlock::Recipe(recipe),
            sim.world.deliveries(),
            session.creative,
        )
    {
        let name = tech::technology_for_unlock(Unlock::Recipe(recipe))
            .map_or("la technologie correspondante", |technology| {
                tech::technology(technology).name.as_str()
            });
        message.0 = format!("Recette verrouillée : débloque « {name} ».");
        return;
    }
    match *action {
        Action::Select(tool) => {
            build.select(tool);
            info!("Outil de construction : {}", tool.name());
            next.set(PlayState::Running);
            return;
        }
        Action::StopBuilding => {
            build.stop();
            next.set(PlayState::Running);
            return;
        }
        Action::DeliverAll => {
            let OpenMenu::Machine(hub) = *menu else {
                return;
            };
            let mut delivered = 0;
            for kind in ItemKind::all() {
                let count = inventory.0.count(kind);
                if count == 0 {
                    continue;
                }
                // D'abord retirer de l'inventaire, puis compter : rien n'est dupliqué.
                let removed = inventory.0.remove(kind, count);
                if sim.world.deliver_by_hand(hub, kind, u64::from(removed)) {
                    delivered += removed;
                } else {
                    inventory.0.add(kind, removed);
                }
            }
            message.0 = if delivered == 0 {
                "Rien à livrer : l'inventaire est vide.".to_string()
            } else {
                format!("{delivered} objet(s) livré(s) au hub.")
            };
            info!("{}", message.0);
            return;
        }
        Action::RemoveModule(id) => {
            if let Some(module) = sim.world.detach_module(id) {
                message.0 = format!(
                    "{} retiré : il disparaît du toit (contenu de la machine conservé).",
                    module.kind.name()
                );
                info!("{}", message.0);
            }
            rebuild.0 = true;
            return;
        }
        _ => {}
    }
    let OpenMenu::Machine(id) = *menu else {
        return;
    };
    let Some(building) = sim.world.building_mut(id) else {
        return;
    };
    message.0 = match (*action, &mut building.machine) {
        (Action::Toggle, machine) => {
            let on = !machine.enabled();
            machine.set_enabled(on);
            format!(
                "{} {}.",
                machine.kind().name(),
                if on { "allumé" } else { "éteint" }
            )
        }
        (Action::TakeAll, Machine::Extractor(e)) => {
            let output = e.output_mut();
            let kind = output.kind();
            let moved = transfer(output, &mut inventory.0);
            take_message(kind, moved, output.count())
        }
        (Action::TakeAll, Machine::Furnace(f)) => match f.output().kind() {
            None => "La sortie est vide.".to_string(),
            Some(kind) => {
                let moved = take_from_slot(f.output_mut(), &mut inventory.0);
                take_message(kind, moved, f.output().count())
            }
        },
        (Action::Deposit, Machine::FuelGenerator(g)) => {
            let fuel = g.kind().fuel();
            match g.load_from(&mut inventory.0) {
                0 if g.fuel().count() >= g.fuel().capacity() => {
                    "La réserve est pleine.".to_string()
                }
                0 => format!("Pas de {} dans l'inventaire.", fuel.name()),
                n => format!("{} {}.", fuel.quantity(n), fuel.agree(n, "déposé")),
            }
        }
        (Action::TakeAll, Machine::FuelGenerator(g)) => match g.fuel().kind() {
            None => "La réserve est vide.".to_string(),
            Some(kind) => {
                let moved = take_from_slot(g.fuel_mut(), &mut inventory.0);
                take_message(kind, moved, g.fuel().count())
            }
        },
        (Action::TakeAll, Machine::Storage(chest)) => {
            let moved = move_all(chest, &mut inventory.0);
            format!("{moved} objet(s) récupéré(s) du coffre.")
        }
        (Action::StoreAll, Machine::Storage(chest)) => {
            let moved = move_all(&mut inventory.0, chest);
            format!("{moved} objet(s) rangé(s) dans le coffre.")
        }
        (Action::Deposit, Machine::Furnace(f)) => match f.load_from(&mut inventory.0) {
            Some((kind, moved)) => format!(
                "{} {} dans le four.",
                kind.quantity(moved),
                kind.agree(moved, "déposé")
            ),
            None if f.input().count() >= f.input().capacity() => "L'entrée est pleine.".to_string(),
            None => "Aucun minerai compatible dans l'inventaire.".to_string(),
        },
        (Action::TakeAll, Machine::Crafter(a)) => match a.output().kind() {
            None => "La sortie est vide.".to_string(),
            Some(kind) => {
                let moved = take_from_slot(a.output_mut(), &mut inventory.0);
                take_message(kind, moved, a.output().count())
            }
        },
        (Action::Deposit, Machine::Crafter(a)) => {
            let moved = a.load_from(&mut inventory.0);
            match (a.recipe(), moved.is_empty()) {
                (None, _) => "Choisis d'abord une recette.".to_string(),
                (Some(_), true) => {
                    "Rien à déposer : pas d'ingrédient de cette recette dans l'inventaire, ou entrées pleines."
                        .to_string()
                }
                (Some(_), false) => {
                    let list: Vec<String> = moved
                        .iter()
                        .map(|&(kind, n)| format!("{} {}", kind.quantity(n), kind.agree(n, "déposé")))
                        .collect();
                    format!("{} dans le {}.", list.join(", "), a.kind().name())
                }
            }
        }
        (Action::SetRecipe(recipe), Machine::Crafter(a)) => {
            if a.recipe() == Some(recipe) {
                format!("Recette déjà choisie : {}.", recipe.describe())
            } else {
                // Avant de changer, la machine rend son contenu (rien ne se perd).
                let mut moved = 0;
                for port in 0..CRAFTER_MAX_INPUTS {
                    if let Some(slot) = a.input_mut(port) {
                        moved += take_from_slot(slot, &mut inventory.0);
                    }
                }
                moved += take_from_slot(a.output_mut(), &mut inventory.0);
                if a.set_recipe(recipe) {
                    rebuild.0 = true;
                    let returned = if moved > 0 {
                        format!(" {moved} objet(s) repris dans l'inventaire.")
                    } else {
                        String::new()
                    };
                    format!("Recette : {}.{returned}", recipe.describe())
                } else {
                    format!(
                        "Inventaire plein : fais de la place pour vider le {} avant de changer de recette.",
                        a.kind().name()
                    )
                }
            }
        }
        _ => return,
    };
    info!(
        "{} #{} : {}",
        building.machine.kind().name(),
        id.0,
        message.0
    );
}

/// Déplace tout ce qui rentre d'un inventaire vers un autre ; retourne le nombre déplacé.
fn move_all(from: &mut Inventory, to: &mut Inventory) -> u32 {
    let mut moved = 0;
    for index in 0..from.slots().len() {
        let Some(stack) = from.slot(index) else {
            continue;
        };
        let wanted = stack.count.min(to.space_for(stack.kind));
        let taken = from.take_at(index, wanted);
        let added = to.add(stack.kind, taken);
        debug_assert_eq!(taken, added, "conservation des objets");
        moved += added;
    }
    moved
}

fn take_message(kind: ItemKind, moved: u32, left: u32) -> String {
    let taken = |n: u32| kind.agree(n, "récupéré");
    match (moved, left) {
        (0, 0) => "La sortie est vide.".to_string(),
        (0, _) => format!(
            "Inventaire plein : impossible de prendre {}.",
            kind.quantity(left)
        ),
        (_, 0) => format!("{} {}.", kind.quantity(moved), taken(moved)),
        _ => format!(
            "{} {} ; inventaire plein, {left} {} dans la machine.",
            kind.quantity(moved),
            taken(moved),
            if left > 1 { "restent" } else { "reste" }
        ),
    }
}

/// Début d'un glisser-déposer : on retient la case d'origine (pour l'icône sous la souris).
fn on_drag_start(
    drag: On<PointerDragStart>,
    slots: Query<&SlotBox>,
    mut dragging: ResMut<Dragging>,
) {
    if drag.button == PointerButton::Primary
        && let Ok(SlotBox(slot)) = slots.get(drag.entity)
    {
        dragging.0 = Some(*slot);
    }
}

fn on_drag_end(_drag: On<PointerDragEnd>, mut dragging: ResMut<Dragging>) {
    dragging.0 = None;
}

/// Lâcher d'une case sur une autre : applique le déplacement (avec conservation).
fn on_drop(
    drop: On<PointerDragDrop>,
    slots: Query<&SlotBox>,
    menu: Res<OpenMenu>,
    mut sim: ResMut<Simulation>,
    mut inventory: ResMut<PlayerInventory>,
    mut message: ResMut<PanelMessage>,
) {
    if drop.button != PointerButton::Primary {
        return;
    }
    let (Ok(SlotBox(from)), Ok(SlotBox(to))) = (slots.get(drop.dropped), slots.get(drop.entity))
    else {
        return;
    };
    let machine = match *menu {
        OpenMenu::Machine(id) => sim.world.building_mut(id).map(|b| &mut b.machine),
        _ => None,
    };
    if let Some(text) = apply_drag(*from, *to, machine, &mut inventory.0) {
        message.0 = text;
    }
}

/// Applique un glisser-déposer entre deux cases. Retourne un message en cas de refus.
fn apply_drag(
    from: SlotRef,
    to: SlotRef,
    machine: Option<&mut Machine>,
    inventory: &mut Inventory,
) -> Option<String> {
    use SlotRef::{Input, Output, Storage};
    match (from, to, machine) {
        (SlotRef::Inventory(i), SlotRef::Inventory(j), _) => inventory.move_within(i, j),
        (SlotRef::Inventory(i), Storage(j), Some(Machine::Storage(chest))) => {
            move_between(inventory, i, chest, j);
        }
        (Storage(i), SlotRef::Inventory(j), Some(Machine::Storage(chest))) => {
            move_between(chest, i, inventory, j);
        }
        (Storage(i), Storage(j), Some(Machine::Storage(chest))) => chest.move_within(i, j),
        (SlotRef::Inventory(i), Input(_), Some(Machine::Furnace(f))) => {
            let stack = inventory.slot(i)?;
            let wanted = stack.count.min(f.input_space_for(stack.kind));
            if wanted == 0 {
                return Some(format!(
                    "Le four n'accepte pas de {} ici.",
                    stack.kind.name()
                ));
            }
            let taken = inventory.take_at(i, wanted);
            let added = f.insert(stack.kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        (SlotRef::Inventory(i), Input(_), Some(Machine::FuelGenerator(g))) => {
            let stack = inventory.slot(i)?;
            let wanted = stack.count.min(g.input_space_for(stack.kind));
            if wanted == 0 {
                return Some(format!(
                    "Ce générateur ne brûle que ceci : {}.",
                    g.kind().fuel().name()
                ));
            }
            let taken = inventory.take_at(i, wanted);
            let added = g.insert(stack.kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        (SlotRef::Inventory(i), Input(_), Some(Machine::Crafter(a))) => {
            // L'ingrédient va dans son entrée, quelle que soit la case visée.
            let stack = inventory.slot(i)?;
            let wanted = stack.count.min(a.input_space_for(stack.kind));
            if wanted == 0 {
                return Some(match a.recipe() {
                    None => "Choisis d'abord une recette.".to_string(),
                    Some(_) if a.input_index_of(stack.kind).is_some() => {
                        "Cette entrée est pleine.".to_string()
                    }
                    Some(recipe) => format!(
                        "La recette « {} » n'utilise pas de {}.",
                        recipe.name(),
                        stack.kind.name()
                    ),
                });
            }
            let taken = inventory.take_at(i, wanted);
            let added = a.insert(stack.kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        (Input(_) | Output, SlotRef::Inventory(j), Some(machine)) => {
            // Reprendre à la main l'entrée ou la sortie d'une machine, vers une case précise.
            let (kind, count) = match (from, &*machine) {
                (Output, Machine::Extractor(e)) => (e.output().kind(), e.output().count()),
                (Output, Machine::Furnace(f)) => f.output().stack().map(|s| (s.kind, s.count))?,
                (Input(_), Machine::Furnace(f)) => f.input().stack().map(|s| (s.kind, s.count))?,
                (Input(_), Machine::FuelGenerator(g)) => {
                    g.fuel().stack().map(|s| (s.kind, s.count))?
                }
                (Output, Machine::Crafter(a)) => a.output().stack().map(|s| (s.kind, s.count))?,
                (Input(port), Machine::Crafter(a)) => a
                    .input(usize::from(port))?
                    .stack()
                    .map(|s| (s.kind, s.count))?,
                _ => return None,
            };
            let wanted = count.min(inventory.space_at(j, kind));
            if wanted == 0 {
                return (count > 0).then(|| "Cette case contient déjà autre chose.".to_string());
            }
            let taken = match (from, machine) {
                (Output, Machine::Extractor(e)) => e.output_mut().take(wanted),
                (Output, Machine::Furnace(f)) => f.output_mut().take(wanted),
                (Input(_), Machine::Furnace(f)) => f.input_mut().take(wanted),
                (Input(_), Machine::FuelGenerator(g)) => g.fuel_mut().take(wanted),
                (Output, Machine::Crafter(a)) => a.output_mut().take(wanted),
                (Input(port), Machine::Crafter(a)) => a
                    .input_mut(usize::from(port))
                    .map_or(0, |slot| slot.take(wanted)),
                _ => 0,
            };
            let added = inventory.add_at(j, kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        _ => return Some("Impossible de déposer ici.".to_string()),
    }
    None
}

fn item_color(kind: ItemKind) -> Color {
    match kind {
        ItemKind::IronOre => Color::srgb(0.50, 0.26, 0.18),
        ItemKind::CopperOre => Color::srgb(0.78, 0.46, 0.20),
        ItemKind::GoldOre => Color::srgb(0.92, 0.75, 0.24),
        ItemKind::Stone => Color::srgb(0.48, 0.49, 0.48),
        ItemKind::Coal => Color::srgb(0.17, 0.18, 0.19),
        ItemKind::CrudeOil => Color::srgb(0.11, 0.075, 0.055),
        ItemKind::UraniumOre => Color::srgb(0.32, 0.72, 0.28),
        ItemKind::IronPlate => Color::srgb(0.55, 0.58, 0.62),
        ItemKind::CopperPlate => Color::srgb(0.85, 0.52, 0.32),
        ItemKind::GoldPlate => Color::srgb(0.96, 0.79, 0.22),
        ItemKind::StoneBrick => Color::srgb(0.54, 0.54, 0.51),
        ItemKind::Carbon => Color::srgb(0.22, 0.23, 0.25),
        ItemKind::SteelPlate => Color::srgb(0.47, 0.53, 0.60),
        ItemKind::Plastic => Color::srgb(0.82, 0.80, 0.69),
        ItemKind::UraniumPlate => Color::srgb(0.49, 0.78, 0.35),
        ItemKind::UraniumFuelRod => Color::srgb(0.42, 0.68, 0.27),
        ItemKind::NuclearCore => Color::srgb(0.22, 0.85, 0.45),
        ItemKind::FusionCore => Color::srgb(0.26, 0.72, 0.88),
        ItemKind::QuantumProcessor => Color::srgb(0.56, 0.42, 0.91),
        ItemKind::IronGear => Color::srgb(0.36, 0.38, 0.43),
        ItemKind::CopperWire => Color::srgb(0.88, 0.62, 0.22),
        ItemKind::Circuit => Color::srgb(0.16, 0.50, 0.30),
        ItemKind::AdvancedCircuit => Color::srgb(0.19, 0.68, 0.61),
        ItemKind::Battery => Color::srgb(0.42, 0.62, 0.82),
        ItemKind::PowerCell => Color::srgb(0.40, 0.82, 0.93),
        ItemKind::CrushedIronOre => Color::srgb(0.62, 0.40, 0.32),
        ItemKind::CrushedCopperOre => Color::srgb(0.88, 0.62, 0.36),
        ItemKind::IronRod => Color::srgb(0.66, 0.68, 0.72),
        ItemKind::ElectricMotor => Color::srgb(0.28, 0.40, 0.56),
        ItemKind::Biomass => Color::srgb(0.38, 0.55, 0.22),
        ItemKind::Quartz => Color::srgb(0.88, 0.86, 0.94),
        ItemKind::Limestone => Color::srgb(0.84, 0.79, 0.64),
        ItemKind::Clay => Color::srgb(0.60, 0.50, 0.44),
        ItemKind::Bauxite => Color::srgb(0.76, 0.27, 0.22),
        ItemKind::Cassiterite => Color::srgb(0.30, 0.20, 0.15),
        ItemKind::RockSalt => Color::srgb(0.95, 0.72, 0.70),
        ItemKind::FlakeGraphite => Color::srgb(0.33, 0.35, 0.42),
        ItemKind::Magnesite => Color::srgb(0.76, 0.88, 0.74),
        _ => {
            let [r, g, b] = kind.generated_rgb();
            Color::srgb(r, g, b)
        }
    }
}

/// Ligne d'état électrique d'un bâtiment.
fn power_line(world: &SimWorld, id: BuildingId, consumer: bool) -> String {
    let Some(stats) = world.network_stats(id) else {
        return String::new();
    };
    if stats.members.len() == 1 {
        return if consumer {
            format!(
                "Non relié : pose un poteau à moins de {POLE_RANGE_M:.0} m, relié à un générateur"
            )
        } else {
            format!("Isolé : pose un poteau à moins de {POLE_RANGE_M:.0} m")
        };
    }
    format!(
        "Réseau de {} bâtiments : {} kW produits · {} kW demandés · alimentation {} %",
        stats.members.len(),
        stats.produced_w / 1000,
        stats.demanded_w / 1000,
        stats.satisfaction / 10
    )
}

/// Recherche accessible suivante et les livraisons qui lui manquent.
fn goal_line(world: &SimWorld, creative: bool) -> String {
    if creative {
        return "Mode créatif : tout est débloqué, construction gratuite".into();
    }
    let deliveries = world.deliveries();
    let completed = tech::technologies_completed(deliveries, false);
    match tech::next_goal(deliveries) {
        Some(id) => format!(
            "Technologies {completed}/{} · {}\nLivrer : {} → {}",
            tech::technology_count(),
            tech::technology(id).name,
            technology_requirements(id, deliveries),
            technology_unlocks(id)
        ),
        None => format!(
            "Plus de recherche accessible pour l'instant ({completed}/{}).",
            tech::technology_count()
        ),
    }
}

/// Technologies déjà annoncées : aucune notification pour les recherches acquises avant
/// l'ouverture du monde ou chargées depuis une sauvegarde.
fn init_announced_technologies(
    mut commands: Commands,
    sim: Res<Simulation>,
    session: Res<GameSession>,
) {
    let completed = tech::research_states(sim.world.deliveries(), session.creative)
        .into_iter()
        .map(|state| state == ResearchState::Complete)
        .collect();
    commands.insert_resource(AnnouncedTechnologies(completed));
}

/// Progression technologique en haut à droite et notifications de recherche.
fn spawn_goal_hud(mut commands: Commands) {
    commands.spawn((
        GoalTracker,
        text("", 15.0, Color::WHITE),
        text_shadow(),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            right: Val::Px(12.0),
            ..default()
        },
        Pickable::IGNORE,
    ));
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                top: Val::Px(90.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child((
            Toast,
            text("", 22.0, ACCENT),
            text_shadow(),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Node {
                padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
}

fn update_goal_hud(
    sim: Res<Simulation>,
    session: Res<GameSession>,
    time: Res<Time>,
    mut announced: ResMut<AnnouncedTechnologies>,
    mut until: ResMut<ToastUntil>,
    mut tracker: Single<&mut Text, (With<GoalTracker>, Without<Toast>)>,
    toast: Single<(&mut Text, &mut Visibility), (With<Toast>, Without<GoalTracker>)>,
) {
    let wanted = goal_line(&sim.world, session.creative);
    if tracker.0 != wanted {
        tracker.0 = wanted;
    }

    let (mut toast_text, mut visibility) = toast.into_inner();
    if announced.0.len() != tech::technology_count() {
        announced.0.resize(tech::technology_count(), false);
    }
    let mut newly_researched = Vec::new();
    let states = tech::research_states(sim.world.deliveries(), session.creative);
    for id in tech::technologies() {
        let researched = states[id.index()] == ResearchState::Complete;
        if researched && !announced.0[id.index()] {
            announced.0[id.index()] = true;
            newly_researched.push(tech::technology(id).name.as_str());
        }
    }
    if !newly_researched.is_empty() {
        toast_text.0 = format!("Recherche débloquée : {} !", newly_researched.join(" · "));
        info!("{}", toast_text.0);
        until.0 = time.elapsed_secs() + 6.0;
    }
    let show = time.elapsed_secs() < until.0;
    let wanted = if show {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *visibility != wanted {
        *visibility = wanted;
    }
}

/// Ligne « Modules » : liste et statistiques résultantes de la machine.
fn modules_line(world: &SimWorld, id: BuildingId, machine: &Machine) -> String {
    let slots = machine.kind().module_slots();
    let modules = world.modules_of(id);
    let names: Vec<&str> = modules.iter().map(|(_, m)| m.kind.short_name()).collect();
    let stats = world.stats_of(id);
    let demand = match machine {
        Machine::Extractor(e) => e.power_demand_w(),
        Machine::Furnace(f) => f.power_demand_w(),
        Machine::Crafter(a) => a.power_demand_w(),
        _ => 0,
    };
    if stats == MachineStats::BASE && modules.is_empty() {
        return format!("Modules (0/{slots}) : aucun — fixe-en depuis le menu de construction (B)");
    }
    format!(
        "Modules ({}/{slots}) : {} · vitesse {} % · consommation {} % ({} kW en marche)",
        modules.len(),
        names.join(", "),
        stats.speed_percent,
        stats.power_percent,
        demand / 1000
    )
}

/// Ligne décrivant les convoyeurs branchés sur un bâtiment.
fn belts_line(world: &SimWorld, id: BuildingId) -> String {
    let incoming = world.conveyors().filter(|(_, c)| c.to == id).count();
    let outgoing = world.conveyors().filter(|(_, c)| c.from == id).count();
    match (incoming, outgoing) {
        (0, 0) => String::new(),
        _ => format!(
            "\nConvoyeurs : {} en entrée · {} en sortie ({}/min max chacun)",
            incoming,
            outgoing,
            conveyor_max_rate_per_min()
        ),
    }
}

fn machine_info(world: &SimWorld, deposits: &Deposits, id: BuildingId) -> String {
    let Some(building) = world.building(id) else {
        return String::new();
    };
    let now = world.clock().tick();
    let belts = belts_line(world, id);
    match &building.machine {
        Machine::Extractor(e) => {
            let deposit = deposits.0.get(e.deposit);
            format!(
                "Extracteur #{} — gisement de {} {}\n\
                 État : {} · {:.1}/min théorique (nominal {}) · {:.1}/min réel · {} produits\n{}{belts}",
                id.0,
                deposit.map_or("?", |d| d.kind.name()),
                deposit.map_or("?", |d| d.purity.name()),
                e.state().name(),
                e.effective_rate_per_min(),
                e.rate_per_min(),
                e.measured_rate_per_min(now),
                e.produced_total(),
                power_line(world, id, true),
            )
        }
        Machine::Furnace(f) => {
            let recipe = f.recipe().map_or_else(
                || "aucune recette : dépose du minerai".to_string(),
                |r| {
                    // Énergie par plaque : puissance demandée × durée réelle (vitesse comprise).
                    let energy_kj = r.energy_j(f.power_demand_w()) * 100
                        / u64::from(f.stats.speed_percent)
                        / 1000;
                    format!(
                        "{} → {} ({:.2} s, {energy_kj} kJ)",
                        r.input.name(),
                        r.output.name(),
                        f.craft_seconds(r)
                    )
                },
            );
            format!(
                "Four #{} — {recipe}\nÉtat : {} · {} fabrication(s) terminée(s)\n{}{belts}",
                id.0,
                f.state().name(),
                f.crafted_total(),
                power_line(world, id, true),
            )
        }
        Machine::Crafter(a) => {
            let recipe = a.recipe().map_or_else(
                || "aucune recette : choisis-en une ci-dessous".to_string(),
                |r| {
                    let seconds = a.craft_seconds(r);
                    let (kind, count) = r.output();
                    let per_min = 60.0 / seconds * count as f32;
                    // Énergie par fabrication : puissance demandée × durée réelle.
                    let energy_kj = a.power_demand_w() * u64::from(r.duration_ticks()) * 100
                        / u64::from(TICK_RATE_HZ)
                        / u64::from(a.stats.speed_percent)
                        / 1000;
                    format!(
                        "{} ({seconds:.2} s, {energy_kj} kJ) · {per_min:.0} {}/min",
                        r.describe(),
                        kind.quantity(2)
                            .split_once(' ')
                            .map_or("", |(_, unit)| unit),
                    )
                },
            );
            format!(
                "{} #{} — {recipe}\nÉtat : {} · {} fabrication(s) terminée(s)\n{}{belts}",
                a.kind().building().name(),
                id.0,
                a.state().name(),
                a.crafted_total(),
                power_line(world, id, true),
            )
        }
        Machine::Storage(chest) => {
            let used = chest.slots().iter().flatten().count();
            let total: u32 = ItemKind::all().map(|k| chest.count(k)).sum();
            format!(
                "Coffre #{} — {total} objet(s) · {used}/{STORAGE_SLOTS} cases occupées\n\
                 Entrée à l'arrière (bloc bleu), sortie à l'avant (bloc jaune){belts}",
                id.0
            )
        }
        Machine::Hub => {
            let deliveries = world.deliveries();
            let totals: Vec<String> = ItemKind::all()
                .filter(|k| deliveries.total(*k) > 0)
                .map(|k| k.quantity(deliveries.total(k) as u32))
                .collect();
            format!(
                "Hub de livraison #{} — tous hubs confondus : {} objet(s) livré(s), {}/min\n{}\nTotaux : {}{belts}",
                id.0,
                deliveries.grand_total(),
                deliveries.per_minute(now),
                goal_line(world, false),
                if totals.is_empty() {
                    "rien pour l'instant".to_string()
                } else {
                    totals.join(" · ")
                }
            )
        }
        Machine::Generator(g) => format!(
            "Générateur #{} — {}\n{}",
            id.0,
            if g.enabled {
                format!("produit {} kW", GENERATOR_POWER_W / 1000)
            } else {
                "éteint".to_string()
            },
            power_line(world, id, false),
        ),
        Machine::FuelGenerator(g) => {
            let autonomy = g.autonomy_s();
            let water = match g.kind() {
                GeneratorKind::Biomass => {
                    "Biomasse : récolte les arbres et buissons (clic gauche)".to_string()
                }
                GeneratorKind::Coal => "Charbon par l'avant · eau pompée sur place".to_string(),
            };
            format!(
                "{} #{} — {}\nFournit {} kW sur {} kW · autonomie à pleine charge {} min {:02} s · {} {} entamée(s)\n{water}\n{}{belts}",
                building.machine.kind().name(),
                id.0,
                if g.state() == MachineState::WaitingInput {
                    "sans combustible"
                } else {
                    g.state().name()
                },
                g.output_w() / 1000,
                g.kind().power_w() / 1000,
                autonomy / 60,
                autonomy % 60,
                g.burned_total(),
                g.kind().fuel().name(),
                power_line(world, id, false),
            )
        }
        Machine::Splitter(r) | Machine::Merger(r) => {
            let waiting: Vec<String> = r.queue().map(|k| k.name().to_string()).collect();
            let rule = if building.machine.kind() == BuildingKind::Splitter {
                "Sert ses sorties branchées à tour de rôle (devant, gauche, droite) ; une sortie bloquée est sautée."
            } else {
                "Prend ses entrées à tour de rôle (derrière, gauche, droite) ; une entrée vide est sautée."
            };
            format!(
                "{} #{} — {} objet(s) passés · en attente : {}\n{rule}{belts}",
                building.machine.kind().name(),
                id.0,
                r.passed_total(),
                if waiting.is_empty() {
                    "rien".to_string()
                } else {
                    waiting.join(", ")
                },
            )
        }
        Machine::Foundation => format!(
            "Fondation #{} — dalle de 4 × 4 m\nRien à régler : construis dessus, ou démonte-la (clic droit en construction) quand plus rien n'y repose.",
            id.0
        ),
        Machine::Pole => format!(
            "Poteau électrique #{} — portée {POLE_RANGE_M:.0} m\n{}",
            id.0,
            power_line(world, id, false),
        ),
    }
}

/// Contenu d'une case : (objet, quantité), ou `None` si elle est vide.
fn slot_content(
    slot: SlotRef,
    machine: Option<&Machine>,
    inventory: &Inventory,
) -> Option<(ItemKind, u32)> {
    let stack = match (slot, machine) {
        (SlotRef::Inventory(i), _) => inventory.slot(i).map(|s| (s.kind, s.count)),
        (SlotRef::Storage(i), Some(Machine::Storage(chest))) => {
            chest.slot(i).map(|s| (s.kind, s.count))
        }
        (SlotRef::Output, Some(Machine::Extractor(e))) => {
            Some((e.output().kind(), e.output().count()))
        }
        (SlotRef::Output, Some(Machine::Furnace(f))) => {
            f.output().stack().map(|s| (s.kind, s.count))
        }
        (SlotRef::Input(_), Some(Machine::Furnace(f))) => {
            f.input().stack().map(|s| (s.kind, s.count))
        }
        (SlotRef::Output, Some(Machine::Crafter(a))) => {
            a.output().stack().map(|s| (s.kind, s.count))
        }
        (SlotRef::Input(_), Some(Machine::FuelGenerator(g))) => {
            g.fuel().stack().map(|s| (s.kind, s.count))
        }
        (SlotRef::Input(port), Some(Machine::Crafter(a))) => a
            .input(usize::from(port))
            .and_then(|slot| slot.stack())
            .map(|s| (s.kind, s.count)),
        _ => None,
    };
    stack.filter(|(_, count)| *count > 0)
}

fn update_menu(
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    deposits: Res<Deposits>,
    inventory: Res<PlayerInventory>,
    message: Res<PanelMessage>,
    dragging: Res<Dragging>,
    mut boxes: Query<(&SlotBox, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<(
        &mut Text,
        Option<&SlotText>,
        Has<MachineInfo>,
        Has<MessageText>,
        Has<InventoryTitle>,
        Has<ToggleLabel>,
        Has<ModulesInfo>,
    )>,
    mut fill: Query<&mut Node, With<ProgressFill>>,
    mut next: ResMut<NextState<PlayState>>,
) {
    let machine = match *menu {
        OpenMenu::Machine(id) => match sim.world.building(id) {
            Some(b) => Some((id, &b.machine)),
            None => {
                // La machine a disparu : on referme.
                next.set(PlayState::Running);
                return;
            }
        },
        _ => None,
    };
    let content = |slot| slot_content(slot, machine.map(|(_, m)| m), &inventory.0);

    for (SlotBox(slot), mut background, mut border) in &mut boxes {
        let color = content(*slot).map_or(SLOT_EMPTY, |(kind, _)| item_color(kind));
        if background.0 != color {
            background.0 = color;
        }
        // La case d'origine du glisser-déposer est entourée.
        let edge = if dragging.0 == Some(*slot) {
            ACCENT
        } else {
            SLOT_BORDER
        };
        if border.top != edge {
            border.set_all(edge);
        }
    }

    for (mut text, slot, is_info, is_message, is_title, is_toggle, is_modules) in &mut texts {
        let wanted = if let Some(SlotText(slot)) = slot {
            content(*slot).map_or_else(String::new, |(kind, count)| {
                format!("{}\n{count}", kind.symbol())
            })
        } else if is_info {
            machine.map_or_else(String::new, |(id, _)| {
                machine_info(&sim.world, &deposits, id)
            })
        } else if is_message {
            message.0.clone()
        } else if is_title {
            let totals: Vec<String> = ItemKind::all()
                .map(|kind| (kind, inventory.0.count(kind)))
                .filter(|(_, count)| *count > 0)
                .map(|(kind, count)| kind.quantity(count))
                .collect();
            if totals.is_empty() {
                "Inventaire — vide".to_string()
            } else {
                format!("Inventaire — {}", totals.join(" · "))
            }
        } else if is_toggle {
            let on = machine.is_some_and(|(_, m)| m.enabled());
            (if on { "Éteindre" } else { "Allumer" }).to_string()
        } else if is_modules {
            machine.map_or_else(String::new, |(id, m)| modules_line(&sim.world, id, m))
        } else {
            continue;
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }

    let progress = match machine.map(|(_, m)| m) {
        Some(Machine::Extractor(e)) => Some(e.progress_fraction()),
        Some(Machine::Furnace(f)) => Some(f.progress_fraction()),
        Some(Machine::Crafter(a)) => Some(a.progress_fraction()),
        Some(Machine::FuelGenerator(g)) => Some(g.burn_fraction()),
        _ => None,
    };
    if let (Some(progress), Ok(mut node)) = (progress, fill.single_mut()) {
        node.width = Val::Percent(progress * 100.0);
    }
}

/// Fait suivre la souris à l'icône du glisser-déposer.
fn follow_cursor(
    window: Single<&Window, With<PrimaryWindow>>,
    dragging: Res<Dragging>,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    inventory: Res<PlayerInventory>,
    ghost: Single<(&mut Node, &mut Visibility, &mut BackgroundColor), With<DragGhost>>,
    mut label: Single<&mut Text, With<DragGhostText>>,
) {
    let (mut node, mut visibility, mut background) = ghost.into_inner();
    let machine = match *menu {
        OpenMenu::Machine(id) => sim.world.building(id).map(|b| &b.machine),
        _ => None,
    };
    let content = dragging
        .0
        .and_then(|slot| slot_content(slot, machine, &inventory.0));
    match (content, window.cursor_position()) {
        (Some((kind, count)), Some(cursor)) => {
            *visibility = Visibility::Inherited;
            node.left = Val::Px(cursor.x - SLOT_PX / 2.0);
            node.top = Val::Px(cursor.y - SLOT_PX / 2.0);
            background.0 = item_color(kind).with_alpha(0.85);
            let wanted = format!("{}\n{count}", kind.symbol());
            if label.0 != wanted {
                label.0 = wanted;
            }
        }
        _ => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
}

fn style_buttons(
    mut buttons: Query<
        (
            &Hovered,
            &mut BackgroundColor,
            Has<Card>,
            Has<screens::Danger>,
        ),
        (Changed<Hovered>, Without<technology_tree::CardId>),
    >,
) {
    for (hovered, mut background, is_card, danger) in &mut buttons {
        background.0 = match (hovered.get(), is_card, danger) {
            (true, _, true) => screens::DANGER_HOVER,
            (false, _, true) => screens::DANGER_IDLE,
            (true, true, _) => CARD_HOVER,
            (false, true, _) => CARD_IDLE,
            (true, false, _) => BUTTON_HOVER,
            (false, false, _) => BUTTON_IDLE,
        };
    }
}

fn spawn_prompt(mut commands: Commands) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                // Décalé sous le réticule.
                padding: UiRect::top(Val::Px(80.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child((
            Prompt,
            text("", 15.0, Color::WHITE),
            text_shadow(),
            Pickable::IGNORE,
        ));
}

/// Aide contextuelle sous le réticule selon ce qui est visé.
fn update_prompt(
    state: Res<State<PlayState>>,
    target: Res<Target>,
    build: Res<BuildMode>,
    sim: Res<Simulation>,
    deposits: Res<Deposits>,
    plants: Res<Plants>,
    inventory: Res<PlayerInventory>,
    mut prompt: Single<&mut Text, With<Prompt>>,
) {
    let wanted = match (state.get(), target.0) {
        (
            PlayState::Running,
            Aim::Ground {
                deposit: Some(id), ..
            },
        ) => deposits.0.get(id).map_or_else(String::new, |deposit| {
            format!(
                "{} · pureté {}{}",
                capitalize(&deposit.kind.deposit_name()),
                deposit.purity.name(),
                if build.active && build.tool == BuildTool::Building(BuildingKind::Extractor) {
                    " · extracteur prêt à poser"
                } else {
                    " · B : construire"
                }
            )
        }),
        (PlayState::Running, Aim::Building { id, .. }) => {
            match sim.world.building(id).map(|b| b.machine.kind()) {
                Some(kind) if build.active => {
                    format!("E : ouvrir ({}) · Clic droit : démonter", kind.name())
                }
                Some(kind) => format!("E : ouvrir ({})", kind.name()),
                None => String::new(),
            }
        }
        (PlayState::Running, Aim::Module { id, .. }) => match sim.world.module(id) {
            Some(m) => format!(
                "{} sur #{} · E : ouvrir la machine{}",
                m.kind.name(),
                m.host.0,
                if build.active {
                    " · Clic droit : retirer"
                } else {
                    ""
                }
            ),
            None => String::new(),
        },
        (PlayState::Running, Aim::Conveyor { id, .. }) => match sim.world.conveyor(id) {
            Some(c) => format!(
                "Convoyeur #{} · {} objet(s) en route · {} livrés{}",
                id.0,
                c.len(),
                c.delivered_total(),
                if build.active {
                    " · Clic droit : démonter"
                } else {
                    ""
                }
            ),
            None => String::new(),
        },
        (PlayState::Running, Aim::Rock { .. }) if !build.active => {
            "Clic gauche : détruire le rocher".to_string()
        }
        (PlayState::Running, Aim::Plant { id, .. }) if !build.active => {
            plants.0.get(id).map_or_else(String::new, |plant| {
                let biomass = plant.species.biomass();
                if inventory.0.space_for(ItemKind::Biomass) < biomass {
                    format!("{} · inventaire plein", capitalize(plant.species.name()))
                } else {
                    format!(
                        "{} · Clic gauche : récolter (+{biomass} biomasse)",
                        capitalize(plant.species.name())
                    )
                }
            })
        }
        _ => String::new(),
    };
    if prompt.0 != wanted {
        prompt.0 = wanted;
    }
}

const HELP_TEXT: &str = "\
CONTRÔLES
Z Q S D : se déplacer · Souris : regarder · Maj : courir
Espace : sauter (marche) / monter (vol) · Ctrl : descendre (vol)
V : marche / vol · Échap : pause (ou arrêter de construire) · Maj + Échap : quitter

CONSTRUIRE
B : menu de construction · Clic gauche : poser · Clic droit : démonter
R : tourner · Convoyeur : sortie jaune, puis entrée bleue (flèches = sens)
Fondations : vise un bord pour prolonger, le dessus pour empiler ou construire à plat
Répartiteur (1 → 3) et fusionneur (3 → 1) : servent leurs tapis à tour de rôle
Modules : vise une machine, ils se posent sur le toit
Chaque pose coûte des plaques (remboursées au démontage) ; mode créatif : gratuit

PROGRESSION
U : arbre technologique · livre les ressources et pièces au hub
Énergie : brûleur à biomasse d'abord, puis centrale à charbon au bord de l'eau
Branches : pierre et charbon · mécanique et acier · or et électronique · pétrole · uranium

PARTIE
F5 : sauvegarder · sauvegarde automatique toutes les 2 min et en quittant
Échap : pause, puis « revenir au menu » pour changer de monde

INTERAGIR
E : ouvrir la machine visée · Tab : inventaire (glisser-déposer)
M : carte de l'île (molette : zoom, glisser : déplacer, F : recentrer)
Clic gauche hors construction : récolter un arbre ou un buisson (biomasse), détruire un rocher

VOYANTS
Vert : actif · Orange : en attente ou sortie pleine
Rouge clignotant : sans énergie · Gris : éteint
Fantôme vert : pose possible · rouge : impossible (motif en bas)

COULEURS
Orange : extraction · Violet : énergie · Brique : fours
Bois : stockage · Blanc et or : hub de livraison

OUTILS DE TEST
T : vitesse du temps ×1 / ×10 / ×100 · G : +50 de chaque ressource brute
I / O : remplir / vider la machine visée · F3 : overlay debug · F12 : capture

H : fermer l'aide";

/// Panneau d'aide (masqué) et rappel « H : aide » en bas à gauche.
fn spawn_help(mut commands: Commands) {
    commands.spawn((
        text("H : aide", 14.0, MUTED),
        text_shadow(),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(12.0),
            ..default()
        },
        Pickable::IGNORE,
    ));
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                padding: UiRect::right(Val::Px(16.0)),
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(15),
        ))
        .with_child((
            HelpPanel,
            text(HELP_TEXT, 14.0, Color::WHITE),
            BackgroundColor(PANEL_BG),
            Node {
                padding: UiRect::all(Val::Px(16.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
}

fn toggle_help(
    keys: Res<ButtonInput<KeyCode>>,
    state: Option<Res<State<PlayState>>>,
    mut help: Single<&mut Visibility, With<HelpPanel>>,
) {
    // Dans la console, H s'écrit.
    let typing = state.is_some_and(|s| *s.get() == PlayState::Console);
    if keys.just_pressed(KeyCode::KeyH) && !typing {
        help.toggle_visible_hidden();
    }
}
