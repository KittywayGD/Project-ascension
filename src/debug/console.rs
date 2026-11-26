//! Console de commandes de développement (builds debug uniquement, donc `cargo dev`).
//!
//! **T** ou **/** ouvre la ligne de saisie, **Entrée** exécute, **Échap** ferme,
//! **↑ / ↓** rappellent les commandes précédentes. `/help` liste les commandes.
//! La simulation continue pendant la saisie, comme avec un menu ouvert.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::app::PlayState;
use crate::game::{GameSession, Screen, WorldSetup};
use crate::inventory::{Inventory, ItemKind};
use crate::player::{EYE_HEIGHT, INVENTORY_SLOTS, MoveMode, Player, PlayerInventory};
use crate::simulation::{SPEEDS, Simulation};
use crate::world::biome::Biome;
use crate::world::{Terrain, WorldParams};

/// Quantité donnée par `/give` sans quantité.
const DEFAULT_GIVE: u32 = 50;
/// Lignes de réponse gardées et affichées.
const HISTORY_LINES: usize = 12;
/// Durée d'affichage des dernières réponses une fois la console fermée, en secondes.
const FADE_AFTER_S: f64 = 6.0;

/// Aide affichée par `/help`.
const HELP: &[&str] = &[
    "/tp <x> <z> · /tp <x> <y> <z> : téléporter (~ = relatif, ex. /tp ~500 ~)",
    "/pos : position actuelle · /spawn : retour au point d'apparition",
    "/biome [nom] : biome actuel, ou aller au plus proche (prairie, forêt, badlands, marais, montagnes)",
    "/give <objet|all> [quantité] : donner des objets · /items : liste des objets",
    "/clear : vider l'inventaire",
    "/speed [1|10|100] : vitesse de la simulation (sans valeur : la suivante)",
    "/creative [on|off] : mode créatif · /fly : vol ou marche",
    "/seed : seed et taille de la carte",
];

/// Coordonnée de `/tp` : absolue, ou relative à la position actuelle (`~`, `~12`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Coord {
    Absolute(f32),
    Relative(f32),
}

impl Coord {
    fn resolve(self, current: f32) -> f32 {
        match self {
            Coord::Absolute(v) => v,
            Coord::Relative(d) => current + d,
        }
    }
}

/// Commande reconnue.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    Teleport {
        x: Coord,
        y: Option<Coord>,
        z: Coord,
    },
    Position,
    Spawn,
    Biome(Option<Biome>),
    Give {
        item: Option<ItemKind>,
        amount: u32,
    },
    Items,
    Clear,
    Speed(Option<u32>),
    Creative(Option<bool>),
    Fly,
    Seed,
}

