//! Petits éléments réutilisés : pilules, boutons, badges, titres.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{self, a, c};

/// Pilule de verre (barre d'outils, filtres, choix).
pub fn pilule(id: impl Into<ElementId>, texte: impl Into<SharedString>) -> Stateful<Div> {
    let texte: SharedString = texte.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(texte.clone())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(14.))
        .py(px(7.))
        .rounded_full()
        .border_1()
        .border_color(theme::trait_())
        .bg(theme::verre())
        .text_size(px(14.))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|s| {
            s.bg(theme::verre_fort())
                .border_color(a(theme::BLANC, 0.16))
        })
        .child(texte)
}

/// Genres de bouton : `Vert` = action principale (pilule blanche), `Principal` = action mise
/// en avant (jaune citron), `Sobre` = secondaire (verre), `Danger` = destructrice.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    Vert,
    Principal,
    Sobre,
    Danger,
}

pub fn bouton(
    id: impl Into<ElementId>,
    texte: impl Into<SharedString>,
    genre: Genre,
) -> Stateful<Div> {
    let texte: SharedString = texte.into();
    let (fond, bord, survol, texte_c) = match genre {
        Genre::Vert => (
            c(theme::TX),
            a(theme::BLANC, 0.0),
            c(theme::BLANC),
            c(theme::BG),
        ),
        Genre::Principal => (
            c(theme::ACCENT),
            a(theme::ACCENT, 0.0),
            c(0xffc45f),
            c(theme::BG),
        ),
        Genre::Sobre => (
            theme::verre(),
            theme::trait_(),
            theme::verre_fort(),
            c(theme::TX),
        ),
        Genre::Danger => (
            a(theme::ROUGE, 0.10),
            a(theme::ROUGE, 0.45),
            a(theme::ROUGE, 0.20),
            c(0xffc9c7),
        ),
    };
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(texte.clone())
        .flex_none()
        .px(px(18.))
        .py(px(9.))
        .rounded_full()
        .border_1()
        .border_color(bord)
        .bg(fond)
        .text_color(texte_c)
        .font_weight(if genre == Genre::Sobre {
            FontWeight::NORMAL
        } else {
            FontWeight::SEMIBOLD
        })
        .text_size(px(14.))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| s.bg(survol))
        .child(texte)
}

/// Petit bouton (`.mini`).
pub fn mini(
    id: impl Into<ElementId>,
    texte: impl Into<SharedString>,
    actif: bool,
) -> Stateful<Div> {
    let texte: SharedString = texte.into();
    let d = div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(texte.clone())
        .px(px(12.))
        .py(px(4.))
        .rounded_full()
        .border_1()
        .border_color(theme::trait_())
        .bg(theme::verre())
        .text_size(px(13.))
        .child(texte);
    if actif {
        d.cursor_pointer().hover(|s| s.bg(theme::verre_fort()))
    } else {
        d.opacity(0.3)
    }
}

/// Badge de suivi : ⚡ à saisir, ⏰ rappel, 📝 note, déjà contacté.
pub fn badge(texte: impl Into<SharedString>, couleur: u32, fond: f32) -> Div {
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(a(couleur, fond.max(0.14)))
        .text_color(c(couleur))
        .text_size(px(13.))
        .whitespace_nowrap()
        .child(texte.into())
}

/// Texte grisé en italique (`.np`).
pub fn np(texte: impl Into<SharedString>) -> Div {
    div()
        .text_color(c(theme::MU))
        .italic()
        .text_size(px(13.))
        .child(texte.into())
}

/// Texte d'information discret (`.ext`).
pub fn ext(texte: impl Into<SharedString>) -> Div {
    div()
        .text_color(c(theme::MU))
        .text_size(px(13.))
        .child(texte.into())
}

/// Titre de fenêtre ou de section.
pub fn titre(texte: impl Into<SharedString>) -> Div {
    div()
        .font_family(theme::TITRE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(19.))
        .mb(px(14.))
        .child(texte.into())
}

/// Étiquette de champ (`label`).
pub fn etiquette(texte: impl Into<SharedString>) -> Div {
    div()
        .mt(px(12.))
        .mb(px(5.))
        .text_color(c(theme::MU))
        .text_size(px(13.5))
        .child(texte.into())
}

/// `JJ/MM` d'une date `AAAA-MM-JJ…` (`jm`).
pub fn jm(d: &str) -> String {
    match (d.get(8..10), d.get(5..7)) {
        (Some(j), Some(m)) => format!("{j}/{m}"),
        _ => String::new(),
    }
}

