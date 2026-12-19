//! Tableau des annonces (onglet Annonces) et des liens de recherche : colonnes, badges et
//! états de ligne (score, nouvelle annonce, sélection, Gagné/Perdu, rappel).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::select::Select;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::commun::{self, ago, badge, jm, np};
use super::entete::point;
use super::{Onglet, Racine, FLASH};
use crate::systeme;
use crate::theme::{self, a, c, icone};

/// Colonnes des deux tableaux.
#[derive(Clone, Copy)]
enum Col {
    // Annonces.
    Publiee,
    ReseauAnnonce,
    TypeAnnonce,
    Lieu,
    Description,
    Tarif,
    Reponses,
    Suivi,
    Contact,
    // Liens de recherche.
    Reseau,
    Type,
    LieuLien,
    Lien,
}

impl Col {
    const ANNONCES: [Col; 9] = [
        Col::Publiee,
        Col::ReseauAnnonce,
        Col::TypeAnnonce,
        Col::Lieu,
        Col::Description,
        Col::Tarif,
        Col::Reponses,
        Col::Suivi,
        Col::Contact,
    ];
    const LIENS: [Col; 4] = [Col::Reseau, Col::Type, Col::LieuLien, Col::Lien];

    fn titre(self) -> &'static str {
        match self {
            Col::Publiee => "Publiée",
            Col::ReseauAnnonce => "Réseau",
            Col::TypeAnnonce => "Type de vidéo",
            Col::Lieu => "Lieu",
            Col::Description => "Description",
            Col::Tarif => "Tarif",
            Col::Reponses => "Réponses",
            Col::Suivi => "Suivi",
            Col::Contact => "Lien",
            Col::Reseau => "Réseau",
            Col::Type => "Type de vidéo",
            Col::LieuLien => "Lieu",
            Col::Lien => "Recherche",
        }
    }

    /// Couleur de la colonne (tableau des annonces) : trait en tête et teinte des cellules.
    fn couleur(self) -> Option<u32> {
        match self {
            Col::ReseauAnnonce | Col::Reseau => Some(theme::BLEU),
            Col::TypeAnnonce | Col::Type => Some(theme::VERT),
            Col::Lieu | Col::LieuLien => Some(theme::ORANGE),
            Col::Description => Some(theme::CYAN),
            Col::Tarif => Some(theme::ACCENT),
            Col::Reponses => Some(theme::VIO),
            Col::Suivi => Some(theme::GRIS),
            Col::Contact | Col::Lien => Some(theme::ROSE),
            _ => None,
        }
    }

    /// Cellule : largeur de base, qui rétrécit avec la fenêtre (même règle pour l'en-tête
    /// et les lignes, donc les colonnes restent alignées). Suivi et Réponses gardent la leur.
    /// Description ne rétrécit jamais (son texte est replié à sa largeur de base) : elle grandit.
    fn cellule(self) -> Div {
        let d = div().min_w_0().px(px(10.)).py(px(12.)).overflow_hidden();
        let base = |d: Div, w: f32| d.flex_basis(px(w)).flex_grow_0().flex_shrink_1();
        let d = match self {
            Col::Lien => d.flex_1(),
            Col::Publiee => base(d, 96.),
            Col::ReseauAnnonce => base(d, 116.),
            Col::TypeAnnonce => base(d, 120.),
            Col::Lieu => base(d, 104.),
            Col::Description => d.flex_basis(px(170.)).flex_grow_1().flex_shrink_0(),
            Col::Tarif => base(d, 146.),
            Col::Reponses => d.w(px(80.)).flex_none().flex().justify_center(),
            Col::Suivi => d.w(px(168.)).flex_none(),
            Col::Contact => base(d, 180.).flex().items_center().gap(px(2.)),
            Col::Reseau => d.w(px(240.)).flex_none(),
            Col::Type => d.w(px(190.)).flex_none(),
            Col::LieuLien => d.w(px(220.)).flex_none(),
        };
        match self.couleur() {
            Some(k) => d.bg(a(k, 0.10)).border_l_1().border_color(a(k, 0.3)),
            None => d,
        }
    }

    /// Cellule d'en-tête. Maquette de l'utilisateur : titre en capitales, petit et
    /// appuyé, fond teinté et trait plein de la couleur de la colonne.
    fn entete(self) -> Div {
        let d = self
            .cellule()
            .py(px(11.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(a(theme::TX, 0.72))
            .truncate()
            .child(self.titre().to_uppercase());
        match self.couleur() {
            Some(k) => d.relative().bg(a(k, 0.16)).child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .bg(a(k, 0.9)),
            ),
            None => d,
        }
    }
}

