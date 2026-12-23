//! Visite guidée (F2) de l'usine vitrine, pour les vidéos : la caméra du joueur suit un
//! rail (survol, travelling le long de la chaîne, approche de la porte des étoiles) et
//! lance la séquence de la porte au bon moment, pour tout filmer en une prise. F2 de
//! nouveau l'interrompt ; la souris et le clavier sont ignorés pendant la visite.
//!
//! Le rail ne sert que pour `--showcase` (il lui faut l'usine et la porte). Les
//! positions sont relatives à la plateforme et à la porte, donc valables sur toute seed.

use bevy::prelude::*;

use crate::app::PlayState;
use crate::building::ShowcaseView;
use crate::cinema::Cinema;
use crate::game::{Screen, reset};
use crate::player::{MoveMode, Player};
use crate::showcase::GateSite;
use crate::stargate::{CENTER_Y, GateClock, GateSiteRes};
use crate::world::Terrain;

/// Instant de la visite où la porte lance sa séquence.
pub const GATE_AT_S: f32 = 46.0;
/// Hauteur minimale de la caméra au-dessus du relief.
const MIN_CLEARANCE_M: f32 = 2.5;
/// Le plus long pas de temps pris en compte : un à-coup ne fait pas sauter la caméra.
const MAX_STEP_S: f32 = 0.1;

/// Une pose du rail : à l'instant `t`, la caméra est en `eye` et regarde `target`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub t: f32,
    pub eye: Vec3,
    pub target: Vec3,
}

/// Suite de poses, interpolée par des courbes de Hermite (tangentes de Catmull-Rom,
/// nulles aux deux bouts : départ et arrivée en douceur).
#[derive(Debug, Clone, PartialEq)]
pub struct Rail {
    keys: Vec<Key>,
}

impl Rail {
    /// Les instants doivent être strictement croissants, et il faut au moins deux poses.
    pub fn new(keys: Vec<Key>) -> Self {
        assert!(keys.len() >= 2, "un rail a au moins deux poses");
        assert!(
            keys.windows(2).all(|w| w[0].t < w[1].t),
            "instants croissants"
        );
        Self { keys }
    }

    pub fn duration(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.t)
    }

    /// Position de la caméra et point visé à l'instant `t` (borné à la durée du rail).
    pub fn pose(&self, t: f32) -> (Vec3, Vec3) {
        let t = t.clamp(self.keys[0].t, self.duration());
        let segment = self
            .keys
            .windows(2)
            .position(|w| t <= w[1].t)
            .unwrap_or(self.keys.len() - 2);
        let eye = |k: &Key| k.eye;
        let target = |k: &Key| k.target;
        (
            self.hermite(segment, t, eye),
            self.hermite(segment, t, target),
        )
    }

    fn hermite(&self, segment: usize, t: f32, value: impl Fn(&Key) -> Vec3) -> Vec3 {
        let keys = &self.keys;
        let (a, b) = (&keys[segment], &keys[segment + 1]);
        // Tangente en une pose : pente entre ses deux voisines ; nulle aux extrémités.
        let tangent = |i: usize| {
            if i == 0 || i == keys.len() - 1 {
                Vec3::ZERO
            } else {
                (value(&keys[i + 1]) - value(&keys[i - 1])) / (keys[i + 1].t - keys[i - 1].t)
            }
        };
        let h = b.t - a.t;
        let s = (t - a.t) / h;
        let (s2, s3) = (s * s, s * s * s);
        value(a) * (2.0 * s3 - 3.0 * s2 + 1.0)
            + tangent(segment) * h * (s3 - 2.0 * s2 + s)
            + value(b) * (-2.0 * s3 + 3.0 * s2)
            + tangent(segment + 1) * h * (s3 - s2)
    }
}

