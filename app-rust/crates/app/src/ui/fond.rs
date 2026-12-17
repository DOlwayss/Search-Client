//! Fond « verre fumé » : graphite chaud, deux lueurs orangées très diffuses qui respirent
//! lentement, vignettage. Fixe si « Fond fixe » ou si Windows demande de réduire les
//! animations (`prefers-reduced-motion`).

use std::f32::consts::PI;
use std::time::Instant;

use gpui_kit::*;

use crate::theme::{a, c, BG, NOIR, ORANGE};

/// Cadence de l'animation : les mouvements durent près d'une minute, 10 images par seconde
/// suffisent et laissent le processeur au repos.
pub const CADENCE_MS: u64 = 100;

pub struct Fond;

/// `ease-in-out` aller-retour : 0 → 1 → 0 sur 2 périodes.
fn aller_retour(t: f32, periode: f32) -> f32 {
    let p = (t / periode) % 2.0;
    let x = if p > 1.0 { 2.0 - p } else { p };
    0.5 - 0.5 * (PI * x).cos()
}

impl Fond {
    pub fn element(anime: bool, debut: Instant, window: &Window) -> AnyElement {
        let t = if anime {
            debut.elapsed().as_secs_f32()
        } else {
            0.0
        };
        let vue = window.viewport_size();
        let (l, h) = (f32::from(vue.width), f32::from(vue.height));
        let vmax = l.max(h) / 100.0;

        // Lueur : un cœur flou dont l'ombre porte la couleur, qui dérive et respire.
        let lueur =
            |cx_: f32, cy_: f32, dx: f32, dy: f32, periode: f32, couleur: u32, alpha: f32| {
                let k = aller_retour(t, periode);
                let taille = 70.0 * vmax * (1.0 + 0.12 * k);
                let coeur = taille * 0.30;
                let (x, y) = (cx_ + dx * vmax * k, cy_ + dy * vmax * k);
                div()
                    .absolute()
                    .left(px(x - coeur / 2.0))
                    .top(px(y - coeur / 2.0))
                    .size(px(coeur))
                    .rounded_full()
                    .shadow(vec![BoxShadow {
                        color: a(couleur, alpha * (0.85 + 0.15 * k)),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(taille * 0.26),
                        spread_radius: px(taille * 0.05),
                        inset: false,
                    }])
            };

        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(c(BG))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(relative(0.7))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(c(0x231a12), 0.),
                        linear_color_stop(c(BG), 1.),
                    )),
            )
            .child(lueur(l * 0.42, -8.0 * vmax, 8.0, 6.0, 58.0, ORANGE, 0.20))
            .child(lueur(l * 0.95, h * 0.55, -10.0, -8.0, 71.0, 0xffb23f, 0.08))
            .child(bord(0.))
            .child(bord(90.))
            .child(bord(270.))
            .into_any_element()
    }
}

/// Vignettage d'un bord (0 = bas, 90 = gauche, 270 = droite).
fn bord(angle: f32) -> Div {
    let d = div().absolute().bg(linear_gradient(
        angle,
        linear_color_stop(a(NOIR, 0.38), 0.),
        linear_color_stop(a(NOIR, 0.0), 1.),
    ));
    match angle as i32 {
        0 => d.left_0().right_0().bottom_0().h(relative(0.25)),
        90 => d.top_0().bottom_0().left_0().w(relative(0.15)),
        _ => d.top_0().bottom_0().right_0().w(relative(0.15)),
    }
}
