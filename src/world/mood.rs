//! Ambiance des biomes : lumière, brume, étalonnage des couleurs et particules.
//! **Purement visuel** : rien ici ne touche à la génération ni aux sauvegardes.
//!
//! L'ambiance est mélangée selon les poids des biomes à l'endroit du joueur, puis suivie
//! avec un peu de retard : en passant une frontière, l'air change doucement. Un monde sans
//! biomes garde l'ambiance d'origine ([`NEUTRAL`]) et n'a pas de particules.

use bevy::light::NotShadowCaster;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::view::ColorGrading;

use super::Terrain;
use super::biome::{Biome, BiomeWeights};
use super::daynight::{Daylight, DaylightSet, Sun};
use super::noise::SplitMix64;
use super::sky::{self, GLOW};
use crate::game::{Screen, WorldSetup};
use crate::player::Player;

/// Tout ce qui fait l'ambiance d'un lieu. Les couleurs sont en sRGB.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mood {
    /// Balance des blancs : positif = plus chaud.
    temperature: f32,
    tint: f32,
    saturation: f32,
    contrast: f32,
    /// Couleur de la brume au loin, et distance où elle cache presque tout.
    haze: Vec3,
    visibility_m: f32,
    /// Teinte de la brume vers le soleil.
    sun_haze: Vec3,
    sun: Vec3,
    /// Lumière d'ambiance, qui réchauffe les ombres.
    ambient: Vec3,
    ambient_brightness: f32,
    /// Particules : couleur, éclat propre, taille, chute (m/s), part affichée.
    mote: Vec3,
    mote_glow: f32,
    mote_size: f32,
    mote_fall: f32,
    mote_share: f32,
}

/// Ambiance des mondes sans biomes : celle d'avant les biomes.
const NEUTRAL: Mood = Mood {
    temperature: 0.0,
    tint: 0.0,
    saturation: 1.0,
    contrast: 1.0,
    haze: Vec3::new(0.72, 0.80, 0.90),
    visibility_m: 2600.0,
    sun_haze: Vec3::new(1.0, 0.92, 0.75),
    sun: Vec3::ONE,
    ambient: Vec3::ONE,
    ambient_brightness: 1500.0,
    mote: Vec3::ONE,
    mote_glow: 0.0,
    mote_size: 0.0,
    mote_fall: 0.0,
    mote_share: 0.0,
};

fn biome_mood(biome: Biome) -> Mood {
    // La chaleur vient surtout du soleil et des ombres ; la balance des blancs reste
    // discrète, pour garder un ciel bleu et des verts francs.
    let base = Mood {
        temperature: 0.0015,
        tint: 0.0,
        saturation: 1.14,
        contrast: 1.04,
        haze: Vec3::new(0.80, 0.85, 0.88),
        visibility_m: 5200.0,
        sun_haze: Vec3::new(1.0, 0.86, 0.62),
        sun: Vec3::new(1.0, 0.98, 0.93),
        ambient: Vec3::new(1.0, 0.93, 0.82),
        ambient_brightness: 2600.0,
        // Pollen doré.
        mote: Vec3::new(1.0, 0.88, 0.50),
        mote_glow: 0.5,
        mote_size: 0.016,
        mote_fall: 0.03,
        mote_share: 0.55,
    };
    match biome {
        Biome::Meadow => base,
        // Sous-bois : lumière dorée filtrée, air un peu chargé, lucioles.
        Biome::Forest => Mood {
            temperature: 0.002,
            haze: Vec3::new(0.78, 0.83, 0.76),
            visibility_m: 3600.0,
            sun: Vec3::new(1.0, 0.97, 0.90),
            mote: Vec3::new(0.95, 1.0, 0.45),
            mote_glow: 1.0,
            mote_share: 0.8,
            ..base
        },
        // Fin d'après-midi dans le canyon, poussière de latérite.
        Biome::Badlands => Mood {
            temperature: 0.002,
            saturation: 1.08,
            haze: Vec3::new(0.90, 0.82, 0.76),
            visibility_m: 4600.0,
            sun_haze: Vec3::new(1.0, 0.78, 0.50),
            sun: Vec3::new(1.0, 0.97, 0.90),
            ambient: Vec3::new(1.0, 0.90, 0.80),
            mote: Vec3::new(0.98, 0.76, 0.52),
            mote_glow: 0.15,
            mote_size: 0.013,
            mote_share: 0.7,
            ..base
        },
        // Brume douce et lucioles.
        Biome::Marsh => Mood {
            temperature: 0.001,
            haze: Vec3::new(0.82, 0.84, 0.76),
            visibility_m: 2500.0,
            sun: Vec3::new(1.0, 0.97, 0.90),
            mote: Vec3::new(1.0, 0.92, 0.36),
            mote_glow: 1.6,
            mote_size: 0.020,
            mote_fall: 0.0,
            mote_share: 1.0,
            ..base
        },
        // Air limpide, soleil franc, flocons.
        Biome::Mountains => Mood {
            temperature: 0.001,
            haze: Vec3::new(0.80, 0.86, 0.93),
            visibility_m: 7000.0,
            sun: Vec3::new(1.0, 0.98, 0.94),
            ambient: Vec3::new(1.0, 0.93, 0.84),
            mote: Vec3::new(1.0, 1.0, 1.0),
            mote_glow: 0.3,
            mote_size: 0.018,
            mote_fall: 0.55,
            mote_share: 0.8,
            ..base
        },
    }
}