/// Analyse une ligne (le `/` initial est facultatif).
pub fn parse(line: &str) -> Result<Command, String> {
    let line = line.trim();
    let line = line.strip_prefix('/').unwrap_or(line);
    let mut words = line.split_whitespace();
    let Some(name) = words.next() else {
        return Err("commande vide : /help pour la liste".into());
    };
    let args: Vec<&str> = words.collect();
    let arity = |range: std::ops::RangeInclusive<usize>, usage: &str| {
        if range.contains(&args.len()) {
            Ok(())
        } else {
            Err(format!("usage : {usage}"))
        }
    };
    match name.to_lowercase().as_str() {
        "help" | "aide" | "?" => Ok(Command::Help),
        "tp" => {
            arity(2..=3, "/tp <x> <z> ou /tp <x> <y> <z>")?;
            let coords = args
                .iter()
                .map(|a| parse_coord(a))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(match coords[..] {
                [x, z] => Command::Teleport { x, y: None, z },
                [x, y, z] => Command::Teleport { x, y: Some(y), z },
                _ => unreachable!("arité vérifiée"),
            })
        }
        "pos" => Ok(Command::Position),
        "spawn" => Ok(Command::Spawn),
        "biome" => {
            arity(0..=1, "/biome [nom]")?;
            match args.first() {
                None => Ok(Command::Biome(None)),
                Some(a) => Biome::ALL
                    .into_iter()
                    .find(|b| normalize(b.name()) == normalize(a))
                    .map(|b| Command::Biome(Some(b)))
                    .ok_or(format!(
                        "biome inconnu : « {a} » ({})",
                        Biome::ALL.map(Biome::name).join(", ")
                    )),
            }
        }
        "give" => {
            arity(1..=2, "/give <objet|all> [quantité]")?;
            let item = if args[0].eq_ignore_ascii_case("all") {
                None
            } else {
                Some(parse_item(args[0])?)
            };
            let amount = match args.get(1) {
                Some(a) => a
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(format!("quantité invalide : « {a} »"))?,
                None => DEFAULT_GIVE,
            };
            Ok(Command::Give { item, amount })
        }
        "items" => Ok(Command::Items),
        "clear" => Ok(Command::Clear),
        "speed" => {
            arity(0..=1, "/speed [1|10|100]")?;
            match args.first() {
                None => Ok(Command::Speed(None)),
                Some(a) => a
                    .parse::<u32>()
                    .ok()
                    .filter(|s| SPEEDS.contains(s))
                    .map(|s| Command::Speed(Some(s)))
                    .ok_or(format!("vitesse invalide : « {a} » (1, 10 ou 100)")),
            }
        }
        "creative" => {
            arity(0..=1, "/creative [on|off]")?;
            match args.first().map(|a| a.to_lowercase()) {
                None => Ok(Command::Creative(None)),
                Some(a) if a == "on" => Ok(Command::Creative(Some(true))),
                Some(a) if a == "off" => Ok(Command::Creative(Some(false))),
                Some(a) => Err(format!("« {a} » : on ou off attendu")),
            }
        }
        "fly" => Ok(Command::Fly),
        "seed" => Ok(Command::Seed),
        other => Err(format!(
            "commande inconnue : /{other} (/help pour la liste)"
        )),
    }
}

fn parse_coord(text: &str) -> Result<Coord, String> {
    let invalid = || format!("coordonnée invalide : « {text} »");
    match text.strip_prefix('~') {
        Some("") => Ok(Coord::Relative(0.0)),
        Some(rest) => rest
            .parse::<f32>()
            .map(Coord::Relative)
            .map_err(|_| invalid()),
        None => text
            .parse::<f32>()
            .map(Coord::Absolute)
            .map_err(|_| invalid()),
    }
    .and_then(|c| match c {
        Coord::Absolute(v) | Coord::Relative(v) if !v.is_finite() => Err(invalid()),
        c => Ok(c),
    })
}

/// Minuscules, sans accents ni séparateurs : `Plaque_de_fer` = `plaquedefer`.
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Identifiant d'objet : nom de code (`IronPlate`, `iron_plate`) ou nom français
/// (`plaque_de_fer`).
fn parse_item(text: &str) -> Result<ItemKind, String> {
    let wanted = normalize(text);
    ItemKind::ALL
        .into_iter()
        .find(|kind| normalize(&format!("{kind:?}")) == wanted || normalize(kind.name()) == wanted)
        .ok_or(format!("objet inconnu : « {text} » (/items pour la liste)"))
}

/// État de la console.
#[derive(Resource, Debug, Default)]
struct Console {
    input: String,
    /// Réponses affichées, les plus anciennes d'abord.
    lines: Vec<String>,
    /// Commandes déjà tapées, pour ↑ / ↓.
    recall: Vec<String>,
    recall_index: Option<usize>,
    /// Les réponses restent visibles jusqu'à cet instant après fermeture.
    visible_until: f64,
}

impl Console {
    fn say(&mut self, line: impl Into<String>) {
        let line = line.into();
        info!("Console : {line}");
        self.lines.push(line);
        let excess = self.lines.len().saturating_sub(HISTORY_LINES);
        self.lines.drain(..excess);
    }
}

#[derive(Component)]
struct ConsoleLog;

#[derive(Component)]
struct ConsoleInput;

