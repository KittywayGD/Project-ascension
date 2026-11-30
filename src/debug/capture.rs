//! Captures d'écran : F12 en jeu, et `--screenshot <fichier.png>` pour l'outil de
//! développement qui prend quelques vues fixes puis quitte (utile pour juger un
//! changement visuel sans jouer).
//!
//! `--screenshot vue.png` produit `vue-usine.png`, `vue-detail.png`, `vue-paysage.png`,
//! `vue-technologies.png` (arbre technologique), `vue-carte.png` (carte de l'île), `vue-pause.png` (menu pause), `vue-construction.png` (menu de construction) et
//! `vue-options.png` (options), puis, dans un monde à biomes, une vue à hauteur d'homme et
//! une vue haute de chacun (`vue-biome-foret.png`, `vue-biome-foret-haut.png`…).
//! Les vues visent le centre des bâtiments posés (lancer avec `--demo`), sinon le joueur.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::transform::TransformSystems;

use crate::app::PlayState;
use crate::building::{Buildings, ShowcaseView};
use crate::game::Screen;
use crate::player::{MoveMode, Player};
use crate::settings::OptionsOpen;
use crate::ui::OpenMenu;
use crate::world::Terrain;
use crate::world::biome::Biome;

/// Dossier des captures F12 (ignoré par Git).
const SCREENSHOT_DIR: &str = "screenshots";
/// Frames laissées au monde avant la première vue (chargement, usine qui démarre).
const WARMUP_FRAMES: u32 = 240;
/// Frames entre deux vues (ombres et exposition stabilisées).
const FRAMES_PER_VIEW: u32 = 45;
/// Frames d'une vue de biome : le décor se charge après un long déplacement.
const FRAMES_PER_BIOME: u32 = 150;

/// `--bench` : chaque vue dure ce multiple de sa durée normale, pour une moyenne stable.
const BENCH_FRAME_FACTOR: u32 = 4;

/// `--bench` demandé avec `--screenshot`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CaptureBench(pub bool);

/// Chemin demandé par `--screenshot` ; `None` en partie normale.
#[derive(Resource, Debug, Clone, Default)]
pub struct CaptureRequest(pub Option<PathBuf>);

#[derive(Debug, Clone, Copy)]
enum View {
    /// Vue plongeante d'ensemble sur l'usine.
    Factory,
    /// Plus près, à hauteur d'homme : voyants, ports, modules.
    Detail,
    /// Vue haute et lointaine : relief, mer, brouillard, ciel.
    Landscape,
    /// Carte de l'île (M) ouverte.
    Map,
    /// Arbre technologique (U) ouvert.
    Technology,
    /// Menu pause par-dessus l'usine.
    Pause,
    /// Menu de construction (B) ouvert.
    BuildMenu,
    /// Options ouvertes depuis le menu pause.
    Options,
    /// Dans un biome, à hauteur d'homme ou (`true`) en l'air.
    Biome(Biome, bool),
}

impl View {
    /// État de la partie pendant cette vue.
    fn play_state(self) -> PlayState {
        match self {
            View::Pause | View::Options => PlayState::Paused,
            View::BuildMenu | View::Map | View::Technology => PlayState::Menu,
            View::Factory | View::Detail | View::Landscape | View::Biome(..) => PlayState::Running,
        }
    }
}

/// Vues à prendre : les vues fixes, puis celles des biomes s'il y en a.
fn views(biomes: bool) -> Vec<(View, String)> {
    let mut views: Vec<(View, String)> = VIEWS
        .iter()
        .map(|&(view, suffix)| (view, suffix.to_string()))
        .collect();
    if biomes {
        for biome in Biome::ALL {
            let name = match biome {
                Biome::Forest => "foret",
                other => other.name(),
            };
            views.push((View::Biome(biome, false), format!("biome-{name}")));
            views.push((View::Biome(biome, true), format!("biome-{name}-haut")));
        }
    }
    views
}