/// Rail de la visite de l'usine vitrine et instant où lancer la porte. `start` est la
/// pose de départ (la caméra actuelle), `center` le centre de la plateforme, `eye_hint` le
/// point de vue d'ensemble (il donne le côté d'où filmer).
pub fn showcase_rail(
    start: (Vec3, Vec3),
    center: Vec3,
    eye_hint: Vec3,
    gate: GateSite,
) -> (Rail, f32) {
    // `u` : sens du flux, de l'entrée de l'usine vers la porte.
    let u = -gate.forward;
    let mut side = Vec3::Y.cross(u);
    if side.dot(eye_hint - center) < 0.0 {
        side = -side;
    }
    let up = Vec3::Y;
    let ring = gate.base + up * CENTER_Y;
    let key = |t: f32, eye: Vec3, target: Vec3| Key { t, eye, target };
    let keys = vec![
        key(0.0, start.0, start.1),
        // Survol d'ensemble par l'arrière, puis descente vers les entrées.
        key(
            6.0,
            center - u * 72.0 + side * 40.0 + up * 42.0,
            center - u * 20.0,
        ),
        key(
            16.0,
            center - u * 50.0 + side * 40.0 + up * 16.0,
            center - u * 22.0,
        ),
        // Travelling le long de la chaîne, côté `side`, regard vers le milieu.
        key(
            28.0,
            center - u * 15.0 + side * 38.0 + up * 11.0,
            center + u * 5.0 - side * 5.0,
        ),
        key(
            38.0,
            center + u * 20.0 + side * 38.0 + up * 10.0,
            center + u * 38.0 - side * 5.0,
        ),
        // Au bout de l'usine, le regard se lève vers la porte.
        key(48.0, center + u * 48.0 + side * 30.0 + up * 12.0, ring),
        // Approche de la porte, par son devant.
        key(
            58.0,
            gate.base + gate.forward * 40.0 + side * 18.0 + up * 9.0,
            ring,
        ),
        key(
            66.0,
            gate.base + gate.forward * 16.0 + side * 5.0 + up * 4.5,
            ring,
        ),
        key(74.0, ring + gate.forward * 6.5, ring),
    ];
    // La porte s'allume pendant le dernier regard vers elle (46 s) ; les verrous
    // s'enclenchent pendant l'approche et l'horizon s'ouvre vers 63 s, avant le face-à-face.
    (Rail::new(keys), GATE_AT_S)
}

/// Visite en cours.
#[derive(Resource, Debug, Default)]
struct Tour(Option<Run>);

#[derive(Debug)]
struct Run {
    t: f32,
    rail: Rail,
    gate_at: f32,
    gate_started: bool,
    /// Le mode caméra propre était-il actif avant la visite ?
    cinema_before: bool,
}

pub struct TourPlugin;

impl Plugin for TourPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tour>()
            .add_systems(OnExit(Screen::InGame), reset::<Tour>)
            .add_systems(Update, toggle.run_if(in_state(PlayState::Running)))
            .add_systems(
                PostUpdate,
                drive
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(Screen::InGame))
                    .run_if(in_state(PlayState::Running)),
            );
    }
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut tour: ResMut<Tour>,
    mut cinema: ResMut<Cinema>,
    showcase: Res<ShowcaseView>,
    gate: Res<GateSiteRes>,
    camera: Single<&Transform, With<Player>>,
) {
    if !keys.just_pressed(KeyCode::F2) {
        return;
    }
    if let Some(run) = tour.0.take() {
        cinema.0 = run.cinema_before;
        info!("Visite interrompue");
        return;
    }
    let (Some((eye, center)), Some(site)) = (showcase.0, gate.0) else {
        warn!("Visite guidée : il faut lancer le jeu avec --seed 42 --showcase");
        return;
    };
    let transform = *camera;
    let start = (
        transform.translation,
        transform.translation + transform.forward() * 30.0,
    );
    let (rail, gate_at) = showcase_rail(start, center, eye, site);
    info!(
        "Visite guidée : {:.0} s, F2 pour l'interrompre",
        rail.duration()
    );
    tour.0 = Some(Run {
        t: 0.0,
        rail,
        gate_at,
        gate_started: false,
        cinema_before: cinema.0,
    });
    cinema.0 = true;
}

