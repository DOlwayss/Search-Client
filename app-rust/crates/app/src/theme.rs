//! Palette de Search Clients (choisie par l'utilisateur le 2026-12-16) : Charcoal `#0C0906`,
//! Smoke Shade `#231A12`, Molten Amber `#FFB23F`, Ember Red `#FF5A36` ; panneaux de verre fumé,
//! statuts en points de couleur.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{px, rgb, svg, App, BoxShadow, Hsla, IntoElement, Pixels, Styled};

/// Texte courant : la police de Windows 11.
pub const POLICE: &str = "Segoe UI Variable Text";
/// Titres et grands chiffres.
pub const TITRE: &str = "Segoe UI Variable Display";

// Fond et texte.
pub const BG: u32 = 0x0c0906;
/// Smoke Shade : panneaux, fenêtres, menus.
pub const FUMEE: u32 = 0x231a12;
pub const TX: u32 = 0xf6efe7;
pub const MU: u32 = 0xa89a8b;
pub const DISCRET: u32 = 0x6e6257;
pub const BLANC: u32 = 0xffffff;
pub const NOIR: u32 = 0x000000;

// Accent et lueur.
/// Molten Amber : chiffres clés, courbes, actions mises en avant.
pub const ACCENT: u32 = 0xffb23f;
/// Ember Red : lueur du fond, alertes, rappels, fermeture.
pub const BRAISE: u32 = 0xff5a36;
pub const ORANGE: u32 = BRAISE;

// Couleurs d'état (points, courbes, badges).
pub const VERT: u32 = 0x5fd38d;
pub const BLEU: u32 = 0x6aa8f0;
pub const VIO: u32 = 0xa98bf5;
pub const JAUNE: u32 = ACCENT;
pub const ROUGE: u32 = BRAISE;
pub const GRIS: u32 = 0x8f8880;
pub const ROSE: u32 = 0xec7fb5;
pub const CYAN: u32 = 0x5cc8d8;

// Anciens noms, gardés pour les écrans qui les utilisent.
pub const C1: u32 = BLEU;
pub const C2: u32 = VERT;
pub const C3: u32 = ORANGE;
pub const C4: u32 = ROUGE;

/// Rayons : grands panneaux, cartes internes, champs.
pub const R_PANNEAU: Pixels = px(22.);
pub const R_CARTE: Pixels = px(16.);

/// Couleur `c` avec l'opacité `alpha` (équivalent de `rgba(r,g,b,alpha)`).
pub fn a(c: u32, alpha: f32) -> Hsla {
    let mut h: Hsla = rgb(c).into();
    h.a = alpha;
    h
}

pub fn c(c: u32) -> Hsla {
    rgb(c).into()
}

/// Fond « verre » des panneaux et pilules.
pub fn verre() -> Hsla {
    a(FUMEE, 0.62)
}

/// Fond « verre » plus dense (cartes posées sur un panneau, survol).
pub fn verre_fort() -> Hsla {
    a(0x3a2c20, 0.70)
}

/// Trait fin des bordures.
pub fn trait_() -> Hsla {
    a(0xffd9b0, 0.09)
}

/// Ombre portée douce des panneaux.
pub fn ombre() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: a(NOIR, 0.35),
        offset: gpui_kit::point(px(0.), px(18.)),
        blur_radius: px(48.),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// Icône SVG embarquée (`icons/s-<nom>.svg` ou une icône de la bibliothèque).
pub fn icone(chemin: &'static str, taille: f32, couleur: Hsla) -> impl IntoElement {
    svg()
        .path(chemin)
        .flex_none()
        .size(px(taille))
        .text_color(couleur)
}

/// Couleur du point d'un réseau.
pub fn couleur_reseau(nom: &str) -> u32 {
    if nom.starts_with("Carte") {
        return ACCENT;
    }
    if nom.starts_with("France Travail") {
        return 0x6fd3ff;
    }
    if nom.starts_with("Welcome to the Jungle") {
        return 0xffe066;
    }
    match nom.split(' ').next().unwrap_or("") {
        "Indeed" => 0x7fa7ff,
        "HelloWork" => 0xb48cff,
        "Facebook" => BLEU,
        "Instagram" => ROSE,
        "X" => 0xe8e4df,
        "TikTok" => CYAN,
        "LinkedIn" => 0x4f8ff0,
        "Reddit" => ORANGE,
        _ => GRIS,
    }
}

/// Couleur du point d'un statut de suivi.
pub fn couleur_statut(statut: &str) -> u32 {
    match statut {
        "Contacté" => BLEU,
        "Gagné" => ACCENT,
        "Relancé" => BRAISE,
        "Perdu" | "Ignoré" => GRIS,
        _ => VERT,
    }
}

pub fn appliquer(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = POLICE.into();
        theme.mono_font_family = "Cascadia Mono".into();
        theme.background = c(BG);
        theme.foreground = c(TX);
        theme.muted_foreground = c(MU);
        theme.border = a(BLANC, 0.12);
        theme.input = a(BLANC, 0.14);
        theme.popover = c(FUMEE);
        theme.popover_foreground = c(TX);
        theme.primary = c(ACCENT);
        theme.primary_foreground = c(BG);
        theme.accent = a(BLANC, 0.08);
        theme.ring = a(ACCENT, 0.7);
        theme.link = c(ACCENT);
        theme.radius = px(10.);
    });
}
