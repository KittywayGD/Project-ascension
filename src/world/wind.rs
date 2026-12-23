//! Vent global cohérent entre le feuillage proche et les nuages en altitude.
//!
//! Purement visuel : les racines, troncs et collisions ne bougent jamais ; seule
//! l'orientation du feuillage dans un rayon proche du joueur oscille doucement sous
//! l'effet d'une onde de vent directionnelle avec rafales.

use bevy::prelude::*;

use crate::player::Player;

/// Direction horizontale normalisée du vent (utilisée par le feuillage et les nuages).
pub const WIND_DIR: Vec2 = Vec2::new(0.819_152, 0.573_576);
/// Rayon autour du joueur dans lequel on anime le feuillage (au-delà, immobile).
const SWAY_RADIUS_M: f32 = 75.0;

/// Couronne / feuillage sensible au vent : pivote autour de son point d'attache.
#[derive(Component, Debug, Clone, Copy)]
pub struct FoliageSway {
    /// Position monde de la plante (pour la propagation cohérente de l'onde).
    pub world_xz: Vec2,
    /// Amplitude angulaire maximale en radians (plus forte pour saules/roseaux).
    pub amplitude: f32,
    /// Déphasage individuel léger pour casser le synchronisme artificiel.
    pub phase: f32,
    /// Rotation de repos de la couronne (avant vent).
    pub base_rotation: Quat,
}

/// Évalue l'inclinaison du vent à `(x, z)` et à l'instant `t` (en secondes) :
/// retourne `(angle_principal, angle_transverse)` dans `[-1, +1]`.
pub fn sample_wind(world_xz: Vec2, time_s: f32, phase: f32) -> (f32, f32) {
    let along = world_xz.dot(WIND_DIR);
    // Onde principale + rafale lente modulée + frémissement secondaire.
    let gust = 0.65 + 0.35 * (time_s * 0.42 - along * 0.025).sin();
    let main = (time_s * 1.45 - along * 0.14 + phase).sin() * gust;
    let cross = (time_s * 2.15 - along * 0.09 + phase * 1.7).cos() * 0.35 * gust;
    (main, cross)
}

/// Anime les couronnes proches du joueur (quelques dizaines d'entités au plus).
pub(super) fn animate_foliage(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    mut crowns: Query<(&FoliageSway, &mut Transform), Without<Player>>,
) {
    let t = time.elapsed_secs();
    let p = Vec2::new(player.translation.x, player.translation.z);
    let max_d2 = SWAY_RADIUS_M * SWAY_RADIUS_M;
    // Axe perpendiculaire à la direction du vent pour incliner dans le sens du flux.
    let tilt_axis = Vec3::new(-WIND_DIR.y, 0.0, WIND_DIR.x);
    let roll_axis = Vec3::new(WIND_DIR.x, 0.0, WIND_DIR.y);

    for (sway, mut transform) in &mut crowns {
        let d2 = sway.world_xz.distance_squared(p);
        if d2 > max_d2 {
            if transform.rotation != sway.base_rotation {
                transform.rotation = sway.base_rotation;
            }
            continue;
        }
        // Atténuation douce aux abords de `SWAY_RADIUS_M` (pas de saut d'arrêt).
        let fade = 1.0 - (d2 / max_d2).powi(2);
        let (main, cross) = sample_wind(sway.world_xz, t, sway.phase);
        let a = sway.amplitude * fade;
        let wind_rot = Quat::from_axis_angle(tilt_axis, main * a)
            * Quat::from_axis_angle(roll_axis, cross * a);
        transform.rotation = wind_rot * sway.base_rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_direction_is_unit_length_and_sample_is_bounded() {
        assert!((WIND_DIR.length() - 1.0).abs() < 1e-4);
        for step in 0..50 {
            let t = step as f32 * 0.37;
            let (m, c) = sample_wind(Vec2::new(12.0, -34.0), t, 1.2);
            assert!(m.abs() <= 1.01 && c.abs() <= 0.40);
        }
    }
}
