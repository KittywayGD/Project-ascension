//! Carte de l'île (M) : relief ombré avec courbes de niveau, joueur, bâtiments.
//! Molette : zoom autour du curseur · glisser : déplacer · flèches aussi · F : recentrer.
//! En créatif, tous les gisements sont affichés ; en partie normale, ils viendront des
//! relevés de la station de prospection (chapitre 1).
//!
//! L'image est calculée une fois par monde à partir de la heightmap ([`render_map`]).

use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;

use crate::player::{EYE_HEIGHT, Player};
use crate::world::deposits::ResourceKind;
use crate::world::generation::HeightField;
use crate::world::terrain::biome_ground_color;
use crate::world::{Terrain, WorldParams};

/// Côté de l'image de la carte, en pixels, au plus (4 m par pixel sur l'île de 8 km).
const MAX_PIXELS: usize = 2048;
/// Écart entre deux courbes de niveau, en mètres.
const CONTOUR_M: f32 = 20.0;
/// Zoom maximal (×1 = toute l'île dans la fenêtre).
const MAX_ZOOM: f32 = 24.0;
const SEA: Color = Color::srgb(0.10, 0.22, 0.33);

/// Image de la carte du monde courant.
#[derive(Resource, Debug)]
pub struct MapImage {
    handle: Handle<Image>,
}

/// Cadrage de la carte, gardé d'une ouverture à l'autre.
#[derive(Resource, Debug, Clone, Copy)]
pub struct MapView {
    /// ×1 : toute la carte tient dans le cadre.
    zoom: f32,
    /// Point du monde (x, z) au centre du cadre.
    center: Vec2,
    /// Le cadre suit le joueur jusqu'au premier déplacement manuel.
    follow: bool,
    /// Position du curseur à l'image précédente, pendant un glisser.
    drag_from: Option<Vec2>,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            zoom: 3.0,
            center: Vec2::ZERO,
            follow: true,
            drag_from: None,
        }
    }
}

impl MapView {
    /// Centre et zoome la carte sur un point du monde (ex. machine en panne depuis la supervision).
    pub fn focus_on(&mut self, x: f32, z: f32) {
        self.center = Vec2::new(x, z);
        self.zoom = 10.0;
        self.follow = false;
        self.drag_from = None;
    }
}

/// Panneau de la carte, rempli par [`update`] à la première image.
#[derive(Component)]
pub(super) struct MapPanel;
#[derive(Component)]
pub(super) struct MapFilled;
#[derive(Component)]
pub(super) struct MapViewport;
#[derive(Component)]
pub(super) struct MapCanvas;
#[derive(Component)]
pub(super) struct MapPlayer;
#[derive(Component)]
pub(super) struct MapCursorLabel;

