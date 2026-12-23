//! Interaction avec le monde : réticule et visée unique (terrain, rocher, plante, bâtiment,
//! convoyeur), la récolte des plantes (biomasse) et la destruction des rochers, hors mode
//! construction.

use crate::sound::{PlaySound, SoundCue};
use bevy::prelude::*;

use crate::cinema::HudRoot;

use crate::app::PlayState;
use crate::building::{BuildMode, Buildings};
use crate::game::{Screen, WorldSetup, reset};
use crate::inventory::ItemKind;
use crate::player::{Player, PlayerInventory};
use crate::simulation::Simulation;
use crate::simulation::sim_world::BuildingId;
use crate::ui::theme::{ACCENT, PANEL_BG, PANEL_EDGE, RADIUS};
use crate::world::deposits::DepositId;
use crate::world::rocks::RockId;
use crate::world::vegetation::PlantId;
use crate::world::{
    Deposits, PlantEntities, PlantMaterials, Plants, RockEntities, RockMaterials, Rocks, Terrain,
};

/// Portée de la visée, en mètres.
pub const REACH_M: f32 = 12.0;
/// Durée d'un coup de minage manuel sur un gisement solide, en secondes.
pub const HAND_MINE_DURATION_S: f32 = 0.75;

/// Ce que le joueur vise : l'élément le plus proche le long du rayon de la caméra.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Aim {
    #[default]
    Nothing,
    Rock {
        id: RockId,
        distance: f32,
    },
    /// Arbre ou buisson, à récolter.
    Plant {
        id: PlantId,
        distance: f32,
    },
    Building {
        id: BuildingId,
        distance: f32,
    },
    Conveyor {
        id: BuildingId,
        distance: f32,
    },
    /// Conduite de fluide.
    Pipe {
        id: BuildingId,
        distance: f32,
    },
    /// Module fixé sur le toit d'une machine.
    Module {
        id: BuildingId,
        distance: f32,
    },
    Ground {
        point: Vec3,
        distance: f32,
        /// Gisement dont la zone contient le point visé.
        deposit: Option<DepositId>,
    },
}

impl Aim {
    pub fn rock(self) -> Option<RockId> {
        match self {
            Aim::Rock { id, .. } => Some(id),
            _ => None,
        }
    }

    pub fn plant(self) -> Option<PlantId> {
        match self {
            Aim::Plant { id, .. } => Some(id),
            _ => None,
        }
    }

    pub fn building(self) -> Option<BuildingId> {
        match self {
            Aim::Building { id, .. } => Some(id),
            _ => None,
        }
    }
}

/// Visée courante, mise à jour chaque frame.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct Target(pub Aim);

/// État du minage manuel d'un gisement solide (touche E maintenue).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct HandMining {
    pub deposit: Option<DepositId>,
    /// Avancement entre 0 et 1 vers la prochaine récolte.
    pub progress: f32,
    /// Vrai si la tentative a échoué faute de place dans l'inventaire.
    pub inventory_full: bool,
}

#[derive(Component)]
struct MiningBar;

#[derive(Component)]
struct MiningFill;

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Target>()
            .init_resource::<HandMining>()
            .add_systems(
                OnEnter(Screen::InGame),
                (spawn_crosshair, spawn_mining_bar).in_set(WorldSetup::Spawn),
            )
            .add_systems(OnEnter(PlayState::Running), show_crosshair::<true>)
            .add_systems(OnExit(PlayState::Running), show_crosshair::<false>)
            .add_systems(
                OnExit(Screen::InGame),
                (reset::<Target>, reset::<HandMining>),
            )
            .add_systems(OnExit(PlayState::Running), reset_mining_bar)
            .add_systems(
                Update,
                (
                    update_target,
                    highlight_rock,
                    highlight_plant,
                    destroy_rock,
                    harvest_plant,
                    mine_deposit,
                    update_mining_bar,
                )
                    .chain()
                    .run_if(in_state(PlayState::Running)),
            );
    }
}

#[derive(Component)]
struct Crosshair;