pub struct ConsolePlugin;

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Console>()
            .add_systems(OnEnter(Screen::InGame), spawn_ui.in_set(WorldSetup::Spawn))
            .add_systems(
                Update,
                (open_console, type_in_console, show_console)
                    .chain()
                    .run_if(in_state(Screen::InGame)),
            );
    }
}

fn spawn_ui(mut commands: Commands) {
    let panel = Color::srgba(0.0, 0.0, 0.0, 0.55);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(48.0),
                width: Val::Percent(55.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                ConsoleLog,
                Text::new(""),
                TextFont::from_font_size(16.0),
                TextColor(Color::srgb(0.92, 0.94, 0.96)),
                BackgroundColor(panel),
                Node {
                    padding: UiRect::all(Val::Px(6.0)),
                    ..default()
                },
                Visibility::Hidden,
            ));
            root.spawn((
                ConsoleInput,
                Text::new(""),
                TextFont::from_font_size(18.0),
                TextColor(Color::WHITE),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
                Node {
                    padding: UiRect::all(Val::Px(6.0)),
                    ..default()
                },
                Visibility::Hidden,
            ));
        });
}

/// T ou / en jeu ouvre la console, préremplie avec « / ».
fn open_console(
    keys: Res<ButtonInput<KeyCode>>,
    mut typed: MessageReader<KeyboardInput>,
    state: Res<State<PlayState>>,
    mut console: ResMut<Console>,
    mut next: ResMut<NextState<PlayState>>,
) {
    if *state.get() != PlayState::Running {
        return;
    }
    let slash = typed
        .read()
        .any(|k| k.state == ButtonState::Pressed && k.logical_key == Key::Character("/".into()));
    if keys.just_pressed(KeyCode::KeyT) || slash {
        console.input = "/".into();
        console.recall_index = None;
        next.set(PlayState::Console);
    }
}

/// Saisie dans la console ouverte. Échap est géré par `app.rs` (retour au jeu).
fn type_in_console(
    mut typed: MessageReader<KeyboardInput>,
    state: Res<State<PlayState>>,
    mut console: ResMut<Console>,
    mut next: ResMut<NextState<PlayState>>,
    mut ctx: CommandContext,
) {
    if *state.get() != PlayState::Console {
        // La touche qui ouvre la console ne doit pas s'écrire dedans.
        typed.clear();
        return;
    }
    for key in typed.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match &key.logical_key {
            Key::Enter => {
                let line = std::mem::take(&mut console.input);
                if line.trim().trim_start_matches('/').is_empty() {
                    next.set(PlayState::Running);
                    return;
                }
                console.recall.push(line.clone());
                console.say(format!("> {line}"));
                match parse(&line) {
                    Ok(command) => {
                        for reply in ctx.run(command) {
                            console.say(reply);
                        }
                    }
                    Err(error) => console.say(error),
                }
                next.set(PlayState::Running);
                return;
            }
            Key::Backspace => {
                console.input.pop();
            }
            Key::ArrowUp | Key::ArrowDown if !console.recall.is_empty() => {
                let last = console.recall.len() - 1;
                let index = match (&key.logical_key, console.recall_index) {
                    (Key::ArrowUp, None) => Some(last),
                    (Key::ArrowUp, Some(i)) => Some(i.saturating_sub(1)),
                    (_, Some(i)) if i < last => Some(i + 1),
                    _ => None,
                };
                console.recall_index = index;
                console.input = index.map_or_else(|| "/".into(), |i| console.recall[i].clone());
            }
            Key::Space => console.input.push(' '),
            Key::Character(text) => console.input.push_str(text),
            _ => {}
        }
    }
}