impl Mood {
    /// Combinaison `self × a + other × b`, champ par champ.
    fn combine(&self, a: f32, other: &Mood, b: f32) -> Mood {
        let f = |x: f32, y: f32| x * a + y * b;
        let v = |x: Vec3, y: Vec3| x * a + y * b;
        Mood {
            temperature: f(self.temperature, other.temperature),
            tint: f(self.tint, other.tint),
            saturation: f(self.saturation, other.saturation),
            contrast: f(self.contrast, other.contrast),
            haze: v(self.haze, other.haze),
            visibility_m: f(self.visibility_m, other.visibility_m),
            sun_haze: v(self.sun_haze, other.sun_haze),
            sun: v(self.sun, other.sun),
            ambient: v(self.ambient, other.ambient),
            ambient_brightness: f(self.ambient_brightness, other.ambient_brightness),
            mote: v(self.mote, other.mote),
            mote_glow: f(self.mote_glow, other.mote_glow),
            mote_size: f(self.mote_size, other.mote_size),
            mote_fall: f(self.mote_fall, other.mote_fall),
            mote_share: f(self.mote_share, other.mote_share),
        }
    }

    fn lerp(&self, other: &Mood, t: f32) -> Mood {
        self.combine(1.0 - t, other, t)
    }

    /// Ambiance d'un lieu ; `None` dans un monde sans biomes.
    fn at(weights: Option<BiomeWeights>) -> Mood {
        let Some(weights) = weights else {
            return NEUTRAL;
        };
        // La somme des poids vaut 1 : partir de zéro donne la moyenne pondérée.
        let zero = NEUTRAL.combine(0.0, &NEUTRAL, 0.0);
        Biome::ALL.into_iter().fold(zero, |sum, biome| {
            sum.combine(1.0, &biome_mood(biome), weights.of(biome))
        })
    }
}

/// Temps de passage d'une ambiance à l'autre, en secondes.
const FADE_S: f32 = 1.8;
/// Particules autour du joueur.
const MOTES: usize = 90;
/// Demi-côté de la boîte de particules, centrée sur le joueur, en mètres.
const MOTE_BOX_M: f32 = 11.0;

/// Ambiance affichée (en retard sur celle du lieu).
#[derive(Resource, Debug, Default)]
pub struct CurrentMood(Option<Mood>);

/// Particule : position dans la boîte, phase de son errance, rang dans [0, 1).
#[derive(Component, Debug)]
struct Mote {
    base: Vec3,
    phase: f32,
    rank: f32,
}

#[derive(Resource, Debug)]
struct MoteMaterial(Handle<StandardMaterial>);

pub struct MoodPlugin;

impl Plugin for MoodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentMood>()
            .add_systems(
                OnEnter(Screen::InGame),
                spawn_motes.in_set(WorldSetup::Spawn),
            )
            .add_systems(
                Update,
                (follow_mood, move_motes)
                    .chain()
                    .after(DaylightSet)
                    .run_if(in_state(Screen::InGame)),
            )
            .add_systems(OnExit(Screen::InGame), forget_mood);
    }
}

/// Une nouvelle partie commence directement dans son ambiance, sans fondu.
fn forget_mood(mut current: ResMut<CurrentMood>) {
    current.0 = None;
}

fn color(v: Vec3) -> Color {
    Color::srgb(v.x, v.y, v.z)
}

