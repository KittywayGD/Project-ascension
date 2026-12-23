//! Thème « industriel sombre » de toute l'interface : panneaux anthracite presque opaques,
//! accent ambre façon signalétique d'usine, coins nets. Les écrans piochent ici leurs
//! couleurs, tailles de texte et panneaux, pour qu'ils se ressemblent.
//!
//! Aussi : le défilement à la molette de tout nœud marqué [`Scrollable`] (celui sous la
//! souris), et l'échelle automatique de l'interface selon la taille de la fenêtre.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::hover::HoverMap;
use bevy::prelude::*;

/// Fond des panneaux (menus, aide, options).
pub const PANEL_BG: Color = Color::srgba(0.065, 0.07, 0.08, 0.96);
/// Liseré des panneaux ; le haut est souligné d'ambre.
pub const PANEL_EDGE: Color = Color::srgb(0.20, 0.21, 0.23);
pub const SLOT_EMPTY: Color = Color::srgb(0.12, 0.125, 0.14);
pub const SLOT_BORDER: Color = Color::srgb(0.25, 0.26, 0.28);
pub const BUTTON_IDLE: Color = Color::srgb(0.16, 0.17, 0.19);
pub const BUTTON_HOVER: Color = Color::srgb(0.25, 0.26, 0.29);
pub const CARD_IDLE: Color = Color::srgb(0.115, 0.12, 0.135);
pub const CARD_HOVER: Color = Color::srgb(0.18, 0.19, 0.21);
/// Ambre : sélection, titres de section, valeurs.
pub const ACCENT: Color = Color::srgb(0.98, 0.67, 0.24);
pub const MUTED: Color = Color::srgb(0.60, 0.62, 0.65);
pub const LOCKED_CARD: Color = Color::srgb(0.085, 0.09, 0.10);
pub const LOCKED_TEXT: Color = Color::srgb(0.90, 0.50, 0.38);
pub const PRICE_TEXT: Color = Color::srgb(0.86, 0.80, 0.64);
/// Fond d'un élément choisi (catégorie, recette, onglet actif).
pub const SELECTED_BG: Color = Color::srgb(0.17, 0.13, 0.08);
/// Fond encastré (canevas de l'arbre technologique, piste de barre).
pub const CANVAS_BG: Color = Color::srgb(0.045, 0.048, 0.055);
/// Fond d'une recherche terminée (vert très sourd).
pub const COMPLETE_BG: Color = Color::srgb(0.085, 0.135, 0.095);
/// Vert « en marche » (barres de progression, état actif).
pub const OK: Color = Color::srgb(0.45, 0.80, 0.47);
/// Fond léger d'une pastille flottante sur la scène 3D (réticule, rappel).
pub const PILL_BG: Color = Color::srgba(0.065, 0.07, 0.08, 0.78);
/// Boutons « dangereux » (suppression).
pub const DANGER_IDLE: Color = Color::srgb(0.46, 0.15, 0.13);
pub const DANGER_HOVER: Color = Color::srgb(0.62, 0.21, 0.18);

/// Tailles de texte.
pub const FONT_TITLE: f32 = 18.0;
pub const FONT_HEAD: f32 = 15.0;
pub const FONT_BODY: f32 = 14.0;
pub const FONT_SMALL: f32 = 12.0;

/// Arrondi des coins : net, juste de quoi adoucir.
pub const RADIUS: f32 = 3.0;

/// Fenêtre de référence : à cette taille (logique), l'interface est à l'échelle 1.
const REFERENCE: Vec2 = Vec2::new(1280.0, 720.0);
/// En dessous, on réduit jusqu'à ce plancher, assez pour que le texte reste lisible.
const MIN_AUTO_SCALE: f32 = 0.85;

/// Échelle de l'interface pour une fenêtre de cette taille (pixels logiques).
///
/// Les écrans sont conçus pour tenir en 1280 × 720. Plus grand, on agrandit, mais
/// moitié moins vite que la fenêtre (1920 × 1080 → 1,25), pour garder de la place
/// autour des panneaux. Plus petit, on réduit, sans descendre sous [`MIN_AUTO_SCALE`].
pub fn auto_ui_scale(window: Vec2) -> f32 {
    let fit = (window / REFERENCE).min_element();
    if !fit.is_finite() || fit <= 0.0 {
        return 1.0;
    }
    if fit >= 1.0 {
        1.0 + (fit - 1.0) * 0.5
    } else {
        fit.max(MIN_AUTO_SCALE)
    }
}

