//! Cycle jour/nuit : horloge, soleil, lune, étoiles et exposition.
//! **Purement visuel** : rien ici ne touche à la simulation ni aux sauvegardes.
//!
//! L'heure découle du temps simulé (ticks), donc elle s'arrête avec la pause, suit les
//! menus et se retrouve toute seule au chargement d'une partie. Un jour dure
//! [`DAY_LENGTH_S`] secondes de jeu. Pour filmer : **F6** saute au moment suivant de la
//! journée, **F7** fige ou relâche l'heure (ces deux réglages ne sont pas sauvegardés).
//!
//! Le soleil monte à l'est, culmine au sud et se couche à l'ouest ; la lune lui fait face.
//! Le ciel (atmosphère) et la lumière d'ambiance suivent tout seuls ; la brume, la lumière
//! d'ambiance et le soleil sont réglés dans `mood.rs`, qui lit [`Daylight`].

use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::camera::Exposure;
use bevy::light::light_consts::lux;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, SunDisk};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::noise::SplitMix64;
use super::sky::{self, EXPOSURE_EV100};
use crate::game::{Persistent, Screen, WorldSetup, reset};
use crate::player::Player;
use crate::settings::{Settings, ShadowQuality};
use crate::simulation::Simulation;
use crate::simulation::clock::TICK_RATE_HZ;

/// Durée d'un jour complet, en secondes de jeu.
pub const DAY_LENGTH_S: f32 = 1200.0;
/// Heure d'une nouvelle partie.
pub const START_HOUR: f32 = 8.0;
/// Heure affichée quand le cycle est désactivé dans les options : la matinée, soleil haut
/// et ombres nettes.
const LOCKED_HOUR: f32 = 10.0;
const HOURS_PER_TICK: f32 = 24.0 / (DAY_LENGTH_S * TICK_RATE_HZ as f32);

/// Hauteur du soleil à midi, en degrés (à minuit, la même, sous l'horizon).
const MAX_SUN_ELEVATION_DEG: f32 = 62.0;
/// Éclairement de la lune (lux) : assez haut pour rester jouable sans lampe, assez doux
/// pour faire ressortir les lampes chaudes de l'usine.
const MOON_LUX: f32 = 2200.0;
/// Perte d'exposition en pleine nuit (stops) : l'œil s'habitue à l'obscurité.
const NIGHT_EV_DROP: f32 = 2.4;
/// Latitude de l'observateur : inclinaison de l'axe autour duquel tourne le ciel étoilé.
const LATITUDE_DEG: f32 = 45.0;

/// Moments proposés par F6 : heure et nom.
const MILESTONES: [(f32, &str); 6] = [
    (5.8, "aube"),
    (8.0, "matin"),
    (12.0, "midi"),
    (17.2, "fin d'après-midi"),
    (18.2, "crépuscule"),
    (23.0, "nuit"),
];

// --- Horloge -------------------------------------------------------------------------

/// Heure du jour (0 à 24) pour un nombre de ticks simulés.
pub fn hour_at(ticks: u64) -> f32 {
    ((f64::from(START_HOUR) + ticks as f64 * f64::from(HOURS_PER_TICK)) % 24.0) as f32
}

/// Heure courante. Avance avec les ticks simulés, sauf si elle est figée.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct DayClock {
    hour: Option<f32>,
    frozen: bool,
    last_ticks: u64,
}

impl DayClock {
    pub fn hour(&self) -> f32 {
        self.hour.unwrap_or(START_HOUR)
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    /// Suit les ticks simulés écoulés depuis le dernier appel.
    fn advance(&mut self, ticks: u64) {
        let hour = match self.hour {
            None => hour_at(ticks),
            Some(hour) if self.frozen => hour,
            Some(hour) => {
                let elapsed = ticks.saturating_sub(self.last_ticks) as f32;
                (hour + elapsed * HOURS_PER_TICK).rem_euclid(24.0)
            }
        };
        self.hour = Some(hour);
        self.last_ticks = ticks;
    }

    pub fn set_hour(&mut self, hour: f32) {
        self.hour = Some(hour.rem_euclid(24.0));
    }

    /// Fige l'heure à `hour` (captures : chaque vue a la sienne).
    pub fn freeze_at(&mut self, hour: f32) {
        self.set_hour(hour);
        self.frozen = true;
    }

    pub fn toggle_frozen(&mut self) {
        self.frozen = !self.frozen;
    }

    /// Saute au prochain moment de la liste (le premier après minuit, au dernier).
    fn jump_to_next_milestone(&mut self) -> &'static str {
        let hour = self.hour();
        let (next, name) = MILESTONES
            .iter()
            .copied()
            .find(|(h, _)| *h > hour + 0.01)
            .unwrap_or(MILESTONES[0]);
        self.set_hour(next);
        name
    }
}

