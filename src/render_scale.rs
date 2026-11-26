//! Résolution de la vue 3D (réglage « Résolution de la vue 3D »).
//!
//! Le jeu est limité par la carte graphique, et le coût suit le nombre de pixels : sur un
//! écran Retina, rendre la 3D à 75 % ou 50 % de la fenêtre est le levier le plus efficace.
//! En dessous de 100 %, la caméra du joueur dessine dans une image plus petite, qu'une
//! caméra d'interface étire sur toute la fenêtre ; l'interface, dessinée par-dessus à la
//! pleine résolution, reste nette. À 100 %, la caméra dessine directement dans la fenêtre.

use bevy::camera::{RenderTarget, visibility::RenderLayers};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::{PrimaryWindow, WindowRef};

use crate::game::Screen;
use crate::player::Player;
use crate::settings::Settings;

pub struct RenderScalePlugin;

impl Plugin for RenderScalePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Canvas>()
            .add_systems(PostUpdate, apply_render_scale);
    }
}

/// Image dans laquelle la vue 3D est rendue quand la résolution est réduite.
#[derive(Resource, Debug, Default)]
struct Canvas {
    image: Option<Handle<Image>>,
    size: UVec2,
}

/// Caméra qui affiche l'image réduite et dessine l'interface par-dessus.
#[derive(Component)]
struct CanvasCamera;

/// Nœud d'interface plein écran qui montre l'image réduite, derrière tout le reste.
#[derive(Component)]
struct CanvasNode;

/// Couche de rendu vide pour la caméra d'interface : elle ne dessine aucun objet 3D.
const CANVAS_LAYER: usize = 31;

/// Taille de l'image de rendu pour une fenêtre et un pourcentage (au moins 1 × 1).
fn canvas_size(window: UVec2, scale_pct: u32) -> Option<UVec2> {
    if scale_pct >= 100 {
        return None;
    }
    let scale = scale_pct as f32 / 100.0;
    Some(
        (window.as_vec2() * scale)
            .round()
            .as_uvec2()
            .max(UVec2::ONE),
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_render_scale(
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    player: Query<(Entity, &RenderTarget), With<Player>>,
    canvas_cameras: Query<Entity, With<CanvasCamera>>,
    mut canvas_nodes: Query<(Entity, &mut ImageNode), With<CanvasNode>>,
    mut canvas: ResMut<Canvas>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let window_size = UVec2::new(window.physical_width(), window.physical_height());
    let wanted = player
        .single()
        .ok()
        .and_then(|_| canvas_size(window_size, settings.render_scale_pct));

    let Some(size) = wanted else {
        // Pleine résolution (ou pas de partie en cours) : rendu direct dans la fenêtre.
        if let Ok((camera, target)) = player.single()
            && !matches!(target, RenderTarget::Window(WindowRef::Primary))
        {
            commands
                .entity(camera)
                .insert(RenderTarget::Window(WindowRef::Primary));
        }
        for entity in canvas_cameras
            .iter()
            .chain(canvas_nodes.iter().map(|(e, _)| e))
        {
            commands.entity(entity).despawn();
        }
        if let Some(image) = canvas.image.take() {
            images.remove(&image);
        }
        canvas.size = UVec2::ZERO;
        return;
    };
    let Ok((camera, target)) = player.single() else {
        return;
    };

    if canvas.image.is_none() || canvas.size != size {
        let image = images.add(Image::new_target_texture(
            size.x,
            size.y,
            TextureFormat::Bgra8UnormSrgb,
            None,
        ));
        if let Some(old) = canvas.image.replace(image) {
            images.remove(&old);
        }
        canvas.size = size;
    }
    let image = canvas.image.clone().expect("image de rendu créée");

    if target.as_image() != Some(&image) {
        commands
            .entity(camera)
            .insert(RenderTarget::Image(image.clone().into()));
    }
    if canvas_cameras.is_empty() {
        commands.spawn((
            Name::new("Caméra d'affichage (résolution réduite)"),
            Camera2d,
            Camera {
                order: 1,
                ..default()
            },
            // L'image arrive déjà tonemappée par la caméra 3D.
            Tonemapping::None,
            Msaa::Off,
            IsDefaultUiCamera,
            RenderLayers::layer(CANVAS_LAYER),
            CanvasCamera,
            DespawnOnExit(Screen::InGame),
        ));
    }
    match canvas_nodes.single_mut() {
        Ok((_, mut node)) => {
            if node.image != image {
                node.image = image;
            }
        }
        Err(_) => {
            commands.spawn((
                Name::new("Vue 3D (résolution réduite)"),
                ImageNode::new(image),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                GlobalZIndex(i32::MIN),
                Pickable::IGNORE,
                CanvasNode,
                DespawnOnExit(Screen::InGame),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_follows_window_and_scale() {
        let window = UVec2::new(2560, 1440);
        assert_eq!(canvas_size(window, 100), None);
        assert_eq!(canvas_size(window, 50), Some(UVec2::new(1280, 720)));
        assert_eq!(canvas_size(window, 75), Some(UVec2::new(1920, 1080)));
        assert_eq!(canvas_size(UVec2::ZERO, 50), Some(UVec2::ONE));
    }
}
