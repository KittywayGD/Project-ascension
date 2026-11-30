//! Graphe des recherches de `technologies.json` : une rangée par profondeur de prérequis,
//! chaque rangée ordonnée d'après la position des parents pour limiter les croisements.
use super::*;
use crate::simulation::tech::TechId;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use std::collections::HashMap;

const WIDTH: f32 = 180.;
const HEIGHT: f32 = 80.;
const STEP_X: f32 = 196.;
const STEP_Y: f32 = 144.;
const MARGIN: f32 = 48.;
const GOLD: Color = Color::srgb(0.99, 0.77, 0.38);
const TRACK: Color = Color::srgb(0.32, 0.39, 0.45);

#[derive(Component)]
pub(super) struct Board {
    selected: TechId,
    drawn: Option<(TechId, u64)>,
}

#[derive(Component)]
pub(super) struct CardId(TechId);
#[derive(Component)]
pub(super) struct Edge(TechId, TechId);
#[derive(Component)]
pub(super) enum Label {
    Count,
    Detail,
    State(TechId),
}

/// Profondeur d'une recherche : 0 sans parent, sinon un de plus que son parent le plus
/// profond.
fn ranks() -> Vec<usize> {
    fn visit(id: TechId, memo: &mut Vec<Option<usize>>) -> usize {
        if let Some(rank) = memo[id.index()] {
            return rank;
        }
        let rank = tech::technology(id)
            .parents
            .iter()
            .map(|&p| visit(p, memo) + 1)
            .max()
            .unwrap_or(0);
        memo[id.index()] = Some(rank);
        rank
    }
    let mut memo = vec![None; tech::technology_count()];
    tech::technologies()
        .map(|id| visit(id, &mut memo))
        .collect()
}

/// Position de chaque carte (coin haut gauche) et largeur du canevas. Rangée par rangée,
/// les cartes sont triées par position moyenne de leurs parents, puis centrées.
fn layout() -> (HashMap<TechId, Vec2>, f32) {
    let ranks = ranks();
    let depth = ranks.iter().copied().max().unwrap_or(0);
    let mut rows: Vec<Vec<TechId>> = vec![Vec::new(); depth + 1];
    for id in tech::technologies() {
        rows[ranks[id.index()]].push(id);
    }
    let widest = rows.iter().map(Vec::len).max().unwrap_or(1);
    let canvas_w = 2. * MARGIN + (widest - 1) as f32 * STEP_X + WIDTH;
    let mut points: HashMap<TechId, Vec2> = HashMap::new();
    for (rank, row) in rows.iter_mut().enumerate() {
        let center = |id: &TechId| {
            let parents = &tech::technology(*id).parents;
            if parents.is_empty() {
                return f32::MAX;
            }
            parents.iter().map(|p| points[p].x).sum::<f32>() / parents.len() as f32
        };
        row.sort_by(|a, b| center(a).total_cmp(&center(b)));
        let left = MARGIN + (widest - row.len()) as f32 * STEP_X * 0.5;
        for (col, &id) in row.iter().enumerate() {
            points.insert(
                id,
                Vec2::new(left + col as f32 * STEP_X, 12. + rank as f32 * STEP_Y),
            );
        }
    }
    (points, canvas_w)
}

/// Décalage propre à une recherche, pour que les traits qui partent d'une même rangée ne
/// se superposent pas.
fn lane(id: TechId) -> f32 {
    (id.index() % 7) as f32
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|header| {
            header.spawn(text("Arbre technologique", 24., Color::WHITE));
            header.spawn((Label::Count, text("", 16., ACCENT)));
        });
    let (points, canvas_w) = layout();
    let ranks = ranks();
    let first = tech::technologies()
        .next()
        .expect("le catalogue a des recherches");
    let canvas_h = points.values().map(|p| p.y).fold(0., f32::max) + HEIGHT + 14.;
    panel
        .spawn((
            Board {
                selected: first,
                drawn: None,
            },
            Node {
                overflow: Overflow::scroll(),
                flex_grow: 1.,
                min_height: px(0.),
                ..default()
            },
            BackgroundColor(Color::srgb(0.055, 0.07, 0.085)),
        ))
        .with_children(|viewport| {
            viewport
                .spawn(Node {
                    width: px(canvas_w),
                    height: px(canvas_h),
                    flex_shrink: 0.,
                    margin: UiRect::horizontal(Val::Auto),
                    ..default()
                })
                .with_children(|canvas| {
                    let mut long_edges = 0;
                    for id in tech::technologies() {
                        let t = tech::technology(id);
                        let end = points[&id];
                        for (i, &p) in t.parents.iter().enumerate() {
                            let start = points[&p];
                            let from = start + Vec2::new(WIDTH * 0.5, HEIGHT);
                            let to = end
                                + Vec2::X * (WIDTH * (i + 1) as f32 / (t.parents.len() + 1) as f32);
                            let exit_y = from.y + 10. + 7. * lane(p);
                            let entry_y = to.y - 8. - 4. * lane(id) - 3. * i as f32;
                            let via_x = if ranks[id.index()] > ranks[p.index()] + 1 {
                                // Les longues dépendances contournent les rangées intermédiaires.
                                long_edges += 1;
                                let inset = 5. * (long_edges % 9 + 1) as f32;
                                if from.x < canvas_w * 0.5 {
                                    inset
                                } else {
                                    canvas_w - inset
                                }
                            } else {
                                to.x
                            };
                            let route = [
                                from,
                                Vec2::new(from.x, exit_y),
                                Vec2::new(via_x, exit_y),
                                Vec2::new(via_x, entry_y),
                                Vec2::new(to.x, entry_y),
                                to,
                            ];
                            for pair in route.windows(2) {
                                let (a, b) = (pair[0], pair[1]);
                                if a == b {
                                    continue;
                                }
                                let size = (a - b).abs().max(Vec2::splat(2.));
                                let pos = (a + b - size) * 0.5;
                                canvas.spawn((
                                    Edge(p, id),
                                    rect(pos.x, pos.y, size.x, size.y),
                                    BackgroundColor(TRACK),
                                    Pickable::IGNORE,
                                ));
                            }
                            canvas.spawn((
                                Edge(p, id),
                                rect(to.x - 3., to.y - 5., 6., 5.),
                                BackgroundColor(TRACK),
                                Pickable::IGNORE,
                            ));
                        }
                    }
                    for id in tech::technologies() {
                        let t = tech::technology(id);
                        let p = points[&id];
                        canvas
                            .spawn((
                                CardId(id),
                                Button,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::Center,
                                    padding: UiRect::horizontal(px(8.)),
                                    border: UiRect::all(px(2.)),
                                    border_radius: BorderRadius::all(px(6.)),
                                    ..rect(p.x, p.y, WIDTH, HEIGHT)
                                },
                                BackgroundColor(CARD_IDLE),
                                BorderColor::all(TRACK),
                                ZIndex(2),
                            ))
                            .observe(select)
                            .with_children(|card| {
                                card.spawn((
                                    text(tech::chapter_label(id), 12., MUTED),
                                    Pickable::IGNORE,
                                ));
                                card.spawn((
                                    text(t.name.clone(), 16., Color::WHITE),
                                    Pickable::IGNORE,
                                ));
                                card.spawn((
                                    Label::State(id),
                                    text("", 12., ACCENT),
                                    Pickable::IGNORE,
                                ));
                            });
                    }
                });
        });
    panel.spawn((Label::Detail, text("", 15., Color::WHITE)));
    panel.spawn(text(
        "Clic sur une recherche · Molette ou flèches pour parcourir · U pour fermer",
        13.,
        MUTED,
    ));
}

