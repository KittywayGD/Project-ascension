//! Ciel et éclairage : atmosphère physique, soleil, exposition, bloom et brume.
//!
//! L'éclairage est **physique** : soleil à l'éclairement réel (~130 000 lux) et caméra
//! exposée en conséquence. Conséquence pour les matériaux : une émission (voyant, four)
//! doit être multipliée par [`GLOW`] pour rester visible en plein jour.

use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::light_consts::lux;
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder, SunDisk};
use bevy::pbr::{AtmosphereSettings, DistanceFog, FogFalloff};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use super::daynight::{Daylight, Sun};
use crate::game::Persistent;

/// Exposition de la caméra (EV100). Plus haut = image plus sombre.
pub const EXPOSURE_EV100: f32 = 13.0;

/// Facteur appliqué aux émissions des matériaux pour qu'elles ressortent sous
/// l'exposition « plein soleil » (et déclenchent le bloom).
pub const GLOW: f32 = 12.0;

/// Couleur de la brume lointaine, proche du bas du ciel.
pub const HAZE_COLOR: Color = Color::srgb(0.72, 0.80, 0.90);

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        // Le ciel est dessiné par l'atmosphère ; le fond ne se voit qu'en cas de souci.
        app.insert_resource(ClearColor(HAZE_COLOR))
            // L'ambiance vient du ciel (`AtmosphereEnvironmentMapLight`) : on garde juste
            // un léger plancher pour que les faces à l'ombre ne soient jamais noires.
            .insert_resource(GlobalAmbientLight {
                color: Color::WHITE,
                brightness: 1500.0,
                ..default()
            })
            .add_systems(Startup, (spawn_atmosphere, spawn_sun));
    }
}

/// Réglages de rendu de la caméra du joueur (HDR, ciel, exposition, bloom, brume).
pub fn camera_rendering() -> impl Bundle {
    (
        AtmosphereSettings::default(),
        AtmosphereEnvironmentMapLight::default(),
        Exposure {
            ev100: EXPOSURE_EV100,
        },
        Tonemapping::TonyMcMapface,
        camera_bloom(),
        // Brume légère qui donne de la profondeur ; l'atmosphère fait le reste au loin.
        haze(),
    )
}

/// Brume d'origine (mondes sans biomes).
pub fn haze() -> DistanceFog {
    DistanceFog {
        color: HAZE_COLOR,
        directional_light_color: Color::srgba(1.0, 0.92, 0.75, 0.5),
        directional_light_exponent: 24.0,
        falloff: FogFalloff::from_visibility_colors(
            2600.0,
            Color::srgb(0.30, 0.35, 0.42),
            Color::srgb(0.85, 0.88, 0.92),
        ),
    }
}

/// Bloom discret : fait briller voyants, four et modules sans baver (désactivable).
pub fn camera_bloom() -> Bloom {
    Bloom {
        intensity: 0.12,
        ..Bloom::NATURAL
    }
}

fn spawn_atmosphere(mut commands: Commands, mut mediums: ResMut<Assets<ScatteringMedium>>) {
    let earth = mediums.add(ScatteringMedium::earth(256, 256));
    commands.spawn((
        Name::new("Atmosphère"),
        Atmosphere::earth(earth),
        Persistent,
    ));
}

/// Direction **vers** un astre, à partir de sa hauteur au-dessus de l'horizon et de son
/// azimut (0° = nord, -Z ; 90° = est, +X), en degrés.
pub fn direction_to(elevation_deg: f32, azimuth_deg: f32) -> Vec3 {
    let elevation = elevation_deg.to_radians();
    let azimuth = azimuth_deg.to_radians();
    Vec3::new(
        azimuth.sin() * elevation.cos(),
        elevation.sin(),
        -azimuth.cos() * elevation.cos(),
    )
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Soleil"),
        Sun,
        Persistent,
        DirectionalLight {
            illuminance: lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            ..default()
        },
        SunDisk::EARTH,
        // Ombres nettes près du joueur, jusqu'à la distance d'affichage des bâtiments.
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            first_cascade_far_bound: 12.0,
            maximum_distance: 220.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(-Daylight::default().to_sun, Vec3::Y),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_follow_the_compass() {
        let near = |a: Vec3, b: Vec3| a.distance(b) < 1e-5;
        assert!(near(direction_to(0.0, 0.0), Vec3::NEG_Z));
        assert!(near(direction_to(0.0, 90.0), Vec3::X));
        assert!(near(direction_to(0.0, 180.0), Vec3::Z));
        assert!(near(direction_to(90.0, 123.0), Vec3::Y));
        assert!((direction_to(35.0, 211.0).length() - 1.0).abs() < 1e-5);
    }
}