/// Port de `ago()` : heure affichée et « il y a … ».
pub fn ago(d: &str, maintenant: chrono::NaiveDateTime) -> (String, String) {
    if d.chars().count() < 16 {
        return (
            if d.is_empty() { "—".into() } else { d.into() },
            String::new(),
        );
    }
    let Ok(t) = chrono::NaiveDateTime::parse_from_str(&d[..16], "%Y-%m-%d %H:%M") else {
        return (d.into(), String::new());
    };
    let m = ((maintenant - t).num_seconds() as f64 / 60.0).round() as i64;
    let mut h = d.get(11..).unwrap_or("").to_string();
    if m >= 1440 {
        h.push_str(&format!(" · {}", jm(d)));
    }
    let a = if m < 1 {
        "à l'instant".to_string()
    } else if m < 60 {
        format!("il y a {m} min")
    } else if m < 1440 {
        format!("il y a {} h", m / 60)
    } else {
        format!("il y a {} j", m / 1440)
    };
    (h, a)
}

/// `parseInt` de JavaScript : préfixe numérique (signe compris) après les blancs.
pub fn parse_int_js(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (signe, reste) = match t.as_bytes().first() {
        Some(b'-') => (-1, &t[1..]),
        Some(b'+') => (1, &t[1..]),
        _ => (1, t),
    };
    let chiffres: String = reste.chars().take_while(char::is_ascii_digit).collect();
    chiffres.parse::<i64>().ok().map(|n| n * signe)
}

/// `parseFloat(String(v).replace(',', '.'))` : préfixe décimal.
pub fn parse_float_js(s: &str) -> Option<f64> {
    let t = s.replacen(',', ".", 1);
    let t = t.trim_start();
    let mut fin = 0;
    let mut point = false;
    for (i, ch) in t.char_indices() {
        let ok =
            ch.is_ascii_digit() || (ch == '.' && !point) || (i == 0 && (ch == '-' || ch == '+'));
        if !ok {
            break;
        }
        point |= ch == '.';
        fin = i + ch.len_utf8();
    }
    t[..fin].parse::<f64>().ok()
}

/// Pastille de profil : la photo si elle existe, sinon l'initiale (ou une silhouette).
pub fn avatar(photo: Option<std::path::PathBuf>, initiale: &str, taille: f32) -> Div {
    let base = div()
        .flex_none()
        .size(px(taille))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(a(theme::BLANC, 0.18));
    match photo {
        Some(p) => base.child(
            img(p)
                .size_full()
                .rounded_full()
                .object_fit(ObjectFit::Cover),
        ),
        None => base
            .bg(linear_gradient(
                135.,
                linear_color_stop(c(theme::ORANGE), 0.),
                linear_color_stop(c(0x8a2a14), 1.),
            ))
            .font_family(theme::TITRE)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(taille * 0.38))
            .map(|d| {
                if initiale.is_empty() {
                    d.child(theme::icone(
                        "icons/s-user.svg",
                        taille * 0.45,
                        c(theme::TX),
                    ))
                } else {
                    d.child(initiale.to_string())
                }
            }),
    }
}

/// Initiale du nom de profil (majuscule), vide s'il n'y a pas de nom.
pub fn initiale(nom: &str) -> String {
    nom.trim()
        .chars()
        .next()
        .map(|x| x.to_uppercase().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{ago, jm, parse_float_js, parse_int_js};

    fn dt(s: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap_or_default()
    }

    #[test]
    fn ago_comme_le_js() {
        let now = dt("2026-12-16 12:00");
        assert_eq!(ago("", now), ("—".into(), String::new()));
        assert_eq!(ago("2026-12-16 12:00", now).1, "à l'instant");
        assert_eq!(
            ago("2026-12-16 11:15", now),
            ("11:15".into(), "il y a 45 min".into())
        );
        assert_eq!(ago("2026-12-16 09:00", now).1, "il y a 3 h");
        assert_eq!(
            ago("2026-12-14 10:30", now),
            ("10:30 · 14/12".into(), "il y a 2 j".into())
        );
        assert_eq!(jm("2026-12-19"), "19/12");
    }

    #[test]
    fn nombres_comme_le_js() {
        assert_eq!(parse_int_js(" 12abc"), Some(12));
        assert_eq!(parse_int_js("0"), Some(0));
        assert_eq!(parse_int_js("abc"), None);
        assert_eq!(parse_int_js("-3"), Some(-3));
        assert_eq!(parse_float_js("1,15"), Some(1.15));
        assert_eq!(parse_float_js("1.2.3"), Some(1.2));
        assert_eq!(parse_float_js("x"), None);
    }
}