/// Un panneau : fond anthracite, liseré, haut souligné d'ambre.
pub fn panel_node(node: Node) -> impl Bundle {
    (
        Node {
            border: UiRect {
                top: Val::Px(2.0),
                ..UiRect::all(Val::Px(1.0))
            },
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            ..node
        },
        BackgroundColor(PANEL_BG),
        BorderColor {
            top: ACCENT,
            ..BorderColor::all(PANEL_EDGE)
        },
    )
}

/// Rangée d'aides clavier : touche en pastille, puis ce qu'elle fait.
pub fn spawn_hints(parent: &mut ChildSpawnerCommands, hints: &[(&str, &str)]) {
    parent
        .spawn((
            Node {
                column_gap: Val::Px(12.0),
                row_gap: Val::Px(4.0),
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                ..default()
            },
            bevy::picking::Pickable::IGNORE,
        ))
        .with_children(|row| {
            for (key, label) in hints {
                row.spawn((
                    Node {
                        column_gap: Val::Px(5.0),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    bevy::picking::Pickable::IGNORE,
                ))
                .with_children(|hint| {
                    hint.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(RADIUS)),
                            ..default()
                        },
                        BackgroundColor(CARD_IDLE),
                        BorderColor::all(SLOT_BORDER),
                        bevy::picking::Pickable::IGNORE,
                    ))
                    .with_child((
                        Text::new(*key),
                        TextFont::from_font_size(FONT_SMALL),
                        TextColor(Color::WHITE),
                        bevy::picking::Pickable::IGNORE,
                    ));
                    hint.spawn((
                        Text::new(*label),
                        TextFont::from_font_size(FONT_SMALL),
                        TextColor(MUTED),
                        bevy::picking::Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Nœud dont le contenu défile à la molette quand la souris est dessus (il lui faut
/// aussi `overflow: Overflow::scroll_y()` et une hauteur bornée).
#[derive(Component, Default)]
pub struct Scrollable;

/// Pixels (logiques) par cran de molette.
const LINE_PX: f32 = 42.0;

/// Défile le [`Scrollable`] sous la souris : le plus proche parent défilable de ce qui
/// est survolé, s'il a de quoi défiler.
pub fn scroll_hovered(
    mut wheel: MessageReader<MouseWheel>,
    hover: Res<HoverMap>,
    parents: Query<&ChildOf>,
    mut scrollables: Query<(&mut ScrollPosition, &ComputedNode), With<Scrollable>>,
) {
    let delta: f32 = wheel
        .read()
        .map(|e| {
            let step = if e.unit == MouseScrollUnit::Line {
                LINE_PX
            } else {
                1.0
            };
            -e.y * step
        })
        .sum();
    if delta == 0.0 {
        return;
    }
    for &hovered in hover.values().flat_map(|hits| hits.keys()) {
        let mut entity = hovered;
        loop {
            if let Ok((mut position, node)) = scrollables.get_mut(entity) {
                let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor())
                    .max(0.0);
                if max > 0.0 {
                    position.0.y = (position.0.y + delta).clamp(0.0, max);
                    return;
                }
            }
            match parents.get(entity) {
                Ok(parent) => entity = parent.parent(),
                Err(_) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_window_is_scale_one() {
        assert_eq!(auto_ui_scale(REFERENCE), 1.0);
    }

    #[test]
    fn larger_windows_grow_half_as_fast() {
        assert!((auto_ui_scale(Vec2::new(1920.0, 1080.0)) - 1.25).abs() < 1e-5);
        // La dimension la plus serrée décide : une fenêtre large mais basse ne grossit pas.
        assert_eq!(auto_ui_scale(Vec2::new(2560.0, 720.0)), 1.0);
    }

    #[test]
    fn small_windows_shrink_down_to_a_floor() {
        assert!((auto_ui_scale(Vec2::new(1152.0, 648.0)) - 0.9).abs() < 1e-5);
        assert_eq!(auto_ui_scale(Vec2::new(640.0, 360.0)), MIN_AUTO_SCALE);
        // Fenêtre réduite à rien (minimisée) : on ne touche à rien.
        assert_eq!(auto_ui_scale(Vec2::ZERO), 1.0);
    }
}