/// `\s?[€$]` à la position `p`.
fn devise(ch: &[char], p: usize) -> Option<usize> {
    let symbole = |x: char| x == '€' || x == '$';
    match (ch.get(p), ch.get(p + 1)) {
        (Some(x), _) if symbole(*x) => Some(p + 1),
        (Some(x), Some(y)) if x.is_whitespace() && symbole(*y) => Some(p + 2),
        _ => None,
    }
}

/// Fin du motif `\d[\d \u00a0]*(?:–\d[\d \u00a0]*)?\s?[€$]` commençant en `i`
/// (quantificateurs gourmands avec retour arrière, comme le moteur JavaScript).
fn fin_montant(ch: &[char], i: usize) -> Option<usize> {
    let suite = |x: char| x.is_ascii_digit() || x == ' ' || x == '\u{a0}';
    let etendre = |mut j: usize| {
        while ch.get(j).is_some_and(|x| suite(*x)) {
            j += 1;
        }
        j
    };
    if !ch.get(i)?.is_ascii_digit() {
        return None;
    }
    for e in (i + 1..=etendre(i + 1)).rev() {
        if ch.get(e) == Some(&'–') && ch.get(e + 1).is_some_and(char::is_ascii_digit) {
            for e2 in (e + 2..=etendre(e + 2)).rev() {
                if let Some(f) = devise(ch, e2) {
                    return Some(f);
                }
            }
        }
        if let Some(f) = devise(ch, e) {
            return Some(f);
        }
    }
    None
}

/// Découpe un tarif en (texte, montant en gras, conversion grisée) comme `tarifHtml`.
fn segments_tarif(s: &str) -> Vec<(String, u8)> {
    let ch: Vec<char> = s.chars().collect();
    let octet = |ix: usize| ch[..ix].iter().map(|x| x.len_utf8()).sum::<usize>();
    let montant = (0..ch.len()).find_map(|i| fin_montant(&ch, i).map(|f| (octet(i), octet(f))));
    let conv = s
        .find("(≈")
        .and_then(|d| s[d..].find(')').map(|f| (d, d + f + 1)));
    let mut bornes: Vec<(usize, usize, u8)> = Vec::new();
    if let Some((d, f)) = montant {
        bornes.push((d, f, 1));
    }
    if let Some((d, f)) = conv {
        if bornes.iter().all(|(bd, bf, _)| f <= *bd || d >= *bf) {
            bornes.push((d, f, 2));
        }
    }
    bornes.sort();
    let mut out = Vec::new();
    let mut pos = 0;
    for (d, f, k) in bornes {
        if d > pos {
            out.push((s[pos..d].to_string(), 0));
        }
        out.push((s[d..f].to_string(), k));
        pos = f;
    }
    if pos < s.len() {
        out.push((s[pos..].to_string(), 0));
    }
    out
}

/// « Facebook (scan) » → (« Facebook », « scan »).
fn decouper_reseau(r: &str) -> (&str, &str) {
    match (r.rfind(" ("), r.strip_suffix(')')) {
        (Some(i), Some(_)) => (&r[..i], &r[i + 2..r.len() - 1]),
        _ => (r, ""),
    }
}

