//! Menus en jeu : inventaire (Tab), panneau de machine (E en visant un bâtiment) et
//! menu de construction (B).
//!
//! Menu ouvert, la souris est libre et le joueur ne bouge plus, mais la simulation
//! continue : on voit les machines travailler en direct. Les cases se manipulent au
//! **glisser-déposer**. Une aide contextuelle s'affiche aussi sous le réticule.

mod encyclopedia;
pub(crate) mod icons;
pub(crate) mod map;
mod screens;
mod supervision;
mod technology_tree;
pub(crate) mod theme;

use bevy::input::keyboard::Key;
use encyclopedia::{EncyclopediaState, HoveredItem, ViewTab};
use icons::UiIcons;
use supervision::SupervisionState;
use theme::*;

pub use screens::ScreensPlugin;

use bevy::picking::Pickable;
use bevy::picking::events::{PointerClick, PointerDragDrop, PointerDragEnd, PointerDragStart};
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;

use crate::app::PlayState;
use crate::building::{BuildCategory, BuildMode, BuildTool};
use crate::cinema::HudRoot;
use crate::game::GameSession;
use crate::game::{Screen, WorldSetup, reset};
use crate::interaction::{Aim, HandMining, Target};
use crate::inventory::{Inventory, ItemKind, move_between, move_part, take_from_slot, transfer};
use crate::player::PlayerInventory;
use crate::simulation::Simulation;
use crate::simulation::clock::TICK_RATE_HZ;
use crate::simulation::energy::{GENERATOR_POWER_W, POLE_RANGE_M};
use crate::simulation::fluids::{FluidPort, FluidSourceKind, FluidTank, PortRole};
use crate::simulation::generators::GeneratorKind;
use crate::simulation::logistics::conveyor_max_rate_per_min;
use crate::simulation::modules::{MachineStats, Module};
use crate::simulation::production::{
    CRAFTER_TOOL_SLOT, CraftRecipe, HandRecipeId, MachineState, Product, can_hand_craft,
    hand_craftable_recipes, try_hand_craft,
};
use crate::simulation::sim_world::{
    BuildingId, BuildingKind, Machine, STORAGE_SLOTS, SimWorld, SmartRule,
};
use crate::simulation::tech::{self, ResearchState, TechId, Unlock};
use crate::sound::{PlaySound, SoundCue};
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
    /// Encyclopédie des recettes et utilisations (J / R / U sur un objet).
    Encyclopedia,
    /// Terminal de supervision des débits, pannes et énergie (P).
    Supervision,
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
struct SlotIcon(SlotRef);

#[derive(Component)]
struct SlotBadge(SlotRef);

#[derive(Component)]
struct DragGhostIcon;

#[derive(Component)]
struct DetailIcon;

#[derive(Component)]
struct ItemTooltip;

#[derive(Component)]
struct TooltipIcon;

#[derive(Component)]
enum TooltipField {
    Title,
    Count,
    Origin,
    Usage,
}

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
    /// Vide les cuves de fluide de la machine (le fluide est perdu).
    PurgeFluids,
    /// Onglet du menu de construction.
    Tab(BuildCategory),
    /// Déplie ou replie la liste des recettes.
    ToggleRecipes,
    /// Choisit une recette dans l'établi.
    SelectHandRecipe(HandRecipeId),
    /// Règle une sortie (0 = avant, 1 = gauche, 2 = droite) d'un répartiteur intelligent.
    SetSmartRule(u8, SmartRule),
    /// Ouvre ou ferme le choix d'objet pour une sortie du répartiteur intelligent.
    PickSmartPort(u8),
    /// Lance un relevé sur la station de prospection ouverte.
    StartSurvey,
}

#[derive(Component)]
struct PanelButton(Action);

/// Liste des recettes dépliée dans le panneau d'une machine.
#[derive(Resource, Debug, Default)]
struct RecipePicker(bool);

/// État du panneau d'établi (recette choisie et avancement de la fabrication manuelle).
#[derive(Resource, Debug, Default)]
struct WorkbenchState {
    selected: Option<HandRecipeId>,
    progress: f32,
    error_played: bool,
}

/// Port dont la liste d'objets est dépliée dans le panneau du répartiteur intelligent.
#[derive(Resource, Debug, Default)]
struct SmartPicker(Option<u8>);

/// Bouton « Maintenir pour fabriquer » de l'établi.
#[derive(Component)]
struct WorkbenchCraftButton;

/// Détail de la recette choisie dans l'établi (ingrédients et stocks en direct).
#[derive(Component)]
struct WorkbenchDetail;

/// Nom et état de la machine, en tête de son panneau.
#[derive(Component, Clone, Copy)]
enum MachineHeader {
    Title,
    Status,
}

/// Largeur de la colonne « machine » de son panneau.
const MACHINE_COLUMN_PX: f32 = 520.0;

/// Tuile d'un outil dans le menu de construction.
#[derive(Component)]
struct ToolTile(BuildTool);

/// Ligne du détail de l'outil, à droite du menu de construction.
#[derive(Component)]
struct DetailText(DetailField);

#[derive(Clone, Copy)]
enum DetailField {
    Name,
    Stats,
    Description,
    Cost,
    Status,
}

/// Bouton qui garde ses couleurs au survol (catégorie choisie, tuile verrouillée, onglet actif).
#[derive(Component)]
pub(super) struct NoHoverStyle;

/// Bouton sans fond, qui ne s'éclaire qu'au survol (catégories, onglets).
#[derive(Component)]
pub(super) struct Flat;

#[derive(Component)]
struct ToggleLabel;

/// Ligne « Modules » du panneau de machine.
#[derive(Component)]
struct ModulesInfo;

/// Prochaine recherche accessible, en haut à droite.
#[derive(Component)]
enum GoalField {
    Title,
    Count,
    Detail,
    Unlocks,
}

#[derive(Component)]
struct GoalProgressTrack;

#[derive(Component)]
struct GoalProgressFill;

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

/// Notification ponctuelle à afficher dans le bandeau toast (carte verrouillée, relevé fini…).
#[derive(Resource, Debug, Default)]
struct PendingToast(Option<String>);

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
struct PromptBox;

#[derive(Component)]
struct Prompt;

/// Éléments de HUD masqués quand un menu ou la pause est ouvert (évite qu'ils ne dépassent
/// derrière les grands panneaux comme l'arbre technologique ou la carte).
#[derive(Component)]
struct RunningOnlyHud;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        icons::register(app);
        app.init_resource::<OpenMenu>()
            .init_resource::<PanelMessage>()
            .init_resource::<Dragging>()
            .init_resource::<RebuildMenu>()
            .init_resource::<RecipePicker>()
            .init_resource::<WorkbenchState>()
            .init_resource::<SmartPicker>()
            .init_resource::<EncyclopediaState>()
            .init_resource::<SupervisionState>()
            .init_resource::<BuildTab>()
            .init_resource::<ToastUntil>()
            .init_resource::<PendingToast>()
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
                    reset::<RecipePicker>,
                    reset::<WorkbenchState>,
                    reset::<SmartPicker>,
                    reset::<EncyclopediaState>,
                    reset::<SupervisionState>,
                    reset::<BuildTab>,
                    reset::<ToastUntil>,
                    reset::<PendingToast>,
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
                    encyclopedia::handle_search_input,
                    encyclopedia_hotkeys,
                    close_menu,
                    switch_build_tab,
                    tick_workbench,
                    rebuild_menu,
                    update_menu,
                    update_build_detail,
                    technology_tree::update,
                    technology_tree::scroll,
                    map::update,
                    follow_cursor,
                    update_item_tooltip,
                )
                    .chain()
                    .run_if(in_state(PlayState::Menu)),
            )
            .add_systems(Update, scroll_hovered)
            .add_systems(
                Update,
                style_buttons.run_if(
                    in_state(PlayState::Menu)
                        .or_else(in_state(PlayState::Paused))
                        .or_else(in_state(Screen::Title)),
                ),
            )
            .add_systems(OnEnter(PlayState::Menu), spawn_menu)
            .add_systems(OnExit(PlayState::Menu), despawn_menu)
            .add_systems(OnEnter(PlayState::Running), show_running_hud::<true>)
            .add_systems(OnExit(PlayState::Running), show_running_hud::<false>);
    }
}

