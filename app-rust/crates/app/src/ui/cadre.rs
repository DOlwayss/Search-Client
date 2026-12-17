//! Cadre de la fenêtre sans barre de titre Windows : boutons Réduire / Agrandir / Fermer et
//! zones de déplacement dessinés dans l'interface. Les zones sont déclarées à Windows
//! (`WindowControlArea`) : glisser, double-clic, ancrage (Snap) et Alt+Espace restent natifs.

use gpui_kit::*;

use crate::theme::{self, a, c, icone};

/// Hauteur de la zone des boutons de fenêtre.
pub const HAUTEUR: f32 = 34.;
/// Largeur réservée aux trois boutons (3 × 46 px).
pub const LARGEUR_BOUTONS: f32 = 138.;

fn bouton(
    id: &'static str,
    chemin: &'static str,
    aide: &'static str,
    zone: WindowControlArea,
    fermer: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(aide)
        .w(px(46.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| {
            if fermer {
                s.bg(c(theme::BRAISE))
            } else {
                s.bg(a(theme::BLANC, 0.08))
            }
        })
        .window_control_area(zone)
        .child(icone(chemin, 14., c(theme::TX)))
}

/// Boutons de la fenêtre, collés au coin haut droit.
pub fn boutons(window: &Window) -> Div {
    let agrandie = window.is_maximized();
    div()
        .absolute()
        .top_0()
        .right_0()
        .h(px(HAUTEUR))
        .flex()
        .child(bouton(
            "w-min",
            "icons/window-minimize.svg",
            "Réduire",
            WindowControlArea::Min,
            false,
        ))
        .child(bouton(
            "w-max",
            if agrandie {
                "icons/window-restore.svg"
            } else {
                "icons/window-maximize.svg"
            },
            if agrandie { "Restaurer" } else { "Agrandir" },
            WindowControlArea::Max,
            false,
        ))
        .child(bouton(
            "w-fermer",
            "icons/window-close.svg",
            "Fermer",
            WindowControlArea::Close,
            true,
        ))
}

/// Zone de déplacement de la fenêtre (à poser là où il n'y a rien de cliquable).
pub fn glisser() -> Div {
    div().window_control_area(WindowControlArea::Drag)
}