fn select(event: On<Activate>, cards: Query<&CardId>, mut board: Single<&mut Board>) {
    if let Ok(card) = cards.get(event.entity) {
        board.selected = card.0;
    }
}

pub(super) fn scroll(
    mut wheel: MessageReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut view: Query<(&mut ScrollPosition, &ComputedNode), With<Board>>,
) {
    let Ok((mut pos, node)) = view.single_mut() else {
        wheel.clear();
        return;
    };
    let mut delta = Vec2::ZERO;
    for e in wheel.read() {
        let step = if e.unit == MouseScrollUnit::Line {
            42.
        } else {
            1.
        };
        delta -= Vec2::new(e.x, e.y) * step;
    }
    for (key, dir) in [
        (KeyCode::ArrowUp, Vec2::NEG_Y),
        (KeyCode::ArrowDown, Vec2::Y),
        (KeyCode::ArrowLeft, Vec2::NEG_X),
        (KeyCode::ArrowRight, Vec2::X),
    ] {
        if keys.pressed(key) {
            delta += dir * 560. * time.delta_secs();
        }
    }
    let max = ((node.content_size() - node.size()) * node.inverse_scale_factor()).max(Vec2::ZERO);
    pos.0 = (pos.0 + delta).clamp(Vec2::ZERO, max);
}

pub(super) fn update(
    sim: Res<Simulation>,
    session: Res<GameSession>,
    mut boards: Query<&mut Board>,
    mut cards: Query<(&CardId, &mut BorderColor, &mut BackgroundColor)>,
    mut edges: Query<(&Edge, &mut BackgroundColor, &mut ZIndex), Without<CardId>>,
    mut labels: Query<(&Label, &mut Text)>,
) {
    let Ok(mut board) = boards.single_mut() else {
        return;
    };
    let d = sim.world.deliveries();
    let key = (board.selected, d.grand_total());
    if board.drawn == Some(key) {
        return;
    }
    board.drawn = Some(key);
    let selected = board.selected;
    let selected_def = tech::technology(selected);
    let states = tech::research_states(d, session.creative);
    let state = |id: TechId| states[id.index()];
    for (card, mut border, mut bg) in &mut cards {
        let color = match state(card.0) {
            ResearchState::Complete => ACCENT,
            ResearchState::Available => PRICE_TEXT,
            ResearchState::Locked => TRACK,
        };
        let active = card.0 == selected;
        border.set_all(if active { Color::WHITE } else { color });
        bg.0 = if active { CARD_HOVER } else { CARD_IDLE };
    }
    for (edge, mut bg, mut z) in &mut edges {
        bg.0 = if edge.1 == selected {
            GOLD
        } else if edge.0 == selected {
            ACCENT
        } else {
            TRACK
        };
        z.0 = i32::from(edge.1 == selected || edge.0 == selected);
    }
    for (label, mut value) in &mut labels {
        value.0 = match *label {
            Label::Count => format!(
                "{} / {} recherches",
                tech::technologies_completed(d, session.creative),
                tech::technology_count()
            ),
            Label::State(id) => match state(id) {
                ResearchState::Complete => "Recherché",
                // Livraison d'un objet à venir, ou retour de fusée : impossible pour l'instant.
                ResearchState::Available
                    if !tech::technology(id).first_returns.is_empty()
                        || tech::requirements(id).iter().any(|r| r.kind().is_none()) =>
                {
                    "Pas encore en jeu"
                }
                ResearchState::Available => "Disponible",
                ResearchState::Locked => "Verrouillé",
            }
            .into(),
            Label::Detail => format!(
                "{}   ·   {}   ·   {}\n{}\n{}",
                selected_def.name,
                tech::chapter_label(selected),
                technology_parents(selected),
                technology_requirements(selected, d),
                technology_unlocks(selected)
            ),
        };
    }
}