const VIEWS: [(View, &str); 8] = [
    (View::Factory, "usine"),
    (View::Detail, "detail"),
    // Entre deux vues en jeu : le menu ouvert ne change qu'en entrant dans l'état Menu.
    (View::Technology, "technologies"),
    (View::Landscape, "paysage"),
    (View::Map, "carte"),
    (View::Pause, "pause"),
    (View::BuildMenu, "construction"),
    (View::Options, "options"),
];

/// Chemin demandé par `--title-screenshot`.
#[derive(Resource, Debug, Clone, Default)]
pub struct TitleCaptureRequest(pub Option<PathBuf>);

#[derive(Resource, Debug, Default)]
struct CaptureRun {
    frame: u32,
    saved: usize,
    /// Durées des frames mesurées dans la vue en cours (seconde moitié de la vue,
    /// une fois le décor chargé).
    frame_times: Vec<f32>,
}

pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        // Mesure : rendre en continu même fenêtre sans focus (sinon Bevy plafonne à 60 Hz).
        if app
            .world()
            .get_resource::<CaptureBench>()
            .is_some_and(|bench| bench.0)
        {
            app.insert_resource(bevy::winit::WinitSettings::continuous());
        }
        app.init_resource::<CaptureRequest>()
            .init_resource::<CaptureBench>()
            .init_resource::<TitleCaptureRequest>()
            .add_systems(
                Update,
                capture_title
                    .run_if(|request: Res<TitleCaptureRequest>| request.0.is_some())
                    .run_if(in_state(Screen::Title)),
            )
            .init_resource::<CaptureRun>()
            .add_systems(Update, screenshot_on_f12)
            .add_systems(
                PostUpdate,
                auto_capture
                    .before(TransformSystems::Propagate)
                    .run_if(|request: Res<CaptureRequest>| request.0.is_some())
                    .run_if(in_state(Screen::InGame)),
            );
    }
}