// --- Lumière du jour -----------------------------------------------------------------

/// Tout ce que l'heure change à l'éclairage. Calculé à chaque image à partir de l'heure.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    pub hour: f32,
    pub elevation_deg: f32,
    /// Direction vers le soleil.
    pub to_sun: Vec3,
    /// Force de la lumière du soleil, de 0 (couché) à 1.
    pub sun: f32,
    /// Force de la lumière de la lune, de 0 (couchée) à 1.
    pub moon: f32,
    /// 0 en plein jour, 1 en pleine nuit.
    pub night: f32,
    /// 1 quand le soleil est sur l'horizon, 0 loin de là.
    pub twilight: f32,
}

impl Default for Daylight {
    fn default() -> Self {
        Self::at(START_HOUR)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Daylight {
    pub fn at(hour: f32) -> Self {
        // Lever à 6 h, coucher à 18 h ; midi plein sud.
        let phase = (hour - 6.0) / 12.0 * PI;
        let elevation_deg = MAX_SUN_ELEVATION_DEG * phase.sin();
        let azimuth_deg = 90.0 + 15.0 * (hour - 6.0);
        Daylight {
            hour,
            elevation_deg,
            to_sun: sky::direction_to(elevation_deg, azimuth_deg),
            sun: smoothstep(-8.0, 3.0, elevation_deg),
            moon: smoothstep(-6.0, 6.0, -elevation_deg),
            night: 1.0 - smoothstep(-14.0, 2.0, elevation_deg),
            twilight: (-((elevation_deg + 1.0) / 7.0).powi(2)).exp(),
        }
    }

    /// Plein jour : ni nuit ni crépuscule à prendre en compte.
    pub fn is_full_day(&self) -> bool {
        self.night == 0.0 && self.twilight < 0.01
    }
}

/// Ordre : l'horloge et la lumière du jour d'abord, tout le reste après.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DaylightSet;

// --- Entités -------------------------------------------------------------------------

/// Lumière du soleil (créée par `sky.rs`).
#[derive(Component, Debug)]
pub struct Sun;

/// Lumière de la lune (seconde lumière directionnelle). Sans disque solaire : l'atmosphère
/// en dessinerait un par défaut, le « soleil » de la lune.
#[derive(Component, Debug)]
struct Moon;

/// Dôme du ciel, centré sur le joueur : étoiles et disque de la lune.
#[derive(Component, Debug)]
struct SkyDome;

#[derive(Component, Debug)]
struct Stars;

/// Voile sombre qui cache le ciel lumineux de l'atmosphère la nuit (la lune, qui éclaire
/// le sol, éclairerait aussi l'atmosphère : le ciel resterait gris).
#[derive(Component, Debug)]
struct NightVeil;

#[derive(Component, Debug)]
struct MoonDisc;

#[derive(Resource, Debug)]
struct SkyMaterials {
    veil: Handle<StandardMaterial>,
    stars: Handle<StandardMaterial>,
    moon: Handle<StandardMaterial>,
}

/// Rayon du dôme, en mètres (sous la distance de coupe de la caméra), et du voile.
const DOME_RADIUS_M: f32 = 900.0;
const VEIL_RADIUS_M: f32 = 950.0;
/// Couleur du ciel nocturne à l'horizon (sRGB, accordée à la brume) et au zénith.
const HORIZON_NIGHT: Vec3 = Vec3::new(0.055, 0.085, 0.16);
const ZENITH_NIGHT: Vec3 = Vec3::new(0.012, 0.022, 0.055);
const STARS: usize = 1800;
/// Ordre de dessin des objets transparents du ciel (voir `spawn_dome`).
const VEIL_SORT_BIAS: f32 = -20_000.0;
const STAR_SORT_BIAS: f32 = -10_000.0;
/// Taille de la lune dans le ciel : demi-côté du carré qui porte son halo, en mètres.
const MOON_QUAD_HALF_M: f32 = 55.0;

pub struct DayNightPlugin;

impl Plugin for DayNightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DayClock>()
            .init_resource::<Daylight>()
            .add_systems(Startup, spawn_moon)
            .add_systems(
                OnEnter(Screen::InGame),
                spawn_dome.in_set(WorldSetup::Spawn),
            )
            .add_systems(
                Update,
                (
                    tick_clock.in_set(DaylightSet),
                    (
                        time_keys,
                        apply_lights,
                        apply_exposure,
                        move_dome,
                        fade_sky_materials,
                    )
                        .after(DaylightSet),
                )
                    .run_if(in_state(Screen::InGame)),
            )
            .add_systems(
                PostUpdate,
                follow_player
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(Screen::InGame)),
            )
            .add_systems(
                OnExit(Screen::InGame),
                (reset::<DayClock>, reset::<Daylight>),
            );
    }
}

