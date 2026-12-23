//! Graphe des recherches de `technologies.json` : une rangée par profondeur de prérequis,
//! chaque rangée ordonnée d'après la position des parents pour limiter les croisements.
//!
//! À gauche : le graphe défilable ; à droite : le détail de la recherche sélectionnée
//! (prérequis, livraisons au hub, déblocages).

use super::*;
use crate::simulation::tech::TechId;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::hover::HoverMap;
use std::collections::HashMap;

const WIDTH: f32 = 184.;
const HEIGHT: f32 = 76.;
const STEP_X: f32 = 200.;
const STEP_Y: f32 = 136.;
const MARGIN: f32 = 44.;

/// Couleur neutre d'un lien entre deux recherches non sélectionnées.
const TRACK: Color = Color::srgb(0.24, 0.25, 0.28);
/// Lien déjà franchi (les deux extrémités sont recherchées).
const TRACK_DONE: Color = Color::srgb(0.22, 0.38, 0.25);
/// Bordure douce pour une recherche disponible mais dont les ingrédients ne sont pas encore en jeu.
const FUTURE_EDGE: Color = Color::srgb(0.45, 0.25, 0.20);

/// État visuel d'une carte (distingue les recherches disponibles faisables de celles à venir).
#[derive(Clone, Copy, PartialEq, Eq)]
enum CardTone {
    Complete,
    Available,
    Future,
    Locked,
}

fn card_tone(id: TechId, state: ResearchState) -> CardTone {
    match state {
        ResearchState::Complete => CardTone::Complete,
        ResearchState::Available
            if !tech::technology(id).first_returns.is_empty()
                || tech::requirements(id).iter().any(|r| !r.obtainable()) =>
        {
            CardTone::Future
        }
        ResearchState::Available => CardTone::Available,
        ResearchState::Locked => CardTone::Locked,
    }
}

#[derive(Component)]
pub(super) struct Board {
    selected: TechId,
    drawn: Option<(TechId, u64)>,
}

#[derive(Component)]
pub(super) struct CardId(TechId);

#[derive(Component)]
pub(super) struct CardTitle(TechId);

#[derive(Component)]
pub(super) struct Edge(TechId, TechId);

#[derive(Component)]
pub(super) struct DetailIconStrip(DetailStripKind);

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailStripKind {
    Requirements,
    Unlocks,
}