fn drive(
    time: Res<Time>,
    terrain: Res<Terrain>,
    mut tour: ResMut<Tour>,
    mut clock: ResMut<GateClock>,
    player: Single<(&mut Transform, &mut Player)>,
) {
    let Some(run) = &mut tour.0 else { return };
    run.t += time.delta_secs().min(MAX_STEP_S);
    if !run.gate_started && run.t >= run.gate_at {
        run.gate_started = true;
        clock.start();
    }
    let (mut eye, target) = run.rail.pose(run.t);
    let ground = terrain.0.height_at(eye.x, eye.z).max(0.0);
    eye.y = eye.y.max(ground + MIN_CLEARANCE_M);

    let (mut transform, mut player) = player.into_inner();
    *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    // Le regard visé suit la caméra : à la fin, le joueur reprend sans saut.
    let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
    player.yaw = yaw;
    player.pitch = pitch;
    player.mode = MoveMode::Fly;

    if run.t >= run.rail.duration() {
        // Fin naturelle : l'image reste propre (le HUD revient avec F1).
        tour.0 = None;
        info!("Visite terminée");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rail() -> Rail {
        Rail::new(vec![
            Key {
                t: 0.0,
                eye: Vec3::ZERO,
                target: Vec3::X,
            },
            Key {
                t: 2.0,
                eye: Vec3::new(10.0, 0.0, 0.0),
                target: Vec3::Y,
            },
            Key {
                t: 5.0,
                eye: Vec3::new(10.0, 10.0, 0.0),
                target: Vec3::Z,
            },
        ])
    }

    #[test]
    fn the_rail_passes_through_every_key() {
        let rail = rail();
        for key in &rail.keys {
            let (eye, target) = rail.pose(key.t);
            assert!(eye.distance(key.eye) < 1e-4, "{key:?}");
            assert!(target.distance(key.target) < 1e-4, "{key:?}");
        }
    }

    #[test]
    fn the_rail_starts_and_ends_at_rest() {
        let rail = rail();
        let eps = 1e-3;
        let speed = |t: f32| (rail.pose(t + eps).0 - rail.pose(t).0).length() / eps;
        assert!(speed(0.0) < 0.05, "départ en douceur");
        assert!(speed(rail.duration() - eps) < 0.05, "arrivée en douceur");
        // Hors bornes : on reste sur la première ou la dernière pose.
        assert_eq!(rail.pose(-3.0), rail.pose(0.0));
        assert_eq!(rail.pose(99.0), rail.pose(rail.duration()));
    }

    #[test]
    fn the_rail_is_continuous() {
        let rail = rail();
        let mut previous = rail.pose(0.0).0;
        for i in 1..=500 {
            let eye = rail.pose(i as f32 * 0.01).0;
            assert!(
                eye.distance(previous) < 0.5,
                "saut à t = {}",
                i as f32 * 0.01
            );
            previous = eye;
        }
    }

    #[test]
    fn the_showcase_tour_ends_in_front_of_the_gate_and_opens_it_in_time() {
        let site = GateSite {
            base: Vec3::new(100.0, 10.0, 0.0),
            forward: Vec3::NEG_X,
            plinth_bottom: 8.0,
        };
        let start = (Vec3::new(0.0, 30.0, 0.0), Vec3::new(30.0, 30.0, 0.0));
        let center = Vec3::new(0.0, 5.0, 0.0);
        let (rail, gate_at) = showcase_rail(start, center, Vec3::new(60.0, 30.0, 50.0), site);
        assert_eq!(rail.pose(0.0).0, start.0);
        let (eye, target) = rail.pose(rail.duration());
        let ring = site.base + Vec3::Y * CENTER_Y;
        assert!(target.distance(ring) < 1e-3);
        // Dernière pose : devant la porte, à 6,5 m.
        assert!((eye - ring).length() - 6.5 < 1e-3);
        assert!(eye.x < site.base.x, "du côté de la plateforme");
        // La porte s'ouvre avant la fin : chevrons puis horizon.
        let open_at = gate_at + crate::stargate::SEQUENCE_S;
        assert!(open_at < rail.duration(), "{open_at}");
        // Le travelling reste du même côté de l'usine que le point de vue d'ensemble.
        let (mid, _) = rail.pose(28.0);
        assert!(mid.z > center.z, "côté de la vue d'ensemble");
    }
}