fn tick_clock(
    sim: Res<Simulation>,
    settings: Res<Settings>,
    mut clock: ResMut<DayClock>,
    mut daylight: ResMut<Daylight>,
) {
    clock.advance(sim.world.clock().tick());
    // Cycle désactivé : l'horloge continue en coulisse, on n'en montre rien.
    let wanted = Daylight::at(if settings.day_night {
        clock.hour()
    } else {
        LOCKED_HOUR
    });
    if *daylight != wanted {
        *daylight = wanted;
    }
}

/// F6 : moment suivant de la journée. F7 : fige ou relâche l'heure.
fn time_keys(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mut clock: ResMut<DayClock>,
) {
    if !settings.day_night {
        if keys.just_pressed(KeyCode::F6) || keys.just_pressed(KeyCode::F7) {
            info!("Cycle jour/nuit désactivé dans les options");
        }
        return;
    }
    if keys.just_pressed(KeyCode::F6) {
        let name = clock.jump_to_next_milestone();
        info!("Heure : {:.1} h ({name})", clock.hour());
    }
    if keys.just_pressed(KeyCode::F7) {
        clock.toggle_frozen();
        info!(
            "Heure {} à {:.1} h",
            if clock.is_frozen() {
                "figée"
            } else {
                "relâchée"
            },
            clock.hour()
        );
    }
}