#[derive(Component)]
pub(super) enum Label {
    Count,
    State(TechId),
    DetailChapter,
    DetailStatus,
    DetailName,
    DetailParents,
    DetailRequirements,
    DetailUnlocks,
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
                Vec2::new(left + col as f32 * STEP_X, 16. + rank as f32 * STEP_Y),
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

fn legend_dot(parent: &mut ChildSpawnerCommands, color: Color, label: &str) {
    parent
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(5.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|item| {
            item.spawn((
                Node {
                    width: Val::Px(8.0),
                    height: Val::Px(8.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(color),
                Pickable::IGNORE,
            ));
            item.spawn((text(label, FONT_SMALL, MUTED), Pickable::IGNORE));
        });
}

/// Icône principale d'une carte technologique : son premier déblocage en jeu, sinon le premier
/// objet requis à livrer au hub.
fn primary_tech_icon(id: TechId, icons: &UiIcons) -> Option<(Handle<Image>, Color)> {
    for unlock in tech::in_game_unlocks(id) {
        if let Some(icon) = icons.unlock(unlock) {
            return Some(icon);
        }
    }
    for req in tech::requirements(id) {
        if let Some(kind) = req.kind() {
            return Some(icons.item(kind));
        }
    }
    None
}

fn detail_section(
    parent: &mut ChildSpawnerCommands,
    heading: &str,
    label: Label,
    color: Color,
    strip: Option<DetailStripKind>,
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::top(Val::Px(8.0)),
                border: UiRect::top(Val::Px(1.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(PANEL_EDGE),
        ))
        .with_children(|section| {
            section.spawn(text(heading, FONT_SMALL, ACCENT));
            if let Some(kind) = strip {
                section.spawn((
                    DetailIconStrip(kind),
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                ));
            }
            section.spawn((label, text("", FONT_BODY, color)));
        });
}

pub(super) fn spawn(panel: &mut ChildSpawnerCommands, initial: TechId, icons: &UiIcons) {
    // En-tête : titre, légende des états, compteur de recherches.
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(16.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|header| {
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(18.0),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|left| {
                    left.spawn(text("Arbre technologique", FONT_TITLE, Color::WHITE));
                    left.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|legend| {
                        legend_dot(legend, OK, "Recherché");
                        legend_dot(legend, ACCENT, "Disponible");
                        legend_dot(legend, LOCKED_TEXT, "À venir");
                        legend_dot(legend, SLOT_BORDER, "Verrouillé");
                    });
                });
            header.spawn((Label::Count, text("", FONT_HEAD, ACCENT)));
        });

    let (points, canvas_w) = layout();
    let ranks = ranks();
    let canvas_h = points.values().map(|p| p.y).fold(0., f32::max) + HEIGHT + 24.;

    // Corps : graphe à gauche, détail de la recherche sélectionnée à droite.
    panel
        .spawn(Node {
            flex_grow: 1.0,
            min_height: px(0.),
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|body| {
            body.spawn((
                Board {
                    selected: initial,
                    drawn: None,
                },
                Node {
                    overflow: Overflow::scroll(),
                    flex_grow: 1.,
                    min_width: px(0.),
                    min_height: px(0.),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(RADIUS)),
                    ..default()
                },
                BackgroundColor(CANVAS_BG),
                BorderColor::all(PANEL_EDGE),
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
                                    + Vec2::X
                                        * (WIDTH * (i + 1) as f32 / (t.parents.len() + 1) as f32);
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
                            let card_icon = primary_tech_icon(id, icons);
                            canvas
                                .spawn((
                                    CardId(id),
                                    Button,
                                    Hovered::default(),
                                    Node {
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        column_gap: Val::Px(8.0),
                                        padding: UiRect::axes(px(8.), px(6.)),
                                        border: UiRect {
                                            top: px(2.),
                                            ..UiRect::all(px(1.))
                                        },
                                        border_radius: BorderRadius::all(px(RADIUS)),
                                        ..rect(p.x, p.y, WIDTH, HEIGHT)
                                    },
                                    BackgroundColor(CARD_IDLE),
                                    BorderColor::all(PANEL_EDGE),
                                    ZIndex(2),
                                ))
                                .observe(select)
                                .with_children(|card| {
                                    if let Some((image, tint)) = card_icon {
                                        card.spawn((
                                            ImageNode::new(image).with_color(tint),
                                            Node {
                                                width: Val::Px(32.0),
                                                height: Val::Px(32.0),
                                                flex_shrink: 0.0,
                                                ..default()
                                            },
                                            Pickable::IGNORE,
                                        ));
                                    }
                                    card.spawn((
                                        Node {
                                            flex_direction: FlexDirection::Column,
                                            justify_content: JustifyContent::Center,
                                            row_gap: Val::Px(2.0),
                                            min_width: Val::Px(0.0),
                                            flex_grow: 1.0,
                                            ..default()
                                        },
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|col| {
                                        col.spawn((
                                            text(tech::chapter_label(id), FONT_SMALL, MUTED),
                                            Pickable::IGNORE,
                                        ));
                                        col.spawn((
                                            CardTitle(id),
                                            text(t.name.clone(), FONT_BODY, Color::WHITE),
                                            Pickable::IGNORE,
                                        ));
                                        col.spawn((
                                            Label::State(id),
                                            text("", FONT_SMALL, ACCENT),
                                            Pickable::IGNORE,
                                        ));
                                    });
                                });
                        }
                    });
            });

            // Panneau de détail à droite, défilable si la liste de déblocages est longue.
            body.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    width: Val::Px(310.0),
                    flex_shrink: 0.0,
                    min_height: Val::Px(0.0),
                    padding: UiRect::left(Val::Px(12.0)),
                    border: UiRect::left(Val::Px(1.0)),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                BorderColor::all(PANEL_EDGE),
                Scrollable,
            ))
            .with_children(|detail| {
                detail
                    .spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|meta| {
                        meta.spawn((Label::DetailChapter, text("", FONT_SMALL, MUTED)));
                        meta.spawn((Label::DetailStatus, text("", FONT_SMALL, ACCENT)));
                    });
                detail.spawn((Label::DetailName, text("", FONT_TITLE, Color::WHITE)));
                detail_section(detail, "PRÉREQUIS", Label::DetailParents, Color::WHITE, None);
                detail_section(
                    detail,
                    "LIVRAISONS AU HUB",
                    Label::DetailRequirements,
                    PRICE_TEXT,
                    Some(DetailStripKind::Requirements),
                );
                detail_section(
                    detail,
                    "DÉBLOQUE",
                    Label::DetailUnlocks,
                    Color::WHITE,
                    Some(DetailStripKind::Unlocks),
                );
            });
        });

    // Pied de panneau : aides clavier et légende des liens sélectionnés.
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|footer| {
            spawn_hints(
                footer,
                &[
                    ("Clic", "sélectionner"),
                    ("Molette / Flèches", "parcourir"),
                    ("U", "fermer"),
                ],
            );
            footer.spawn(text(
                "Liens sélectionnés · ambre : prérequis · vert : débloque",
                FONT_SMALL,
                MUTED,
            ));
        });
}

#[derive(Component)]
struct TechItemButton(TechId, ItemKind);

