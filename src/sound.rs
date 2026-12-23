//! Son : couches d'ambiance en boucle et sons ponctuels.
//!
//! Les sons sont fabriqués par `art/sounds/make_sounds.py` et embarqués dans l'exécutable.
//! Cinq boucles jouent en permanence pendant une partie ; leur volume suit ce qui entoure le
//! joueur (heure, mer proche, altitude, machines actives) et glisse sans à-coup vers sa
//! cible. Les sons ponctuels passent par le message [`PlaySound`], écrit par les systèmes
//! qui posent, démontent, récoltent… ; les clics de bouton sont captés ici.

use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::audio::Volume;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use crate::app::PlayState;
use crate::building::Buildings;
use crate::debug::capture::{CaptureRequest, TitleCaptureRequest};
use crate::game::Screen;
use crate::player::Player;
use crate::settings::Settings;
use crate::simulation::Simulation;
use crate::simulation::production::MachineState;
use crate::world::Terrain;
use crate::world::daynight::Daylight;

/// Sons ponctuels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCue {
    Place,
    Remove,
    Click,
    Error,
    Research,
    Harvest,
    Rock,
}

impl SoundCue {
    const ALL: [SoundCue; 7] = [
        SoundCue::Place,
        SoundCue::Remove,
        SoundCue::Click,
        SoundCue::Error,
        SoundCue::Research,
        SoundCue::Harvest,
        SoundCue::Rock,
    ];

    fn file(self) -> &'static str {
        match self {
            SoundCue::Place => "place",
            SoundCue::Remove => "remove",
            SoundCue::Click => "click",
            SoundCue::Error => "error",
            SoundCue::Research => "research",
            SoundCue::Harvest => "harvest",
            SoundCue::Rock => "rock",
        }
    }

    /// Volume propre du son, avant les réglages du joueur.
    fn gain(self) -> f32 {
        match self {
            SoundCue::Click => 0.35,
            SoundCue::Error => 0.45,
            SoundCue::Research => 0.7,
            _ => 0.6,
        }
    }
}

/// Demande de jouer un son ponctuel.
#[derive(Message, Debug, Clone, Copy)]
pub struct PlaySound(pub SoundCue);

/// Couches d'ambiance en boucle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Wind,
    Waves,
    Birds,
    Crickets,
    Hum,
}

impl Layer {
    const ALL: [Layer; 5] = [
        Layer::Wind,
        Layer::Waves,
        Layer::Birds,
        Layer::Crickets,
        Layer::Hum,
    ];

    fn file(self) -> &'static str {
        match self {
            Layer::Wind => "wind",
            Layer::Waves => "waves",
            Layer::Birds => "birds",
            Layer::Crickets => "crickets",
            Layer::Hum => "factory_hum",
        }
    }

    /// Volume de la couche à plein régime : l'ambiance reste sous les effets.
    fn gain(self) -> f32 {
        match self {
            Layer::Wind => 0.30,
            Layer::Waves => 0.55,
            Layer::Birds => 0.35,
            Layer::Crickets => 0.22,
            Layer::Hum => 0.45,
        }
    }

    /// L'usine compte comme un effet (elle suit le réglage « effets »), le reste comme
    /// de l'ambiance.
    fn is_ambience(self) -> bool {
        self != Layer::Hum
    }
}