/// Couleurs RGBA (sRGB) de la carte : profondeur, altitude, pente, ombrage venant du
/// nord-ouest et courbes de niveau tous les [`CONTOUR_M`].
pub fn render_map(field: &HeightField, pixels: usize) -> Vec<u8> {
    let cells = field.samples() - 1;
    let step = (cells / pixels).max(1);
    let cell_m = field.config().cell_size_m * step as f32;
    let light = Vec3::new(-1.0, 1.4, -1.0).normalize();
    let sample = |i: usize, j: usize| field.sample(i * step, j * step);
    let mut data = Vec::with_capacity(pixels * pixels * 4);
    for j in 0..pixels {
        for i in 0..pixels {
            let h = sample(i, j);
            let (east, south) = (sample(i + 1, j), sample(i, j + 1));
            let (west, north) = (
                sample(i.saturating_sub(1), j),
                sample(i, j.saturating_sub(1)),
            );
            let normal = Vec3::new(
                -(east - west) / (2.0 * cell_m),
                1.0,
                -(south - north) / (2.0 * cell_m),
            )
            .normalize();
            let rgb = if h < 0.0 {
                let deep = Vec3::new(0.08, 0.20, 0.32);
                let shallow = Vec3::new(0.22, 0.45, 0.58);
                shallow.lerp(deep, (-h / 12.0).clamp(0.0, 1.0))
            } else {
                // Monde à biomes : les couleurs du sol, un peu éclaircies.
                let (x, z) = field.sample_position(i * step, j * step);
                let biomes = field.biome_weights(x, z).map(|weights| {
                    let [r, g, b, _] = biome_ground_color(h, normal.y, 0.0, &weights);
                    let c = LinearRgba::rgb(r, g, b);
                    let c = Srgba::from(c);
                    Vec3::new(c.red, c.green, c.blue).lerp(Vec3::ONE, 0.10)
                });
                let sand = Vec3::new(0.86, 0.80, 0.60);
                let grass = Vec3::new(0.40, 0.60, 0.30);
                let high = Vec3::new(0.55, 0.60, 0.40);
                let rock = Vec3::new(0.60, 0.58, 0.54);
                let snow = Vec3::new(0.93, 0.93, 0.92);
                let mut c = sand.lerp(grass, ((h - 0.8) / 1.5).clamp(0.0, 1.0));
                c = c.lerp(high, ((h - 30.0) / 40.0).clamp(0.0, 1.0));
                c = c.lerp(rock, ((0.80 - normal.y) / 0.1).clamp(0.0, 1.0));
                c = c.lerp(snow, ((h - 105.0) / 20.0).clamp(0.0, 1.0));
                c = biomes.unwrap_or(c);
                let shade = 0.62 + 0.5 * normal.dot(light);
                let mut c = c * shade;
                // Courbe de niveau : le palier change avec un voisin.
                let level = (h / CONTOUR_M).floor();
                if h > 1.0
                    && ((east / CONTOUR_M).floor() != level || (south / CONTOUR_M).floor() != level)
                {
                    c *= 0.82;
                }
                c
            };
            let srgb = rgb.clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
            data.extend_from_slice(&[srgb.x as u8, srgb.y as u8, srgb.z as u8, 255]);
        }
    }
    data
}

/// Côté de l'image pour une carte : un pixel par cellule, au plus [`MAX_PIXELS`].
fn map_pixels(field: &HeightField) -> usize {
    (field.samples() - 1).min(MAX_PIXELS)
}

/// Calcule l'image de la carte du monde qui vient d'être généré.
pub(super) fn setup(
    mut commands: Commands,
    terrain: Res<Terrain>,
    mut images: ResMut<Assets<Image>>,
) {
    let start = std::time::Instant::now();
    let pixels = map_pixels(&terrain.0);
    let image = Image::new(
        Extent3d {
            width: pixels as u32,
            height: pixels as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        render_map(&terrain.0, pixels),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    commands.insert_resource(MapImage {
        handle: images.add(image),
    });
    info!(
        "Carte {pixels} × {pixels} px calculée en {:.0} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
}

/// Couleur d'un gisement sur la carte.
fn deposit_color(kind: ResourceKind) -> Color {
    match kind {
        ResourceKind::Iron => Color::srgb(0.75, 0.35, 0.22),
        ResourceKind::Copper => Color::srgb(0.95, 0.58, 0.25),
        ResourceKind::Gold => Color::srgb(0.98, 0.84, 0.30),
        ResourceKind::Stone => Color::srgb(0.70, 0.70, 0.70),
        ResourceKind::Coal => Color::srgb(0.12, 0.12, 0.13),
        ResourceKind::Oil => Color::srgb(0.30, 0.18, 0.30),
        ResourceKind::Uranium => Color::srgb(0.45, 0.95, 0.35),
        ResourceKind::Quartz => Color::srgb(0.88, 0.86, 0.94),
        ResourceKind::Limestone => Color::srgb(0.84, 0.79, 0.64),
        ResourceKind::Clay => Color::srgb(0.60, 0.50, 0.44),
        ResourceKind::Bauxite => Color::srgb(0.76, 0.27, 0.22),
        ResourceKind::Cassiterite => Color::srgb(0.30, 0.20, 0.15),
        ResourceKind::RockSalt => Color::srgb(0.95, 0.72, 0.70),
        ResourceKind::Graphite => Color::srgb(0.33, 0.35, 0.42),
        ResourceKind::Magnesite => Color::srgb(0.76, 0.88, 0.74),
        ResourceKind::Helium => Color::srgb(0.42, 0.88, 0.84),
    }
}

/// Repère centré sur un point du monde, en pourcentage du canevas : rond (gisement)
/// ou carré (bâtiment).
fn marker(x: f32, z: f32, size_m: f32, px_size: f32, round: bool, color: Color) -> impl Bundle {
    let half = size_m / 2.0;
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent((x + half) / size_m * 100.0),
            top: Val::Percent((z + half) / size_m * 100.0),
            width: Val::Px(px_size),
            height: Val::Px(px_size),
            margin: UiRect {
                left: Val::Px(-px_size / 2.0),
                top: Val::Px(-px_size / 2.0),
                ..default()
            },
            border: UiRect::all(Val::Px(if round { 1.0 } else { 2.0 })),
            border_radius: BorderRadius::all(Val::Px(if round { px_size / 2.0 } else { 1.0 })),
            ..default()
        },
        BackgroundColor(color),
        BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.7)),
        Pickable::IGNORE,
    )
}