fn on_tech_item_click(
    activate: On<Activate>,
    buttons: Query<&TechItemButton>,
    mut enc: ResMut<EncyclopediaState>,
    mut menu: ResMut<OpenMenu>,
    mut rebuild: ResMut<RebuildMenu>,
) {
    if let Ok(&TechItemButton(tech_id, kind)) = buttons.get(activate.entity) {
        enc.open_from_tech(tech_id, kind, ViewTab::Production);
        *menu = OpenMenu::Encyclopedia;
        rebuild.0 = true;
    }
}

fn select(event: On<Activate>, cards: Query<&CardId>, mut board: Single<&mut Board>) {
    if let Ok(card) = cards.get(event.entity) {
        board.selected = card.0;
    }
}

/// Vrai si le curseur survole le graphe (ou l'une de ses cartes), et pas le panneau de
/// détail défilable à droite.
fn is_over_board(board_entity: Entity, hover: &HoverMap, parents: &Query<&ChildOf>) -> bool {
    for &hovered in hover.values().flat_map(|hits| hits.keys()) {
        let mut entity = hovered;
        loop {
            if entity == board_entity {
                return true;
            }
            match parents.get(entity) {
                Ok(parent) => entity = parent.parent(),
                Err(_) => break,
            }
        }
    }
    false
}