fn show_crosshair<const VISIBLE: bool>(mut hair: Query<&mut Visibility, With<Crosshair>>) {
    let wanted = if VISIBLE {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut hair {
        *visibility = wanted;
    }
}

fn spawn_crosshair(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            Crosshair,
            Visibility::Hidden,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_child((
            Text::new("+"),
            TextFont::from_font_size(24.0),
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
        ));
}

pub fn update_target(
    camera: Single<&Transform, With<Player>>,
    terrain: Res<Terrain>,
    rocks: Res<Rocks>,
    plants: Res<Plants>,
    deposits: Res<Deposits>,
    buildings: Res<Buildings>,
    sim: Res<Simulation>,
    mut target: ResMut<Target>,
) {
    let origin = camera.translation;
    let direction = camera.forward().as_vec3();

    let mut aim = Aim::Nothing;
    let mut nearest = REACH_M;
    if let Some(distance) = terrain.0.raycast(origin, direction, nearest) {
        let point = origin + direction * distance;
        let deposit = deposits.0.find_at(point.x, point.z).map(|d| d.id);
        aim = Aim::Ground {
            point,
            distance,
            deposit,
        };
        nearest = distance;
    }
    // Rochers et bâtiments ne gagnent que s'ils sont devant le terrain.
    if let Some((id, distance)) = rocks.0.raycast(origin, direction, nearest) {
        aim = Aim::Rock { id, distance };
        nearest = distance;
    }
    if let Some((id, distance)) = plants.0.raycast(origin, direction, nearest) {
        aim = Aim::Plant { id, distance };
        nearest = distance;
    }
    if let Some((id, distance)) = buildings.0.raycast(origin, direction, nearest) {
        aim = Aim::Building { id, distance };
        nearest = distance;
    }
    // Les modules sont posés sur les toits, à l'intérieur de la boîte englobante du
    // bâtiment : un module touché juste derrière l'entrée dans cette boîte est bien visible.
    let building_hit = nearest;
    if let Some((id, distance)) = buildings
        .0
        .raycast_modules(&sim.world, origin, direction, REACH_M)
        .filter(|(_, t)| *t <= building_hit + 1.0)
    {
        aim = Aim::Module { id, distance };
        nearest = distance;
    }
    if let Some((id, distance)) = buildings
        .0
        .raycast_conveyors(&sim.world, origin, direction, nearest)
    {
        aim = Aim::Conveyor { id, distance };
        nearest = distance;
    }
    if let Some((id, distance)) = buildings
        .0
        .raycast_pipes(&sim.world, origin, direction, nearest)
    {
        aim = Aim::Pipe { id, distance };
    }
    // N'écrit que si ça change, pour que `is_changed` reste significatif.
    target.set_if_neq(Target(aim));
}

/// Surligne le rocher visé ; remet l'ancien à son matériau normal.
fn highlight_rock(
    target: Res<Target>,
    mut previous: Local<Option<RockId>>,
    terrain: Res<Terrain>,
    rocks: Res<Rocks>,
    entities: Res<RockEntities>,
    materials: Res<RockMaterials>,
    mut rock_materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let current = target.0.rock();
    if current == *previous {
        return;
    }
    let mut set = |id: RockId, handle: &Handle<StandardMaterial>| {
        if let Some(mut material) = entities
            .0
            .get(&id)
            .and_then(|entity| rock_materials.get_mut(*entity).ok())
        {
            material.0 = handle.clone();
        }
    };
    if let Some(old) = *previous
        && let Some(rock) = rocks.0.get(old)
    {
        set(old, materials.normal(&terrain.0, rock));
    }
    if let Some(new) = current {
        set(new, &materials.highlighted);
    }
    *previous = current;
}

fn destroy_rock(
    mouse: Res<ButtonInput<MouseButton>>,
    build: Res<BuildMode>,
    mut commands: Commands,
    mut target: ResMut<Target>,
    mut rocks: ResMut<Rocks>,
    mut entities: ResMut<RockEntities>,
    mut sounds: MessageWriter<PlaySound>,
) {
    // En mode construction, le clic gauche pose un bâtiment.
    if build.active || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(id) = target.0.rock() else {
        return;
    };
    // D'abord la donnée de jeu, ensuite l'affichage : le terrain n'est jamais touché.
    if rocks.0.destroy(id) {
        sounds.write(PlaySound(SoundCue::Rock));
        if let Some(entity) = entities.0.remove(&id) {
            commands.entity(entity).despawn();
        }
        target.0 = Aim::Nothing;
        info!(
            "Rocher #{} détruit ({} restants)",
            id.0,
            rocks.0.live_count()
        );
    }
}

/// Surligne la plante visée ; remet l'ancienne à son feuillage normal.
fn highlight_plant(
    target: Res<Target>,
    mut previous: Local<Option<PlantId>>,
    plants: Res<Plants>,
    entities: Res<PlantEntities>,
    materials: Res<PlantMaterials>,
    mut crowns: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let current = target.0.plant();
    if current == *previous {
        return;
    }
    let mut set = |id: PlantId, handle: &Handle<StandardMaterial>| {
        if let Some(mut material) = entities
            .0
            .get(&id)
            .and_then(|e| crowns.get_mut(e.crown).ok())
        {
            material.0 = handle.clone();
        }
    };
    if let Some(old) = *previous
        && let Some(plant) = plants.0.get(old)
    {
        set(old, materials.leaves(plant));
    }
    if let Some(new) = current {
        set(new, &materials.highlighted);
    }
    *previous = current;
}

/// Clic gauche sur une plante : elle disparaît et sa biomasse va dans l'inventaire.
/// Refusé si l'inventaire ne peut pas tout prendre (rien ne se perd).
fn harvest_plant(
    mouse: Res<ButtonInput<MouseButton>>,
    build: Res<BuildMode>,
    mut commands: Commands,
    mut target: ResMut<Target>,
    mut plants: ResMut<Plants>,
    mut entities: ResMut<PlantEntities>,
    mut inventory: ResMut<PlayerInventory>,
    mut sounds: MessageWriter<PlaySound>,
) {
    if build.active || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(id) = target.0.plant() else {
        return;
    };
    let Some(plant) = plants.0.get(id) else {
        return;
    };
    let (name, biomass) = (plant.species.name(), plant.species.biomass());
    if inventory.0.space_for(ItemKind::Biomass) < biomass {
        info!("Inventaire plein : impossible de récolter");
        sounds.write(PlaySound(SoundCue::Error));
        return;
    }
    if plants.0.harvest(id).is_some() {
        sounds.write(PlaySound(SoundCue::Harvest));
        let added = inventory.0.add(ItemKind::Biomass, biomass);
        debug_assert_eq!(added, biomass, "place vérifiée avant la récolte");
        if let Some(entity) = entities.0.remove(&id) {
            commands.entity(entity.root).despawn();
        }
        target.0 = Aim::Nothing;
        info!(
            "{} #{} récolté : +{biomass} biomasse ({} plantes restantes)",
            name,
            id.0,
            plants.0.live_count()
        );
    }
}

fn spawn_mining_bar(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            MiningBar,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(58.0),
                width: px(180.0),
                height: px(10.0),
                margin: UiRect::left(px(-90.0)),
                padding: UiRect::all(px(1.0)),
                border: UiRect::all(px(1.0)),
                border_radius: BorderRadius::all(px(RADIUS)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_EDGE),
        ))
        .with_child((
            MiningFill,
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                border_radius: BorderRadius::all(px(1.0)),
                ..default()
            },
            BackgroundColor(ACCENT),
        ));
}

