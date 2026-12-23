//! Nuages mobiles semi-stylisés en altitude : dérivent dans le sens du vent ([`WIND_DIR`]),
//! bouclent discrètement autour du joueur et suivent la teinte du cycle jour/nuit.
//!
//! Purement visuel (`NotShadowCaster`, ~42 entités partageant 3 maillages et 1 matériau).

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::daynight::{Daylight, DaylightSet};
use super::noise::SplitMix64;
use super::wind::WIND_DIR;
use crate::game::{Screen, WorldSetup};
use crate::player::Player;

/// Nombre de formations nuageuses réparties autour du joueur.
const CLOUD_COUNT: usize = 42;
/// Demi-largeur de la zone de bouclage autour du joueur (soit un carré de 8,4 km).
const FIELD_HALF_M: f32 = 4_200.0;
/// Vitesse de dérive horizontale dans le sens du vent (m/s).
const DRIFT_SPEED_MPS: f32 = 4.5;

#[derive(Component, Debug)]
struct Cloud {
    /// Position de base dans le carré `[-FIELD_HALF_M, +FIELD_HALF_M]`.
    origin: Vec2,
    altitude: f32,
}

#[derive(Resource, Debug)]
struct CloudMaterial(Handle<StandardMaterial>);

pub struct CloudsPlugin;

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(Screen::InGame),
            spawn_clouds.in_set(WorldSetup::Spawn),
        )
        .add_systems(
            Update,
            (drift_clouds, tint_clouds)
                .after(DaylightSet)
                .run_if(in_state(Screen::InGame)),
        );
    }
}

/// Construit une forme de cumulus stylisé (base aplatie, lobes gonflés au sommet).
fn cloud_mesh(variant: usize) -> Mesh {
    let lobes: &[([f32; 3], [f32; 3])] = match variant {
        0 => &[
            ([0.0, 2.0, 0.0], [28.0, 11.0, 18.0]),
            ([-22.0, 0.0, 5.0], [18.0, 8.0, 14.0]),
            ([21.0, -0.5, -4.0], [19.0, 8.5, 14.0]),
            ([4.0, 6.0, 2.0], [16.0, 9.0, 13.0]),
        ],
        1 => &[
            ([0.0, 1.5, 0.0], [34.0, 10.0, 16.0]),
            ([-24.0, 0.5, -3.0], [20.0, 7.5, 13.0]),
            ([26.0, 0.0, 4.0], [22.0, 8.0, 15.0]),
            ([-6.0, 5.5, 1.0], [18.0, 8.0, 12.0]),
            ([12.0, 4.5, -2.0], [15.0, 7.5, 11.0]),
        ],
        _ => &[
            ([0.0, 2.0, 0.0], [24.0, 12.0, 22.0]),
            ([-16.0, -0.5, 10.0], [16.0, 7.5, 14.0]),
            ([18.0, 0.0, -8.0], [17.0, 8.0, 15.0]),
            ([0.0, 7.0, -2.0], [14.0, 8.5, 13.0]),
        ],
    };
    let mut whole: Option<Mesh> = None;
    for &(pos, scale) in lobes {
        let part = Sphere::new(1.0)
            .mesh()
            .ico(1)
            .expect("icosphère nuage valide")
            .transformed_by(
                Transform::from_translation(Vec3::from_array(pos))
                    .with_scale(Vec3::from_array(scale)),
            );
        match &mut whole {
            None => whole = Some(part),
            Some(m) => {
                m.merge(&part).expect("lobes compatibles");
            }
        }
    }
    let mesh = whole
        .expect("au moins un lobe")
        .with_duplicated_vertices()
        .with_computed_flat_normals();
    // Base légèrement ombrée, sommet lumineux (comme les nuages éclairés par le ciel).
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh;
    };
    let (lo, hi) = positions
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    let span = (hi - lo).max(1.0);
    let colors: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let t = ((p[1] - lo) / span).clamp(0.0, 1.0);
            let shade = 0.78 + 0.22 * t;
            [shade, shade, (shade + 0.02).min(1.0), 1.0]
        })
        .collect();
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

fn spawn_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let variants = [
        meshes.add(cloud_mesh(0)),
        meshes.add(cloud_mesh(1)),
        meshes.add(cloud_mesh(2)),
    ];
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.96, 0.98, 0.88),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        reflectance: 0.05,
        ..default()
    });
    commands.insert_resource(CloudMaterial(mat.clone()));

    let mut rng = SplitMix64::new(0xC10D_5EED_2026);
    for i in 0..CLOUD_COUNT {
        let ox = (rng.next_f64() as f32 * 2.0 - 1.0) * FIELD_HALF_M;
        let oz = (rng.next_f64() as f32 * 2.0 - 1.0) * FIELD_HALF_M;
        let altitude = 310.0 + rng.next_f64() as f32 * 105.0;
        let scale = 1.6 + rng.next_f64() as f32 * 1.9;
        let yaw = rng.next_f64() as f32 * std::f32::consts::TAU;
        commands.spawn((
            Name::new(format!("Nuage #{i}")),
            Cloud {
                origin: Vec2::new(ox, oz),
                altitude,
            },
            Mesh3d(variants[i % variants.len()].clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(ox, altitude, oz)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::new(scale, scale * 0.72, scale)),
            NotShadowCaster,
        ));
    }
}

/// Enroule une coordonnée dans `[-half, +half]` autour du centre.
fn wrap_around(pos: f32, center: f32, half: f32) -> f32 {
    let span = half * 2.0;
    let rel = (pos - center + half).rem_euclid(span) - half;
    center + rel
}

fn drift_clouds(
    time: Res<Time>,
    player: Single<&Transform, With<Player>>,
    mut clouds: Query<(&Cloud, &mut Transform), Without<Player>>,
) {
    let drift = WIND_DIR * (time.elapsed_secs() * DRIFT_SPEED_MPS);
    let p = player.translation;
    for (cloud, mut transform) in &mut clouds {
        let raw = cloud.origin + drift;
        transform.translation = Vec3::new(
            wrap_around(raw.x, p.x, FIELD_HALF_M),
            cloud.altitude,
            wrap_around(raw.y, p.z, FIELD_HALF_M),
        );
    }
}

/// Teinte les nuages selon l'heure du jour : blancs au zénith, dorés/rosés au crépuscule,
/// ardoise sombre la nuit.
fn tint_clouds(
    daylight: Res<Daylight>,
    handle: Option<Res<CloudMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(handle) = handle else { return };
    let Some(mut mat) = materials.get_mut(&handle.0) else {
        return;
    };
    let day = Vec3::new(0.96, 0.97, 0.99);
    let dusk = Vec3::new(0.98, 0.70, 0.54);
    let night = Vec3::new(0.14, 0.17, 0.24);
    let c = day
        .lerp(night, daylight.night)
        .lerp(dusk, daylight.twilight * 0.75);
    mat.base_color = Color::srgba(c.x, c.y, c.z, 0.86);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_wrapping_stays_within_field_around_player() {
        for raw in [-12_345.0, -500.0, 0.0, 9_876.0] {
            let w = wrap_around(raw, 1200.0, FIELD_HALF_M);
            assert!(
                (w - 1200.0).abs() <= FIELD_HALF_M + 1e-3,
                "hors zone : {w}"
            );
        }
    }
}