/// Lumière d'ambiance la nuit : bleutée et douce (la lune et les lampes d'usine font le reste).
const NIGHT_AMBIENT: Vec3 = Vec3::new(0.42, 0.56, 1.0);
const NIGHT_AMBIENT_BRIGHTNESS: f32 = 480.0;
/// Brume de nuit (accordée à l'horizon du ciel), et brume au crépuscule (l'horizon rougeoie).
const NIGHT_HAZE: Vec3 = Vec3::new(0.04, 0.065, 0.13);
const DUSK_HAZE: Vec3 = Vec3::new(0.85, 0.58, 0.50);
/// Lumière d'ambiance en plus au crépuscule : le ciel éclaire encore le sol.
const TWILIGHT_AMBIENT: f32 = 3500.0;

/// Couleur de la brume du lieu à l'heure qu'il est.
fn haze_at(day: Vec3, daylight: &Daylight) -> Vec3 {
    let base = day.lerp(NIGHT_HAZE, daylight.night);
    base.lerp(
        DUSK_HAZE * (1.0 - 0.8 * daylight.night),
        daylight.twilight * 0.3,
    )
}

/// Applique l'ambiance du lieu et l'heure à la caméra, au soleil et à la lumière
/// d'ambiance.
fn follow_mood(
    time: Res<Time>,
    terrain: Res<Terrain>,
    daylight: Res<Daylight>,
    mut current: ResMut<CurrentMood>,
    mut applied: Local<Option<Daylight>>,
    camera: Single<(&Transform, &mut DistanceFog, &mut ColorGrading), With<Player>>,
    mut suns: Query<&mut DirectionalLight, With<Sun>>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    let (transform, mut fog, mut grading) = camera.into_inner();
    let p = transform.translation;
    let target = Mood::at(terrain.0.biome_weights(p.x, p.z));
    let same_hour = *applied == Some(*daylight);
    let mood = match current.0 {
        // Déjà en place : rien à réécrire (surtout dans un monde sans biomes).
        Some(shown) if shown == target && same_hour => return,
        Some(shown) if shown == target => shown,
        Some(shown) => {
            let next = shown.lerp(&target, 1.0 - (-time.delta_secs() / FADE_S * 3.0).exp());
            if next == shown { target } else { next }
        }
        None => target,
    };
    current.0 = Some(mood);
    *applied = Some(*daylight);
    let night = daylight.night;

    grading.global.temperature = mood.temperature;
    grading.global.tint = mood.tint;
    // La nuit, les couleurs se ternissent un peu.
    grading.global.post_saturation = mood.saturation * (1.0 - 0.35 * night);
    for section in grading.all_sections_mut() {
        section.contrast = mood.contrast;
    }
    if mood == NEUTRAL && daylight.is_full_day() {
        // Exactement la brume d'avant les biomes.
        *fog = sky::haze();
    } else {
        let haze = haze_at(mood.haze, &daylight);
        fog.color = color(haze);
        fog.directional_light_color = color(mood.sun_haze).with_alpha(0.5 * (1.0 - night));
        // Absorption un peu plus marquée que la couleur diffusée, comme dans `sky.rs`.
        fog.falloff = FogFalloff::from_visibility_colors(
            mood.visibility_m,
            color(haze * 0.45),
            color((haze * 1.06).min(Vec3::ONE)),
        );
    }
    for mut sun in &mut suns {
        sun.color = color(mood.sun);
    }
    ambient.color = color(mood.ambient.lerp(NIGHT_AMBIENT, night));
    ambient.brightness = mood.ambient_brightness
        + (NIGHT_AMBIENT_BRIGHTNESS - mood.ambient_brightness) * night
        + TWILIGHT_AMBIENT * daylight.twilight * (1.0 - night);
}

fn spawn_motes(
    mut commands: Commands,
    terrain: Res<Terrain>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 1.0,
        ..default()
    });
    commands.insert_resource(MoteMaterial(material.clone()));
    if !terrain.0.config().biomes {
        return;
    }
    let mesh = meshes.add(Sphere::new(1.0).mesh().ico(0).expect("icosphère valide"));
    let mut rng = SplitMix64::new(0x3077_E500);
    let mut next = || rng.next_f64() as f32;
    for k in 0..MOTES {
        commands.spawn((
            Name::new("Particule"),
            Mote {
                base: Vec3::new(next(), next(), next()) * 2.0 * MOTE_BOX_M,
                phase: next() * std::f32::consts::TAU,
                rank: k as f32 / MOTES as f32,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_scale(Vec3::ZERO),
            NotShadowCaster,
        ));
    }
}