fn spawn_moon(mut commands: Commands) {
    commands.spawn((
        Name::new("Lune"),
        Moon,
        SunDisk::OFF,
        Persistent,
        DirectionalLight {
            illuminance: 0.0,
            color: Color::srgb(0.62, 0.72, 1.0),
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            first_cascade_far_bound: 12.0,
            maximum_distance: 220.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(Vec3::NEG_Y, Vec3::Z),
        Visibility::Hidden,
    ));
}

/// Oriente et règle le soleil et la lune. Un astre couché est caché : sans lumière, sans
/// ombres à calculer.
fn apply_lights(
    daylight: Res<Daylight>,
    settings: Res<Settings>,
    mut sun: Single<
        (&mut Transform, &mut DirectionalLight, &mut Visibility),
        (With<Sun>, Without<Moon>),
    >,
    mut moon: Single<
        (&mut Transform, &mut DirectionalLight, &mut Visibility),
        (With<Moon>, Without<Sun>),
    >,
) {
    let (sun_transform, sun_light, sun_visibility) = &mut *sun;
    let (moon_transform, moon_light, moon_visibility) = &mut *moon;

    // Un seul astre projette des ombres à la fois : celui qui éclaire vraiment le sol (le
    // soleil couchant éclaire encore le ciel, pas les objets).
    let shadows = settings.shadows != ShadowQuality::Off;
    let sun_shadows = shadows && daylight.elevation_deg > 0.0;
    let moon_shadows = shadows && daylight.elevation_deg < -2.0;
    if sun_light.shadow_maps_enabled != sun_shadows {
        sun_light.shadow_maps_enabled = sun_shadows;
    }
    if moon_light.shadow_maps_enabled != moon_shadows {
        moon_light.shadow_maps_enabled = moon_shadows;
    }
    let sun_up = daylight.sun > 0.002;
    set_if_changed(sun_visibility, shown(sun_up));
    if sun_up {
        **sun_transform = Transform::default().looking_to(-daylight.to_sun, Vec3::Y);
        sun_light.illuminance = lux::RAW_SUNLIGHT * daylight.sun;
    }
    let moon_up = daylight.moon > 0.002;
    set_if_changed(moon_visibility, shown(moon_up));
    if moon_up {
        **moon_transform = Transform::default().looking_to(daylight.to_sun, Vec3::Y);
        moon_light.illuminance = MOON_LUX * daylight.moon;
    }
}

fn shown(visible: bool) -> Visibility {
    if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

fn set_if_changed(current: &mut Visibility, wanted: Visibility) {
    if *current != wanted {
        *current = wanted;
    }
}

/// La nuit, l'œil s'habitue : on ouvre l'exposition de quelques stops.
fn apply_exposure(daylight: Res<Daylight>, mut exposure: Single<&mut Exposure, With<Player>>) {
    let wanted = EXPOSURE_EV100 - NIGHT_EV_DROP * daylight.night;
    if (exposure.ev100 - wanted).abs() > 1e-3 {
        exposure.ev100 = wanted;
    }
}

// --- Dôme : étoiles et lune ----------------------------------------------------------

fn spawn_dome(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let star_texture = images.add(glow_texture(32, 0.0, 2.0));
    let moon_texture = images.add(moon_texture(128));
    let sky_material = |texture: Handle<Image>| StandardMaterial {
        depth_bias: STAR_SORT_BIAS,
        base_color: Color::linear_rgba(1.0, 1.0, 1.0, 0.0),
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        ..default()
    };
    let stars = materials.add(sky_material(star_texture));
    let moon = materials.add(sky_material(moon_texture));
    // Le voile se dessine avant les étoiles et la lune, et tous trois avant le reste des
    // objets transparents (la porte des étoiles, par exemple) : les biais de profondeur
    // dépassent de loin toute distance de la scène.
    let veil = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(1.0, 1.0, 1.0, 0.0),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        depth_bias: VEIL_SORT_BIAS,
        ..default()
    });
    commands.insert_resource(SkyMaterials {
        veil: veil.clone(),
        stars: stars.clone(),
        moon: moon.clone(),
    });
    commands
        .spawn((
            Name::new("Dôme du ciel"),
            SkyDome,
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_children(|dome| {
            dome.spawn((
                Name::new("Voile de nuit"),
                NightVeil,
                Mesh3d(meshes.add(veil_mesh())),
                MeshMaterial3d(veil),
                Transform::default(),
                NotShadowCaster,
            ));
            dome.spawn((
                Name::new("Étoiles"),
                Stars,
                Mesh3d(meshes.add(star_mesh())),
                MeshMaterial3d(stars),
                Transform::default(),
                NotShadowCaster,
            ));
            dome.spawn((
                Name::new("Disque de la lune"),
                MoonDisc,
                Mesh3d(meshes.add(Rectangle::new(
                    2.0 * MOON_QUAD_HALF_M,
                    2.0 * MOON_QUAD_HALF_M,
                ))),
                MeshMaterial3d(moon),
                Transform::default(),
                NotShadowCaster,
            ));
        });
}

/// Le dôme suit le joueur : le ciel est toujours à la même distance.
fn follow_player(
    player: Single<&Transform, (With<Player>, Without<SkyDome>)>,
    mut dome: Single<&mut Transform, With<SkyDome>>,
) {
    dome.translation = player.translation;
}

/// Fait tourner les étoiles autour de l'axe du monde et place le disque de la lune face
/// au soleil. Le dôme est caché de jour.
fn move_dome(
    daylight: Res<Daylight>,
    mut dome: Single<&mut Visibility, With<SkyDome>>,
    mut stars: Single<&mut Transform, (With<Stars>, Without<MoonDisc>)>,
    mut moon: Single<&mut Transform, (With<MoonDisc>, Without<Stars>)>,
) {
    set_if_changed(
        &mut dome,
        shown(daylight.night > 0.0 || daylight.moon > 0.0),
    );
    let latitude = LATITUDE_DEG.to_radians();
    let axis = Vec3::new(0.0, latitude.sin(), -latitude.cos());
    stars.rotation = Quat::from_axis_angle(axis, daylight.hour / 24.0 * TAU);
    **moon = Transform::from_translation(-daylight.to_sun * DOME_RADIUS_M)
        .looking_at(Vec3::ZERO, Vec3::Y);
}

/// Étoiles : visibles la nuit seulement. Lune : tant qu'elle est levée.
fn fade_sky_materials(
    daylight: Res<Daylight>,
    sky: Option<Res<SkyMaterials>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(sky) = sky else { return };
    let mut fade = |handle: &Handle<StandardMaterial>, alpha: f32, level: f32| {
        if let Some(mut material) = materials.get_mut(handle) {
            let color = Color::linear_rgba(level, level, level * 1.06, alpha);
            if material.base_color != color {
                material.base_color = color;
            }
        }
    };
    fade(&sky.veil, daylight.night.powf(1.3) * 0.97, 1.0);
    fade(&sky.stars, daylight.night.powf(1.5), 2.6);
    fade(&sky.moon, daylight.moon * daylight.night.max(0.25), 1.3);
}

/// Un carré de lumière douce : blanc au centre, noir au bord (mélange additif).
/// `core` : rayon du cœur plein (0 à 1) ; `falloff` : raideur de la décroissance.
fn glow_texture(size: u32, core: f32, falloff: f32) -> Image {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt();
            let v = (1.0 - ((r - core).max(0.0) / (1.0 - core))).clamp(0.0, 1.0);
            let v = (v.powf(falloff) * 255.0) as u8;
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    sky_image(size, data)
}

/// Disque de la lune (limbe assombri, quelques mers sombres) dans un halo discret.
fn moon_texture(size: u32) -> Image {
    const DISC: f32 = 0.32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt();
            let edge = ((DISC - r) / 0.012).clamp(0.0, 1.0);
            let mottling = ((dx * 7.0 + 1.0).sin() * (dy * 5.0 + 2.0).sin()
                + 0.5 * (dx * 13.0 - dy * 9.0).sin())
                / 1.5;
            let limb = 1.0 - 0.2 * (r / DISC).min(1.0).powi(3);
            let disc = edge * (0.82 + 0.18 * mottling) * limb;
            let halo = (1.0 - ((r - DISC).max(0.0) / (1.0 - DISC)))
                .clamp(0.0, 1.0)
                .powi(5)
                * 0.12;
            let v = ((disc + halo).min(1.0) * 255.0) as u8;
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    sky_image(size, data)
}

/// Sphère du voile, du bleu de l'horizon au bleu presque noir du zénith (couleurs des
/// sommets). Vue de l'intérieur.
fn veil_mesh() -> Mesh {
    let linear = |c: Vec3| Color::srgb(c.x, c.y, c.z).to_linear();
    let (horizon, zenith) = (linear(HORIZON_NIGHT), linear(ZENITH_NIGHT));
    let mut mesh = Sphere::new(VEIL_RADIUS_M).mesh().uv(32, 16);
    let colors: Vec<[f32; 4]> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(positions)) => positions
            .iter()
            .map(|p| {
                let up = (p[1] / VEIL_RADIUS_M).clamp(0.0, 1.0).sqrt();
                [
                    horizon.red + (zenith.red - horizon.red) * up,
                    horizon.green + (zenith.green - horizon.green) * up,
                    horizon.blue + (zenith.blue - horizon.blue) * up,
                    1.0,
                ]
            })
            .collect(),
        _ => unreachable!("une sphère a toujours des positions"),
    };
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

fn sky_image(size: u32, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Étoiles : un petit carré par étoile, toujours tourné vers le centre du dôme. Les
/// couleurs (un peu bleues ou dorées) et l'éclat sont dans les couleurs des sommets.
fn star_mesh() -> Mesh {
    let mut rng = SplitMix64::new(0x57A2_5000);
    let mut next = || rng.next_f64() as f32;
    let mut positions = Vec::with_capacity(STARS * 4);
    let mut normals = Vec::with_capacity(STARS * 4);
    let mut uvs = Vec::with_capacity(STARS * 4);
    let mut colors = Vec::with_capacity(STARS * 4);
    let mut indices = Vec::with_capacity(STARS * 6);
    for k in 0..STARS {
        // Direction uniforme sur la sphère.
        let z = next() * 2.0 - 1.0;
        let phi = next() * TAU;
        let ring = (1.0 - z * z).sqrt();
        let d = Vec3::new(ring * phi.cos(), z, ring * phi.sin());
        let brightness = next().powi(4);
        let radius = DOME_RADIUS_M * (0.0007 + 0.0016 * brightness);
        let warmth = next();
        let rgb = Vec3::new(0.75, 0.85, 1.0).lerp(Vec3::new(1.0, 0.92, 0.75), warmth)
            * (0.3 + 0.7 * brightness);
        let t1 = d
            .cross(if d.y.abs() > 0.9 { Vec3::X } else { Vec3::Y })
            .normalize();
        let t2 = d.cross(t1);
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let corner =
                d * DOME_RADIUS_M + t1 * (u * 2.0 - 1.0) * radius + t2 * (v * 2.0 - 1.0) * radius;
            positions.push(corner.to_array());
            normals.push((-d).to_array());
            uvs.push([u, v]);
            colors.push([rgb.x, rgb.y, rgb.z, 1.0]);
        }
        let first = (k * 4) as u32;
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICKS_PER_DAY: u64 = DAY_LENGTH_S as u64 * TICK_RATE_HZ as u64;

    #[test]
    fn a_new_game_starts_in_the_morning_and_a_day_comes_back_to_it() {
        assert_eq!(hour_at(0), START_HOUR);
        assert!((hour_at(TICKS_PER_DAY) - START_HOUR).abs() < 1e-3);
        assert!((hour_at(TICKS_PER_DAY / 2) - 20.0).abs() < 1e-3);
        assert!((0.0..24.0).contains(&hour_at(123_456_789)));
    }

    #[test]
    fn the_sun_rises_in_the_east_peaks_in_the_south_and_sets_in_the_west() {
        let rising = Daylight::at(6.5);
        let noon = Daylight::at(12.0);
        let setting = Daylight::at(17.5);
        assert!(rising.to_sun.x > 0.9 && setting.to_sun.x < -0.9);
        assert!(noon.to_sun.z > 0.4, "midi : plein sud (+Z)");
        assert!((noon.elevation_deg - MAX_SUN_ELEVATION_DEG).abs() < 1e-3);
        for hour in 0..48 {
            let d = Daylight::at(hour as f32 / 2.0);
            assert!((d.to_sun.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn day_dusk_and_night_light_the_world_differently() {
        let noon = Daylight::at(12.0);
        assert!(noon.is_full_day() && noon.sun == 1.0 && noon.moon == 0.0);
        let midnight = Daylight::at(0.0);
        assert!(midnight.night == 1.0 && midnight.sun == 0.0 && midnight.moon == 1.0);
        let dusk = Daylight::at(18.0);
        assert!(dusk.twilight > 0.9 && !dusk.is_full_day());
        // Le soleil et la lune ne brillent jamais ensemble à pleine force.
        for hour in 0..96 {
            let d = Daylight::at(hour as f32 / 4.0);
            assert!(d.sun + d.moon <= 1.5, "{} h : {d:?}", d.hour);
            assert!((0.0..=1.0).contains(&d.night));
        }
    }

    #[test]
    fn the_clock_follows_the_ticks_unless_frozen() {
        let mut clock = DayClock::default();
        clock.advance(0);
        assert_eq!(clock.hour(), START_HOUR);
        clock.advance(TICKS_PER_DAY / 24);
        assert!((clock.hour() - (START_HOUR + 1.0)).abs() < 1e-3);

        clock.toggle_frozen();
        clock.advance(TICKS_PER_DAY);
        assert!((clock.hour() - (START_HOUR + 1.0)).abs() < 1e-3);
        // Relâchée, elle repart de l'heure figée, sans rattraper le temps perdu.
        clock.toggle_frozen();
        clock.advance(TICKS_PER_DAY + TICKS_PER_DAY / 24);
        assert!((clock.hour() - (START_HOUR + 2.0)).abs() < 1e-3);
    }

    #[test]
    fn a_loaded_game_resumes_at_its_own_hour() {
        let mut clock = DayClock::default();
        clock.advance(TICKS_PER_DAY / 4);
        assert!((clock.hour() - (START_HOUR + 6.0)).abs() < 1e-3);
    }

    #[test]
    fn f6_walks_through_the_milestones_and_wraps_around() {
        let mut clock = DayClock::default();
        clock.set_hour(0.0);
        let mut seen = vec![];
        for _ in 0..MILESTONES.len() + 1 {
            clock.jump_to_next_milestone();
            seen.push(clock.hour());
        }
        let expected: Vec<f32> = MILESTONES.iter().map(|(h, _)| *h).collect();
        assert_eq!(seen[..MILESTONES.len()], expected[..]);
        assert_eq!(seen[MILESTONES.len()], MILESTONES[0].0);
        assert!(MILESTONES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn the_star_mesh_has_one_quad_per_star() {
        let mesh = star_mesh();
        assert_eq!(mesh.count_vertices(), STARS * 4);
        assert_eq!(mesh.indices().map(|i| i.len()), Some(STARS * 6));
    }
}