fn open_menu(
    keys: Res<ButtonInput<KeyCode>>,
    target: Res<Target>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    build: Res<BuildMode>,
    mut tab: ResMut<BuildTab>,
    mut menu: ResMut<OpenMenu>,
    mut pending_toast: ResMut<PendingToast>,
    mut sounds: MessageWriter<PlaySound>,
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
    } else if keys.just_pressed(KeyCode::KeyJ) {
        Some(OpenMenu::Encyclopedia)
    } else if keys.just_pressed(KeyCode::KeyP) {
        Some(OpenMenu::Supervision)
    } else if keys.just_pressed(KeyCode::KeyM) {
        if tech::map_unlocked(sim.world.deliveries(), session.creative) {
            Some(OpenMenu::Map)
        } else {
            pending_toast.0 = Some(
                "Carte verrouillée : termine « Cartographie et prospection » (5 minerais de fer au hub)."
                    .to_string(),
            );
            sounds.write(PlaySound(SoundCue::Error));
            None
        }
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

/// Détecte une lettre logique pressée (indépendant d'AZERTY / QWERTY).
fn just_pressed_char(logical: &ButtonInput<Key>, ch: char) -> bool {
    logical.get_just_pressed().any(|k| match k {
        Key::Character(s) => s.chars().next().is_some_and(|c| c.eq_ignore_ascii_case(&ch)),
        _ => false,
    })
}

/// Raccourcis JEI dans les menus : R (fabrication), U (utilisations), A (favori), Retour arrière.
#[allow(clippy::too_many_arguments)]
fn encyclopedia_hotkeys(
    logical: Res<ButtonInput<Key>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<OpenMenu>,
    sim: Res<Simulation>,
    inventory: Res<PlayerInventory>,
    mut enc: ResMut<EncyclopediaState>,
    mut message: ResMut<PanelMessage>,
    mut rebuild: ResMut<RebuildMenu>,
    slots: Query<(&SlotBox, &Hovered)>,
    hovered_items: Query<(&HoveredItem, &Hovered)>,
) {
    if enc.search_focused {
        return;
    }
    let machine = match *menu {
        OpenMenu::Machine(id) => sim.world.building(id).map(|b| &b.machine),
        _ => None,
    };
    let hovered = slots
        .iter()
        .find(|(_, h)| h.get())
        .and_then(|(SlotBox(slot), _)| slot_content(*slot, machine, &inventory.0))
        .map(|(kind, _)| kind)
        .or_else(|| {
            hovered_items
                .iter()
                .find(|(_, h)| h.get())
                .map(|(HoveredItem(kind), _)| *kind)
        });
    let target = hovered.or((*menu == OpenMenu::Encyclopedia).then_some(enc.current));

    if *menu == OpenMenu::Encyclopedia && keys.just_pressed(KeyCode::Backspace) {
        if let Some(prev) = enc.go_back() {
            *menu = prev;
            rebuild.0 = true;
        }
        return;
    }
    let Some(kind) = target else {
        return;
    };
    if just_pressed_char(&logical, 'r') {
        let from = *menu;
        enc.open_item(from, kind, ViewTab::Production);
        *menu = OpenMenu::Encyclopedia;
        rebuild.0 = true;
    } else if just_pressed_char(&logical, 'u') && (hovered.is_some() || *menu == OpenMenu::Encyclopedia) {
        let from = *menu;
        enc.open_item(from, kind, ViewTab::Uses);
        *menu = OpenMenu::Encyclopedia;
        rebuild.0 = true;
    } else if just_pressed_char(&logical, 'a') {
        let added = enc.toggle_favorite(kind);
        message.0 = if added {
            format!("★ {} ajouté aux favoris.", capitalize(kind.name()))
        } else {
            format!("{} retiré des favoris.", capitalize(kind.name()))
        };
        if *menu == OpenMenu::Encyclopedia {
            rebuild.0 = true;
        }
    }
}

/// Tab, E, B, U, J ou M referment le menu (sauf pendant la saisie dans la recherche
/// ou lorsque U vient d'ouvrir les utilisations d'un objet survolé).
fn close_menu(
    keys: Res<ButtonInput<KeyCode>>,
    enc: Res<EncyclopediaState>,
    rebuild: Res<RebuildMenu>,
    mut next: ResMut<NextState<PlayState>>,
) {
    if enc.search_focused || rebuild.0 {
        return;
    }
    if keys.any_just_pressed([
        KeyCode::Tab,
        KeyCode::KeyE,
        KeyCode::KeyB,
        KeyCode::KeyU,
        KeyCode::KeyM,
        KeyCode::KeyJ,
        KeyCode::KeyP,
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

/// Une case : icône 3D centrée sur fond sombre et pastille de quantité en bas à droite.
fn spawn_slot(parent: &mut ChildSpawnerCommands, slot: SlotRef) {
    parent
        .spawn((
            SlotBox(slot),
            Hovered::default(),
            Node {
                width: Val::Px(SLOT_PX),
                height: Val::Px(SLOT_PX),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(SLOT_EMPTY),
            BorderColor::all(SLOT_BORDER),
        ))
        .with_children(|cell| {
            cell.spawn((
                SlotIcon(slot),
                ImageNode::default(),
                Node {
                    width: Val::Px(SLOT_PX - 10.0),
                    height: Val::Px(SLOT_PX - 10.0),
                    ..default()
                },
                Visibility::Hidden,
                Pickable::IGNORE,
            ));
            cell.spawn((
                SlotBadge(slot),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(2.0),
                    bottom: Val::Px(2.0),
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.86)),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_child((
                SlotText(slot),
                text("", 12.0, Color::WHITE),
                TextLayout::justify(Justify::Right),
                Pickable::IGNORE,
            ));
        })
        .observe(on_drag_start)
        .observe(on_drag_end)
        .observe(on_drop)
        .observe(on_slot_click);
}

fn spawn_button(parent: &mut ChildSpawnerCommands, action: Action, label: &str) {
    spawn_choice(parent, action, label, false);
}

/// Bouton d'un choix (recette) : le choix en cours est entouré.
fn spawn_choice(parent: &mut ChildSpawnerCommands, action: Action, label: &str, selected: bool) {
    spawn_icon_choice(parent, action, label, selected, None);
}

/// Bouton d'un choix avec icône optionnelle (recette, filtre d'objet…).
fn spawn_icon_choice(
    parent: &mut ChildSpawnerCommands,
    action: Action,
    label: &str,
    selected: bool,
    icon: Option<(Handle<Image>, Color)>,
) {
    let mut button = parent.spawn((
        PanelButton(action),
        Button,
        Hovered::default(),
        Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            ..default()
        },
        BackgroundColor(BUTTON_IDLE),
        BorderColor::all(if selected { ACCENT } else { SLOT_BORDER }),
    ));
    button.observe(on_button);
    button.with_children(|b| {
        if let Some((image, tint)) = icon {
            b.spawn((
                ImageNode::new(image).with_color(tint),
                Node {
                    width: Val::Px(22.0),
                    height: Val::Px(22.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
        }
        let mut label = b.spawn((text(label, FONT_BODY, Color::WHITE), Pickable::IGNORE));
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
                height: Val::Px(8.0),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(SLOT_BORDER),
        ))
        .with_child((
            ProgressFill,
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(OK),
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

#[allow(clippy::too_many_arguments)]
fn spawn_menu(
    mut commands: Commands,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    build: Res<BuildMode>,
    tab: Res<BuildTab>,
    session: Res<GameSession>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    mut enc: ResMut<EncyclopediaState>,
    sup: Res<SupervisionState>,
    mut picker: ResMut<RecipePicker>,
    mut wb: ResMut<WorkbenchState>,
    mut smart_picker: ResMut<SmartPicker>,
) {
    // À l'ouverture, la liste des recettes est repliée (sauf sans recette choisie).
    picker.0 = false;
    wb.progress = 0.0;
    wb.error_played = false;
    smart_picker.0 = None;
    enc.search_focused = false;
    spawn_menu_ui(
        &mut commands,
        *menu,
        &sim,
        &build,
        tab.0,
        session.creative,
        &inventory.0,
        &icons,
        &mut enc,
        &sup,
        (false, 0.0),
        wb.selected,
        None,
    );
}

/// Reconstruit le menu ouvert (la liste des modules a changé).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn rebuild_menu(
    mut rebuild: ResMut<RebuildMenu>,
    mut last_slots: Local<usize>,
    roots: Query<Entity, With<MenuRoot>>,
    recipe_list: Query<&ScrollPosition, With<RecipeList>>,
    mut commands: Commands,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    (build, tab): (Res<BuildMode>, Res<BuildTab>),
    session: Res<GameSession>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    mut enc: ResMut<EncyclopediaState>,
    sup: Res<SupervisionState>,
    (picker, wb, smart_picker): (Res<RecipePicker>, Res<WorkbenchState>, Res<SmartPicker>),
) {
    let current_slots = inventory.0.slots().len();
    if *last_slots != 0 && *last_slots != current_slots {
        rebuild.0 = true;
    }
    *last_slots = current_slots;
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
        &inventory.0,
        &icons,
        &mut enc,
        &sup,
        (picker.0, recipe_scroll),
        wb.selected,
        smart_picker.0,
    );
}

/// Touches 1 à 6 : onglets du menu de construction.
fn switch_build_tab(
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<OpenMenu>,
    mut tab: ResMut<BuildTab>,
    mut rebuild: ResMut<RebuildMenu>,
) {
    if *menu != OpenMenu::Build {
        return;
    }
    const KEYS: [KeyCode; 6] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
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

#[allow(clippy::too_many_arguments)]
fn spawn_menu_ui(
    commands: &mut Commands,
    menu: OpenMenu,
    sim: &Simulation,
    build: &BuildMode,
    tab: BuildCategory,
    creative: bool,
    player_inventory: &Inventory,
    icons: &UiIcons,
    enc: &mut EncyclopediaState,
    sup: &SupervisionState,
    (picker, recipe_scroll): (bool, f32),
    wb_selected: Option<HandRecipeId>,
    smart_pick_port: Option<u8>,
) {
    let kind = match menu {
        OpenMenu::Machine(id) => sim.world.building(id).map(|b| b.machine.kind()),
        _ => None,
    };
    let smart_rules = match menu {
        OpenMenu::Machine(id) => match sim.world.building(id).map(|b| &b.machine) {
            Some(Machine::SmartSplitter(r)) => Some(r.rules),
            _ => None,
        },
        _ => None,
    };
    let smart_queue: Vec<ItemKind> = match menu {
        OpenMenu::Machine(id) => match sim.world.building(id).map(|b| &b.machine) {
            Some(Machine::SmartSplitter(r)) => r.queue().collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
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
            // Panneaux de taille fixe (leur contenu défile ou se cadre lui-même) ; les
            // autres prennent la taille de leur contenu et défilent s'il dépasse.
            let full = matches!(
                menu,
                OpenMenu::Technology
                    | OpenMenu::Map
                    | OpenMenu::Build
                    | OpenMenu::Encyclopedia
                    | OpenMenu::Supervision
            );
            let (width, height) = match menu {
                OpenMenu::Build => (Val::Px(1080.0), Val::Px(560.0)),
                OpenMenu::Technology
                | OpenMenu::Map
                | OpenMenu::Encyclopedia
                | OpenMenu::Supervision => (Val::Percent(94.0), Val::Percent(92.0)),
                _ => (Val::Auto, Val::Auto),
            };
            let mut panel = root.spawn(panel_node(Node {
                width,
                height,
                max_width: Val::Percent(96.0),
                // Une fenêtre trop petite fait défiler le panneau au lieu de le couper.
                max_height: Val::Percent(94.0),
                overflow: if full {
                    Overflow::visible()
                } else {
                    Overflow::scroll_y()
                },
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(14.0)),
                row_gap: Val::Px(8.0),
                ..default()
            }));
            if !full {
                panel.insert(Scrollable);
            }
            panel.with_children(|outer| {
                // Le contenu ne se tasse pas : trop haut, il défile dans le panneau.
                let column = Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    flex_shrink: if full { 1.0 } else { 0.0 },
                    flex_grow: if full { 1.0 } else { 0.0 },
                    min_height: Val::Px(0.0),
                    ..default()
                };
                outer.spawn(column).with_children(|panel| {
                    if menu == OpenMenu::Build {
                        spawn_build_menu(panel, build, sim, tab, creative, icons);
                        return;
                    }
                    if menu == OpenMenu::Technology {
                        let initial = enc
                            .restore_tech
                            .take()
                            .or_else(|| (!creative).then(|| tech::next_goal(sim.world.deliveries())).flatten())
                            .unwrap_or_else(|| {
                                tech::technologies()
                                    .next()
                                    .expect("le catalogue a des recherches")
                            });
                        technology_tree::spawn(panel, initial, icons);
                        return;
                    }
                    if menu == OpenMenu::Encyclopedia {
                        encyclopedia::spawn(panel, enc, sim, creative, player_inventory, icons);
                        return;
                    }
                    if menu == OpenMenu::Supervision {
                        supervision::spawn(panel, sup, sim, player_inventory, icons);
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
                    // La machine à gauche, l'inventaire à droite.
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(16.0),
                            align_items: AlignItems::FlexStart,
                            ..default()
                        })
                        .with_children(|columns| {
                            if let Some(kind) = kind {
                                columns
                                    .spawn(Node {
                                        flex_direction: FlexDirection::Column,
                                        row_gap: Val::Px(8.0),
                                        width: Val::Px(MACHINE_COLUMN_PX),
                                        ..default()
                                    })
                                    .with_children(|machine| {
                                        spawn_machine_section(
                                            machine,
                                            kind,
                                            &modules,
                                            recipe,
                                            sim.world.deliveries(),
                                            creative,
                                            player_inventory,
                                            icons,
                                            (picker, recipe_scroll),
                                            wb_selected,
                                            smart_rules,
                                            &smart_queue,
                                            smart_pick_port,
                                        );
                                    });
                            }
                            columns
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|inventory| {
                                    inventory.spawn((
                                        InventoryTitle,
                                        text("Inventaire", FONT_HEAD, Color::WHITE),
                                    ));
                                    slot_grid(
                                        inventory,
                                        (0..player_inventory.slots().len()).map(SlotRef::Inventory),
                                    );
                                });
                        });
                    panel.spawn((MessageText, text("", FONT_BODY, ACCENT)));
                    // Maj+clic n'a de sens qu'avec une machine en face.
                    let hints: &[(&str, &str)] = if kind.is_some() {
                        &[
                            ("Glisser", "déplacer"),
                            ("Maj+clic", "transférer"),
                            ("R / U / A", "recettes / usages / favori"),
                            ("E", "fermer"),
                        ]
                    } else {
                        &[
                            ("Glisser", "déplacer"),
                            ("Clic droit", "moitié"),
                            ("R / U / A", "recettes / usages / favori"),
                            ("Tab", "fermer"),
                        ]
                    };
                    spawn_hints(panel, hints);
                });
            });

            // Icône du glisser-déposer, au-dessus de tout, transparente aux clics.
            root.spawn((
                DragGhost,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(SLOT_PX),
                    height: Val::Px(SLOT_PX),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.14, 0.16, 0.20, 0.90)),
                BorderColor::all(ACCENT),
                GlobalZIndex(20),
                Pickable::IGNORE,
                Visibility::Hidden,
            ))
            .with_children(|ghost| {
                ghost.spawn((
                    DragGhostIcon,
                    ImageNode::default(),
                    Node {
                        width: Val::Px(SLOT_PX - 8.0),
                        height: Val::Px(SLOT_PX - 8.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                ghost
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            right: Val::Px(2.0),
                            bottom: Val::Px(2.0),
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.88)),
                        Pickable::IGNORE,
                    ))
                    .with_child((
                        DragGhostText,
                        text("", 12.0, Color::WHITE),
                        TextLayout::justify(Justify::Right),
                        Pickable::IGNORE,
                    ));
            });

            // Infobulle flottante au survol d'une case d'inventaire / machine.
            root.spawn((
                ItemTooltip,
                Node {
                    position_type: PositionType::Absolute,
                    max_width: Val::Px(286.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(RADIUS)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.96)),
                BorderColor::all(ACCENT),
                GlobalZIndex(25),
                Pickable::IGNORE,
                Visibility::Hidden,
            ))
            .with_children(|tip| {
                tip.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        TooltipIcon,
                        ImageNode::default(),
                        Node {
                            width: Val::Px(34.0),
                            height: Val::Px(34.0),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    hdr.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(1.0),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|meta| {
                        meta.spawn((TooltipField::Title, text("", FONT_BODY, Color::WHITE), Pickable::IGNORE));
                        meta.spawn((TooltipField::Count, text("", FONT_SMALL, ACCENT), Pickable::IGNORE));
                    });
                });
                tip.spawn((TooltipField::Origin, text("", FONT_SMALL, MUTED), Pickable::IGNORE));
                tip.spawn((TooltipField::Usage, text("", FONT_SMALL, MUTED), Pickable::IGNORE));
                tip.spawn((
                    text("R Fabrication · U Utilisations · A Favori", 11.0, PRICE_TEXT),
                    Pickable::IGNORE,
                ));
            });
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

/// Outils montrés dans un onglet du menu de construction (le générateur créatif
/// n'apparaît qu'en mode créatif).
fn tab_tools(tab: BuildCategory, creative: bool) -> Vec<BuildTool> {
    BuildTool::ALL
        .into_iter()
        .filter(|t| t.category() == tab && (creative || !tech::creative_only(t.unlock())))
        .collect()
}

/// Menu de construction : catégories à gauche, une tuile par outil au centre (nom,
/// puissance, prix), et à droite le détail de l'outil survolé.
fn spawn_build_menu(
    panel: &mut ChildSpawnerCommands,
    build: &BuildMode,
    sim: &Simulation,
    tab: BuildCategory,
    creative: bool,
    icons: &UiIcons,
) {
    panel
        .spawn(Node {
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|body| {
            // Catégories.
            body.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                width: Val::Px(176.0),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|nav| {
                nav.spawn((
                    text("Construction", FONT_TITLE, Color::WHITE),
                    Node {
                        margin: UiRect::bottom(Val::Px(8.0)),
                        ..default()
                    },
                ));
                for (index, category) in BuildCategory::ALL.into_iter().enumerate() {
                    let tools = tab_tools(category, creative);
                    let available = tools
                        .iter()
                        .filter(|t| t.locked_reason(sim, creative).is_none())
                        .count();
                    spawn_category(
                        nav,
                        index,
                        category,
                        available,
                        tools.len(),
                        category == tab,
                    );
                }
            });

            // Tuiles de l'onglet.
            body.spawn((
                Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                Scrollable,
            ))
            .with_children(|view| {
                let tools = tab_tools(tab, creative);
                if tools.is_empty() {
                    view.spawn(text(
                        "Rien pour l'instant : murs, escaliers et passerelles arriveront ici.",
                        FONT_BODY,
                        MUTED,
                    ));
                }
                view.spawn(Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                    row_gap: Val::Px(6.0),
                    column_gap: Val::Px(6.0),
                    align_content: AlignContent::Start,
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|grid| {
                    for tool in tools {
                        let selected = build.active && build.tool == tool;
                        spawn_tool_tile(grid, tool, sim, creative, selected, icons);
                    }
                });
            });

            // Détail de l'outil survolé (rempli par `update_build_detail`).
            body.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                width: Val::Px(250.0),
                flex_shrink: 0.0,
                padding: UiRect::left(Val::Px(12.0)),
                border: UiRect::left(Val::Px(1.0)),
                ..default()
            })
            .insert(BorderColor::all(PANEL_EDGE))
            .with_children(|detail| {
                detail
                    .spawn((
                        Node {
                            width: Val::Px(104.0),
                            height: Val::Px(104.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            align_self: AlignSelf::Center,
                            margin: UiRect::bottom(Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(RADIUS)),
                            ..default()
                        },
                        BackgroundColor(SLOT_EMPTY),
                        BorderColor::all(SLOT_BORDER),
                    ))
                    .with_child((
                        DetailIcon,
                        ImageNode::default(),
                        Node {
                            width: Val::Px(92.0),
                            height: Val::Px(92.0),
                            ..default()
                        },
                        Visibility::Hidden,
                    ));
                for (field, size, color) in [
                    (DetailField::Name, FONT_TITLE, Color::WHITE),
                    (DetailField::Stats, FONT_BODY, ACCENT),
                    (DetailField::Description, FONT_BODY, MUTED),
                    (DetailField::Cost, FONT_BODY, Color::WHITE),
                    (DetailField::Status, FONT_BODY, OK),
                ] {
                    detail.spawn((DetailText(field), text("", size, color)));
                }
            });
        });

    panel
        .spawn(Node {
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|footer| {
            if build.active {
                spawn_button(footer, Action::StopBuilding, "Arrêter de construire");
            }
            spawn_hints(
                footer,
                &[
                    ("Clic", "choisir"),
                    ("1–6", "catégorie"),
                    ("B", "fermer"),
                    ("Échap", "arrêter de construire"),
                ],
            );
        });
}

/// Une catégorie de la colonne de gauche : touche, nom, outils disponibles.
fn spawn_category(
    nav: &mut ChildSpawnerCommands,
    index: usize,
    category: BuildCategory,
    available: usize,
    total: usize,
    selected: bool,
) {
    let mut entry = nav.spawn((
        PanelButton(Action::Tab(category)),
        Button,
        Hovered::default(),
        Node {
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
            border: UiRect::left(Val::Px(2.0)),
            ..default()
        },
        BackgroundColor(if selected { SELECTED_BG } else { Color::NONE }),
        BorderColor::all(if selected { ACCENT } else { Color::NONE }),
    ));
    if selected {
        entry.insert(NoHoverStyle);
    } else {
        entry.insert(Flat);
    }
    entry.observe(on_button).with_children(|e| {
        e.spawn((
            Node {
                width: Val::Px(18.0),
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BorderColor::all(SLOT_BORDER),
            Pickable::IGNORE,
        ))
        .with_child((
            text((index + 1).to_string(), FONT_SMALL, MUTED),
            Pickable::IGNORE,
        ));
        e.spawn((
            text(
                category.name(),
                FONT_BODY,
                if selected { Color::WHITE } else { MUTED },
            ),
            Node {
                flex_grow: 1.0,
                ..default()
            },
            Pickable::IGNORE,
        ));
        let count = if total == 0 {
            "bientôt".to_string()
        } else if available == total {
            total.to_string()
        } else {
            format!("{available}/{total}")
        };
        e.spawn((text(count, FONT_SMALL, MUTED), Pickable::IGNORE));
    });
}

/// Tuile d'un outil : nom, puissance (ou la recherche qui le débloque), prix.
fn spawn_tool_tile(
    grid: &mut ChildSpawnerCommands,
    tool: BuildTool,
    sim: &Simulation,
    creative: bool,
    selected: bool,
    icons: &UiIcons,
) {
    let locked = tool.locked_reason(sim, creative).is_some();
    let mut tile = grid.spawn((
        ToolTile(tool),
        Hovered::default(),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            ..default()
        },
        BackgroundColor(if locked { LOCKED_CARD } else { CARD_IDLE }),
        BorderColor::all(if selected { ACCENT } else { SLOT_BORDER }),
    ));
    if locked {
        // Survolable (pour le détail) mais pas cliquable.
        tile.insert(NoHoverStyle);
    } else {
        tile.insert((PanelButton(Action::Select(tool)), Card, Button))
            .observe(on_button);
    }
    tile.with_children(|tile| {
        tile.spawn((
            ImageNode::new(icons.tool(tool)).with_color(if locked {
                Color::srgba(0.60, 0.62, 0.66, 0.72)
            } else {
                Color::WHITE
            }),
            Node {
                width: Val::Px(44.0),
                height: Val::Px(44.0),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ));
        tile.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                min_width: Val::Px(0.0),
                flex_grow: 1.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|col| {
            col.spawn((
                text(
                    tool.name(),
                    FONT_BODY,
                    if locked { MUTED } else { Color::WHITE },
                ),
                Pickable::IGNORE,
            ));
            let (line, color) = match tool_research(tool).filter(|_| locked) {
                Some(research) => (research, LOCKED_TEXT),
                None if locked => ("verrouillé".to_string(), LOCKED_TEXT),
                None => (
                    tool.stats()
                        .split(" · ")
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    MUTED,
                ),
            };
            col.spawn((text(line, FONT_SMALL, color), Pickable::IGNORE));
            let cost = tool.unit_cost();
            let price = match cost.split_first() {
                _ if creative => "gratuit".to_string(),
                None => "gratuit".to_string(),
                Some((&(kind, count), [])) => kind.quantity(count),
                Some((&(kind, count), rest)) => {
                    format!("{} +{}", kind.quantity(count), rest.len())
                }
            };
            col.spawn((text(price, FONT_SMALL, PRICE_TEXT), Pickable::IGNORE));
        });
    });
}

/// Recherche qui débloque l'outil (« réservé au créatif » pour le générateur).
fn tool_research(tool: BuildTool) -> Option<String> {
    if tech::creative_only(tool.unlock()) {
        return Some("mode créatif".to_string());
    }
    tech::technology_for_unlock(tool.unlock()).map(|id| tech::technology(id).name.clone())
}

/// Détail à droite du menu de construction : l'outil survolé, sinon celui en main,
/// sinon le premier de l'onglet.
#[allow(clippy::too_many_arguments)]
fn update_build_detail(
    menu: Res<OpenMenu>,
    tab: Res<BuildTab>,
    build: Res<BuildMode>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    tiles: Query<(&ToolTile, &Hovered)>,
    mut texts: Query<(&DetailText, &mut Text, &mut TextColor)>,
    mut preview: Query<(&mut ImageNode, &mut Visibility), With<DetailIcon>>,
) {
    if *menu != OpenMenu::Build {
        return;
    }
    let creative = session.creative;
    let tool = tiles
        .iter()
        .find(|(_, hovered)| hovered.get())
        .map(|(tile, _)| tile.0)
        .or_else(|| (build.active && build.tool.category() == tab.0).then_some(build.tool))
        .or_else(|| tab_tools(tab.0, creative).into_iter().next());
    let locked = tool.and_then(|t| t.locked_reason(&sim, creative));
    let cost = tool.map(BuildTool::unit_cost).unwrap_or_default();
    let missing = tech::missing(&inventory.0, &cost);
    for (mut image, mut visibility) in &mut preview {
        if let Some(tool) = tool {
            let handle = icons.tool(tool);
            if image.image != handle {
                image.image = handle;
            }
            image.color = if locked.is_some() {
                Color::srgba(0.65, 0.67, 0.72, 0.78)
            } else {
                Color::WHITE
            };
            *visibility = Visibility::Inherited;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
    for (DetailText(field), mut text, mut color) in &mut texts {
        let Some(tool) = tool else {
            text.0.clear();
            continue;
        };
        let (wanted, wanted_color) = match field {
            DetailField::Name => (tool.name().to_string(), Color::WHITE),
            DetailField::Stats => (tool.stats(), ACCENT),
            DetailField::Description => (tool.description().to_string(), MUTED),
            DetailField::Cost if creative => ("Gratuit (mode créatif)".to_string(), PRICE_TEXT),
            DetailField::Cost => {
                let lines: Vec<String> = cost
                    .iter()
                    .map(|&(kind, count)| {
                        format!(
                            "{} · {} en stock",
                            kind.quantity(count),
                            inventory.0.count(kind)
                        )
                    })
                    .collect();
                (
                    format!("Coût : {}\n{}", tool.cost_label(), lines.join("\n")),
                    PRICE_TEXT,
                )
            }
            DetailField::Status => match &locked {
                Some(reason) => (capitalize(reason), LOCKED_TEXT),
                None if !creative && !missing.is_empty() => (
                    format!("Il manque {}", tech::describe(&missing)),
                    LOCKED_TEXT,
                ),
                None => ("Clic : construire".to_string(), OK),
            },
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
        if color.0 != wanted_color {
            color.0 = wanted_color;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_machine_section(
    panel: &mut ChildSpawnerCommands,
    kind: BuildingKind,
    modules: &[(BuildingId, Module)],
    recipe: Option<CraftRecipe>,
    deliveries: &crate::simulation::hub::Deliveries,
    creative: bool,
    player_inventory: &Inventory,
    icons: &UiIcons,
    (picker, recipe_scroll): (bool, f32),
    wb_selected: Option<HandRecipeId>,
    smart_rules: Option<[SmartRule; 3]>,
    smart_queue: &[ItemKind],
    smart_pick_port: Option<u8>,
) {
    // En-tête : icône 3D du bâtiment, nom et état (remplis par `update_menu`).
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|header| {
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|left| {
                    left.spawn((
                        ImageNode::new(icons.building(kind)),
                        Node {
                            width: Val::Px(32.0),
                            height: Val::Px(32.0),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    left.spawn((MachineHeader::Title, text("", FONT_TITLE, Color::WHITE)));
                });
            header.spawn((MachineHeader::Status, text("", FONT_BODY, ACCENT)));
        });
    match kind {
        BuildingKind::Extractor => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                r.spawn(text("Sortie", FONT_BODY, MUTED));
                spawn_slot(r, SlotRef::Output);
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Furnace => {
            panel.spawn(row()).with_children(|r| {
                r.spawn(text("Entrée", FONT_BODY, MUTED));
                spawn_slot(r, SlotRef::Input(0));
                progress_bar(r, Val::Px(160.0));
                spawn_slot(r, SlotRef::Output);
                r.spawn(text("Sortie", FONT_BODY, MUTED));
            });
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Deposit, "Déposer du minerai");
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        _ if kind.crafter().is_some() => {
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
            // Recette en cours, et la liste pour en changer (dépliée sans recette).
            panel
                .spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(RADIUS)),
                        ..default()
                    },
                    BackgroundColor(CARD_IDLE),
                    BorderColor::all(SLOT_BORDER),
                ))
                .with_children(|r| {
                    r.spawn(text("Recette", FONT_BODY, MUTED));
                    r.spawn((
                        text(
                            recipe.map_or("aucune : choisis-en une", |r| r.name()),
                            FONT_BODY,
                            if recipe.is_some() {
                                Color::WHITE
                            } else {
                                ACCENT
                            },
                        ),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ));
                    if recipe.is_some() {
                        spawn_button(
                            r,
                            Action::ToggleRecipes,
                            if picker { "Replier" } else { "Changer" },
                        );
                    }
                });
            if picker || recipe.is_none() {
                panel
                    .spawn((
                        RecipeList,
                        Scrollable,
                        ScrollPosition(Vec2::new(0.0, recipe_scroll)),
                        Node {
                            flex_direction: FlexDirection::Column,
                            max_height: Val::Px(176.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                    ))
                    .with_children(|viewport| {
                        viewport
                            .spawn(Node {
                                display: Display::Grid,
                                grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                                row_gap: Val::Px(4.0),
                                column_gap: Val::Px(4.0),
                                flex_shrink: 0.0,
                                ..default()
                            })
                            .with_children(|r| {
                                for (choice, unlocked) in choices {
                                    spawn_recipe_option(
                                        r,
                                        choice,
                                        recipe == Some(choice),
                                        unlocked,
                                        icons,
                                    );
                                }
                            });
                    });
            }
            if let Some(recipe) = recipe {
                panel.spawn(row()).with_children(|r| {
                    for port in 0..recipe.inputs().len() {
                        spawn_slot(r, SlotRef::Input(port as u8));
                    }
                    if recipe.tool().is_some() {
                        r.spawn(text("Gabarit", FONT_SMALL, MUTED));
                        spawn_slot(r, SlotRef::Input(CRAFTER_TOOL_SLOT as u8));
                    }
                    progress_bar(r, Val::Px(140.0));
                    spawn_slot(r, SlotRef::Output);
                });
            }
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Deposit, "Déposer les ingrédients");
                spawn_button(r, Action::TakeAll, "Tout prendre");
                spawn_button(r, Action::Toggle, "Éteindre");
                if kind.fluid_ports() > 0 {
                    spawn_button(r, Action::PurgeFluids, "Vider les cuves");
                }
            });
        }
        BuildingKind::WaterIntake | BuildingKind::AirIntake | BuildingKind::HeliumWell => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Toggle, "Éteindre");
                spawn_button(r, Action::PurgeFluids, "Vider la cuve");
            });
        }
        BuildingKind::FluidReservoir => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::PurgeFluids, "Vider le réservoir");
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
                r.spawn(text("Combustible", FONT_BODY, MUTED));
                spawn_slot(r, SlotRef::Input(0));
                r.spawn(text("en cours", FONT_BODY, MUTED));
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
        BuildingKind::SurveyStation => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::StartSurvey, "Lancer un relevé");
            });
        }
        BuildingKind::AccumulatorBank => {
            progress_bar(panel, Val::Percent(100.0));
            panel.spawn(row()).with_children(|r| {
                spawn_button(r, Action::Toggle, "Éteindre");
            });
        }
        BuildingKind::Workbench => {
            let recipes = hand_craftable_recipes(deliveries, creative);
            let selected = wb_selected
                .filter(|id| recipes.iter().any(|r| r.id == *id))
                .or_else(|| recipes.first().map(|r| r.id));
            panel.spawn(text(
                format!("Recettes manuelles débloquées ({})", recipes.len()),
                FONT_SMALL,
                MUTED,
            ));
            panel
                .spawn((
                    RecipeList,
                    Scrollable,
                    ScrollPosition(Vec2::new(0.0, recipe_scroll)),
                    Node {
                        flex_direction: FlexDirection::Column,
                        max_height: Val::Px(220.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ))
                .with_children(|viewport| {
                    viewport
                        .spawn(Node {
                            display: Display::Grid,
                            grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                            row_gap: Val::Px(4.0),
                            column_gap: Val::Px(4.0),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|grid| {
                            for recipe in &recipes {
                                let is_sel = selected == Some(recipe.id);
                                let ready = can_hand_craft(recipe, player_inventory).is_ok();
                                let label = if ready {
                                    recipe.name.clone()
                                } else {
                                    format!("{} ·", recipe.name)
                                };
                                spawn_icon_choice(
                                    grid,
                                    Action::SelectHandRecipe(recipe.id),
                                    &label,
                                    is_sel,
                                    Some(icons.item(recipe.output.0)),
                                );
                            }
                        });
                });
            panel.spawn((WorkbenchDetail, text("", FONT_BODY, Color::WHITE)));
            progress_bar(panel, Val::Percent(100.0));
            panel
                .spawn((
                    WorkbenchCraftButton,
                    Button,
                    Hovered::default(),
                    Node {
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(RADIUS)),
                        ..default()
                    },
                    BackgroundColor(SELECTED_BG),
                    BorderColor::all(ACCENT),
                ))
                .with_child((
                    text(
                        "Maintenir pour fabriquer (clic gauche ou Espace)",
                        FONT_BODY,
                        Color::WHITE,
                    ),
                    Pickable::IGNORE,
                ));
        }
        BuildingKind::SmartSplitter => {
            let rules = smart_rules.unwrap_or([SmartRule::Any; 3]);
            // Ordre spatial intuitif : Gauche (1), Avant (0), Droite (2).
            for (port, side) in [
                (1u8, "Sortie gauche"),
                (0u8, "Sortie avant"),
                (2u8, "Sortie droite"),
            ] {
                let current = rules[usize::from(port)];
                panel
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(RADIUS)),
                            ..default()
                        },
                        BackgroundColor(CARD_IDLE),
                        BorderColor::all(if smart_pick_port == Some(port) {
                            ACCENT
                        } else {
                            SLOT_BORDER
                        }),
                    ))
                    .with_children(|box_node| {
                        box_node
                            .spawn(Node {
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Baseline,
                                ..default()
                            })
                            .with_children(|top| {
                                top.spawn(text(side, FONT_BODY, Color::WHITE));
                                top.spawn(text(current.label(), FONT_BODY, ACCENT));
                            });
                        box_node.spawn(row()).with_children(|r| {
                            spawn_choice(
                                r,
                                Action::SetSmartRule(port, SmartRule::Any),
                                "Tout",
                                current == SmartRule::Any,
                            );
                            spawn_choice(
                                r,
                                Action::SetSmartRule(port, SmartRule::Overflow),
                                "Trop-plein",
                                current == SmartRule::Overflow,
                            );
                            spawn_choice(
                                r,
                                Action::SetSmartRule(port, SmartRule::None),
                                "Aucun",
                                current == SmartRule::None,
                            );
                            let filter_label = match current {
                                SmartRule::Filter(kind) => format!("Objet : {}", kind.symbol()),
                                _ => "Choisir un objet…".to_string(),
                            };
                            spawn_choice(
                                r,
                                Action::PickSmartPort(port),
                                &filter_label,
                                matches!(current, SmartRule::Filter(_))
                                    || smart_pick_port == Some(port),
                            );
                        });
                    });
            }
            if let Some(port) = smart_pick_port {
                let side = ["avant", "gauche", "droite"]
                    .get(usize::from(port))
                    .copied()
                    .unwrap_or("?");
                panel.spawn(text(
                    format!("Filtre pour la sortie {side} (objets en main d'abord) :"),
                    FONT_SMALL,
                    ACCENT,
                ));
                // Objets présents dans l'inventaire ou dans la file du répartiteur d'abord.
                let mut priority_items: Vec<ItemKind> = Vec::new();
                for kind in smart_queue.iter().copied() {
                    if !priority_items.contains(&kind) {
                        priority_items.push(kind);
                    }
                }
                for stack in player_inventory.slots().iter().flatten() {
                    if !priority_items.contains(&stack.kind) {
                        priority_items.push(stack.kind);
                    }
                }
                let mut all_items: Vec<ItemKind> = priority_items.clone();
                for kind in ItemKind::all() {
                    if crate::catalog::game::obtainable(kind) && !all_items.contains(&kind) {
                        all_items.push(kind);
                    }
                }
                let current = rules[usize::from(port)];
                panel
                    .spawn((
                        RecipeList,
                        Scrollable,
                        ScrollPosition(Vec2::new(0.0, recipe_scroll)),
                        Node {
                            flex_direction: FlexDirection::Column,
                            max_height: Val::Px(170.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                    ))
                    .with_children(|viewport| {
                        viewport
                            .spawn(Node {
                                display: Display::Grid,
                                grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                                row_gap: Val::Px(4.0),
                                column_gap: Val::Px(4.0),
                                flex_shrink: 0.0,
                                ..default()
                            })
                            .with_children(|grid| {
                                for kind in all_items {
                                    spawn_icon_choice(
                                        grid,
                                        Action::SetSmartRule(port, SmartRule::Filter(kind)),
                                        &capitalize(kind.name()),
                                        current == SmartRule::Filter(kind),
                                        Some(icons.item(kind)),
                                    );
                                }
                            });
                    });
            }
        }
        _ => {}
    }
    if kind.module_slots() > 0 {
        panel.spawn(row()).with_children(|r| {
            r.spawn((ModulesInfo, text("", FONT_SMALL, MUTED)));
            for (id, module) in modules {
                spawn_button(
                    r,
                    Action::RemoveModule(*id),
                    &format!("Retirer {}", module.kind.short_name()),
                );
            }
        });
    }
    // Détails : recette, débit, énergie, convoyeurs.
    panel.spawn((MachineInfo, text("", FONT_SMALL, MUTED)));
}