/// Fait dériver les particules dans une boîte qui suit le joueur : une particule sortie
/// d'un côté rentre de l'autre, donc elles restent fixes dans le monde quand il avance.
#[allow(clippy::too_many_arguments)]
fn move_motes(
    time: Res<Time>,
    terrain: Res<Terrain>,
    daylight: Res<Daylight>,
    current: Res<CurrentMood>,
    player: Single<&Transform, (With<Player>, Without<Mote>)>,
    material: Res<MoteMaterial>,
    mut shown: Local<Option<(Vec3, f32)>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut motes: Query<(&mut Transform, &mut Mote)>,
) {
    let Some(mood) = current.0 else { return };
    if motes.is_empty() {
        return;
    }
    let night = daylight.night;
    let is_snow = mood.mote_fall > 0.3;
    // La nuit (hors neige), les particules deviennent des lucioles dorées plus visibles.
    let mote_color = if is_snow {
        mood.mote
    } else {
        mood.mote.lerp(Vec3::new(1.0, 0.88, 0.36), night * 0.75)
    };
    let mote_glow = if is_snow {
        mood.mote_glow * (1.0 - 0.7 * night)
    } else {
        // L'exposition nocturne amplifie déjà l'émission : un éclat modéré suffit.
        mood.mote_glow.max(0.65 * night) * (1.0 - 0.45 * night)
    };
    let mote_share = if is_snow {
        mood.mote_share
    } else {
        mood.mote_share.max(0.75 * night)
    };
    let wanted = (mote_color, mote_glow);
    if shown.is_none_or(|(c, g)| c.distance(wanted.0) + (g - wanted.1).abs() > 0.01)
        && let Some(mut m) = materials.get_mut(&material.0)
    {
        m.base_color = color(mote_color);
        m.emissive = color(mote_color).to_linear() * mote_glow * GLOW * 8.0;
        *shown = Some(wanted);
    }
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    let center = player.translation;
    for (mut transform, mut mote) in &mut motes {
        mote.base.y -= mood.mote_fall * dt;
        let wander = Vec3::new(
            (t * 0.31 + mote.phase).sin() * 0.9,
            (t * 0.43 + mote.phase * 1.7).sin() * 0.45,
            (t * 0.27 + mote.phase * 2.3).cos() * 0.9,
        );
        let p = center
            + (mote.base + wander - center + Vec3::splat(MOTE_BOX_M))
                .map(|v| v.rem_euclid(2.0 * MOTE_BOX_M))
            - Vec3::splat(MOTE_BOX_M);
        // Ni sous terre, ni collée à la caméra ; fondu au bord de la boîte.
        let above = p.y - terrain.0.height_at(p.x, p.z).max(0.0);
        let d = p.distance(center);
        let fade = ((MOTE_BOX_M - d) / 3.0).clamp(0.0, 1.0) * ((d - 0.8) / 1.2).clamp(0.0, 1.0);
        // Les lucioles et le pollen restent près du sol ; la neige tombe de plus haut.
        let low = if is_snow { 12.0 } else { 4.5 };
        let visible = mote.rank < mote_share && above > 0.1 && above < low;
        // Scintillement lent.
        let twinkle = 0.7 + 0.3 * (t * 1.3 + mote.phase * 5.0).sin();
        let size = if visible {
            mood.mote_size * fade * twinkle
        } else {
            0.0
        };
        transform.translation = p;
        transform.scale = Vec3::splat(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_without_biomes_keep_the_original_mood() {
        assert_eq!(Mood::at(None), NEUTRAL);
    }

    #[test]
    fn moods_blend_with_the_weights() {
        let pure = Mood::at(Some(BiomeWeights([0.0, 1.0, 0.0, 0.0, 0.0])));
        assert_eq!(pure, biome_mood(Biome::Forest));
        let half = Mood::at(Some(BiomeWeights([0.5, 0.0, 0.0, 0.5, 0.0])));
        let (a, b) = (biome_mood(Biome::Meadow), biome_mood(Biome::Marsh));
        assert!((half.visibility_m - (a.visibility_m + b.visibility_m) / 2.0).abs() < 0.1);
    }

    /// Chaque biome est plus chaud que l'ambiance d'origine.
    #[test]
    fn every_biome_is_warm() {
        for biome in Biome::ALL {
            let mood = biome_mood(biome);
            assert!(mood.temperature > 0.0, "{}", biome.name());
            assert!(mood.sun.x > mood.sun.z && mood.ambient.x > mood.ambient.z);
            assert!((0.0..=1.0).contains(&mood.mote_share));
        }
    }
}