const SOUND_FILES: [(&str, &[u8]); 12] = [
    (
        "sounds/wind.ogg",
        include_bytes!("../assets/sounds/wind.ogg"),
    ),
    (
        "sounds/waves.ogg",
        include_bytes!("../assets/sounds/waves.ogg"),
    ),
    (
        "sounds/birds.ogg",
        include_bytes!("../assets/sounds/birds.ogg"),
    ),
    (
        "sounds/crickets.ogg",
        include_bytes!("../assets/sounds/crickets.ogg"),
    ),
    (
        "sounds/factory_hum.ogg",
        include_bytes!("../assets/sounds/factory_hum.ogg"),
    ),
    (
        "sounds/place.ogg",
        include_bytes!("../assets/sounds/place.ogg"),
    ),
    (
        "sounds/remove.ogg",
        include_bytes!("../assets/sounds/remove.ogg"),
    ),
    (
        "sounds/click.ogg",
        include_bytes!("../assets/sounds/click.ogg"),
    ),
    (
        "sounds/error.ogg",
        include_bytes!("../assets/sounds/error.ogg"),
    ),
    (
        "sounds/research.ogg",
        include_bytes!("../assets/sounds/research.ogg"),
    ),
    (
        "sounds/harvest.ogg",
        include_bytes!("../assets/sounds/harvest.ogg"),
    ),
    (
        "sounds/rock.ogg",
        include_bytes!("../assets/sounds/rock.ogg"),
    ),
];

fn sound_path(file: &str) -> String {
    format!("embedded://sounds/{file}.ogg")
}

#[derive(Resource)]
struct SoundAssets {
    cues: Vec<Handle<AudioSource>>,
    layers: Vec<Handle<AudioSource>>,
}

/// Une couche qui joue, avec son volume actuel et celui vers lequel elle glisse.
#[derive(Component, Debug)]
struct LayerSink {
    layer: Layer,
    level: f32,
    target: f32,
}

/// Recalcul des cibles d'ambiance (le terrain et les machines ne changent pas si vite).
#[derive(Resource)]
struct MixTimer(Timer);

impl Default for MixTimer {
    fn default() -> Self {
        Self(Timer::from_seconds(0.25, TimerMode::Repeating))
    }
}

/// Captures automatiques : silence, pour ne pas faire de bruit pendant les essais.
#[derive(Resource, Debug, Default)]
struct Muted(bool);

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        let embedded = app.world().resource::<EmbeddedAssetRegistry>();
        for (path, bytes) in SOUND_FILES {
            embedded.insert_asset(PathBuf::from(path), Path::new(path), bytes);
        }
        app.add_message::<PlaySound>()
            .init_resource::<MixTimer>()
            .init_resource::<Muted>()
            .add_systems(Startup, (load_sounds, mute_captures))
            .add_systems(OnEnter(Screen::InGame), start_layers)
            .add_systems(OnExit(Screen::InGame), stop_layers)
            .add_observer(button_click)
            .add_systems(
                Update,
                (
                    play_cues,
                    mix_targets.run_if(in_state(Screen::InGame)),
                    apply_layer_volumes,
                )
                    .chain(),
            );
    }
}

fn load_sounds(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(SoundAssets {
        cues: SoundCue::ALL
            .map(|cue| asset_server.load(sound_path(cue.file())))
            .to_vec(),
        layers: Layer::ALL
            .map(|layer| asset_server.load(sound_path(layer.file())))
            .to_vec(),
    });
}

fn mute_captures(
    mut muted: ResMut<Muted>,
    capture: Res<CaptureRequest>,
    title: Res<TitleCaptureRequest>,
) {
    muted.0 = capture.0.is_some() || title.0.is_some();
}

/// Volume final (0 à 1) d'une catégorie, réglages du joueur compris.
fn channel_volume(settings: &Settings, muted: &Muted, ambience: bool) -> f32 {
    if muted.0 {
        return 0.0;
    }
    let channel = if ambience {
        settings.volume_ambience_pct
    } else {
        settings.volume_effects_pct
    };
    settings.volume_master_pct as f32 / 100.0 * channel as f32 / 100.0
}

fn start_layers(mut commands: Commands, assets: Res<SoundAssets>) {
    for (layer, handle) in Layer::ALL.into_iter().zip(&assets.layers) {
        commands.spawn((
            Name::new(format!("Son : {}", layer.file())),
            AudioPlayer(handle.clone()),
            // Silencieuse au départ : elle monte doucement vers sa cible.
            PlaybackSettings::LOOP.with_volume(Volume::SILENT),
            LayerSink {
                layer,
                level: 0.0,
                target: 0.0,
            },
        ));
    }
}