fn spawn_recipe_option(
    parent: &mut ChildSpawnerCommands,
    recipe: CraftRecipe,
    selected: bool,
    unlocked: bool,
    icons: &UiIcons,
) {
    let icon = icons.unlock(Unlock::Recipe(recipe));
    if unlocked {
        spawn_icon_choice(parent, Action::SetRecipe(recipe), recipe.name(), selected, icon);
        return;
    }
    let research = tech::technology_for_unlock(Unlock::Recipe(recipe))
        .map_or("recherche", |technology| {
            tech::technology(technology).name.as_str()
        });
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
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
            if let Some((image, tint)) = icon {
                card.spawn((
                    ImageNode::new(image).with_color(tint.with_alpha(0.45)),
                    Node {
                        width: Val::Px(22.0),
                        height: Val::Px(22.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            card.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|col| {
                col.spawn((text(recipe.name(), 14.0, MUTED), Pickable::IGNORE));
                col.spawn((
                    text(format!("Verrouillée · {research}"), 11.0, LOCKED_TEXT),
                    Pickable::IGNORE,
                ));
            });
        });
}

/// Réagit à un clic sur un bouton ou une carte d'un menu.
#[allow(clippy::too_many_arguments)]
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
    mut picker: ResMut<RecipePicker>,
    mut wb: ResMut<WorkbenchState>,
    mut smart_picker: ResMut<SmartPicker>,
) {
    let Ok(PanelButton(action)) = buttons.get(activate.entity) else {
        return;
    };
    if *action == Action::ToggleRecipes {
        picker.0 = !picker.0;
        rebuild.0 = true;
        return;
    }
    if let Action::SelectHandRecipe(id) = *action {
        wb.selected = Some(id);
        wb.progress = 0.0;
        wb.error_played = false;
        message.0.clear();
        rebuild.0 = true;
        return;
    }
    if let Action::PickSmartPort(port) = *action {
        smart_picker.0 = if smart_picker.0 == Some(port) {
            None
        } else {
            Some(port)
        };
        rebuild.0 = true;
        return;
    }
    if let Action::SetSmartRule(port, rule) = *action {
        if let OpenMenu::Machine(id) = *menu
            && let Some(Machine::SmartSplitter(router)) =
                sim.world.building_mut(id).map(|b| &mut b.machine)
        {
            router.set_rule(port, rule);
            smart_picker.0 = None;
            let side = ["avant", "gauche", "droite"]
                .get(usize::from(port))
                .copied()
                .unwrap_or("?");
            message.0 = format!("Sortie {side} : {}.", rule.label());
            rebuild.0 = true;
        }
        return;
    }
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
        (Action::PurgeFluids, machine) => {
            let purged = purge_fluids(machine);
            if purged.is_empty() {
                "Les cuves sont déjà vides.".to_string()
            } else {
                format!("Cuves vidées : {} perdu(s).", purged.join(", "))
            }
        }
        (Action::StartSurvey, Machine::SurveyStation(s)) => {
            if s.start_scan() {
                "Relevé lancé : garde la station alimentée jusqu'à 100 %.".to_string()
            } else {
                "Un relevé est déjà en cours.".to_string()
            }
        }
        (Action::SetRecipe(recipe), Machine::Crafter(a)) => {
            if a.recipe() == Some(recipe) {
                format!("Recette déjà choisie : {}.", recipe.describe())
            } else {
                // Avant de changer, la machine rend son contenu. Les objets reviennent dans
                // l'inventaire ; les fluides n'y vont pas : on les jette, et on le dit.
                let mut moved = 0;
                // Les ingrédients puis le gabarit.
                for port in 0..=CRAFTER_TOOL_SLOT {
                    if let Some(slot) = a.input_mut(port) {
                        moved += take_from_slot(slot, &mut inventory.0);
                    }
                }
                moved += take_from_slot(a.output_mut(), &mut inventory.0);
                let items_back = a.output().count() == 0
                    && (0..=CRAFTER_TOOL_SLOT).all(|i| a.input(i).is_none_or(|s| s.count() == 0));
                let purged: Vec<String> = if items_back {
                    a.purge_fluids()
                        .into_iter()
                        .map(|f| f.kind.quantity(f.amount))
                        .collect()
                } else {
                    Vec::new()
                };
                if a.set_recipe(recipe) {
                    rebuild.0 = true;
                    picker.0 = false;
                    let returned = if moved > 0 {
                        format!(" {moved} objet(s) repris dans l'inventaire.")
                    } else {
                        String::new()
                    };
                    let thrown = if purged.is_empty() {
                        String::new()
                    } else {
                        format!(" Fluide jeté : {}.", purged.join(", "))
                    };
                    format!("Recette : {}.{returned}{thrown}", recipe.describe())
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

/// Vide les cuves de fluide d'une machine ; retourne ce qui a été jeté (« 40 L d'eau »).
fn purge_fluids(machine: &mut Machine) -> Vec<String> {
    let stacks = match machine {
        Machine::Crafter(a) => a.purge_fluids(),
        Machine::FluidSource(f) => f.tank_mut().purge().into_iter().collect(),
        Machine::Reservoir(tank) => tank.purge().into_iter().collect(),
        _ => Vec::new(),
    };
    stacks
        .into_iter()
        .map(|f| f.kind.quantity(f.amount))
        .collect()
}

/// Une cuve : « 40/100 L d'eau douce », ou « vide (100 L) ».
fn tank_line(tank: &FluidTank) -> String {
    match tank.stack() {
        Some(stack) => format!(
            "{}/{} {} {}",
            stack.amount,
            tank.capacity(),
            stack.kind.unit(),
            stack
                .kind
                .quantity(stack.amount)
                .split_once(stack.kind.unit())
                .map_or("", |(_, rest)| rest.trim_start())
        ),
        None => format!("vide ({})", tank.capacity()),
    }
}

/// Cuves d'une machine à prises de fluide, et le fluide de chaque réseau branché.
fn fluids_line(world: &SimWorld, id: BuildingId, machine: &Machine) -> String {
    let kind = machine.kind();
    if kind.fluid_ports() == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    for port in 0..kind.fluid_ports() {
        let Some(tank) = machine.fluid_tank(port) else {
            continue;
        };
        let role = match kind.fluid_port_role(port) {
            Some(PortRole::Inlet) => format!("entrée {}", port + 1),
            Some(PortRole::Outlet) => "sortie".to_string(),
            Some(PortRole::Buffer) => {
                if port > 0 {
                    continue; // Une seule cuve pour les deux côtés.
                }
                "cuve".to_string()
            }
            None => continue,
        };
        let fluid_port = FluidPort { building: id, port };
        let pipes = world.pipes_on(fluid_port);
        let network = if pipes == 0 {
            " · non raccordée".to_string()
        } else {
            match world.network_fluid(fluid_port) {
                Some(f) => format!(" · réseau : {}", f.name()),
                None => " · réseau vide".to_string(),
            }
        };
        parts.push(format!("{role} : {}{network}", tank_line(tank)));
    }
    format!("\nFluides (blocs verts) — {}", parts.join(" · "))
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
    if matches!(
        drag.button,
        PointerButton::Primary | PointerButton::Secondary
    ) && let Ok(SlotBox(slot)) = slots.get(drag.entity)
    {
        dragging.0 = Some(*slot);
    }
}

fn on_drag_end(_drag: On<PointerDragEnd>, mut dragging: ResMut<Dragging>) {
    dragging.0 = None;
}

/// Lâcher d'une case sur une autre : applique le déplacement (avec conservation). Glissé
/// au clic droit, seule la moitié de la pile part.
fn on_drop(
    drop: On<PointerDragDrop>,
    slots: Query<&SlotBox>,
    menu: Res<OpenMenu>,
    mut sim: ResMut<Simulation>,
    mut inventory: ResMut<PlayerInventory>,
    mut message: ResMut<PanelMessage>,
) {
    if !matches!(
        drop.button,
        PointerButton::Primary | PointerButton::Secondary
    ) {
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
    let limit = match drop.button {
        PointerButton::Secondary => {
            let Some((_, count)) = slot_content(*from, machine.as_deref(), &inventory.0) else {
                return;
            };
            Some(count.div_ceil(2))
        }
        _ => None,
    };
    if let Some(text) = apply_drag(*from, *to, machine, &mut inventory.0, limit) {
        message.0 = text;
    }
}

/// Maj+clic sur une case : toute la pile passe de l'autre côté.
fn on_slot_click(
    click: On<PointerClick>,
    keys: Res<ButtonInput<KeyCode>>,
    slots: Query<&SlotBox>,
    menu: Res<OpenMenu>,
    mut sim: ResMut<Simulation>,
    mut inventory: ResMut<PlayerInventory>,
    mut message: ResMut<PanelMessage>,
) {
    if click.button != PointerButton::Primary
        || !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    {
        return;
    }
    let Ok(SlotBox(slot)) = slots.get(click.entity) else {
        return;
    };
    let machine = match *menu {
        OpenMenu::Machine(id) => sim.world.building_mut(id).map(|b| &mut b.machine),
        _ => None,
    };
    if let Some(text) = quick_move(*slot, machine, &mut inventory.0) {
        message.0 = text;
    }
}

/// Applique un glisser-déposer entre deux cases. `limit` borne la quantité déplacée
/// (glisser au clic droit : la moitié de la pile) ; une pile bornée ne s'échange jamais.
/// Retourne un message en cas de refus.
fn apply_drag(
    from: SlotRef,
    to: SlotRef,
    machine: Option<&mut Machine>,
    inventory: &mut Inventory,
    limit: Option<u32>,
) -> Option<String> {
    use SlotRef::{Input, Output, Storage};
    let cap = |n: u32| limit.map_or(n, |l| n.min(l));
    match (from, to, machine) {
        (SlotRef::Inventory(i), SlotRef::Inventory(j), _) => match limit {
            None => inventory.move_within(i, j),
            Some(n) => {
                inventory.move_part_within(i, j, n);
            }
        },
        (SlotRef::Inventory(i), Storage(j), Some(Machine::Storage(chest))) => match limit {
            None => move_between(inventory, i, chest, j),
            Some(n) => {
                move_part(inventory, i, chest, j, n);
            }
        },
        (Storage(i), SlotRef::Inventory(j), Some(Machine::Storage(chest))) => match limit {
            None => move_between(chest, i, inventory, j),
            Some(n) => {
                move_part(chest, i, inventory, j, n);
            }
        },
        (Storage(i), Storage(j), Some(Machine::Storage(chest))) => match limit {
            None => chest.move_within(i, j),
            Some(n) => {
                chest.move_part_within(i, j, n);
            }
        },
        (SlotRef::Inventory(i), Input(_), Some(machine)) if accepts_items(machine) => {
            // L'objet va dans l'entrée de son type, quelle que soit la case visée.
            let stack = inventory.slot(i)?;
            let wanted = cap(stack.count).min(machine_space_for(machine, stack.kind));
            if wanted == 0 {
                return Some(machine_refusal(machine, stack.kind));
            }
            let taken = inventory.take_at(i, wanted);
            let added = machine_insert(machine, stack.kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        (Input(_) | Output, SlotRef::Inventory(j), Some(machine)) => {
            // Reprendre à la main l'entrée ou la sortie d'une machine, vers une case précise.
            let (kind, count) = slot_content(from, Some(&*machine), inventory)?;
            let wanted = cap(count).min(inventory.space_at(j, kind));
            if wanted == 0 {
                return Some("Cette case contient déjà autre chose.".to_string());
            }
            let taken = take_from_machine(from, machine, wanted);
            let added = inventory.add_at(j, kind, taken);
            debug_assert_eq!(taken, added, "conservation des objets");
        }
        _ => return Some("Impossible de déposer ici.".to_string()),
    }
    None
}

/// Maj+clic : envoie toute la pile de l'autre côté (inventaire ↔ coffre ou machine ouverte).
fn quick_move(
    from: SlotRef,
    machine: Option<&mut Machine>,
    inventory: &mut Inventory,
) -> Option<String> {
    match (from, machine) {
        (SlotRef::Inventory(i), Some(Machine::Storage(chest))) => {
            let stack = inventory.slot(i)?;
            let added = chest.add(stack.kind, stack.count);
            let taken = inventory.take_at(i, added);
            debug_assert_eq!(taken, added, "conservation des objets");
            (added < stack.count).then(|| "Le coffre est plein.".to_string())
        }
        (SlotRef::Inventory(_), Some(machine)) if accepts_items(machine) => {
            apply_drag(from, SlotRef::Input(0), Some(machine), inventory, None)
        }
        (SlotRef::Inventory(_), _) => {
            Some("Ouvre un coffre ou une machine pour y envoyer des objets.".to_string())
        }
        (SlotRef::Storage(i), Some(Machine::Storage(chest))) => {
            let stack = chest.slot(i)?;
            let added = inventory.add(stack.kind, stack.count);
            let taken = chest.take_at(i, added);
            debug_assert_eq!(taken, added, "conservation des objets");
            (added < stack.count).then(|| "Inventaire plein.".to_string())
        }
        (SlotRef::Input(_) | SlotRef::Output, Some(machine)) => {
            let (kind, count) = slot_content(from, Some(&*machine), inventory)?;
            let added = inventory.add(kind, count);
            let taken = take_from_machine(from, machine, added);
            debug_assert_eq!(taken, added, "conservation des objets");
            (added < count).then(|| "Inventaire plein.".to_string())
        }
        _ => None,
    }
}

/// La machine a-t-elle une entrée où déposer des objets à la main ?
fn accepts_items(machine: &Machine) -> bool {
    matches!(
        machine,
        Machine::Furnace(_) | Machine::FuelGenerator(_) | Machine::Crafter(_)
    )
}

/// Place offerte à `kind` par l'entrée de la machine (0 : refusé).
fn machine_space_for(machine: &Machine, kind: ItemKind) -> u32 {
    match machine {
        Machine::Furnace(f) => f.input_space_for(kind),
        Machine::FuelGenerator(g) => g.input_space_for(kind),
        Machine::Crafter(a) => a.input_space_for(kind),
        _ => 0,
    }
}

fn machine_insert(machine: &mut Machine, kind: ItemKind, amount: u32) -> u32 {
    match machine {
        Machine::Furnace(f) => f.insert(kind, amount),
        Machine::FuelGenerator(g) => g.insert(kind, amount),
        Machine::Crafter(a) => a.insert(kind, amount),
        _ => 0,
    }
}

/// Pourquoi l'entrée de la machine refuse cet objet.
fn machine_refusal(machine: &Machine, kind: ItemKind) -> String {
    match machine {
        Machine::Furnace(_) => format!("Le four n'accepte pas de {} ici.", kind.name()),
        Machine::FuelGenerator(g) => format!(
            "Ce générateur ne brûle que ceci : {}.",
            g.kind().fuel().name()
        ),
        Machine::Crafter(a) => match a.recipe() {
            None => "Choisis d'abord une recette.".to_string(),
            Some(_) if a.input_index_of(kind).is_some() => "Cette entrée est pleine.".to_string(),
            Some(recipe) => format!(
                "La recette « {} » n'utilise pas de {}.",
                recipe.name(),
                kind.name()
            ),
        },
        _ => "Impossible de déposer ici.".to_string(),
    }
}

/// Retire jusqu'à `amount` objets d'une case de machine ; retourne le nombre retiré.
fn take_from_machine(slot: SlotRef, machine: &mut Machine, amount: u32) -> u32 {
    use SlotRef::{Input, Output};
    match (slot, machine) {
        (Output, Machine::Extractor(e)) => e.output_mut().take(amount),
        (Output, Machine::Furnace(f)) => f.output_mut().take(amount),
        (Input(_), Machine::Furnace(f)) => f.input_mut().take(amount),
        (Input(_), Machine::FuelGenerator(g)) => g.fuel_mut().take(amount),
        (Output, Machine::Crafter(a)) => a.output_mut().take(amount),
        (Input(port), Machine::Crafter(a)) => a
            .input_mut(usize::from(port))
            .map_or(0, |slot| slot.take(amount)),
        _ => 0,
    }
}

/// Formate une durée en secondes (« 45 s », « 1 min 30 s »).
fn format_duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} min {:02} s", seconds / 60, seconds % 60)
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
    let battery = if stats.battery_capacity_j > 0 {
        let stored_mj =
            format!("{:.2}", stats.battery_stored_j as f64 / 1_000_000.0).replace('.', ",");
        let cap_mj =
            format!("{:.1}", stats.battery_capacity_j as f64 / 1_000_000.0).replace('.', ",");
        let flow = if stats.battery_flow_w > 0 {
            format!(" (+{} kW)", stats.battery_flow_w / 1000)
        } else if stats.battery_flow_w < 0 {
            format!(" (−{} kW)", (-stats.battery_flow_w) / 1000)
        } else {
            String::new()
        };
        format!(" · réserve {stored_mj}/{cap_mj} MJ{flow}")
    } else {
        String::new()
    };
    format!(
        "Réseau de {} bâtiments : {} kW produits · {} kW demandés · alimentation {} %{battery}",
        stats.members.len(),
        stats.produced_w / 1000,
        stats.demanded_w / 1000,
        stats.satisfaction / 10
    )
}

/// Résumé de l'objectif affiché en haut à droite du HUD.
struct GoalSummary {
    title: String,
    count: String,
    detail: String,
    unlocks: String,
    /// Avancement moyen des livraisons demandées, dans `[0, 1]` (`None` en créatif ou
    /// lorsqu'aucune recherche n'est accessible).
    progress: Option<f32>,
}

/// Recherche accessible suivante et les livraisons qui lui manquent.
fn goal_summary(world: &SimWorld, creative: bool) -> GoalSummary {
    if creative {
        return GoalSummary {
            title: "Mode créatif".into(),
            count: "U · arbre".into(),
            detail: "Tout débloqué · construction gratuite".into(),
            unlocks: String::new(),
            progress: None,
        };
    }
    let deliveries = world.deliveries();
    let completed = tech::technologies_completed(deliveries, false);
    let total = tech::technology_count();
    let count = format!("{completed}/{total} · U");
    match tech::next_goal(deliveries) {
        Some(id) => {
            let reqs = tech::requirements(id);
            let returns = tech::required_returns(id);
            let req_count = reqs.len() + returns.len();
            let ratio = if req_count == 0 {
                1.0
            } else {
                let sum: f32 = reqs
                    .iter()
                    .map(|r| (r.delivered(deliveries).min(r.amount) as f32) / (r.amount as f32))
                    .sum();
                (sum / req_count as f32).clamp(0.0, 1.0)
            };
            let unlocks = tech::unlock_names(id);
            GoalSummary {
                title: tech::technology(id).name.clone(),
                count,
                detail: technology_requirements(id, deliveries),
                unlocks: if unlocks.is_empty() {
                    String::new()
                } else {
                    format!("→ {}", unlocks.join(", "))
                },
                progress: Some(ratio),
            }
        }
        None => GoalSummary {
            title: "Progression".into(),
            count,
            detail: "Plus de recherche accessible pour l'instant.".into(),
            unlocks: String::new(),
            progress: None,
        },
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

/// Progression technologique en haut à droite (carte compacte) et notifications de recherche.
fn spawn_goal_hud(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            RunningOnlyHud,
            Visibility::Hidden,
            panel_node(Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(12.0),
                min_width: Val::Px(230.0),
                max_width: Val::Px(340.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                ..default()
            }),
            Pickable::IGNORE,
        ))
        .with_children(|card| {
            card.spawn((
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|header| {
                header.spawn((
                    GoalField::Title,
                    text("", FONT_BODY, Color::WHITE),
                    Pickable::IGNORE,
                ));
                header.spawn((
                    GoalField::Count,
                    text("", FONT_SMALL, ACCENT),
                    Pickable::IGNORE,
                ));
            });
            card.spawn((
                GoalField::Detail,
                text("", FONT_SMALL, PRICE_TEXT),
                Pickable::IGNORE,
            ));
            card.spawn((
                GoalProgressTrack,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(4.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    overflow: Overflow::clip(),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(SLOT_EMPTY),
                Pickable::IGNORE,
            ))
            .with_child((
                GoalProgressFill,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(ACCENT),
                Pickable::IGNORE,
            ));
            card.spawn((
                GoalField::Unlocks,
                text("", FONT_SMALL, MUTED),
                Node {
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
    commands
        .spawn((
            HudRoot,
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
            text("", FONT_TITLE, ACCENT),
            panel_node(Node {
                padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                ..default()
            }),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
}

#[allow(clippy::too_many_arguments)]
fn update_goal_hud(
    sim: Res<Simulation>,
    session: Res<GameSession>,
    time: Res<Time>,
    mut announced: ResMut<AnnouncedTechnologies>,
    mut until: ResMut<ToastUntil>,
    mut pending_toast: ResMut<PendingToast>,
    mut surveys: MessageReader<crate::simulation::SurveyCompleted>,
    mut sounds: MessageWriter<PlaySound>,
    mut fields: Query<(&GoalField, &mut Text, &mut Node), Without<Toast>>,
    mut track: Single<
        &mut Node,
        (
            With<GoalProgressTrack>,
            Without<GoalField>,
            Without<GoalProgressFill>,
        ),
    >,
    mut fill: Single<
        &mut Node,
        (
            With<GoalProgressFill>,
            Without<GoalField>,
            Without<GoalProgressTrack>,
        ),
    >,
    toast: Single<(&mut Text, &mut Visibility), (With<Toast>, Without<GoalField>)>,
) {
    let summary = goal_summary(&sim.world, session.creative);
    for (field, mut label, mut node) in &mut fields {
        let wanted = match field {
            GoalField::Title => summary.title.as_str(),
            GoalField::Count => summary.count.as_str(),
            GoalField::Detail => summary.detail.as_str(),
            GoalField::Unlocks => summary.unlocks.as_str(),
        };
        if label.0 != wanted {
            label.0.clear();
            label.0.push_str(wanted);
        }
        if matches!(field, GoalField::Unlocks) {
            let display = if wanted.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            if node.display != display {
                node.display = display;
            }
        }
    }
    match summary.progress {
        Some(ratio) => {
            if track.display != Display::Flex {
                track.display = Display::Flex;
            }
            let width = Val::Percent(ratio * 100.0);
            if fill.width != width {
                fill.width = width;
            }
        }
        None => {
            if track.display != Display::None {
                track.display = Display::None;
            }
        }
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
        sounds.write(PlaySound(SoundCue::Research));
    } else if let Some(survey) = surveys.read().last().copied() {
        toast_text.0 = if survey.newly_found > 0 {
            let plural = if survey.newly_found > 1 { "x" } else { "" };
            let s = if survey.newly_found > 1 { "s" } else { "" };
            format!(
                "Relevé terminé : {} nouveau{plural} gisement{s} repéré{s} sur la carte (M) !",
                survey.newly_found
            )
        } else if survey.in_range > 0 {
            format!(
                "Relevé terminé : {} gisement(s) dans le rayon (déjà sur la carte).",
                survey.in_range
            )
        } else {
            "Relevé terminé : aucun gisement dans le rayon de cette station.".to_string()
        };
        info!("{}", toast_text.0);
        until.0 = time.elapsed_secs() + 5.0;
        sounds.write(PlaySound(if survey.newly_found > 0 {
            SoundCue::Research
        } else {
            SoundCue::Click
        }));
    } else if let Some(msg) = pending_toast.0.take() {
        toast_text.0 = msg;
        until.0 = time.elapsed_secs() + 4.5;
    }
    // Vider les éventuels événements de relevé non lus lors d'une recherche simultanée.
    surveys.clear();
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
                    let count = match r.output() {
                        Product::Item(_, n) | Product::Fluid(_, n) => n,
                    };
                    let per_min = 60.0 / seconds * count as f32;
                    // Énergie par fabrication : puissance demandée × durée réelle.
                    let energy_kj = a.power_demand_w() * u64::from(r.duration_ticks()) * 100
                        / u64::from(TICK_RATE_HZ)
                        / u64::from(a.stats.speed_percent)
                        / 1000;
                    format!(
                        "{} ({seconds:.2} s, {energy_kj} kJ) · {per_min:.0} {}/min",
                        r.describe(),
                        match r.output() {
                            Product::Item(kind, _) => kind
                                .quantity(2)
                                .split_once(' ')
                                .map_or(String::new(), |(_, unit)| unit.to_string()),
                            Product::Fluid(kind, _) => kind.unit().to_string(),
                        },
                    )
                },
            );
            format!(
                "{} #{} — {recipe}\nÉtat : {} · {} fabrication(s) terminée(s)\n{}{belts}{}",
                a.kind().building().name(),
                id.0,
                a.state().name(),
                a.crafted_total(),
                power_line(world, id, true),
                fluids_line(world, id, &building.machine),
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
            let goal = goal_summary(world, false);
            let next_line = if goal.unlocks.is_empty() {
                format!("{} ({}) · {}", goal.title, goal.count, goal.detail)
            } else {
                format!(
                    "Objectif : {} ({})\nLivrer : {} {}",
                    goal.title, goal.count, goal.detail, goal.unlocks
                )
            };
            format!(
                "Hub de livraison #{} — tous hubs confondus : {} objet(s) livré(s), {}/min\n{next_line}\nTotaux : {}{belts}",
                id.0,
                deliveries.grand_total(),
                deliveries.per_minute(now),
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
        Machine::SmartSplitter(r) => {
            let waiting: Vec<String> = r.queue().map(|k| k.name().to_string()).collect();
            format!(
                "Répartiteur intelligent #{} — {} objet(s) passés · en attente : {}\nPriorité : filtre exact → tout → trop-plein (tour de rôle si plusieurs sorties correspondent).{belts}",
                id.0,
                r.passed_total(),
                if waiting.is_empty() {
                    "rien".to_string()
                } else {
                    waiting.join(", ")
                },
            )
        }
        Machine::Workbench => {
            "Établi — fabrication manuelle sans énergie.\nSeules les recettes solides déjà débloquées (sans fluide ni gabarit) sont disponibles ici.".to_string()
        }
        Machine::SurveyStation(s) => {
            let last = if s.scans_completed() > 0 {
                format!(
                    "\nDernier relevé : {} gisement(s) dans le rayon ({} nouveau(x)) · {} relevé(s) sur la carte (M).",
                    s.last_in_range(),
                    s.last_new(),
                    world.surveyed_deposits().len()
                )
            } else {
                format!(
                    "\n{} gisement(s) relevé(s) sur la carte (M). La zone couverte s'affiche sur la carte.",
                    world.surveyed_deposits().len()
                )
            };
            format!(
                "Station de prospection #{} — portée {:.0} m · {:.0} s · {} kW en relevé (0 kW au repos)\nÉtat : {}{last}\n{}",
                id.0,
                s.radius_m(),
                s.scan_seconds(),
                s.power_demand_w() / 1000,
                s.state().name(),
                power_line(world, id, s.is_scanning()),
            )
        }
        Machine::AccumulatorBank(a) => {
            let stored = format!("{:.2}", a.stored_j() as f64 / 1_000_000.0).replace('.', ",");
            let cap = format!("{:.2}", a.capacity_j() as f64 / 1_000_000.0).replace('.', ",");
            let pct = (a.fill_fraction() * 100.0).round() as u32;
            let flow = if a.flow_w() > 0 {
                let eta = a
                    .time_to_full_s()
                    .map_or(String::new(), |s| format!(" · plein dans {}", format_duration(s)));
                format!("charge +{} kW{eta}", a.flow_w() / 1000)
            } else if a.flow_w() < 0 {
                let eta = a
                    .autonomy_s()
                    .map_or(String::new(), |s| format!(" · autonomie {}", format_duration(s)));
                format!("décharge −{} kW{eta}", (-a.flow_w()) / 1000)
            } else {
                "repos 0 kW".to_string()
            };
            format!(
                "Banc d'accumulateurs #{} — {stored} / {cap} MJ ({pct} %) · max ±{} kW\nÉtat : {} · {flow}\n{}",
                id.0,
                a.charge_limit_w() / 1000,
                a.state().name(),
                power_line(world, id, false),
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
        Machine::FluidSource(f) => {
            let fluid = f.kind().fluid();
            let place = match f.kind() {
                FluidSourceKind::Water => "Pompe l'eau sur place, au bord de l'eau.",
                FluidSourceKind::Air => "Aspire l'air ambiant, n'importe où.",
                FluidSourceKind::Helium => "Capte le gaz hélié sur une poche dédiée de l'île.",
            };
            format!(
                "{} #{} — {} {}/min de {}\nÉtat : {} · {} {} produits\n{place} Sortie à l'avant (bloc vert) : relie-la par une conduite.\n{}{}",
                building.machine.kind().name(),
                id.0,
                f.kind().rate_per_min(),
                fluid.unit(),
                fluid.name(),
                f.state().name(),
                f.produced_total(),
                fluid.unit(),
                power_line(world, id, true),
                fluids_line(world, id, &building.machine),
            )
        }
        Machine::Reservoir(_) => format!(
            "Réservoir tampon #{} — prend le surplus du réseau et le rend aux machines qui manquent de fluide.\nUn seul fluide à la fois · sans énergie · deux prises (une de chaque côté), une seule cuve.{}",
            id.0,
            fluids_line(world, id, &building.machine),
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

/// Fabrication manuelle à l'établi tant que le bouton ou Espace est maintenu.
#[allow(clippy::too_many_arguments)]
fn tick_workbench(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    craft_btn: Query<&Hovered, With<WorkbenchCraftButton>>,
    mut inventory: ResMut<PlayerInventory>,
    mut wb: ResMut<WorkbenchState>,
    mut message: ResMut<PanelMessage>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let is_workbench = matches!(*menu, OpenMenu::Machine(id) if matches!(
        sim.world.building(id).map(|b| &b.machine),
        Some(Machine::Workbench)
    ));
    if !is_workbench {
        wb.progress = 0.0;
        wb.error_played = false;
        return;
    }
    let holding_btn = craft_btn
        .iter()
        .any(|h| h.get() && mouse.pressed(MouseButton::Left));
    let holding = holding_btn || keys.pressed(KeyCode::Space);
    if !holding {
        wb.progress = 0.0;
        wb.error_played = false;
        return;
    }
    let recipes = hand_craftable_recipes(sim.world.deliveries(), session.creative);
    let Some(recipe) = wb
        .selected
        .and_then(|id| recipes.iter().find(|r| r.id == id))
        .or_else(|| recipes.first())
    else {
        wb.progress = 0.0;
        return;
    };
    wb.selected = Some(recipe.id);
    if let Err(reason) = can_hand_craft(recipe, &inventory.0) {
        wb.progress = 0.0;
        message.0 = format!("{reason}.");
        if !wb.error_played {
            sounds.write(PlaySound(SoundCue::Error));
            wb.error_played = true;
        }
        return;
    }
    wb.error_played = false;
    wb.progress += time.delta_secs() / recipe.duration_s;
    if wb.progress >= 1.0 {
        wb.progress -= 1.0;
        if try_hand_craft(recipe, &mut inventory.0).is_ok() {
            let (out_kind, out_count) = recipe.output;
            message.0 = format!("Fabriqué : {}.", out_kind.quantity(out_count));
            sounds.write(PlaySound(SoundCue::Place));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_menu(
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    deposits: Res<Deposits>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    message: Res<PanelMessage>,
    dragging: Res<Dragging>,
    wb: Res<WorkbenchState>,
    mut boxes: Query<(&SlotBox, &Hovered, &mut BackgroundColor, &mut BorderColor)>,
    mut slot_icons: Query<(&SlotIcon, &mut ImageNode, &mut Visibility), Without<SlotBadge>>,
    mut slot_badges: Query<(&SlotBadge, &mut Visibility), Without<SlotIcon>>,
    mut texts: Query<
        (
            &mut Text,
            Option<&SlotText>,
            Has<MachineInfo>,
            Has<MessageText>,
            Has<InventoryTitle>,
            Has<ToggleLabel>,
            Has<ModulesInfo>,
            Has<WorkbenchDetail>,
        ),
        Without<MachineHeader>,
    >,
    mut header: Query<(&MachineHeader, &mut Text, &mut TextColor)>,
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
    let slot_count = inventory.0.slots().len();

    for (SlotBox(slot), hovered, mut background, mut border) in &mut boxes {
        let filled = content(*slot).is_some();
        let bg = if hovered.get() {
            CARD_HOVER
        } else if filled {
            CARD_IDLE
        } else {
            SLOT_EMPTY
        };
        if background.0 != bg {
            background.0 = bg;
        }
        // La case d'origine du glisser-déposer ou survolée est entourée.
        let edge = if dragging.0 == Some(*slot) {
            ACCENT
        } else if hovered.get() {
            Color::WHITE
        } else {
            SLOT_BORDER
        };
        if border.top != edge {
            border.set_all(edge);
        }
    }

    for (SlotIcon(slot), mut image, mut visibility) in &mut slot_icons {
        if let Some((kind, _)) = content(*slot) {
            let (handle, tint) = icons.item(kind);
            if image.image != handle {
                image.image = handle;
            }
            if image.color != tint {
                image.color = tint;
            }
            if *visibility != Visibility::Inherited {
                *visibility = Visibility::Inherited;
            }
        } else if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }

    for (SlotBadge(slot), mut visibility) in &mut slot_badges {
        let wanted = if content(*slot).is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }

    for (mut text, slot, is_info, is_message, is_title, is_toggle, is_modules, is_wb_detail) in
        &mut texts
    {
        let wanted = if let Some(SlotText(slot)) = slot {
            content(*slot).map_or_else(String::new, |(_, count)| count.to_string())
        } else if is_info {
            machine.map_or_else(String::new, |(id, _)| {
                machine_info(&sim.world, &deposits, id)
            })
        } else if is_message {
            message.0.clone()
        } else if is_title {
            let used = (0..slot_count)
                .filter(|&i| content(SlotRef::Inventory(i)).is_some())
                .count();
            let speed_pct =
                ((tech::player_speed_multiplier(sim.world.deliveries(), session.creative) - 1.0)
                    * 100.0)
                    .round() as i32;
            if speed_pct > 0 {
                format!("Inventaire · {used}/{slot_count} cases · course +{speed_pct} %")
            } else {
                format!("Inventaire · {used}/{slot_count} cases")
            }
        } else if is_toggle {
            let on = machine.is_some_and(|(_, m)| m.enabled());
            (if on { "Éteindre" } else { "Allumer" }).to_string()
        } else if is_modules {
            machine.map_or_else(String::new, |(id, m)| modules_line(&sim.world, id, m))
        } else if is_wb_detail {
            let recipes = hand_craftable_recipes(sim.world.deliveries(), session.creative);
            match wb
                .selected
                .and_then(|id| recipes.iter().find(|r| r.id == id))
                .or_else(|| recipes.first())
            {
                Some(r) => {
                    let inputs: Vec<String> = r
                        .inputs
                        .iter()
                        .map(|&(k, n)| {
                            format!("{} ({} en stock)", k.quantity(n), inventory.0.count(k))
                        })
                        .collect();
                    let (ok, oc) = r.output;
                    format!(
                        "{} → {} · {:.1} s\n{}",
                        inputs.join(" + "),
                        ok.quantity(oc),
                        r.duration_s,
                        match can_hand_craft(r, &inventory.0) {
                            Ok(()) => "Prêt à fabriquer",
                            Err(e) => e,
                        }
                    )
                }
                None => "Aucune recette manuelle disponible.".to_string(),
            }
        } else {
            continue;
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }

    for (field, mut text, mut color) in &mut header {
        let Some((id, m)) = machine else { continue };
        let (wanted, wanted_color) = match field {
            MachineHeader::Title => (format!("{} #{}", m.kind().name(), id.0), Color::WHITE),
            MachineHeader::Status => match m.state() {
                Some(state) => (capitalize(state.name()), state_color(state)),
                None if !m.enabled() => ("Éteint".to_string(), MUTED),
                None => (String::new(), MUTED),
            },
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
        if color.0 != wanted_color {
            color.0 = wanted_color;
        }
    }

    let progress = match machine.map(|(_, m)| m) {
        Some(Machine::Extractor(e)) => Some(e.progress_fraction()),
        Some(Machine::Furnace(f)) => Some(f.progress_fraction()),
        Some(Machine::Crafter(a)) => Some(a.progress_fraction()),
        Some(Machine::FuelGenerator(g)) => Some(g.burn_fraction()),
        Some(Machine::Workbench) => Some(wb.progress.clamp(0.0, 1.0)),
        Some(Machine::SurveyStation(s)) => Some(s.progress_fraction()),
        Some(Machine::AccumulatorBank(a)) => Some(a.fill_fraction()),
        // Pompe et réservoir : remplissage de la cuve.
        Some(Machine::FluidSource(f)) => {
            Some(f.tank().amount() as f32 / f.tank().capacity().max(1) as f32)
        }
        Some(Machine::Reservoir(tank)) => {
            Some(tank.amount() as f32 / tank.capacity().max(1) as f32)
        }
        _ => None,
    };
    if let (Some(progress), Ok(mut node)) = (progress, fill.single_mut()) {
        node.width = Val::Percent(progress * 100.0);
    }
}

/// Couleur de l'état d'une machine, comme son voyant.
fn state_color(state: MachineState) -> Color {
    match state {
        MachineState::Active => OK,
        MachineState::WaitingInput | MachineState::NoRecipe | MachineState::OutputFull => ACCENT,
        MachineState::NoPower => LOCKED_TEXT,
        MachineState::Off => MUTED,
    }
}

/// Fait suivre la souris à l'icône du glisser-déposer.
#[allow(clippy::too_many_arguments)]
fn follow_cursor(
    window: Single<&Window, With<PrimaryWindow>>,
    dragging: Res<Dragging>,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    ui_scale: Res<UiScale>,
    ghost: Single<(&mut Node, &mut Visibility), With<DragGhost>>,
    mut icon: Single<&mut ImageNode, With<DragGhostIcon>>,
    mut label: Single<&mut Text, With<DragGhostText>>,
) {
    let (mut node, mut visibility) = ghost.into_inner();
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
            // Le curseur est en pixels de fenêtre, les nœuds en pixels d'interface.
            let at = cursor / ui_scale.0;
            node.left = Val::Px(at.x - SLOT_PX / 2.0);
            node.top = Val::Px(at.y - SLOT_PX / 2.0);
            let (handle, tint) = icons.item(kind);
            if icon.image != handle {
                icon.image = handle;
            }
            if icon.color != tint {
                icon.color = tint;
            }
            let wanted = count.to_string();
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

/// Met à jour l'infobulle flottante lorsqu'une case occupée est survolée.
#[allow(clippy::too_many_arguments)]
fn update_item_tooltip(
    window: Single<&Window, With<PrimaryWindow>>,
    dragging: Res<Dragging>,
    menu: Res<OpenMenu>,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    inventory: Res<PlayerInventory>,
    icons: Res<UiIcons>,
    enc: Res<EncyclopediaState>,
    ui_scale: Res<UiScale>,
    slots: Query<(&SlotBox, &Hovered)>,
    mut tooltip: Query<(&mut Node, &mut Visibility), With<ItemTooltip>>,
    mut tip_icon: Query<&mut ImageNode, With<TooltipIcon>>,
    mut fields: Query<(&TooltipField, &mut Text)>,
) {
    let Ok((mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    if dragging.0.is_some() {
        *visibility = Visibility::Hidden;
        return;
    }
    let machine = match *menu {
        OpenMenu::Machine(id) => sim.world.building(id).map(|b| &b.machine),
        _ => None,
    };
    let hovered = slots
        .iter()
        .find(|(_, h)| h.get())
        .and_then(|(SlotBox(slot), _)| slot_content(*slot, machine, &inventory.0));

    let (Some((kind, count)), Some(cursor)) = (hovered, window.cursor_position()) else {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
        return;
    };

    *visibility = Visibility::Inherited;
    let scale = ui_scale.0.max(0.5);
    let win_w = window.width() / scale;
    let win_h = window.height() / scale;
    let at = cursor / scale;
    // Recale dans la fenêtre pour éviter tout dépassement près des bords (y compris en 1280×720).
    let left = (at.x + 16.0).min((win_w - 296.0).max(8.0)).max(8.0);
    let top = (at.y + 16.0).min((win_h - 150.0).max(8.0)).max(8.0);
    node.left = Val::Px(left);
    node.top = Val::Px(top);

    if let Ok(mut image) = tip_icon.single_mut() {
        let (handle, tint) = icons.item(kind);
        if image.image != handle {
            image.image = handle;
        }
        if image.color != tint {
            image.color = tint;
        }
    }
    let (origin, usage) = encyclopedia::tooltip_summary(kind, sim.world.deliveries(), session.creative);
    let total = inventory.0.count(kind);
    let fav = if enc.is_favorite(kind) { " ★" } else { "" };
    for (field, mut txt) in &mut fields {
        let wanted = match field {
            TooltipField::Title => format!("{}{fav}", capitalize(kind.name())),
            TooltipField::Count => {
                if total != count {
                    format!("{count} dans la case · {total} en inventaire")
                } else {
                    format!("{count} en stock")
                }
            }
            TooltipField::Origin => origin.clone(),
            TooltipField::Usage => usage.clone(),
        };
        if txt.0 != wanted {
            txt.0 = wanted;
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
            Has<Flat>,
        ),
        (
            Changed<Hovered>,
            Without<technology_tree::CardId>,
            Without<NoHoverStyle>,
        ),
    >,
) {
    for (hovered, mut background, is_card, danger, flat) in &mut buttons {
        if flat {
            background.0 = if hovered.get() {
                CARD_HOVER
            } else {
                Color::NONE
            };
            continue;
        }
        background.0 = match (hovered.get(), is_card, danger) {
            (true, _, true) => DANGER_HOVER,
            (false, _, true) => DANGER_IDLE,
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
            HudRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                // Décalé sous le réticule.
                padding: UiRect::top(Val::Px(84.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                PromptBox,
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(RADIUS)),
                    ..default()
                },
                BackgroundColor(PILL_BG),
                BorderColor::all(PANEL_EDGE),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_child((Prompt, text("", FONT_BODY, Color::WHITE), Pickable::IGNORE));
        });
}

/// Aide contextuelle sous le réticule selon ce qui est visé.
#[allow(clippy::too_many_arguments)]
fn update_prompt(
    state: Res<State<PlayState>>,
    target: Res<Target>,
    build: Res<BuildMode>,
    sim: Res<Simulation>,
    deposits: Res<Deposits>,
    plants: Res<Plants>,
    inventory: Res<PlayerInventory>,
    hand_mining: Res<HandMining>,
    mut prompt: Single<&mut Text, With<Prompt>>,
    mut prompt_box: Single<&mut Visibility, With<PromptBox>>,
) {
    let wanted = match (state.get(), target.0) {
        (
            PlayState::Running,
            Aim::Ground {
                deposit: Some(id), ..
            },
        ) => deposits.0.get(id).map_or_else(String::new, |deposit| {
            let suffix = if deposit.kind.is_gas_pocket() {
                if build.active && build.tool == BuildTool::Building(BuildingKind::HeliumWell) {
                    " · puits de gaz hélié prêt à poser".to_string()
                } else if build.active {
                    " · B : construire".to_string()
                } else if sim.world.extractor_on(id).is_some() {
                    " · puits installé".to_string()
                } else {
                    " · puits de gaz hélié requis (gaz)".to_string()
                }
            } else if build.active && build.tool == BuildTool::Building(BuildingKind::Extractor) {
                " · extracteur prêt à poser".to_string()
            } else if build.active {
                " · B : construire".to_string()
            } else if sim.world.extractor_on(id).is_some() {
                " · extracteur installé".to_string()
            } else if !deposit.kind.is_hand_mineable() {
                " · extracteur requis (liquide)".to_string()
            } else if hand_mining.inventory_full && hand_mining.deposit == Some(id) {
                " · inventaire plein".to_string()
            } else {
                format!(
                    " · maintenir E : miner (+{})",
                    deposit.purity.hand_mine_yield()
                )
            };
            if deposit.kind.is_gas_pocket() {
                format!("{}{}", capitalize(&deposit.kind.deposit_name()), suffix)
            } else {
                format!(
                    "{} · pureté {}{}",
                    capitalize(&deposit.kind.deposit_name()),
                    deposit.purity.name(),
                    suffix
                )
            }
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
        (PlayState::Running, Aim::Pipe { id, .. }) => match sim.world.pipe(id) {
            Some(p) => format!(
                "Conduite #{} · {}{}",
                id.0,
                sim.world.network_fluid(p.ends()[0]).map_or(
                    "réseau vide".to_string(),
                    |f| format!("réseau : {}", f.name())
                ),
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
    let visibility = if wanted.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    if **prompt_box != visibility {
        **prompt_box = visibility;
    }
    if prompt.0 != wanted {
        prompt.0 = wanted;
    }
}

const HELP_TEXT: &str = "\
CONTRÔLES
Z Q S D : se déplacer · Souris : regarder · Maj : courir
Espace : sauter (marche) / monter (vol) · Ctrl : descendre (vol)
V : marche / vol · L : lampe frontale · Échap : pause (ou arrêter de construire) · Maj + Échap : quitter

CONSTRUIRE
B : menu de construction · Clic gauche : poser · Clic droit : démonter
R : tourner · Convoyeur : sortie jaune, puis entrée bleue (flèches = sens)
A (Q en QWERTY) ou clic molette : pipette, reprend ce qui est visé avec sa recette
Ctrl+Z (⌘Z sur Mac) : annuler la dernière pose (remboursée)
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
Maj+clic : envoyer la pile de l'autre côté · glisser au clic droit : la moitié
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
F1 : mode caméra propre (HUD masqué, caméra lissée)

H : fermer l'aide";

/// Sections de l'aide : titre, puis corps ; la dernière ligne de [`HELP_TEXT`] (« H :
/// fermer ») sert de pied de panneau.
fn help_sections() -> (Vec<(&'static str, &'static str)>, &'static str) {
    let mut blocks: Vec<&str> = HELP_TEXT.split("\n\n").collect();
    let footer = blocks.pop().unwrap_or_default();
    let sections = blocks
        .into_iter()
        .map(|block| block.split_once('\n').unwrap_or((block, "")))
        .collect();
    (sections, footer)
}

/// Panneau d'aide (masqué), sur deux colonnes, et rappel « H : aide » en bas à gauche.
fn spawn_help(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            RunningOnlyHud,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.0),
                left: Val::Px(12.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(RADIUS)),
                ..default()
            },
            BackgroundColor(PILL_BG),
            BorderColor::all(PANEL_EDGE),
            Pickable::IGNORE,
        ))
        .with_children(|pill| {
            spawn_hints(pill, &[("H", "aide")]);
        });
    let (sections, footer) = help_sections();
    // Deux colonnes d'à peu près autant de lignes.
    let lines = |body: &str| body.lines().count() + 2;
    let total: usize = sections.iter().map(|(_, body)| lines(body)).sum();
    let mut left = 0;
    let split = sections
        .iter()
        .position(|(_, body)| {
            left += lines(body);
            left * 2 > total
        })
        .map_or(sections.len(), |i| i + 1);
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(15),
        ))
        .with_children(|root| {
            root.spawn((
                HelpPanel,
                panel_node(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    max_width: Val::Percent(94.0),
                    max_height: Val::Percent(94.0),
                    ..default()
                }),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|panel| {
                panel
                    .spawn((
                        Node {
                            column_gap: Val::Px(28.0),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|columns| {
                        for half in [&sections[..split], &sections[split..]] {
                            columns
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Column,
                                        row_gap: Val::Px(4.0),
                                        flex_basis: Val::Px(0.0),
                                        flex_grow: 1.0,
                                        max_width: Val::Px(560.0),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ))
                                .with_children(|column| {
                                    for (title, body) in half {
                                        column.spawn((
                                            text(*title, FONT_SMALL, ACCENT),
                                            Node {
                                                margin: UiRect::top(Val::Px(6.0)),
                                                ..default()
                                            },
                                            Pickable::IGNORE,
                                        ));
                                        column.spawn((
                                            text(*body, FONT_BODY, Color::WHITE),
                                            Pickable::IGNORE,
                                        ));
                                    }
                                });
                        }
                    });
                panel.spawn((text(footer, FONT_SMALL, MUTED), Pickable::IGNORE));
            });
        });
}

fn show_running_hud<const VISIBLE: bool>(mut hud: Query<&mut Visibility, With<RunningOnlyHud>>) {
    let wanted = if VISIBLE {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut hud {
        *visibility = wanted;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_summary_tracks_creative_and_normal_progress() {
        let mut world = SimWorld::default();
        let hub = world
            .add_building(BuildingKind::Hub, 0.0, 0.0)
            .expect("hub posé");
        let creative = goal_summary(&world, true);
        assert_eq!(creative.title, "Mode créatif");
        assert!(creative.progress.is_none());
        assert!(creative.unlocks.is_empty());

        let normal = goal_summary(&world, false);
        assert!(normal.progress.is_some());
        assert_eq!(normal.progress, Some(0.0));
        assert!(!normal.unlocks.is_empty());

        // Livrer une partie de la première recherche fait avancer la barre sans la terminer.
        let next = tech::next_goal(world.deliveries()).expect("première recherche disponible");
        let req = tech::requirements(next)[0];
        if let Some(item) = req.kind()
            && req.amount > 1
        {
            assert!(world.deliver_by_hand(hub, item, 1));
            let partial = goal_summary(&world, false);
            let ratio = partial.progress.expect("barre visible");
            assert!(ratio > 0.0 && ratio < 1.0, "avancement attendu : {ratio}");
        }
    }

    #[test]
    fn help_splits_into_titled_sections_and_a_footer() {
        let (sections, footer) = help_sections();
        assert_eq!(footer, "H : fermer l'aide");
        assert!(sections.len() >= 6);
        for (title, body) in sections {
            assert_eq!(title, title.to_uppercase(), "titre de section : {title}");
            assert!(!body.is_empty(), "section vide : {title}");
        }
    }
}