pub(super) fn scroll(
    mut wheel: MessageReader<MouseWheel>,
    hover: Res<HoverMap>,
    parents: Query<&ChildOf>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut view: Query<(Entity, &mut ScrollPosition, &ComputedNode), With<Board>>,
) {
    let Ok((board_entity, mut pos, node)) = view.single_mut() else {
        wheel.clear();
        return;
    };
    let mut delta = Vec2::ZERO;
    if is_over_board(board_entity, &hover, &parents) {
        for e in wheel.read() {
            let step = if e.unit == MouseScrollUnit::Line {
                42.
            } else {
                1.
            };
            delta -= Vec2::new(e.x, e.y) * step;
        }
    } else {
        wheel.clear();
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
    if delta == Vec2::ZERO {
        return;
    }
    let max = ((node.content_size() - node.size()) * node.inverse_scale_factor()).max(Vec2::ZERO);
    pos.0 = (pos.0 + delta).clamp(Vec2::ZERO, max);
}

fn detail_parents(id: TechId, states: &[ResearchState]) -> String {
    let parents = &tech::technology(id).parents;
    if parents.is_empty() {
        return "Aucun (point de départ)".into();
    }
    parents
        .iter()
        .map(|&p| {
            let suffix = if states[p.index()] == ResearchState::Complete {
                " (recherché)"
            } else {
                ""
            };
            format!("• {}{suffix}", tech::technology(p).name)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn detail_requirements(id: TechId, deliveries: &crate::simulation::hub::Deliveries) -> String {
    let mut lines: Vec<String> = tech::requirements(id)
        .into_iter()
        .map(|r| {
            let have = r.delivered(deliveries).min(r.amount);
            let suffix = if !r.obtainable() {
                " (pas encore en jeu)"
            } else if have >= r.amount {
                " (fait)"
            } else {
                ""
            };
            format!("• {have}/{}{suffix}", r.quantity(r.amount))
        })
        .collect();
    lines.extend(
        tech::required_returns(id)
            .into_iter()
            .map(|world| format!("• Premier retour de {world} (fusées à venir)")),
    );
    if lines.is_empty() {
        "Aucune (acquise dès le départ)".into()
    } else {
        lines.join("\n")
    }
}

fn detail_unlocks(id: TechId) -> String {
    let unlocks = tech::unlock_names(id);
    if unlocks.is_empty() {
        "—".into()
    } else {
        unlocks
            .into_iter()
            .map(|name| format!("• {name}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut commands: Commands,
    sim: Res<Simulation>,
    session: Res<GameSession>,
    icons: Res<UiIcons>,
    mut boards: Query<&mut Board>,
    mut cards: Query<(&CardId, &mut BorderColor, &mut BackgroundColor, &mut Node)>,
    mut titles: Query<(&CardTitle, &mut TextColor), Without<Label>>,
    mut edges: Query<(&Edge, &mut BackgroundColor, &mut ZIndex), Without<CardId>>,
    mut labels: Query<(&Label, &mut Text, &mut TextColor), Without<CardTitle>>,
    strips: Query<(Entity, &DetailIconStrip)>,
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
    let tone = |id: TechId| card_tone(id, states[id.index()]);

    for (card, mut border, mut bg, mut node) in &mut cards {
        let active = card.0 == selected;
        let t = tone(card.0);
        let (card_bg, edge, top_edge) = match t {
            CardTone::Complete => (COMPLETE_BG, OK, OK),
            CardTone::Available => (CARD_IDLE, PANEL_EDGE, ACCENT),
            CardTone::Future => (LOCKED_CARD, FUTURE_EDGE, LOCKED_TEXT),
            CardTone::Locked => (LOCKED_CARD, PANEL_EDGE, SLOT_BORDER),
        };
        bg.0 = if active { SELECTED_BG } else { card_bg };
        if active {
            node.border = UiRect::all(px(2.));
            border.set_all(Color::WHITE);
        } else {
            node.border = UiRect {
                top: px(2.),
                ..UiRect::all(px(1.))
            };
            *border = BorderColor {
                top: top_edge,
                ..BorderColor::all(edge)
            };
        }
    }

    for (title, mut color) in &mut titles {
        let active = title.0 == selected;
        color.0 = match tone(title.0) {
            CardTone::Locked | CardTone::Future if !active => MUTED,
            _ => Color::WHITE,
        };
    }

    for (edge, mut bg, mut z) in &mut edges {
        let done = states[edge.0.index()] == ResearchState::Complete
            && states[edge.1.index()] == ResearchState::Complete;
        bg.0 = if edge.1 == selected {
            ACCENT
        } else if edge.0 == selected {
            OK
        } else if done {
            TRACK_DONE
        } else {
            TRACK
        };
        z.0 = i32::from(edge.1 == selected || edge.0 == selected);
    }

    let status_meta = |t: CardTone| match t {
        CardTone::Complete => ("Recherché", OK),
        CardTone::Available => ("Disponible", ACCENT),
        CardTone::Future => ("Pas encore en jeu", LOCKED_TEXT),
        CardTone::Locked => ("Verrouillé", MUTED),
    };

    for (label, mut value, mut color) in &mut labels {
        match *label {
            Label::Count => {
                value.0 = format!(
                    "{} / {} recherches",
                    tech::technologies_completed(d, session.creative),
                    tech::technology_count()
                );
            }
            Label::State(id) => {
                let (text_str, text_color) = status_meta(tone(id));
                value.0 = text_str.into();
                color.0 = text_color;
            }
            Label::DetailChapter => {
                value.0 = tech::chapter_label(selected);
            }
            Label::DetailStatus => {
                let (text_str, text_color) = status_meta(tone(selected));
                value.0 = text_str.into();
                color.0 = text_color;
            }
            Label::DetailName => {
                value.0 = selected_def.name.clone();
            }
            Label::DetailParents => {
                value.0 = detail_parents(selected, &states);
            }
            Label::DetailRequirements => {
                value.0 = detail_requirements(selected, d);
                color.0 = match tone(selected) {
                    CardTone::Complete => OK,
                    CardTone::Future => LOCKED_TEXT,
                    _ => PRICE_TEXT,
                };
            }
            Label::DetailUnlocks => {
                value.0 = detail_unlocks(selected);
            }
        }
    }

    // Met à jour les vignettes visuelles des livraisons et déblocages de la recherche choisie.
    // Cliquer une pièce ouvre sa fiche dans l'encyclopédie avec retour sur cette recherche.
    for (entity, DetailIconStrip(kind)) in &strips {
        commands.entity(entity).despawn_related::<Children>();
        let entries: Vec<(Handle<Image>, Color, Option<ItemKind>)> = match kind {
            DetailStripKind::Requirements => tech::requirements(selected)
                .into_iter()
                .filter_map(|r| {
                    let k = r.kind()?;
                    let (img, tint) = icons.item(k);
                    Some((img, tint, Some(k)))
                })
                .collect(),
            DetailStripKind::Unlocks => tech::in_game_unlocks(selected)
                .into_iter()
                .filter_map(|u| {
                    let (img, tint) = icons.unlock(u)?;
                    let item = match u {
                        Unlock::Recipe(r) => match r.def().output {
                            crate::simulation::production::Product::Item(k, _) => Some(k),
                            _ => None,
                        },
                        _ => None,
                    };
                    Some((img, tint, item))
                })
                .take(12)
                .collect(),
        };
        if entries.is_empty() {
            continue;
        }
        commands.entity(entity).with_children(|strip| {
            for (image, tint, item) in entries {
                let mut tile = strip.spawn((
                    Node {
                        width: Val::Px(34.0),
                        height: Val::Px(34.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(RADIUS)),
                        ..default()
                    },
                    BackgroundColor(SLOT_EMPTY),
                    BorderColor::all(SLOT_BORDER),
                ));
                if let Some(k) = item {
                    tile.insert((
                        TechItemButton(selected, k),
                        HoveredItem(k),
                        Button,
                        Hovered::default(),
                    ))
                    .observe(on_tech_item_click);
                }
                tile.with_child((
                    ImageNode::new(image).with_color(tint),
                    Node {
                        width: Val::Px(28.0),
                        height: Val::Px(28.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
    }
}