/// Réseau : point de couleur, nom complet, mode (« scan », « manuel ») en discret.
fn cellule_reseau(r: &str) -> Div {
    let (nom, suf) = decouper_reseau(r);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .child(point(theme::couleur_reseau(nom), 7.))
        .child(
            div()
                .text_color(a(theme::TX, 0.9))
                .whitespace_nowrap()
                .child(nom.to_string()),
        )
        .when(!suf.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(12.5))
                    .text_color(c(theme::DISCRET))
                    .child(suf.to_string()),
            )
        })
}

fn pil_type(t: &str) -> Option<Div> {
    (!t.is_empty() && t != "—").then(|| {
        div()
            .flex_none()
            .px(px(9.))
            .py(px(1.))
            .rounded_full()
            .border_1()
            .border_color(a(theme::VERT, 0.4))
            .bg(a(theme::VERT, 0.12))
            .text_size(px(12.5))
            .text_color(c(theme::TX))
            .whitespace_nowrap()
            .child(t.to_string())
    })
}

fn arreter(_: &MouseDownEvent, _: &mut Window, cx: &mut App) {
    cx.stop_propagation();
}

/// Petit bouton à icône d'une ligne (fiche, ignorer).
fn action(
    id: impl Into<ElementId>,
    chemin: &'static str,
    aide: &'static str,
    survol: u32,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(aide)
        .flex_none()
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(move |s| s.bg(a(survol, 0.16)))
        .child(icone(chemin, 17., a(theme::TX, 0.82)))
        .tooltip(move |w, cx| Tooltip::new(aide).build(w, cx))
        .on_mouse_down(MouseButton::Left, arreter)
}