fn stop_layers(mut commands: Commands, layers: Query<Entity, With<LayerSink>>) {
    for entity in &layers {
        commands.entity(entity).despawn();
    }
}

/// Tout bouton activé (menus, panneaux, écran titre) fait un petit clic.
fn button_click(_activate: On<Activate>, mut sounds: MessageWriter<PlaySound>) {
    sounds.write(PlaySound(SoundCue::Click));
}

fn play_cues(
    mut cues: MessageReader<PlaySound>,
    assets: Option<Res<SoundAssets>>,
    settings: Res<Settings>,
    muted: Res<Muted>,
    mut commands: Commands,
) {
    let Some(assets) = assets else {
        cues.clear();
        return;
    };
    let volume = channel_volume(&settings, &muted, false);
    // Le même son demandé deux fois dans une image ne joue qu'une fois.
    let mut played = Vec::new();
    for PlaySound(cue) in cues.read() {
        if volume <= 0.0 || played.contains(cue) {
            continue;
        }
        played.push(*cue);
        let index = SoundCue::ALL.iter().position(|c| c == cue).unwrap_or(0);
        commands.spawn((
            AudioPlayer(assets.cues[index].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume * cue.gain())),
        ));
    }
}

/// Distance à partir de laquelle on n'entend plus une machine, en mètres.
const HUM_RANGE_M: f32 = 40.0;

/// Présence d'une machine active à `distance` mètres : 1 tout près, ~0,2 à 16 m.
fn hum_falloff(distance: f32) -> f32 {
    if distance > HUM_RANGE_M {
        return 0.0;
    }
    let fade = 1.0 - distance / HUM_RANGE_M;
    fade / (1.0 + (distance / 8.0).powi(2))
}

/// Volume de l'usine (0 à 1) d'après la distance des machines actives.
fn hum_level(distances: impl IntoIterator<Item = f32>) -> f32 {
    // Trois machines proches suffisent à un bourdonnement franc.
    (distances.into_iter().map(hum_falloff).sum::<f32>() / 3.0).min(1.0)
}

/// Points sondés autour du joueur pour entendre la mer : deux cercles de 8.
const SHORE_RING_M: [f32; 2] = [25.0, 60.0];

/// Volume des vagues (0 à 1) : la part de mer autour du joueur, qui s'efface en altitude.
fn wave_level(sea_fraction: f32, height_above_sea: f32) -> f32 {
    let altitude = (1.0 - height_above_sea.max(0.0) / 60.0).clamp(0.0, 1.0);
    (sea_fraction * 1.6).min(1.0) * altitude
}

/// Volumes cibles des couches d'ambiance.
fn ambience_levels(night: f32, sea_fraction: f32, height_above_sea: f32) -> [(Layer, f32); 4] {
    let day = 1.0 - night;
    let inland = 1.0 - sea_fraction;
    [
        // Plus de vent en hauteur.
        (
            Layer::Wind,
            0.45 + 0.55 * (height_above_sea / 80.0).clamp(0.0, 1.0),
        ),
        (Layer::Waves, wave_level(sea_fraction, height_above_sea)),
        (Layer::Birds, day * (0.4 + 0.6 * inland)),
        (Layer::Crickets, night * (0.5 + 0.5 * inland)),
    ]
}

