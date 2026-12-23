//! Mode caméra propre (F1) pour filmer : masque le HUD de jeu et lisse la caméra.
//!
//! Le HUD est l'ensemble des nœuds marqués [`HudRoot`] ; on les masque par `Node.display`
//! (et non `Visibility`, que plusieurs systèmes pilotent déjà). L'overlay debug (F3) en fait
//! partie (F3 reste son interrupteur) ; les menus et la console restent hors de ce mode. Le lissage du regard et de l'inertie en vol
//! est appliqué par `player`, qui lit [`Cinema`].

use bevy::prelude::*;

use crate::app::PlayState;
use crate::game::{Screen, reset};

/// Mode caméra propre actif.
#[derive(Resource, Debug, Default)]
pub struct Cinema(pub bool);

/// Racine d'un élément de HUD affiché en jeu (réticule, objectif, aide, notifications…).
#[derive(Component)]
pub struct HudRoot;

pub struct CinemaPlugin;

impl Plugin for CinemaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cinema>()
            .add_systems(OnExit(Screen::InGame), reset::<Cinema>)
            .add_systems(
                Update,
                (
                    toggle.run_if(in_state(PlayState::Running)),
                    apply.run_if(resource_changed::<Cinema>),
                )
                    .chain(),
            );
    }
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut cinema: ResMut<Cinema>) {
    if keys.just_pressed(KeyCode::F1) {
        cinema.0 = !cinema.0;
    }
}

fn apply(cinema: Res<Cinema>, mut hud: Query<&mut Node, With<HudRoot>>) {
    let display = if cinema.0 {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut hud {
        node.display = display;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<PlayState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Cinema>()
            .add_systems(
                Update,
                (toggle, apply.run_if(resource_changed::<Cinema>)).chain(),
            );
        app
    }

    fn press_f1(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::F1);
        keys.clear();
        keys.press(KeyCode::F1);
        app.update();
    }

    #[test]
    fn f1_hides_then_restores_the_hud() {
        let mut app = app();
        let hud = app.world_mut().spawn((HudRoot, Node::default())).id();
        let other = app.world_mut().spawn(Node::default()).id();
        let display = |app: &App, e| app.world().get::<Node>(e).unwrap().display;

        press_f1(&mut app);
        assert_eq!(display(&app, hud), Display::None);
        assert_eq!(display(&app, other), Display::Flex);

        press_f1(&mut app);
        assert_eq!(display(&app, hud), Display::Flex);
    }
}