/// Zone de portée d'une station de prospection sur la carte (en pourcentage du canevas,
/// donc redimensionnée automatiquement avec le zoom).
fn survey_circle(x: f32, z: f32, radius_m: f32, size_m: f32) -> impl Bundle {
    let half = size_m / 2.0;
    let diameter_pct = (2.0 * radius_m) / size_m * 100.0;
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent((x - radius_m + half) / size_m * 100.0),
            top: Val::Percent((z - radius_m + half) / size_m * 100.0),
            width: Val::Percent(diameter_pct),
            height: Val::Percent(diameter_pct),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.22, 0.78, 0.92, 0.14)),
        BorderColor::all(Color::srgba(0.32, 0.88, 1.0, 0.72)),
        Pickable::IGNORE,
    )
}

/// Remplit le panneau de la carte (une fois, à son ouverture).
fn fill(
    commands: &mut Commands,
    panel: Entity,
    image: &MapImage,
    size_m: f32,
    buildings: &crate::building::Buildings,
    deposits: &Deposits,
    surveyed: &std::collections::BTreeSet<crate::world::deposits::DepositId>,
    creative: bool,
) {
    let survey_radius = crate::catalog::game::survey_radius_m() as f32;
    let surveyed_count = surveyed.len();
    commands
        .entity(panel)
        .insert(MapFilled)
        .with_children(|panel| {
            panel
                .spawn(Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|header| {
                    header.spawn(text("Carte de l'île", FONT_TITLE, Color::WHITE));
                    header.spawn((MapCursorLabel, text("", FONT_BODY, ACCENT)));
                });
            panel
                .spawn((
                    MapViewport,
                    RelativeCursorPosition::default(),
                    Node {
                        flex_grow: 1.0,
                        min_height: Val::Px(0.0),
                        overflow: Overflow::clip(),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(RADIUS)),
                        ..default()
                    },
                    BackgroundColor(SEA),
                    BorderColor::all(PANEL_EDGE),
                ))
                .with_children(|viewport| {
                    viewport
                        .spawn((
                            MapCanvas,
                            ImageNode::new(image.handle.clone()),
                            Node {
                                position_type: PositionType::Absolute,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|canvas| {
                            // Prévisualisation des zones couvertes par les stations posées.
                            for (_, b) in buildings.0.iter() {
                                if b.kind == BuildingKind::SurveyStation {
                                    canvas.spawn(survey_circle(b.x, b.z, survey_radius, size_m));
                                }
                            }
                            for d in deposits.0.all() {
                                if creative || surveyed.contains(&d.id) {
                                    canvas.spawn(marker(
                                        d.x,
                                        d.z,
                                        size_m,
                                        7.0,
                                        true,
                                        deposit_color(d.kind),
                                    ));
                                }
                            }
                            for (_, b) in buildings.0.iter() {
                                let color = match b.kind {
                                    BuildingKind::Hub => Color::srgb(0.98, 0.80, 0.30),
                                    BuildingKind::SurveyStation => Color::srgb(0.28, 0.85, 0.96),
                                    _ => Color::srgb(0.95, 0.95, 0.92),
                                };
                                canvas.spawn(marker(b.x, b.z, size_m, 11.0, false, color));
                            }
                            // Joueur : disque blanc et « nez » dans la direction regardée.
                            canvas
                                .spawn((
                                    MapPlayer,
                                    Node {
                                        position_type: PositionType::Absolute,
                                        width: Val::Px(16.0),
                                        height: Val::Px(16.0),
                                        margin: UiRect {
                                            left: Val::Px(-8.0),
                                            top: Val::Px(-8.0),
                                            ..default()
                                        },
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                    UiTransform::default(),
                                    Pickable::IGNORE,
                                ))
                                .with_children(|arrow| {
                                    arrow.spawn((
                                        Node {
                                            position_type: PositionType::Absolute,
                                            width: Val::Px(4.0),
                                            height: Val::Px(11.0),
                                            top: Val::Px(-7.0),
                                            border_radius: BorderRadius::all(Val::Px(2.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.95, 0.25, 0.20)),
                                    ));
                                    arrow.spawn((
                                        Node {
                                            width: Val::Px(16.0),
                                            height: Val::Px(16.0),
                                            border: UiRect::all(Val::Px(2.0)),
                                            border_radius: BorderRadius::all(Val::Px(8.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.95, 0.25, 0.20)),
                                        BorderColor::all(Color::WHITE),
                                    ));
                                });
                        });
                });
            let mut hints: Vec<(&str, &str)> = vec![
                ("Molette", "zoom"),
                ("Glisser / Flèches", "déplacer"),
                ("F", "recentrer"),
                ("M", "fermer"),
            ];
            if cfg!(debug_assertions) {
                hints.push(("Clic droit", "téléporter (debug)"));
            }
            panel
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|footer| {
                    spawn_hints(footer, &hints);
                    let status = if creative {
                        "Gisements affichés (créatif)".to_string()
                    } else if surveyed_count == 0 {
                        "Aucun gisement relevé — pose une station de prospection".to_string()
                    } else if surveyed_count == 1 {
                        "1 gisement relevé".to_string()
                    } else {
                        format!("{surveyed_count} gisements relevés")
                    };
                    footer.spawn(text(
                        status,
                        FONT_SMALL,
                        if creative || surveyed_count > 0 {
                            ACCENT
                        } else {
                            MUTED
                        },
                    ));
                });
        });
}

/// Données du monde lues par la carte.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct MapWorld<'w> {
    image: Option<Res<'w, MapImage>>,
    params: Res<'w, WorldParams>,
    terrain: Res<'w, Terrain>,
    session: Res<'w, GameSession>,
    sim: Res<'w, Simulation>,
    buildings: Res<'w, crate::building::Buildings>,
    deposits: Res<'w, Deposits>,
}

/// Souris, clavier et temps.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct MapInput<'w, 's> {
    mouse: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    time: Res<'w, Time>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    ui_scale: Res<'w, UiScale>,
}

/// Nœuds de la carte.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct MapNodes<'w, 's> {
    unfilled: Query<'w, 's, Entity, (With<MapPanel>, Without<MapFilled>)>,
    viewport:
        Query<'w, 's, (&'static ComputedNode, &'static RelativeCursorPosition), With<MapViewport>>,
    canvas: Query<'w, 's, &'static mut Node, (With<MapCanvas>, Without<MapPlayer>)>,
    arrow: Query<
        'w,
        's,
        (&'static mut Node, &'static mut UiTransform),
        (With<MapPlayer>, Without<MapCanvas>),
    >,
    label: Query<'w, 's, &'static mut Text, With<MapCursorLabel>>,
}