#[allow(clippy::too_many_arguments)]
fn mix_targets(
    time: Res<Time<Real>>,
    mut timer: ResMut<MixTimer>,
    state: Res<State<PlayState>>,
    player: Query<&Transform, With<Player>>,
    terrain: Option<Res<Terrain>>,
    daylight: Res<Daylight>,
    sim: Res<Simulation>,
    buildings: Res<Buildings>,
    mut layers: Query<&mut LayerSink>,
) {
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }
    let (Ok(player), Some(terrain)) = (player.single(), terrain) else {
        return;
    };
    let at = player.translation;
    let mut sea = 0;
    let mut probes = 0;
    for radius in SHORE_RING_M {
        for k in 0..8 {
            let angle = k as f32 / 8.0 * std::f32::consts::TAU;
            let (x, z) = (at.x + radius * angle.cos(), at.z + radius * angle.sin());
            probes += 1;
            if terrain.0.height_at(x, z) < 0.0 {
                sea += 1;
            }
        }
    }
    let sea_fraction = sea as f32 / probes as f32;
    let levels = ambience_levels(daylight.night, sea_fraction, at.y);
    let hum = hum_level(sim.world.buildings().filter_map(|(id, b)| {
        (b.machine.state() == Some(MachineState::Active))
            .then(|| buildings.0.get(id))
            .flatten()
            .map(|p| Vec2::new(p.x - at.x, p.z - at.z).length())
    }));
    // En pause, la simulation s'arrête : l'usine se tait et l'ambiance baisse.
    let running = *state.get() != PlayState::Paused;
    for mut sink in &mut layers {
        let base = match sink.layer {
            Layer::Hum => hum,
            layer => levels
                .iter()
                .find(|(l, _)| *l == layer)
                .map_or(0.0, |(_, v)| *v),
        };
        sink.target = match (running, sink.layer) {
            (true, _) => base,
            (false, Layer::Hum) => 0.0,
            (false, _) => base * 0.5,
        };
    }
}

fn apply_layer_volumes(
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    muted: Res<Muted>,
    mut layers: Query<(&mut LayerSink, Option<&mut AudioSink>)>,
) {
    // Une seconde environ pour rejoindre la cible.
    let step = (time.delta_secs() * 1.5).min(1.0);
    for (mut sink, audio) in &mut layers {
        sink.level += (sink.target - sink.level) * step;
        let Some(mut audio) = audio else {
            continue;
        };
        let volume = sink.level
            * sink.layer.gain()
            * channel_volume(&settings, &muted, sink.layer.is_ambience());
        audio.set_volume(Volume::Linear(volume));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_are_heard_close_and_forgotten_far_away() {
        assert!(hum_falloff(0.0) > 0.99);
        assert!(hum_falloff(16.0) < hum_falloff(8.0));
        assert_eq!(hum_falloff(HUM_RANGE_M + 1.0), 0.0);
        assert_eq!(hum_level([]), 0.0);
        assert!(hum_level([2.0; 10]) <= 1.0);
        assert!(hum_level([5.0]) < hum_level([5.0, 5.0]));
    }

    #[test]
    fn waves_follow_the_sea_and_fade_with_altitude() {
        assert_eq!(wave_level(0.0, 2.0), 0.0);
        assert!(wave_level(0.5, 2.0) > 0.7);
        assert!(wave_level(0.5, 40.0) < wave_level(0.5, 2.0));
        assert_eq!(wave_level(1.0, 100.0), 0.0);
    }

    #[test]
    fn birds_by_day_crickets_by_night() {
        let get =
            |levels: [(Layer, f32); 4], layer| levels.iter().find(|(l, _)| *l == layer).unwrap().1;
        let day = ambience_levels(0.0, 0.0, 10.0);
        let night = ambience_levels(1.0, 0.0, 10.0);
        assert!(get(day, Layer::Birds) > 0.9 && get(day, Layer::Crickets) == 0.0);
        assert!(get(night, Layer::Crickets) > 0.9 && get(night, Layer::Birds) == 0.0);
    }

    #[test]
    fn captures_are_silent() {
        let settings = Settings::default();
        assert_eq!(channel_volume(&settings, &Muted(true), true), 0.0);
        assert!(channel_volume(&settings, &Muted(false), false) > 0.0);
    }

    #[test]
    fn every_sound_file_is_embedded() {
        for cue in SoundCue::ALL {
            let path = format!("sounds/{}.ogg", cue.file());
            assert!(SOUND_FILES.iter().any(|(p, _)| *p == path), "{path}");
        }
        for layer in Layer::ALL {
            let path = format!("sounds/{}.ogg", layer.file());
            assert!(SOUND_FILES.iter().any(|(p, _)| *p == path), "{path}");
        }
    }
}