impl Racine {
    pub(super) fn render_tableau(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let onglet = self.onglet;
        let colonnes: &[Col] = if onglet == Onglet::Liens {
            &Col::LIENS
        } else {
            &Col::ANNONCES
        };
        let entete = div()
            .w_full()
            .flex()
            .flex_none()
            .px(px(10.))
            .border_b_1()
            .border_color(theme::trait_())
            // Place du trait de score des lignes, pour aligner les colonnes.
            .when(onglet != Onglet::Liens, |d| {
                d.child(div().flex_none().w(px(3.)))
            })
            .children(colonnes.iter().map(|k| {
                let e = k.entete();
                if matches!(k, Col::Contact | Col::Lien) {
                    e.relative().child(self.repere("col-lien"))
                } else {
                    e
                }
            }));
        let n = match onglet {
            Onglet::Liens => self.liens_affiches().count(),
            _ => self.visibles.len(),
        };
        let corps = if n == 0 {
            let texte = if !self.charge {
                "Chargement…"
            } else if onglet == Onglet::Liens && !self.config.textes("liens_retires").is_empty() {
                "Liste de recherche vidée. « Rétablir les liens retirés » la remet."
            } else if onglet == Onglet::Liens {
                "Active au moins une région et un type de vidéo."
            } else if !self.rows.is_empty() || self.filtre == super::Filtre::Ignorees {
                "Aucune annonce dans ce filtre."
            } else {
                "Aucune annonce pour le moment. Active l'extension (logo Search en couleur) puis défile sur Facebook, Instagram, X, LinkedIn ou un site d'emploi (Indeed, HelloWork, France Travail, Welcome to the Jungle) : les annonces arrivent ici en direct."
            };
            div()
                .flex_1()
                .flex()
                .justify_center()
                .px(px(24.))
                .py(px(64.))
                .text_color(c(theme::MU))
                .text_size(px(15.))
                .line_height(px(22.))
                .child(div().max_w(px(560.)).text_center().child(texte))
                .into_any_element()
        } else {
            list(
                self.liste.clone(),
                cx.processor(|this, ix: usize, window, cx| this.ligne(ix, window, cx)),
            )
            .flex_1()
            .into_any_element()
        };
        let outils = match onglet {
            Onglet::Liens => self.render_ouvrir_reseau(cx).into_any_element(),
            _ => self.render_filtres(cx).into_any_element(),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme::verre())
            .border_1()
            .border_color(theme::trait_())
            .rounded(theme::R_PANNEAU)
            .shadow(theme::ombre())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(10.))
                    .child(div().flex_1().min_w(px(320.)).child(outils))
                    .child(self.render_menus(cx)),
            )
            .children(self.render_lot(cx))
            .child(entete)
            .child(corps)
    }

    fn ligne(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.onglet {
            Onglet::Liens => self.ligne_lien(ix, cx),
            _ => self.ligne_annonce(ix, window, cx),
        }
    }

    fn ligne_lien(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(l) = self.liens_affiches().nth(ix) else {
            return div().into_any_element();
        };
        let url = l.url.clone();
        let a_retirer = l.url.clone();
        div()
            .id(("lien", ix))
            .w_full()
            .flex()
            .items_center()
            .px(px(10.))
            .border_b_1()
            .border_color(a(theme::BLANC, 0.05))
            .text_size(px(14.5))
            .cursor_pointer()
            .hover(|s| s.bg(a(theme::BLANC, 0.04)))
            .on_click(cx.listener(move |_, _, _, cx| {
                systeme::ouvrir_url(&url, cx);
            }))
            .child(Col::Reseau.cellule().child(cellule_reseau(&l.reseau)))
            .child(
                Col::Type.cellule().flex().child(
                    pil_type(&l.type_)
                        .map_or_else(|| np("—").into_any_element(), |d| d.into_any_element()),
                ),
            )
            .child(Col::LieuLien.cellule().truncate().child(l.lieu.clone()))
            .child(
                Col::Lien
                    .cellule()
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_color(c(theme::ACCENT))
                            .child("Ouvrir la recherche")
                            .child(icone("icons/external-link.svg", 15., c(theme::ACCENT))),
                    )
                    .child(
                        action(
                            ("retirer-lien", ix as u64),
                            "icons/s-x.svg",
                            "Retirer ce lien de la liste",
                            theme::ROUGE,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.retirer_liens(vec![a_retirer.clone()], window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    fn ligne_annonce(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(r) = self
            .visibles
            .get(ix)
            .and_then(|i| self.rows.get(*i))
            .cloned()
        else {
            return div().into_any_element();
        };
        let select = self.select_statut(r.id, &r.statut, window, cx);
        let maintenant = chrono::Local::now().naive_local();
        let (h, il_y_a) = ago(&r.date, maintenant);
        let s = (r.score as f32 / 14.0).clamp(0.0, 1.0);
        let neuf = self.nouveaux.get(&r.id).copied();
        let fini = r.statut == "Gagné" || r.statut == "Perdu";
        let choisie = self.selection.contains(&r.id);
        let id = r.id;
        let url = r.url.clone();

        let (nom_reseau, mode) = decouper_reseau(&r.reseau);
        let nom_complet = r.reseau.clone();
        let reseau = Col::ReseauAnnonce
            .cellule()
            .text_size(px(14.))
            .child(
                div()
                    .id(("rs", id as u64))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .min_w_0()
                    .tooltip(move |w, cx| Tooltip::new(nom_complet.clone()).build(w, cx))
                    .child(
                        div()
                            .flex_none()
                            .child(point(theme::couleur_reseau(nom_reseau), 7.)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(a(theme::TX, 0.9))
                            .child(nom_reseau.to_string()),
                    ),
            )
            .when(!mode.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(2.))
                        .pl(px(14.))
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(c(theme::DISCRET))
                        .child(mode.to_string()),
                )
            });

        let type_video =
            Col::TypeAnnonce
                .cellule()
                .flex()
                .items_start()
                .child(pil_type(&r.type_).map_or_else(
                    || np("—").into_any_element(),
                    |d| d.flex_shrink_1().min_w_0().truncate().into_any_element(),
                ));

        let description = Col::Description.cellule().child(
            div()
                .text_size(px(14.5))
                .line_height(px(19.))
                .text_color(a(theme::TX, 0.86))
                .line_clamp(3)
                .text_ellipsis()
                .child(if r.resume.is_empty() {
                    "Ouvrir l’annonce".to_string()
                } else {
                    r.resume.clone()
                }),
        );

        let lieu =
            Col::Lieu
                .cellule()
                .text_size(px(14.))
                .child(if r.lieu.is_empty() || r.lieu == "—" {
                    np("—").into_any_element()
                } else {
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(r.lieu.clone())
                        .into_any_element()
                });

        let tarif = Col::Tarif.cellule().child(if r.tarifs.is_empty() {
            np("pas précisé").into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .text_size(px(14.))
                .line_height(px(18.))
                .children(r.tarifs.iter().enumerate().map(|(i, t)| {
                    div()
                        .when(i > 0, |d| {
                            d.mt(px(4.))
                                .pt(px(4.))
                                .border_t_1()
                                .border_color(theme::trait_())
                        })
                        .child(div().flex().flex_wrap().children(
                            segments_tarif(t).into_iter().map(|(x, k)| {
                                match k {
                                    1 => div()
                                        .text_color(c(theme::ACCENT))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(x),
                                    2 => {
                                        div().text_color(c(theme::MU)).text_size(px(12.5)).child(x)
                                    }
                                    _ => div().child(x),
                                }
                            }),
                        ))
                }))
                .into_any_element()
        });

        let reponses = Col::Reponses.cellule().child(match r.reponses {
            None => np("—").into_any_element(),
            Some(n) => {
                let chaud = n >= 10;
                div()
                    .min_w(px(34.))
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .font_family(theme::TITRE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(15.))
                    .border_1()
                    .border_color(a(theme::VIO, 0.35))
                    .bg(if chaud {
                        a(theme::ACCENT, 0.16)
                    } else {
                        a(theme::VIO, 0.16)
                    })
                    .text_color(if chaud {
                        c(theme::ACCENT)
                    } else {
                        c(theme::TX)
                    })
                    .child(n.to_string())
                    .into_any_element()
            }
        });

        let suivi = Col::Suivi
            .cellule()
            .on_mouse_down(MouseButton::Left, arreter)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(10.))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::trait_())
                    .bg(theme::verre())
                    .text_size(px(13.5))
                    .child(point(theme::couleur_statut(&r.statut), 7.))
                    .child(
                        div().flex_1().min_w_0().child(
                            Select::new(&select)
                                .id(("st", id as u64))
                                .small()
                                .appearance(false),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .mt(px(5.))
                    .when(r.saisir, |d| {
                        d.child(badge("⚡ à saisir", theme::ACCENT, 0.14))
                    })
                    .when(!r.rappel.is_empty(), |d| {
                        let k = if r.rappel_du {
                            theme::ROUGE
                        } else {
                            theme::VIO
                        };
                        d.child(badge(format!("⏰ {}", jm(&r.rappel)), k, 0.14))
                    })
                    .when(!r.note.is_empty(), |d| {
                        let note = r.note.clone();
                        d.child(
                            div()
                                .id(("note", id as u64))
                                .child(badge("📝 note", theme::GRIS, 0.14))
                                .tooltip(move |w, cx| Tooltip::new(note.clone()).build(w, cx)),
                        )
                    })
                    .when(!r.deja.is_empty(), |d| {
                        d.child(badge(r.deja.clone(), theme::ORANGE, 0.14))
                    }),
            );

        let publiee = Col::Publiee
            .cellule()
            .child(
                div()
                    .text_size(px(14.))
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(if neuf.is_some() {
                        c(theme::ACCENT)
                    } else {
                        c(theme::TX)
                    })
                    .child(h),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(c(theme::MU))
                    .child(format!(
                        "{}{il_y_a}",
                        if r.publie { "" } else { "détectée · " }
                    )),
            );

        let liste_fiche: Vec<i64> = self
            .visibles
            .iter()
            .filter_map(|i| self.rows.get(*i).map(|x| x.id))
            .collect();
        let a_ouvrir = r.url.clone();
        let contact = Col::Contact
            .cellule()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .child(if r.auteur.is_empty() {
                        np("—").into_any_element()
                    } else {
                        let auteur = r.auteur.clone();
                        div()
                            .id(("auteur", id as u64))
                            .truncate()
                            .child(r.auteur.clone())
                            .tooltip(move |w, cx| Tooltip::new(auteur.clone()).build(w, cx))
                            .into_any_element()
                    }),
            )
            .child(
                action(
                    ("ouvrir", id as u64),
                    "icons/carte/external-link.svg",
                    "Ouvrir l'annonce (sa page d'origine)",
                    theme::BLEU,
                )
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    systeme::ouvrir_url(&a_ouvrir, cx);
                }),
            )
            .child(
                action(
                    ("mb", id as u64),
                    "icons/s-mail.svg",
                    "Fiche client et message proposé",
                    theme::ACCENT,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.ouvrir_fiche(id, liste_fiche.clone(), window, cx);
                })),
            )
            .child(
                action(
                    ("x", id as u64),
                    "icons/s-x.svg",
                    "Ignorer cette annonce",
                    theme::ROUGE,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.changer_statut(id, "Ignoré", window, cx);
                })),
            );

        let ligne = div()
            .id(("ligne", id as u64))
            .w_full()
            .flex()
            .px(px(10.))
            .border_b_1()
            .border_color(a(theme::BLANC, 0.05))
            .cursor_pointer()
            .when(fini, |d| d.opacity(0.5))
            .when(choisie, |d| d.bg(a(theme::BLEU, 0.14)))
            .hover(|s| s.bg(a(theme::BLANC, 0.04)))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.modifiers().control {
                    if !this.selection.remove(&id) {
                        this.selection.insert(id);
                    }
                    cx.notify();
                } else {
                    systeme::ouvrir_url(&url, cx);
                }
            }))
            .child(
                // Score : trait jaune citron d'autant plus visible que l'annonce est pertinente.
                div()
                    .flex_none()
                    .w(px(3.))
                    .my(px(12.))
                    .rounded_full()
                    .bg(a(theme::ACCENT, 0.08 + s * 0.8)),
            )
            .child(publiee)
            .child(reseau)
            .child(type_video)
            .child(lieu)
            .child(description)
            .child(tarif)
            .child(reponses)
            .child(suivi)
            .child(contact);

        match neuf.filter(|t| t.elapsed() < FLASH) {
            Some(_) if self.animations => ligne
                .with_animation(
                    ("neuf", id as u64),
                    Animation::new(FLASH).with_easing(ease_out_quint()),
                    |d, t| d.bg(a(theme::ACCENT, 0.16 * (1.0 - t))),
                )
                .into_any_element(),
            _ => ligne.into_any_element(),
        }
    }

    /// Liens de recherche : choix du site (menu), « Ouvrir les N recherches » du site choisi
    /// (Tkinter P74 : ouvrir toutes les recherches d'un réseau) et « Rétablir ».
    fn render_ouvrir_reseau(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sites: Vec<(String, usize)> = Vec::new();
        for l in &self.liens {
            match sites.iter_mut().find(|(n, _)| *n == l.reseau) {
                Some((_, k)) => *k += 1,
                None => sites.push((l.reseau.clone(), 1)),
            }
        }
        let choix = self.site_liens.clone();
        let affiches = self.liens_affiches().count();
        let retires = self.config.textes("liens_retires").len();
        let titre = match &choix {
            Some(s) => format!("Site : {s} ({affiches})"),
            None => format!("Site : tous ({})", self.liens.len()),
        };
        let vue = cx.entity();
        let mut options: Vec<(Option<String>, String)> =
            vec![(None, format!("Tous les sites ({})", self.liens.len()))];
        options.extend(
            sites
                .iter()
                .map(|(nom, n)| (Some(nom.clone()), format!("{nom} ({n})"))),
        );
        let choix_menu = choix.clone();
        let menu = Popover::new("site-liens")
            .anchor(Anchor::TopLeft)
            .trigger(
                Button::new("site-liens-b")
                    .label(titre)
                    .dropdown_caret(true)
                    .ghost()
                    .small()
                    .rounded_full()
                    .border_1()
                    .border_color(a(theme::BLEU, 0.4))
                    .bg(theme::verre())
                    .text_size(px(13.5)),
            )
            .content(move |_, _, cx| {
                let popover = cx.entity();
                div()
                    .id("site-liens-m")
                    .min_w(px(260.))
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .text_size(px(14.))
                    .children(options.iter().enumerate().map(|(i, (site, texte))| {
                        let on = *site == choix_menu;
                        let (site, vue, popover) = (site.clone(), vue.clone(), popover.clone());
                        div()
                            .id(("site", i))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|s| s.bg(a(theme::BLANC, 0.06)))
                            .child(div().w(px(14.)).text_color(c(theme::ACCENT)).child(if on {
                                "✓"
                            } else {
                                ""
                            }))
                            .child(texte.clone())
                            .on_click(move |_, window, app| {
                                vue.update(app, |r, cx| r.choisir_site_liens(site.clone(), cx));
                                popover.update(app, |p, cx| p.dismiss(window, cx));
                            })
                    }))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(commun::ext(
                "Chaque lien ouvre une recherche toute prête sur un site. Choisis un site, puis ouvre ses recherches une par une ou toutes d'un coup.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .when(!sites.is_empty(), |d| {
                        d.child(div().relative().child(menu).child(self.repere("site-liens")))
                    })
                    .when_some(choix, |d, site| {
                        d.child(
                            commun::bouton(
                                "ouvrir-site",
                                format!("Ouvrir les {affiches} recherches"),
                                commun::Genre::Principal,
                            )
                            .py(px(6.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let urls: Vec<String> =
                                    this.liens_affiches().map(|l| l.url.clone()).collect();
                                this.confirmer(
                                    "Ouvrir",
                                    format!("Ouvrir {} onglets pour « {site} » ?", urls.len()),
                                    window,
                                    cx,
                                    move |_, _, cx| {
                                        for u in &urls {
                                            systeme::ouvrir_url(u, cx);
                                        }
                                    },
                                );
                            })),
                        )
                    })
                    .when(retires > 0, |d| {
                        d.child(
                            div()
                                .id("retablir-liens")
                                .role(Role::Button)
                                .cursor_pointer()
                                .text_size(px(13.5))
                                .text_color(c(theme::ACCENT))
                                .hover(|s| s.underline())
                                .child(format!("Rétablir les liens retirés ({retires})"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.retablir_liens(window, cx)
                                })),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{decouper_reseau, segments_tarif};

    #[test]
    fn tarif_montant_et_conversion() {
        let s = segments_tarif("Budget : 500 $ (≈ 463 €)");
        assert_eq!(
            s,
            vec![
                ("Budget : ".to_string(), 0),
                ("500 $".to_string(), 1),
                (" ".to_string(), 0),
                ("(≈ 463 €)".to_string(), 2)
            ]
        );
        let s = segments_tarif("1 200–1 500 € la journée");
        assert_eq!(s[0], ("1 200–1 500 €".to_string(), 1));
        assert_eq!(
            segments_tarif("pas de prix"),
            vec![("pas de prix".to_string(), 0)]
        );
    }

    #[test]
    fn reseau_et_suffixe() {
        assert_eq!(decouper_reseau("Facebook (scan)"), ("Facebook", "scan"));
        assert_eq!(decouper_reseau("Manuel"), ("Manuel", ""));
    }
}