/// Remplit la carte à l'ouverture, puis gère zoom, déplacement, repères et coordonnées.
pub(super) fn update(
    menu: Res<OpenMenu>,
    world: MapWorld,
    mut input: MapInput,
    mut view: ResMut<MapView>,
    mut player: Single<(&mut Transform, &Player)>,
    mut nodes: MapNodes,
    mut commands: Commands,
) {
    let MapWorld {
        image,
        params,
        terrain,
        session,
        sim,
        buildings,
        deposits,
    } = world;
    let (mouse, keys, time) = (&input.mouse, &input.keys, &input.time);
    let window = &*input.window;
    let wheel = &mut input.wheel;
    let MapNodes {
        unfilled,
        viewport,
        canvas,
        arrow,
        label,
    } = &mut nodes;
    if *menu != OpenMenu::Map {
        wheel.clear();
        view.drag_from = None;
        return;
    }
    let size_m = params.config.size_m as f32;
    let half = size_m / 2.0;
    if let Ok(panel) = unfilled.single() {
        if let Some(image) = image {
            fill(
                &mut commands,
                panel,
                &image,
                size_m,
                &buildings,
                &deposits,
                sim.world.surveyed_deposits(),
                session.creative,
            );
        }
        if view.follow {
            let p = player.0.translation;
            view.center = Vec2::new(p.x, p.z);
        }
        return;
    }
    let Ok((node, cursor)) = viewport.single() else {
        return;
    };
    let frame = node.size() * node.inverse_scale_factor();
    if frame.min_element() <= 1.0 {
        return;
    }
    // Pixels (logiques) par mètre au zoom ×1.
    let base = frame.min_element() / size_m;
    // Point du monde sous le curseur, s'il est dans le cadre.
    let under = |view: &MapView, ppm: f32| {
        cursor
            .normalized
            .filter(|_| cursor.cursor_over)
            .map(|n| view.center + n * frame / ppm)
    };

    for e in wheel.read() {
        let lines = if e.unit == MouseScrollUnit::Line {
            e.y
        } else {
            e.y / 40.0
        };
        let before = under(&view, base * view.zoom);
        view.zoom = (view.zoom * 1.15_f32.powf(lines)).clamp(1.0, MAX_ZOOM);
        // Le point sous le curseur reste sous le curseur.
        if let (Some(before), Some(n)) = (before, cursor.normalized) {
            view.center = before - n * frame / (base * view.zoom);
            view.follow = false;
        }
    }
    let ppm_now = base * view.zoom;

    // Curseur en pixels d'interface, comme le cadre.
    let screen = window.cursor_position().map(|c| c / input.ui_scale.0);
    if mouse.pressed(MouseButton::Left) && (cursor.cursor_over || view.drag_from.is_some()) {
        if let (Some(from), Some(now)) = (view.drag_from, screen) {
            let delta = now - from;
            if delta != Vec2::ZERO {
                view.center -= delta / ppm_now;
                view.follow = false;
            }
        }
        view.drag_from = screen;
    } else {
        view.drag_from = None;
    }
    let mut pan = Vec2::ZERO;
    for (key, dir) in [
        (KeyCode::ArrowUp, Vec2::NEG_Y),
        (KeyCode::ArrowDown, Vec2::Y),
        (KeyCode::ArrowLeft, Vec2::NEG_X),
        (KeyCode::ArrowRight, Vec2::X),
    ] {
        if keys.pressed(key) {
            pan += dir;
        }
    }
    if pan != Vec2::ZERO {
        view.center += pan * 600.0 / ppm_now * time.delta_secs();
        view.follow = false;
    }
    let p = player.0.translation;
    if keys.just_pressed(KeyCode::KeyF) {
        view.follow = true;
    }
    if view.follow {
        view.center = Vec2::new(p.x, p.z);
    }
    view.center = view.center.clamp(Vec2::splat(-half), Vec2::splat(half));

    // Clic droit (debug) : téléportation au point visé.
    if cfg!(debug_assertions)
        && mouse.just_pressed(MouseButton::Right)
        && let Some(target) = under(&view, ppm_now)
    {
        let (x, z) = (target.x.clamp(-half, half), target.y.clamp(-half, half));
        let y = terrain.0.height_at(x, z).max(0.0) + EYE_HEIGHT + 0.5;
        player.0.translation = Vec3::new(x, y, z);
        info!("Carte : téléporté en ({x:.0}, {z:.0})");
    }

    if let Ok(mut node) = canvas.single_mut() {
        let side = size_m * ppm_now;
        node.width = Val::Px(side);
        node.height = Val::Px(side);
        node.left = Val::Px(frame.x / 2.0 - (view.center.x + half) * ppm_now);
        node.top = Val::Px(frame.y / 2.0 - (view.center.y + half) * ppm_now);
    }
    let p = player.0.translation;
    if let Ok((mut node, mut transform)) = arrow.single_mut() {
        node.left = Val::Percent((p.x + half) / size_m * 100.0);
        node.top = Val::Percent((p.z + half) / size_m * 100.0);
        // Le nez pointe vers le haut (nord, -Z) à yaw = 0 ; la rotation de l'UI est horaire.
        transform.rotation = Rot2::radians(-player.1.yaw);
    }
    if let Ok(mut text) = label.single_mut() {
        let wanted = match under(&view, ppm_now) {
            Some(w) => {
                let altitude = terrain.0.height_at(w.x, w.y);
                let distance = (w - Vec2::new(p.x, p.z)).length();
                let biome = terrain
                    .0
                    .biome_at(w.x, w.y)
                    .filter(|_| altitude >= 0.0)
                    .map_or(String::new(), |b| format!("{} · ", b.name()));
                // Gisement sous le curseur (créatif : tous ; normal : ceux relevés).
                let surveyed = sim.world.surveyed_deposits();
                let deposit = deposits
                    .0
                    .all()
                    .iter()
                    .filter(|d| session.creative || surveyed.contains(&d.id))
                    .map(|d| (d, Vec2::new(d.x, d.z).distance(w) * ppm_now))
                    .filter(|&(_, pixels)| pixels <= 8.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(String::new(), |(d, _)| {
                        if d.kind.is_gas_pocket() {
                            format!("{} · ", d.kind.deposit_name())
                        } else {
                            format!("{} ({}) · ", d.kind.deposit_name(), d.purity.name())
                        }
                    });
                format!(
                    "{deposit}{biome}x {:.0} · z {:.0} · {} · à {}",
                    w.x,
                    w.y,
                    if altitude < 0.0 {
                        format!("fond à {:.0} m", -altitude)
                    } else {
                        format!("altitude {altitude:.0} m")
                    },
                    format_distance(distance)
                )
            }
            None => format!(
                "Zoom ×{:.1} · toi en x {:.0} · z {:.0}",
                view.zoom, p.x, p.z
            ),
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
}

fn format_distance(meters: f32) -> String {
    if meters < 1000.0 {
        format!("{meters:.0} m")
    } else {
        format!("{:.1} km", meters / 1000.0).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::{WorldGenConfig, WorldSeed};

    #[test]
    fn map_is_sea_at_the_edges_and_land_near_spawn() {
        let field = HeightField::generate(WorldSeed(42), &WorldGenConfig::default());
        let pixels = map_pixels(&field);
        assert_eq!(pixels, 512);
        let data = render_map(&field, pixels);
        assert_eq!(data.len(), pixels * pixels * 4);
        let rgb = |i: usize, j: usize| {
            let k = (j * pixels + i) * 4;
            (data[k], data[k + 1], data[k + 2])
        };
        let (r, g, b) = rgb(0, 0);
        assert!(b > r && b > g, "coin dans la mer : {:?}", (r, g, b));
        let (sx, sz) = field.find_spawn().unwrap();
        let (i, j) = ((sx + 256.0) as usize, (sz + 256.0) as usize);
        let (r, g, b) = rgb(i, j);
        assert!(g > b, "terre au point d'apparition : {:?}", (r, g, b));
    }

    #[test]
    fn big_maps_are_downsampled() {
        let config = WorldGenConfig {
            size_m: 4096,
            ..WorldGenConfig::island(4096)
        };
        let field = HeightField::generate(WorldSeed(1), &config);
        assert_eq!(map_pixels(&field), MAX_PIXELS);
        assert_eq!(
            render_map(&field, MAX_PIXELS).len(),
            MAX_PIXELS * MAX_PIXELS * 4
        );
    }

    #[test]
    fn distances_read_naturally() {
        assert_eq!(format_distance(420.4), "420 m");
        assert_eq!(format_distance(1240.0), "1,2 km");
    }
}
