//! Onglets Activité (journal des analyses) et Bilan (entonnoir et taux de gain).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::services::prospects::LigneTaux;

use super::commun::np;
use super::Racine;
use crate::theme::{self, a, c};

fn boite() -> Stateful<Div> {
    div()
        .id("boite")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .bg(theme::verre())
        .border_1()
        .border_color(theme::trait_())
        .rounded(theme::R_PANNEAU)
        .shadow(theme::ombre())
}

fn vide(texte: &'static str) -> Div {
    div()
        .px(px(24.))
        .py(px(64.))
        .flex()
        .justify_center()
        .text_color(c(theme::MU))
        .text_size(px(15.))
        .child(texte)
}

fn th(texte: &'static str, largeur: Option<f32>) -> Div {
    let d = div()
        .px(px(14.))
        .pt(px(16.))
        .pb(px(10.))
        .text_size(px(13.5))
        .text_color(c(theme::MU))
        .child(texte);
    match largeur {
        Some(l) => d.w(px(l)).flex_none(),
        None => d.flex_1().min_w_0(),
    }
}

fn td(largeur: Option<f32>) -> Div {
    let d = div().px(px(14.)).py(px(11.)).min_w_0();
    match largeur {
        Some(l) => d.w(px(l)).flex_none(),
        None => d.flex_1(),
    }
}

impl Racine {
    pub(super) fn render_activite(&self, _: &mut Context<Self>) -> impl IntoElement {
        const L: [Option<f32>; 6] = [
            Some(90.),
            Some(120.),
            Some(150.),
            Some(70.),
            Some(110.),
            None,
        ];
        let entete = div()
            .flex()
            .border_b_1()
            .border_color(theme::trait_())
            .child(th("Heure", L[0]))
            .child(th("Verdict", L[1]))
            .child(th("Type", L[2]))
            .child(th("Score", L[3]))
            .child(th("Publié", L[4]))
            .child(th("Texte analysé (début)", L[5]));
        let corps = if self.journal.is_empty() {
            vec![vide("Aucune publication analysée pour le moment. Active l’extension (logo Search en couleur) et défile sur Facebook.").into_any_element()]
        } else {
            self.journal
                .iter()
                .map(|x| {
                    let couleur = match x.verdict {
                        "Pertinente" => theme::VERT,
                        "Exclue" => theme::C4,
                        _ => theme::MU,
                    };
                    div()
                        .flex()
                        .border_b_1()
                        .border_color(a(theme::BLANC, 0.05))
                        .text_size(px(14.))
                        .child(td(L[0]).child(x.t.clone()))
                        .child(td(L[1]).text_color(c(couleur)).child(x.verdict).when(
                            !x.raison.is_empty(),
                            |d| {
                                d.child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(c(theme::MU))
                                        .child(x.raison.clone()),
                                )
                            },
                        ))
                        .child(td(L[2]).child(x.type_.clone()))
                        .child(td(L[3]).child(x.score.to_string()))
                        .child(td(L[4]).child(if x.publie.is_empty() {
                            "?".to_string()
                        } else {
                            x.publie.clone()
                        }))
                        .child(td(L[5]).child(x.texte.clone()))
                        .into_any_element()
                })
                .collect()
        };
        boite().child(entete).children(corps)
    }

    pub(super) fn render_bilan(&self, _: &mut Context<Self>) -> impl IntoElement {
        let Some(b) = &self.bilan else {
            return boite().child(vide("Chargement…"));
        };
        let carte = |v: String, l: &'static str| {
            div()
                .flex_1()
                .min_w(px(150.))
                .px(px(18.))
                .py(px(16.))
                .border_1()
                .border_color(theme::trait_())
                .rounded(theme::R_CARTE)
                .bg(a(theme::NOIR, 0.18))
                .child(
                    div()
                        .font_family(theme::TITRE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(30.))
                        .child(v),
                )
                .child(div().text_size(px(13.5)).text_color(c(theme::MU)).child(l))
        };
        let taux = if b.contactes > 0 {
            format!(
                "{} %",
                (100.0 * b.gagnes as f64 / b.contactes as f64).round()
            )
        } else {
            "—".into()
        };
        boite()
            .px(px(22.))
            .py(px(20.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(14.))
                    .child(carte(b.total.to_string(), "Annonces suivies"))
                    .child(carte(b.contactes.to_string(), "Contactées"))
                    .child(carte(b.gagnes.to_string(), "Gagnées"))
                    .child(carte(taux, "Taux de gain")),
            )
            .child(table_taux("Par type de vidéo", "Type", &b.types))
            .child(table_taux("Par réseau", "Réseau", &b.reseaux))
    }
}

fn table_taux(titre: &'static str, col: &'static str, l: &[LigneTaux]) -> Div {
    let cell = |d: Div| {
        d.px(px(12.))
            .py(px(8.))
            .border_b_1()
            .border_color(theme::trait_())
    };
    let entete = div()
        .flex()
        .text_size(px(13.5))
        .text_color(c(theme::MU))
        .child(cell(div().flex_1()).child(col))
        .children(
            ["Annonces", "Contactées", "Gagnées", "Perdues"]
                .map(|t| cell(div().w(px(110.))).child(t)),
        )
        .child(cell(div().w(px(170.))).child("Taux de gain"));
    let lignes: Vec<AnyElement> = if l.is_empty() {
        vec![vide("Aucune donnée pour le moment.").into_any_element()]
    } else {
        l.iter()
            .map(|x| {
                let t = x.taux.map(|t| (t * 100.0).round());
                div()
                    .flex()
                    .text_size(px(14.))
                    .child(cell(div().flex_1()).child(x.nom.clone()))
                    .children(
                        [x.total, x.contactes, x.gagnes, x.perdus]
                            .map(|n| cell(div().w(px(110.))).child(n.to_string())),
                    )
                    .child(
                        cell(div().w(px(170.)).flex().items_center()).child(match t {
                            None => np("—").into_any_element(),
                            Some(p) => div()
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .h(px(7.))
                                        .mr(px(8.))
                                        .rounded(px(6.))
                                        .bg(a(theme::BLANC, 0.1))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative((p / 100.0) as f32))
                                                .bg(c(theme::ACCENT)),
                                        ),
                                )
                                .child(format!("{p} %"))
                                .into_any_element(),
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    };
    div()
        .child(
            div()
                .mt(px(20.))
                .mb(px(10.))
                .font_family(theme::TITRE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(17.))
                .child(titre),
        )
        .child(entete)
        .children(lignes)
}