fn screenshot_on_f12(keys: Res<ButtonInput<KeyCode>>, mut commands: Commands) {
    if !keys.just_pressed(KeyCode::F12) {
        return;
    }
    if let Err(error) = std::fs::create_dir_all(SCREENSHOT_DIR) {
        warn!("Capture impossible : {error}");
        return;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = Path::new(SCREENSHOT_DIR).join(format!("ascension-{stamp}.png"));
    info!("Capture : {}", path.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

/// Une capture de l'écran titre après quelques frames, puis fermeture.
fn capture_title(
    request: Res<TitleCaptureRequest>,
    mut frame: Local<u32>,
    mut saved: Local<bool>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = &request.0 else { return };
    *frame += 1;
    if *frame == 60 {
        info!("Capture de l'écran titre : {}", path.display());
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.clone()));
        *saved = true;
    }
    if *saved && *frame > 90 {
        exit.write(AppExit::Success);
    }
}

/// `vue.png` + `usine` → `vue-usine.png`.
fn view_path(base: &Path, suffix: &str) -> PathBuf {
    let stem = base
        .file_stem()
        .map_or("capture".into(), |s| s.to_string_lossy());
    let ext = base
        .extension()
        .map_or("png".into(), |s| s.to_string_lossy());
    base.with_file_name(format!("{stem}-{suffix}.{ext}"))
}

fn auto_capture(
    request: Res<CaptureRequest>,
    mut run: ResMut<CaptureRun>,
    state: Res<State<PlayState>>,
    mut next: ResMut<NextState<PlayState>>,
    terrain: Res<Terrain>,
    buildings: Res<Buildings>,
    showcase: Res<ShowcaseView>,
    player: Single<(&mut Transform, &mut Player)>,
    mut overlay: Query<&mut Visibility, With<super::DebugOverlay>>,
    mut menu: ResMut<OpenMenu>,
    mut options: ResMut<OptionsOpen>,
    bench: Res<CaptureBench>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(base) = &request.0 else { return };
    let factor = if bench.0 { BENCH_FRAME_FACTOR } else { 1 };
    run.frame += 1;
    for mut visibility in &mut overlay {
        *visibility = Visibility::Hidden;
    }

    let views = views(terrain.0.config().biomes);
    if run.saved >= views.len() {
        exit.write(AppExit::Success);
        return;
    }
    let Some(elapsed) = run.frame.checked_sub(WARMUP_FRAMES) else {
        if *state.get() != PlayState::Running {
            next.set(PlayState::Running);
        }
        return;
    };
    // Vue en cours et frames écoulées depuis son début.
    let mut left = elapsed;
    let Some((view, suffix, frames)) = views.into_iter().find_map(|(view, suffix)| {
        let frames = factor
            * match view {
                View::Biome(..) => FRAMES_PER_BIOME,
                _ => FRAMES_PER_VIEW,
            };
        if left < frames {
            return Some((view, suffix, frames));
        }
        left -= frames;
        None
    }) else {
        return;
    };
    let wants_options = matches!(view, View::Options);
    if options.0 != wants_options {
        options.0 = wants_options;
    }
    let wanted = view.play_state();
    if *state.get() != wanted {
        if wanted == PlayState::Menu {
            *menu = match view {
                View::Map => OpenMenu::Map,
                View::Technology => OpenMenu::Technology,
                _ => OpenMenu::Build,
            };
        }
        next.set(wanted);
    }

    let (mut transform, mut player) = player.into_inner();
    player.mode = MoveMode::Fly;
    // La recherche d'un biome est longue : une fois par vue suffit.
    if left == 0 || !matches!(view, View::Biome(..)) {
        *transform = camera_for(
            view,
            &terrain,
            &buildings,
            showcase.0,
            transform.translation,
        );
    }

    if left == 0 {
        run.frame_times.clear();
    } else if left >= frames / 2 {
        run.frame_times.push(time.delta_secs());
    }

    if left == frames - 1 {
        let path = view_path(base, &suffix);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        let stats = FrameStats::from_times(&run.frame_times);
        run.frame_times.clear();
        info!("Capture automatique : {} ({stats})", path.display());
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(
                |captured: On<ScreenshotCaptured>, mut run: ResMut<CaptureRun>| {
                    run.saved += 1;
                    if captured.image.data.as_deref().is_some_and(is_black) {
                        warn!(
                            "Capture noire : fenêtre masquée ou sur un autre bureau, \
                             vue et FPS de cette capture invalides"
                        );
                    }
                },
            );
    }
}

/// Image entièrement noire : macOS ne dessine pas une fenêtre cachée (et les FPS mesurés
/// sont alors sans valeur).
fn is_black(pixels: &[u8]) -> bool {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .step_by(97)
        .all(|p| p[0] < 4 && p[1] < 4 && p[2] < 4)
}

/// Images par seconde d'une vue : moyenne et pire frame (en ms), sur les frames mesurées.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FrameStats {
    frames: usize,
    mean_ms: f32,
    worst_ms: f32,
}

impl FrameStats {
    fn from_times(times: &[f32]) -> Self {
        let total: f32 = times.iter().sum();
        Self {
            frames: times.len(),
            mean_ms: if times.is_empty() {
                0.0
            } else {
                total * 1000.0 / times.len() as f32
            },
            worst_ms: times
                .iter()
                .fold(0.0_f32, |worst, &t| worst.max(t * 1000.0)),
        }
    }
}

impl std::fmt::Display for FrameStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fps = if self.mean_ms > 0.0 {
            1000.0 / self.mean_ms
        } else {
            0.0
        };
        write!(
            f,
            "{fps:.0} FPS, {:.1} ms en moyenne, pire {:.1} ms sur {} frames",
            self.mean_ms, self.worst_ms, self.frames
        )
    }
}