fn reset_mining_bar(mut mining: ResMut<HandMining>, mut bars: Query<&mut Node, With<MiningBar>>) {
    *mining = HandMining::default();
    for mut node in &mut bars {
        node.display = Display::None;
    }
}

/// Maintenir E sur un gisement solide libre mine du minerai à la main (façon Satisfactory).
#[allow(clippy::too_many_arguments)]
fn mine_deposit(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    build: Res<BuildMode>,
    target: Res<Target>,
    deposits: Res<Deposits>,
    sim: Res<Simulation>,
    mut inventory: ResMut<PlayerInventory>,
    mut mining: ResMut<HandMining>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let deposit_id = match target.0 {
        Aim::Ground {
            deposit: Some(id), ..
        } if !build.active && keys.pressed(KeyCode::KeyE) => Some(id),
        _ => None,
    };
    let Some(id) = deposit_id else {
        if mining.deposit.is_some() || mining.inventory_full {
            *mining = HandMining::default();
        }
        return;
    };
    let Some(deposit) = deposits.0.get(id) else {
        *mining = HandMining::default();
        return;
    };
    if !deposit.kind.is_hand_mineable() || sim.world.extractor_on(id).is_some() {
        *mining = HandMining::default();
        return;
    }
    let Some(ore) = ItemKind::ore_of(deposit.kind) else {
        *mining = HandMining::default();
        return;
    };
    if inventory.0.space_for(ore) == 0 {
        if !mining.inventory_full {
            sounds.write(PlaySound(SoundCue::Error));
            mining.inventory_full = true;
        }
        mining.deposit = Some(id);
        mining.progress = 0.0;
        return;
    }
    if mining.deposit != Some(id) {
        mining.deposit = Some(id);
        mining.progress = 0.0;
    }
    mining.inventory_full = false;
    mining.progress += time.delta_secs() / HAND_MINE_DURATION_S;
    if mining.progress >= 1.0 {
        mining.progress -= 1.0;
        let amount = deposit.purity.hand_mine_yield();
        let added = inventory.0.add(ore, amount);
        if added > 0 {
            sounds.write(PlaySound(SoundCue::Rock));
            if inventory.0.space_for(ore) == 0 {
                mining.progress = 0.0;
                mining.inventory_full = true;
            }
        } else {
            mining.progress = 0.0;
            mining.inventory_full = true;
            sounds.write(PlaySound(SoundCue::Error));
        }
    }
}

fn update_mining_bar(
    mining: Res<HandMining>,
    mut bar: Single<&mut Node, (With<MiningBar>, Without<MiningFill>)>,
    mut fill: Single<&mut Node, (With<MiningFill>, Without<MiningBar>)>,
) {
    let active = mining.deposit.is_some() && mining.progress > 0.0;
    bar.display = if active { Display::Flex } else { Display::None };
    if active {
        fill.width = Val::Percent(mining.progress.clamp(0.0, 1.0) * 100.0);
    }
}
