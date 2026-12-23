//! Porte des étoiles : **décor animé**, pour les vidéos (`--showcase`). Ce n'est ni un
//! bâtiment ni une donnée de jeu : rien dans la simulation ni dans les sauvegardes. Elle
//! est posée par l'usine vitrine (voir `showcase::GateSite`) et disparaît avec le monde.
//!
//! Le modèle vient de Blender (`art/stargate/build_stargate.py` → `stargate.glb`) : un
//! anneau ancien en pierre remis en service par l'usine, **9 verrous** dans l'ordre des
//! emplacements du chantier du catalogue (`stargate.stages`) — pied (1-2), flanc (3-4),
//! couronne (5-6), flanc (7-8), pied (9), en partant du bas — et deux pylônes d'énergie.
//! Son unique clip, `Sequence`, joue la mise sous tension, la rotation de l'anneau
//! intérieur et l'enclenchement des verrous ; le jeu le cale sur [`GateClock`].
//!
//! Le socle et l'horizon des événements (shader `assets/shaders/stargate_horizon.wesl`,
//! et le jet de l'ouverture) sont dessinés ici. Leur état est une fonction pure du temps
//! ([`look`]) ; les systèmes ne font que l'appliquer.

use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::world_serialization::WorldInstanceReady;

use crate::app::PlayState;
use crate::building::GATE_MODEL;
use crate::game::{Screen, reset};
use crate::showcase::{GATE_PLINTH_HALF, GateSite};

/// Nombre de verrous (et de segments de l'anneau).
pub const SEGMENTS: usize = 9;
/// Hauteur de la dalle posée sur le socle : le modèle commence sur son dessus.
const SLAB_M: f32 = 0.35;
/// Centre de l'anneau au-dessus de la dalle (`RING_Z` du script Blender).
const RING_CENTER_M: f32 = 5.95;
/// Hauteur du centre de l'anneau au-dessus du dessus du socle.
pub const CENTER_Y: f32 = SLAB_M + RING_CENTER_M;
/// Rayon de l'horizon des événements : juste sous l'anneau intérieur (4,15 m).
const HORIZON_R: f32 = 4.12;

// --- Séquence ------------------------------------------------------------------------
// Ces instants sont aussi ceux du script Blender : le clip `Sequence` dure SEQUENCE_S
// (vérifié par un test).

/// Instant où le premier verrou s'enclenche, et délai entre deux verrous (l'anneau
/// intérieur tourne de 40° entre deux).
pub const FIRST_S: f32 = 2.5;
pub const STEP_S: f32 = 1.5;
/// Instant où le dernier verrou est allumé, puis où l'horizon s'ouvre.
const LOCK_S: f32 = FIRST_S + STEP_S * SEGMENTS as f32;
pub const OPEN_S: f32 = LOCK_S + 1.0;
/// Durée du jet, et sa longueur maximale en mètres.
const BURST_S: f32 = 2.0;
const BURST_M: f32 = 10.0;
/// Durée totale de la séquence jusqu'au régime établi.
pub const SEQUENCE_S: f32 = OPEN_S + BURST_S;

/// Ce que la séquence demande à l'horizon à l'instant `t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateLook {
    /// Ouverture de l'horizon (0 fermé, 1 plein rayon).
    pub disc: f32,
    /// Longueur du jet, en mètres, et son opacité.
    pub burst_len: f32,
    pub burst: f32,
    /// Intensité de l'horizon (1 en régime établi, plus à l'ouverture).
    pub glow: f32,
}

/// État de l'horizon `t` secondes après le début de la séquence (`None` : au repos).
pub fn look(t: Option<f32>) -> GateLook {
    let mut out = GateLook {
        disc: 0.0,
        burst_len: 0.0,
        burst: 0.0,
        glow: 1.0,
    };
    let Some(t) = t else { return out };
    if t >= OPEN_S {
        let tau = t - OPEN_S;
        // L'horizon jaillit du centre en 0,6 s, puis le jet sort, s'étire et retombe.
        out.disc = 1.0 - (1.0 - (tau / 0.6).clamp(0.0, 1.0)).powi(3);
        if tau < BURST_S {
            let k = tau / BURST_S;
            out.burst_len = BURST_M * (PI * k).sin().powf(0.6);
            out.burst = (1.0 - k).powf(0.7);
        }
        out.glow = 1.0 + 1.5 * (-tau * 2.5).exp();
    }
    out
}

/// Temps de la séquence en cours ; `None` : porte au repos.
#[derive(Resource, Debug, Default)]
pub struct GateClock(pub Option<f32>);