/// Ligne de saisie visible pendant la console ; réponses visibles quelques secondes après.
fn show_console(
    time: Res<Time>,
    state: Res<State<PlayState>>,
    mut console: ResMut<Console>,
    mut log: Single<(&mut Text, &mut Visibility), (With<ConsoleLog>, Without<ConsoleInput>)>,
    mut input: Single<(&mut Text, &mut Visibility), (With<ConsoleInput>, Without<ConsoleLog>)>,
) {
    let now = time.elapsed_secs_f64();
    let open = *state.get() == PlayState::Console;
    if open {
        console.visible_until = now + FADE_AFTER_S;
    }
    let caret = if ((now * 2.0) as u64).is_multiple_of(2) {
        "_"
    } else {
        " "
    };
    let wanted = format!("{}{caret}", console.input);
    if open && input.0.0 != wanted {
        input.0.0 = wanted;
    }
    *input.1 = if open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let text = console.lines.join("\n");
    if log.0.0 != text {
        log.0.0 = text;
    }
    *log.1 = if !console.lines.is_empty() && now < console.visible_until {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
}

/// Tout ce qu'une commande peut modifier.
#[derive(bevy::ecs::system::SystemParam)]
struct CommandContext<'w, 's> {
    terrain: Res<'w, Terrain>,
    params: Res<'w, WorldParams>,
    session: ResMut<'w, GameSession>,
    sim: ResMut<'w, Simulation>,
    inventory: ResMut<'w, PlayerInventory>,
    player: Single<'w, 's, (&'static mut Transform, &'static mut Player)>,
}

impl CommandContext<'_, '_> {
    /// Exécute une commande et renvoie les lignes de réponse.
    fn run(&mut self, command: Command) -> Vec<String> {
        let field = &self.terrain.0;
        let half = field.config().half_size();
        match command {
            Command::Help => HELP.iter().map(|line| line.to_string()).collect(),
            Command::Teleport { x, y, z } => {
                let here = self.player.0.translation;
                let x = x.resolve(here.x).clamp(-half, half);
                let z = z.resolve(here.z).clamp(-half, half);
                let ground = field.height_at(x, z).max(0.0) + EYE_HEIGHT;
                let y = y.map_or(ground + 0.5, |y| y.resolve(here.y).max(ground));
                self.teleport(Vec3::new(x, y, z));
                vec![format!("Téléporté en x {x:.0} · y {y:.0} · z {z:.0}")]
            }
            Command::Position => {
                let p = self.player.0.translation;
                vec![format!(
                    "x {:.1} · y {:.1} · z {:.1} (sol à {:.1} m)",
                    p.x,
                    p.y,
                    p.z,
                    field.height_at(p.x, p.z)
                )]
            }
            Command::Spawn => {
                let (x, z) = field.find_spawn().unwrap_or((0.0, 0.0));
                let y = field.height_at(x, z) + EYE_HEIGHT + 0.5;
                self.teleport(Vec3::new(x, y, z));
                vec![format!("Retour au point d'apparition ({x:.0}, {z:.0})")]
            }
            Command::Biome(wanted) => {
                let here = self.player.0.translation;
                let Some(current) = field.biome_at(here.x, here.z) else {
                    return vec!["Ce monde n'a pas de biomes".into()];
                };
                let Some(wanted) = wanted else {
                    return vec![format!("Biome : {}", current.name())];
                };
                let Some((x, z)) = field.find_biome(wanted, (here.x, here.z)) else {
                    return vec![format!("Aucun endroit trouvé : {}", wanted.name())];
                };
                let y = field.height_at(x, z) + EYE_HEIGHT + 0.5;
                self.teleport(Vec3::new(x, y, z));
                vec![format!("{} : x {x:.0} · z {z:.0}", wanted.name())]
            }
            Command::Give { item, amount } => {
                let kinds: Vec<ItemKind> = item.map_or(ItemKind::ALL.to_vec(), |k| vec![k]);
                let given: Vec<String> = kinds
                    .into_iter()
                    .map(|kind| (kind, self.inventory.0.add(kind, amount)))
                    .filter(|&(_, added)| added > 0)
                    .map(|(kind, added)| format!("+{added} {}", kind.name()))
                    .collect();
                if given.is_empty() {
                    vec!["Inventaire plein".into()]
                } else {
                    vec![given.join(", ")]
                }
            }
            Command::Items => ItemKind::ALL
                .chunks(6)
                .map(|row| {
                    row.iter()
                        .map(|k| format!("{k:?}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .collect(),
            Command::Clear => {
                self.inventory.0 = Inventory::new(INVENTORY_SLOTS);
                vec!["Inventaire vidé".into()]
            }
            Command::Speed(speed) => {
                match speed {
                    Some(s) => self.sim.speed = s,
                    None => self.sim.cycle_speed(),
                }
                vec![format!("Vitesse de simulation ×{}", self.sim.speed)]
            }
            Command::Creative(wanted) => {
                self.session.creative = wanted.unwrap_or(!self.session.creative);
                vec![format!(
                    "Mode créatif {} (rouvre le menu B pour voir les outils)",
                    if self.session.creative {
                        "activé"
                    } else {
                        "désactivé"
                    }
                )]
            }
            Command::Fly => {
                let player = &mut self.player.1;
                player.mode = match player.mode {
                    MoveMode::Walk => MoveMode::Fly,
                    MoveMode::Fly => MoveMode::Walk,
                };
                player.velocity = Vec3::ZERO;
                vec![
                    match player.mode {
                        MoveMode::Fly => "Vol activé",
                        MoveMode::Walk => "Marche activée",
                    }
                    .into(),
                ]
            }
            Command::Seed => vec![format!(
                "Seed {} · carte de {} × {} m",
                self.params.seed.0, self.params.config.size_m, self.params.config.size_m
            )],
        }
    }

    fn teleport(&mut self, to: Vec3) {
        let (transform, player) = &mut *self.player;
        transform.translation = to;
        player.velocity = Vec3::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::generation::{HeightField, WorldGenConfig, WorldSeed};
    use bevy::state::app::StatesPlugin;

    /// Application sans fenêtre : le joueur au centre d'une petite carte, en jeu.
    fn headless_game() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<Screen>()
            .add_sub_state::<PlayState>()
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(ConsolePlugin);
        let config = WorldGenConfig {
            size_m: 256,
            ..WorldGenConfig::default()
        };
        app.insert_resource(Terrain(HeightField::generate(WorldSeed(5), &config)))
            .insert_resource(WorldParams {
                seed: WorldSeed(5),
                config,
            })
            .insert_resource(GameSession {
                slot: None,
                name: "Essai".into(),
                creative: false,
                created_unix: 0,
            })
            .init_resource::<Simulation>()
            .init_resource::<PlayerInventory>();
        app.world_mut()
            .spawn((Transform::from_xyz(0.0, 50.0, 0.0), Player::default()));
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::InGame);
        app.update();
        app.world_mut()
            .resource_mut::<NextState<PlayState>>()
            .set(PlayState::Running);
        app.update();
        app
    }

    /// Une frappe : touche physique, texte produit, appui puis relâche.
    fn press(app: &mut App, code: KeyCode, key: Key) {
        let window = Entity::PLACEHOLDER;
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code: code,
                logical_key: key.clone(),
                state,
                text: None,
                repeat: false,
                window,
            });
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            match state {
                ButtonState::Pressed => keys.press(code),
                ButtonState::Released => keys.release(code),
            }
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear();
        }
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            let key = if c == ' ' {
                Key::Space
            } else {
                Key::Character(c.to_string().into())
            };
            press(app, KeyCode::KeyA, key);
        }
    }

    fn play_state(app: &App) -> PlayState {
        *app.world().resource::<State<PlayState>>().get()
    }

    #[test]
    fn biome_command_accepts_names_without_accents() {
        assert_eq!(parse("/biome"), Ok(Command::Biome(None)));
        assert_eq!(
            parse("/biome foret"),
            Ok(Command::Biome(Some(Biome::Forest)))
        );
        assert!(parse("/biome toundra").is_err());
    }

    #[test]
    fn t_opens_the_console_and_enter_runs_the_command() {
        let mut app = headless_game();
        assert_eq!(play_state(&app), PlayState::Running);

        press(&mut app, KeyCode::KeyT, Key::Character("t".into()));
        assert_eq!(play_state(&app), PlayState::Console);
        assert_eq!(
            app.world().resource::<Console>().input,
            "/",
            "le t ne s'écrit pas"
        );

        type_text(&mut app, "tp 20 -30");
        press(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(play_state(&app), PlayState::Running);
        let mut players = app.world_mut().query::<(&Transform, &Player)>();
        let (transform, _) = players.single(app.world()).unwrap();
        assert_eq!(
            (transform.translation.x, transform.translation.z),
            (20.0, -30.0)
        );

        // / ouvre aussi ; ↑ rappelle la commande précédente.
        press(&mut app, KeyCode::Digit7, Key::Character("/".into()));
        assert_eq!(play_state(&app), PlayState::Console);
        press(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
        assert_eq!(app.world().resource::<Console>().input, "/tp 20 -30");
        press(&mut app, KeyCode::Backspace, Key::Backspace);
        press(&mut app, KeyCode::Backspace, Key::Backspace);
        press(&mut app, KeyCode::Backspace, Key::Backspace);
        type_text(&mut app, "0");
        assert_eq!(app.world().resource::<Console>().input, "/tp 20 0");

        // Ligne effacée, puis une commande qui donne des objets.
        app.world_mut().resource_mut::<Console>().input.clear();
        type_text(&mut app, "/give IronPlate 7");
        press(&mut app, KeyCode::Enter, Key::Enter);
        let inventory = &app.world().resource::<PlayerInventory>().0;
        assert_eq!(inventory.count(ItemKind::IronPlate), 7);
        let lines = &app.world().resource::<Console>().lines;
        assert!(lines.iter().any(|l| l.contains("+7")), "{lines:?}");
    }

    #[test]
    fn teleport_accepts_absolute_and_relative_coordinates() {
        assert_eq!(
            parse("/tp 100 -250"),
            Ok(Command::Teleport {
                x: Coord::Absolute(100.0),
                y: None,
                z: Coord::Absolute(-250.0),
            })
        );
        assert_eq!(
            parse("tp ~ 80 ~-12.5"),
            Ok(Command::Teleport {
                x: Coord::Relative(0.0),
                y: Some(Coord::Absolute(80.0)),
                z: Coord::Relative(-12.5),
            })
        );
        assert!(parse("/tp 1").is_err());
        assert!(parse("/tp a b").is_err());
        assert!(parse("/tp NaN 0").is_err());
    }

    #[test]
    fn give_finds_items_by_code_or_french_name() {
        let give = |item, amount| Ok(Command::Give { item, amount });
        assert_eq!(
            parse("/give IronPlate 10"),
            give(Some(ItemKind::IronPlate), 10)
        );
        assert_eq!(
            parse("/give iron_plate"),
            give(Some(ItemKind::IronPlate), 50)
        );
        assert_eq!(
            parse("/give plaque_de_fer 3"),
            give(Some(ItemKind::IronPlate), 3)
        );
        assert_eq!(parse("/give all 5"), give(None, 5));
        assert!(parse("/give licorne").is_err());
        assert!(parse("/give IronPlate 0").is_err());
    }

    #[test]
    fn every_item_can_be_named_by_its_code() {
        for kind in ItemKind::ALL {
            assert_eq!(parse_item(&format!("{kind:?}")), Ok(kind));
        }
    }

    #[test]
    fn small_commands_and_errors() {
        assert_eq!(parse("/speed 100"), Ok(Command::Speed(Some(100))));
        assert_eq!(parse("/speed"), Ok(Command::Speed(None)));
        assert!(parse("/speed 7").is_err());
        assert_eq!(parse("/creative off"), Ok(Command::Creative(Some(false))));
        assert_eq!(parse("/HELP"), Ok(Command::Help));
        assert!(parse("/").is_err());
        assert!(parse("/plop").unwrap_err().contains("inconnue"));
    }
}