/// Position et visée de la caméra pour une vue.
/// `showcase` : point de vue de l'usine vitrine (œil, centre), qui remplace le barycentre
/// des bâtiments (ses lignes partent loin).
fn camera_for(
    view: View,
    terrain: &Terrain,
    buildings: &Buildings,
    showcase: Option<(Vec3, Vec3)>,
    fallback: Vec3,
) -> Transform {
    let field = &terrain.0;
    let ground = |x: f32, z: f32| field.height_at(x, z).max(0.0);
    if let View::Biome(biome, high) = view {
        let home = field.find_spawn().unwrap_or((0.0, 0.0));
        let (x, z) = field.find_biome(biome, home).unwrap_or(home);
        let up = if high { 45.0 } else { 2.2 };
        let eye = Vec3::new(x, ground(x, z) + up, z);
        // Regard vers l'extérieur de l'île, donc vers le cœur du biome.
        let away = Vec3::new(x - home.0, 0.0, z - home.1).normalize_or(Vec3::X);
        let target = eye + away * 100.0 - Vec3::Y * if high { 22.0 } else { 2.0 };
        return Transform::from_translation(eye).looking_at(target, Vec3::Y);
    }
    if let Some((eye, center)) = showcase {
        match view {
            View::Factory
            | View::Pause
            | View::BuildMenu
            | View::Options
            | View::Map
            | View::Technology => {
                return Transform::from_translation(eye).looking_at(center, Vec3::Y);
            }
            View::Detail => {
                let eye = center + Vec3::new(9.0, 6.0, -8.0);
                return Transform::from_translation(eye).looking_at(center, Vec3::Y);
            }
            View::Landscape | View::Biome(..) => {}
        }
    }
    let placed: Vec<Vec3> = buildings
        .0
        .iter()
        .map(|(_, b)| Vec3::new(b.x, b.base_y, b.z))
        .collect();
    let center = if placed.is_empty() {
        Vec3::new(fallback.x, ground(fallback.x, fallback.z), fallback.z)
    } else {
        placed.iter().sum::<Vec3>() / placed.len() as f32
    };

    let (offset, height, look_up) = match view {
        View::Factory
        | View::Pause
        | View::BuildMenu
        | View::Options
        | View::Map
        | View::Technology => (Vec3::new(16.0, 0.0, 16.0), 11.0, 0.5),
        View::Detail => (Vec3::new(7.0, 0.0, -6.0), 3.2, 1.2),
        View::Landscape => (Vec3::new(-120.0, 0.0, -150.0), 70.0, 0.0),
        View::Biome(..) => unreachable!("traité plus haut"),
    };
    let x = center.x + offset.x;
    let z = center.z + offset.z;
    let eye = Vec3::new(x, ground(x, z).max(center.y) + height, z);
    Transform::from_translation(eye).looking_at(center + Vec3::Y * look_up, Vec3::Y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_frames_are_detected() {
        assert!(is_black(&[0, 0, 0, 255].repeat(1000)));
        let mut pixels = [0, 0, 0, 255].repeat(1000);
        pixels[97 * 4 * 3] = 200;
        assert!(!is_black(&pixels));
    }

    #[test]
    fn frame_stats_average_and_worst() {
        let stats = FrameStats::from_times(&[0.010, 0.020, 0.030]);
        assert_eq!(stats.frames, 3);
        assert!((stats.mean_ms - 20.0).abs() < 1e-3);
        assert!((stats.worst_ms - 30.0).abs() < 1e-3);
        assert_eq!(FrameStats::from_times(&[]).mean_ms, 0.0);
    }

    #[test]
    fn view_paths_keep_folder_and_extension() {
        assert_eq!(
            view_path(Path::new("out/vue.png"), "usine"),
            PathBuf::from("out/vue-usine.png")
        );
        assert_eq!(
            view_path(Path::new("vue"), "detail"),
            PathBuf::from("vue-detail.png")
        );
    }
}