impl GateClock {
    /// Relance la séquence depuis le début.
    pub fn start(&mut self) {
        self.0 = Some(0.0);
    }

    /// Instant du clip `Sequence` à montrer : 0 au repos, la fin une fois ouverte.
    fn clip_time(&self) -> f32 {
        self.0.unwrap_or(0.0).clamp(0.0, SEQUENCE_S)
    }
}

/// Emplacement de la porte, renseigné par la construction de l'usine vitrine.
#[derive(Resource, Debug, Default)]
pub struct GateSiteRes(pub Option<GateSite>);

// --- Horizon -------------------------------------------------------------------------

const HORIZON_SHADER: &str = "embedded://shaders/stargate_horizon.wesl";

/// Matériau de l'horizon et du jet : remous animés par le shader, sans éclairage.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct HorizonMaterial {
    /// x : temps, y : opacité, z : intensité, w : 0 disque, 1 jet.
    #[uniform(0)]
    state: Vec4,
}

impl Material for HorizonMaterial {
    fn fragment_shader() -> ShaderRef {
        HORIZON_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

/// Jet de l'ouverture : un fuseau de révolution le long de +Z, de longueur 1, de rayon
/// ~0,9 au plus large près de la base, qui s'effile jusqu'à une pointe fermée. UV : u
/// autour de l'axe, v le long.
fn jet_mesh() -> Mesh {
    const AROUND: usize = 32;
    const ALONG: usize = 20;
    let radius = |v: f32| (1.0 - v).max(0.0).powf(0.6) * (0.85 + 0.3 * (PI * v).sin());
    let (mut positions, mut normals, mut uvs, mut indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::<u32>::new());
    for j in 0..=ALONG {
        let v = j as f32 / ALONG as f32;
        let r = radius(v);
        // Pente du profil, pour des normales correctes.
        let dv = 1e-3;
        let slope = (radius((v + dv).min(1.0)) - radius((v - dv).max(0.0))) / (2.0 * dv);
        for i in 0..=AROUND {
            let u = i as f32 / AROUND as f32;
            let (s, c) = (u * TAU).sin_cos();
            positions.push([r * c, r * s, v]);
            normals.push(Vec3::new(c, s, -slope).normalize_or_zero().to_array());
            uvs.push([u, v]);
        }
    }
    let row = (AROUND + 1) as u32;
    for j in 0..ALONG as u32 {
        for i in 0..AROUND as u32 {
            let (a, b) = (j * row + i, (j + 1) * row + i);
            indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

// --- Entités -------------------------------------------------------------------------

/// Racine de la porte et poignées de ce qu'on anime.
#[derive(Component)]
struct Gate {
    horizon: Handle<HorizonMaterial>,
    jet: Handle<HorizonMaterial>,
}

/// Modèle Blender de la porte : son graphe d'animation, branché dès que la scène est là.
#[derive(Component)]
struct GateModel {
    graph: Handle<AnimationGraph>,
    sequence: AnimationNodeIndex,
}

/// Lecteur d'animation du modèle, calé sur [`GateClock`].
#[derive(Component)]
struct GateAnimator(AnimationNodeIndex);

/// Face de l'horizon (avant ou arrière) : grandit avec l'ouverture.
#[derive(Component)]
struct HorizonFace;

/// Jet de l'ouverture.
#[derive(Component)]
struct Burst;

pub struct StargatePlugin;

impl Plugin for StargatePlugin {
    fn build(&self, app: &mut App) {
        // Shader embarqué : une build release se lance sans dossier `assets/`.
        let path = "shaders/stargate_horizon.wesl";
        app.world()
            .resource::<EmbeddedAssetRegistry>()
            .insert_asset(
                PathBuf::from(path),
                Path::new(path),
                include_bytes!("../assets/shaders/stargate_horizon.wesl"),
            );
        app.add_plugins(MaterialPlugin::<HorizonMaterial>::default())
            .init_resource::<GateSiteRes>()
            .init_resource::<GateClock>()
            .add_observer(attach_gate_animation)
            .add_systems(
                OnExit(Screen::InGame),
                (reset::<GateSiteRes>, reset::<GateClock>),
            )
            .add_systems(
                Update,
                (
                    spawn_gate.run_if(resource_changed::<GateSiteRes>),
                    restart_on_key,
                    (advance, animate)
                        .chain()
                        .run_if(in_state(PlayState::Running)),
                ),
            );
    }
}

fn restart_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    site: Res<GateSiteRes>,
    mut clock: ResMut<GateClock>,
) {
    if keys.just_pressed(KeyCode::F4) && site.0.is_some() {
        clock.start();
    }
}

fn advance(time: Res<Time>, mut clock: ResMut<GateClock>) {
    if let Some(t) = &mut clock.0 {
        *t += time.delta_secs().min(0.1);
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_gate(
    mut commands: Commands,
    site: Res<GateSiteRes>,
    existing: Query<(), With<Gate>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut horizon_materials: ResMut<Assets<HorizonMaterial>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Some(site) = site.0 else { return };
    if !existing.is_empty() {
        return;
    }

    let concrete = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.62, 0.60),
        perceptual_roughness: 0.9,
        ..default()
    });
    let (hw, hd) = GATE_PLINTH_HALF;
    let depth = site.base.y - site.plinth_bottom;
    let horizon = horizon_materials.add(HorizonMaterial {
        state: Vec4::new(0.0, 0.0, 1.0, 0.0),
    });
    let jet = horizon_materials.add(HorizonMaterial {
        state: Vec4::new(0.0, 0.0, 1.0, 1.0),
    });
    let (graph, nodes) = AnimationGraph::from_clips([
        asset_server.load(GltfAssetLabel::Animation(0).from_asset(GATE_MODEL))
    ]);
    let model = GateModel {
        graph: graphs.add(graph),
        sequence: nodes[0],
    };

    // La porte regarde vers `forward` : son +Z local (le -Y de Blender).
    let transform = Transform::from_translation(site.base).looking_to(-site.forward, Dir3::Y);
    let disc_mesh = meshes.add(Circle::new(HORIZON_R));
    let jet_mesh = meshes.add(jet_mesh());

    commands
        .spawn((
            Name::new("Porte des étoiles"),
            Gate {
                horizon: horizon.clone(),
                jet: jet.clone(),
            },
            transform,
            Visibility::default(),
        ))
        .with_children(|gate| {
            // Socle : un bloc enterré sous le terrain le plus bas, une dalle dessus.
            gate.spawn((
                Mesh3d(meshes.add(Cuboid::new(2.0 * hw, depth, 2.0 * hd))),
                MeshMaterial3d(concrete.clone()),
                Transform::from_xyz(0.0, -depth / 2.0, 0.0),
            ));
            gate.spawn((
                Mesh3d(meshes.add(Cuboid::new(2.0 * (hw - 1.2), SLAB_M, 2.0 * (hd - 1.0)))),
                MeshMaterial3d(concrete),
                Transform::from_xyz(0.0, SLAB_M / 2.0, 0.0),
            ));
            gate.spawn((
                Name::new("Modèle"),
                WorldAssetRoot(asset_server.load(GltfAssetLabel::Scene(0).from_asset(GATE_MODEL))),
                model,
                Transform::from_xyz(0.0, SLAB_M, 0.0),
            ));
            // Horizon : une face de chaque côté (le matériau n'éclaire que l'avant des
            // triangles), et le jet, vers l'avant.
            gate.spawn((
                Name::new("Horizon"),
                Transform::from_xyz(0.0, CENTER_Y, 0.0),
                Visibility::default(),
            ))
            .with_children(|ring| {
                for turn in [0.0, PI] {
                    ring.spawn((
                        Mesh3d(disc_mesh.clone()),
                        MeshMaterial3d(horizon.clone()),
                        Transform::from_rotation(Quat::from_rotation_y(turn))
                            .with_scale(Vec3::splat(0.001)),
                        HorizonFace,
                        NotShadowCaster,
                    ));
                }
                ring.spawn((
                    Mesh3d(jet_mesh),
                    MeshMaterial3d(jet),
                    Transform::from_scale(Vec3::splat(0.001)),
                    Burst,
                    NotShadowCaster,
                ));
            });
        });
    info!(
        "Porte des étoiles posée en ({:.0}, {:.0}) : F4 lance la séquence",
        site.base.x, site.base.z
    );
}

/// Branche le clip `Sequence` sur le modèle dès que sa scène est créée ; la lecture est
/// en pause, `animate` place la tête de lecture.
fn attach_gate_animation(
    ready: On<WorldInstanceReady>,
    models: Query<&GateModel>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
    mut commands: Commands,
) {
    let Ok(model) = models.get(ready.entity) else {
        return;
    };
    for entity in children.iter_descendants(ready.entity) {
        let Ok(mut player) = players.get_mut(entity) else {
            continue;
        };
        player.play(model.sequence).pause();
        commands.entity(entity).insert((
            AnimationGraphHandle(model.graph.clone()),
            GateAnimator(model.sequence),
        ));
    }
}

// --- Animation -----------------------------------------------------------------------

#[allow(clippy::type_complexity)]
fn animate(
    clock: Res<GateClock>,
    time: Res<Time>,
    gates: Query<&Gate>,
    mut players: Query<(&GateAnimator, &mut AnimationPlayer)>,
    mut materials: ResMut<Assets<HorizonMaterial>>,
    mut faces: Query<&mut Transform, (With<HorizonFace>, Without<Burst>)>,
    mut burst: Query<&mut Transform, (With<Burst>, Without<HorizonFace>)>,
) {
    // Le modèle : sa tête de lecture suit l'horloge (F4, visite, captures à instant fixe).
    let clip_time = clock.clip_time();
    for (animator, mut player) in &mut players {
        if let Some(active) = player.animation_mut(animator.0) {
            active.set_seek_time(clip_time);
        }
    }

    let Some(gate) = gates.iter().next() else {
        return;
    };
    let state = look(clock.0);
    let seconds = time.elapsed_secs();
    if let Some(mut m) = materials.get_mut(&gate.horizon) {
        m.state = Vec4::new(seconds, state.disc.min(1.0), state.glow, 0.0);
    }
    if let Some(mut m) = materials.get_mut(&gate.jet) {
        m.state = Vec4::new(seconds, state.burst, state.glow, 1.0);
    }
    for mut transform in &mut faces {
        transform.scale = Vec3::splat(state.disc.max(0.001));
    }
    for mut transform in &mut burst {
        let length = state.burst_len.max(0.001);
        // Le jet sort de tout l'horizon puis s'affine en s'étirant : un jet, pas une bulle.
        let thin = 0.9 - 0.5 * (length / BURST_M).min(1.0);
        let radius = (HORIZON_R * thin * state.disc.min(1.0)).max(0.001);
        transform.scale = Vec3::new(radius, radius, length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dormant_gate_is_closed() {
        let state = look(None);
        assert_eq!((state.disc, state.burst, state.burst_len), (0.0, 0.0, 0.0));
        // Pendant les verrous, l'horizon reste fermé.
        assert_eq!(look(Some(OPEN_S - 0.01)), state);
        assert_eq!(GateClock(None).clip_time(), 0.0);
        assert_eq!(GateClock(Some(SEQUENCE_S + 30.0)).clip_time(), SEQUENCE_S);
    }

    #[test]
    fn the_horizon_opens_with_a_burst_then_settles() {
        let opening = look(Some(OPEN_S + BURST_S / 2.0));
        assert!(opening.disc > 0.99);
        assert!(opening.burst_len > BURST_M * 0.9, "{opening:?}");
        assert!(opening.glow > 1.0);
        let settled = look(Some(SEQUENCE_S + 5.0));
        assert!(settled.disc > 0.99);
        assert_eq!((settled.burst, settled.burst_len), (0.0, 0.0));
        assert!((settled.glow - 1.0).abs() < 0.01);
    }

    /// Le modèle Blender a un seul clip, `Sequence`, qui dure toute la séquence : sinon
    /// les verrous ne seraient plus calés sur l'horizon.
    #[test]
    fn the_model_clip_lasts_the_whole_sequence() {
        let path = GATE_MODEL.strip_prefix("embedded://").unwrap();
        let (_, glb) = crate::building::EMBEDDED_MODELS
            .iter()
            .find(|(embedded, _)| *embedded == path)
            .expect("modèle de la porte embarqué");
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        let animations = json["animations"].as_array().expect("animations exportées");
        assert_eq!(animations.len(), 1);
        assert_eq!(animations[0]["name"], "Sequence");
        let end = animations[0]["samplers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let input = s["input"].as_u64().unwrap() as usize;
                json["accessors"][input]["max"][0].as_f64().unwrap() as f32
            })
            .fold(0.0, f32::max);
        assert!((end - SEQUENCE_S).abs() < 0.05, "clip de {end} s");
    }

    #[test]
    fn the_jet_is_closed_at_its_tip_and_faces_outward() {
        let mesh = jet_mesh();
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .unwrap();
        for p in positions {
            let p = Vec3::from(*p);
            if p.z > 0.999 {
                assert!(p.truncate().length() < 1e-3, "pointe ouverte en {p:?}");
            }
            assert!(p.truncate().length() <= 1.1);
        }
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) => n.clone(),
            _ => panic!("normales attendues"),
        };
        for (p, n) in positions.iter().zip(&normals) {
            let radial = Vec3::new(p[0], p[1], 0.0);
            if radial.length() > 0.1 {
                assert!(
                    Vec3::from(*n).dot(radial) > 0.0,
                    "normale vers l'axe en {p:?}"
                );
            }
        }
    }
}
