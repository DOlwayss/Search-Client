//! Cadre de l'écran principal : barre d'icônes à gauche, en-tête (titre, extension, son,
//! devise, fond, ajout, Mon profil), bandeaux, panneau d'accueil (indicateurs, extension en
//! direct, rappels du jour), barre d'outils du tableau (filtres, menus, statut en lot).

use std::time::{Duration, Instant};

use gpui_kit::component::select::Select;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{json, Map, Value};

use super::commun::{self, bouton, Genre};
use super::{Filtre, Onglet, Racine};
use crate::systeme;
use crate::theme::{self, a, c, icone};

/// Un signal de l'extension est « récent » pendant 20 s (`majExt`).
const RECENT: Duration = Duration::from_secs(20);

/// Hauteur de fenêtre sous laquelle le panneau d'accueil est masqué (le tableau d'abord).
const HAUTEUR_ACCUEIL: f32 = 700.;

fn patch(cle: &str, v: Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(cle.to_string(), v);
    m
}

/// Point de couleur (statut, réseau, indicateur).
pub fn point(couleur: u32, taille: f32) -> Div {
    div()
        .flex_none()
        .size(px(taille))
        .rounded_full()
        .bg(c(couleur))
}

/// Bouton rond à icône de l'en-tête et de la barre latérale.
fn bouton_icone(
    id: &'static str,
    chemin: &'static str,
    aide: &'static str,
    actif: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(aide)
        .flex_none()
        .size(px(40.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(14.))
        .cursor_pointer()
        .when(actif, |d| {
            d.bg(theme::verre_fort())
                .border_1()
                .border_color(a(theme::BLANC, 0.12))
        })
        .hover(|s| s.bg(theme::verre_fort()))
        .child(icone(
            chemin,
            20.,
            if actif { c(theme::TX) } else { c(theme::MU) },
        ))
        .tooltip(move |w, cx| Tooltip::new(aide).build(w, cx))
}

/// Largeur de la barre latérale repliée / dépliée.
pub const LATERALE: f32 = 64.;
const LATERALE_OUVERTE: f32 = 224.;

/// Entrée de la barre latérale : icône (avec point d'état éventuel) puis son nom, révélé
/// quand la barre se déplie.
fn entree_nav(
    id: &'static str,
    chemin: &'static str,
    libelle: &'static str,
    actif: bool,
    etat: Option<u32>,
    ouverte: bool,
) -> Stateful<Div> {
    let teinte = if actif { c(theme::TX) } else { c(theme::MU) };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(libelle)
        .relative()
        .flex_none()
        .h(px(40.))
        .w_full()
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(11.))
        .rounded(px(14.))
        .cursor_pointer()
        .when(actif, |d| d.bg(theme::verre_fort()))
        .hover(|s| s.bg(theme::verre_fort()))
        .child(
            div()
                .relative()
                .flex_none()
                .child(icone(chemin, 18., teinte))
                .children(etat.map(|couleur| {
                    point(couleur, 8.)
                        .absolute()
                        .top(px(-3.))
                        .right(px(-4.))
                        .border_1()
                        .border_color(c(theme::BG))
                })),
        )
        .child(
            div()
                .whitespace_nowrap()
                .text_size(px(15.))
                .text_color(teinte)
                .when(actif, |d| d.font_weight(FontWeight::MEDIUM))
                .when(!ouverte, |d| d.opacity(0.))
                .child(libelle),
        )
}

/// État court de l'extension pour l'en-tête et la barre latérale.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EtatExt {
    Silence,
    Off,
    On,
}

impl EtatExt {
    pub(super) fn couleur(self) -> u32 {
        match self {
            EtatExt::Silence => theme::DISCRET,
            EtatExt::Off => theme::JAUNE,
            EtatExt::On => theme::VERT,
        }
    }
}

impl Racine {
    pub(super) fn render_bandeaux(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bandeau = |id: &'static str,
                       texte: SharedString,
                       couleur: u32,
                       cx: &mut Context<Self>,
                       fermer: fn(&mut Racine)| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_3()
                .mb(px(12.))
                .px(px(16.))
                .py(px(10.))
                .rounded(theme::R_CARTE)
                .border_1()
                .border_color(a(couleur, 0.4))
                .bg(a(couleur, 0.10))
                .text_size(px(14.))
                .child(point(couleur, 8.))
                .child(div().flex_1().child(texte))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-x")))
                        .role(Role::Button)
                        .aria_label("Fermer")
                        .p(px(4.))
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::verre_fort()))
                        .child(icone("icons/s-x.svg", 16., c(theme::MU)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            fermer(this);
                            cx.notify();
                        })),
                )
                .into_any_element()
        };
        let mut v = Vec::new();
        if let Some(t) = self.avertissement.clone() {
            v.push(bandeau("b-avert", t, theme::ORANGE, cx, |r| {
                r.avertissement = None
            }));
        }
        if let Some(t) = self.erreur.clone() {
            v.push(bandeau("b-erreur", t, theme::ROUGE, cx, |r| {
                r.erreur = None
            }));
        }
        if let Some(t) = self.info.clone() {
            v.push(bandeau("b-info", t, theme::VERT, cx, |r| r.info = None));
        }
        v
    }

    /// Texte complet, texte court et état de l'extension (`majExt`, 5 états).
    pub(super) fn pastille(&self) -> (String, String, EtatExt) {
        let x = self.etat.extension();
        let now = Instant::now();
        let recent =
            |t: Option<Instant>| t.is_some_and(|t| now.saturating_duration_since(t) < RECENT);
        let (ping, scan) = (recent(x.ping), recent(x.derniere_analyse));
        if !ping && !scan {
            return (
                "Extension : aucun signal (extension non rechargée, page non rechargée ou ancienne version)".into(),
                "Extension : aucun signal".into(),
                EtatExt::Silence,
            );
        }
        let bilan = format!(
            "{} analysées, {} pertinentes, {} envoyées, {} exclues",
            x.analysees, x.pertinentes, x.envoyees, x.exclues
        );
        if !ping {
            return (
                format!("Extension : {bilan}"),
                format!("Extension : {} analysées", x.analysees),
                EtatExt::On,
            );
        }
        if !search_core::services::ingest::extension_a_jour(&x.v) {
            // Extension pas rechargée après une mise à jour : ses règles ne sont plus les bonnes.
            let v = if x.v.is_empty() {
                "ancienne version".to_string()
            } else {
                format!("v{}", x.v)
            };
            return (
                format!(
                    "Extension {v} : recharge-la dans chrome://extensions (bouton ↻), version attendue {}",
                    search_core::services::ingest::VERSION_EXTENSION
                ),
                format!("Extension à recharger ({v})"),
                EtatExt::Off,
            );
        }
        if !x.actif {
            return (
                format!(
                    "Extension connectée sur {} mais sur OFF : clique sur son icône",
                    x.page
                ),
                "Extension sur OFF".into(),
                EtatExt::Off,
            );
        }
        let complet = if x.vus == 0 {
            format!(
                "Extension ON sur {} : aucun post reconnu sur cette page",
                x.page
            )
        } else {
            format!(
                "Extension ON sur {}, {} posts vus : {bilan}{}",
                x.page,
                x.vus,
                if x.v.is_empty() {
                    String::new()
                } else {
                    format!(" (v{})", x.v)
                }
            )
        };
        (complet, format!("Extension ON · {}", x.page), EtatExt::On)
    }

    /// Barre d'icônes à gauche : logo, onglets, extension, sauvegarde.
    /// Replie la barre latérale (une fenêtre s'ouvre par-dessus : le survol ne se terminera pas).
    fn replier_laterale(&mut self) {
        if self.laterale && !self.laterale_epinglee {
            self.laterale = false;
            self.laterale_bascule += 1;
        }
    }

    /// Barre dépliée : gardée ouverte par son bouton, ou survolée.
    fn laterale_ouverte(&self) -> bool {
        (self.laterale && self.fenetre.is_none()) || self.laterale_epinglee
    }

    /// Bouton « Garder la barre ouverte » / « Replier la barre ».
    fn basculer_epingle(&mut self, cx: &mut Context<Self>) {
        let avant = self.laterale_ouverte();
        self.laterale_epinglee = !self.laterale_epinglee;
        if !self.laterale_epinglee {
            self.laterale = false;
        }
        if self.laterale_ouverte() != avant {
            self.laterale_bascule += 1;
        }
        self.epingle_bascule += 1;
        cx.notify();
    }

    /// Place réservée à la barre dans la rangée : 64 px, ou sa largeur dépliée quand elle est
    /// gardée ouverte (le contenu se décale alors en douceur).
    pub(super) fn render_espace_laterale(&self) -> AnyElement {
        let (epinglee, bascule) = (self.laterale_epinglee, self.epingle_bascule);
        let largeur = |p: f32| px(LATERALE + (LATERALE_OUVERTE - LATERALE) * p);
        let espace = div().flex_none();
        if bascule == 0 {
            espace.w(largeur(0.)).into_any_element()
        } else {
            espace
                .with_animation(
                    ElementId::NamedInteger("espace-laterale".into(), bascule),
                    Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                    move |d, t| d.w(largeur(if epinglee { t } else { 1. - t })),
                )
                .into_any_element()
        }
    }

    /// Barre latérale : icônes seules (64 px) ; au survol elle se déplie en douceur au-dessus
    /// du contenu et affiche le nom de chaque entrée à côté de son icône.
    pub(super) fn render_laterale(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ouverte = self.laterale_ouverte();
        let (_, _, etat_ext) = self.pastille();
        let nav = Onglet::TOUS.iter().map(|(o, _)| {
            let o = *o;
            let (id, chemin, libelle) = match o {
                Onglet::Tableau => ("nav-tableau", "icons/s-layout-dashboard.svg", "Annonces"),
                Onglet::Liens => ("nav-liens", "icons/s-link.svg", "Liens de recherche"),
                Onglet::Carte => ("nav-carte", "icons/s-map.svg", "Carte"),
                Onglet::Activite => ("nav-activite", "icons/s-activity.svg", "Activité"),
                Onglet::Bilan => ("nav-bilan", "icons/s-chart-column.svg", "Bilan"),
            };
            entree_nav(id, chemin, libelle, o == self.onglet, None, ouverte)
                .child(self.repere(id))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.changer_onglet(o, window, cx)),
                )
        });
        let panneau = div()
            .id("laterale")
            .absolute()
            .top(px(16.))
            .left(px(16.))
            .bottom(px(16.))
            .overflow_hidden()
            .flex()
            .flex_col()
            .px(px(12.))
            .py(px(14.))
            .gap(px(6.))
            .rounded(theme::R_PANNEAU)
            .bg(c(0x110c08))
            .border_1()
            .border_color(theme::trait_())
            .when(self.laterale && !self.laterale_epinglee, |d| {
                d.shadow(theme::ombre())
            })
            .on_hover(cx.listener(|this, survol: &bool, _, cx| {
                let avant = this.laterale_ouverte();
                this.laterale = *survol;
                if this.laterale_ouverte() != avant {
                    this.laterale_bascule += 1;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .h(px(40.))
                    .px(px(5.))
                    .mb(px(10.))
                    .flex_none()
                    .child(img("images/logo.png").size(px(30.)).flex_none())
                    .child(
                        div()
                            .when(!ouverte, |d| d.opacity(0.))
                            .whitespace_nowrap()
                            .font_family(theme::TITRE)
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Search Clients"),
                    ),
            )
            .children(nav)
            .child(div().flex_1())
            .child(
                entree_nav(
                    "nav-epingle",
                    if self.laterale_epinglee {
                        "icons/s-panel-left-close.svg"
                    } else {
                        "icons/s-panel-left-open.svg"
                    },
                    if self.laterale_epinglee {
                        "Replier la barre"
                    } else {
                        "Garder la barre ouverte"
                    },
                    false,
                    None,
                    ouverte,
                )
                .on_click(cx.listener(|this, _, _, cx| this.basculer_epingle(cx))),
            )
            .child(
                entree_nav(
                    "nav-ia",
                    "icons/s-wand-sparkles.svg",
                    "Assistant IA",
                    false,
                    None,
                    ouverte,
                )
                .child(self.repere("nav-ia"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.replier_laterale();
                    this.ouvrir_ia(window, cx)
                })),
            )
            .child(
                entree_nav(
                    "nav-extension",
                    "icons/s-puzzle.svg",
                    "Extension",
                    false,
                    Some(etat_ext.couleur()),
                    ouverte,
                )
                .child(self.repere("nav-extension"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.replier_laterale();
                    this.ouvrir_extension(window, cx)
                })),
            )
            .child(
                entree_nav(
                    "nav-sauvegarde",
                    "icons/s-save.svg",
                    "Sauvegarde",
                    false,
                    None,
                    ouverte,
                )
                .child(self.repere("nav-sauvegarde"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.replier_laterale();
                    this.ouvrir_sauvegarde(None, window, cx)
                })),
            )
            .child(
                entree_nav(
                    "nav-mise-a-jour",
                    "icons/s-download.svg",
                    "Mises à jour",
                    false,
                    // Pastille bleue : une nouvelle version attend d'être installée.
                    self.maj_dispo.as_ref().map(|_| theme::BLEU),
                    ouverte,
                )
                .child(self.repere("nav-mise-a-jour"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.replier_laterale();
                    this.ouvrir_mise_a_jour(window, cx)
                })),
            );
        let bascule = self.laterale_bascule;
        let largeur = |p: f32| px(LATERALE + (LATERALE_OUVERTE - LATERALE) * p);
        if bascule == 0 {
            panneau.w(largeur(0.)).into_any_element()
        } else {
            panneau
                .with_animation(
                    ElementId::NamedInteger("laterale".into(), bascule),
                    Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                    move |d, t| d.w(largeur(if ouverte { t } else { 1. - t })),
                )
                .into_any_element()
        }
    }

    /// En-tête : titre de l'onglet à gauche, réglages rapides et Mon profil à droite.
    pub(super) fn render_entete(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let son = self.config.valeur("son") != Some(&Value::Bool(false));
        let fond = self.config.valeur("fond") != Some(&Value::Bool(false));
        let dollar = self.config.texte("devise") == "$";
        let (complet, court, etat_ext) = self.pastille();
        let titre = match self.onglet {
            Onglet::Tableau => "Annonces",
            Onglet::Liens => "Liens de recherche",
            Onglet::Carte => "Carte des commerces",
            Onglet::Activite => "Activité de l'extension",
            Onglet::Bilan => "Bilan",
        };
        let nom = self
            .config
            .moi()
            .get("nom")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let initiale = commun::initiale(&nom);
        let photo = search_core::services::photo::chemin(
            self.etat.dossier(),
            self.config
                .moi()
                .get("photo")
                .and_then(Value::as_str)
                .unwrap_or(""),
        );

        let pastille = point(etat_ext.couleur(), 8.);
        let pastille = if self.animations && etat_ext == EtatExt::On {
            pastille
                .with_animation(
                    "puls",
                    Animation::new(Duration::from_millis(2400)).repeat(),
                    |p, t| {
                        let e = (t / 0.7).min(1.0);
                        p.shadow(vec![BoxShadow {
                            color: a(theme::VERT, 0.5 * (1.0 - e)),
                            offset: point_px(0., 0.),
                            blur_radius: px(0.),
                            spread_radius: px(7. * e),
                            inset: false,
                        }])
                    },
                )
                .into_any_element()
        } else {
            pastille.into_any_element()
        };

        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(52.))
            .mb(px(14.))
            .pr(px(super::cadre::LARGEUR_BOUTONS - 22.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .truncate()
                    .window_control_area(WindowControlArea::Drag)
                    .font_family(theme::TITRE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(26.))
                    .child(titre),
            )
            .child(
                div()
                    .id("pastille-ext")
                    .relative()
                    .child(self.repere("ext-pastille"))
                    .role(Role::Button)
                    .aria_label("Extension du navigateur")
                    .flex()
                    .flex_shrink(1.)
                    .min_w_0()
                    .max_w(px(300.))
                    .items_center()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(9.))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::trait_())
                    .bg(theme::verre())
                    .text_size(px(14.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::verre_fort()))
                    .child(pastille)
                    .child(div().min_w_0().truncate().child(court))
                    .tooltip(move |w, cx| Tooltip::new(complet.clone()).build(w, cx))
                    .on_click(cx.listener(|r, _, w, cx| r.ouvrir_extension(w, cx))),
            )
            .child(
                bouton_icone(
                    "cloche",
                    if son {
                        "icons/s-bell.svg"
                    } else {
                        "icons/s-bell-off.svg"
                    },
                    if son {
                        "Son activé quand une nouvelle annonce arrive (cliquer pour couper)"
                    } else {
                        "Son coupé (cliquer pour l'activer)"
                    },
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !son {
                        systeme::bip();
                    }
                    this.modifier_config(patch("son", json!(!son)), window, cx);
                })),
            )
            .child(
                bouton_icone(
                    "bdev",
                    if dollar {
                        "icons/s-dollar-sign.svg"
                    } else {
                        "icons/s-euro.svg"
                    },
                    if dollar {
                        "Prix en dollars (cliquer pour l'euro)"
                    } else {
                        "Prix en euros (cliquer pour le dollar)"
                    },
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    let d = if dollar { "€" } else { "$" };
                    this.modifier_config(patch("devise", json!(d)), window, cx);
                })),
            )
            .child(
                bouton_icone(
                    "bfond",
                    "icons/s-sparkles.svg",
                    if fond {
                        "Fond animé (cliquer pour un fond fixe)"
                    } else {
                        "Fond fixe (cliquer pour l'animer)"
                    },
                    fond,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.modifier_config(patch("fond", json!(!fond)), window, cx);
                })),
            )
            .child(
                bouton("bajout", "＋  Ajouter un lien", Genre::Vert)
                    .ml(px(4.))
                    .tooltip(|w, cx| {
                        Tooltip::new("Ajouter à la main le lien d'une publication").build(w, cx)
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.ouvrir_ajout(window, cx))),
            )
            .child(
                commun::avatar(photo, &initiale, 40.)
                    .id("moi")
                    .relative()
                    .child(self.repere("avatar"))
                    .role(Role::Button)
                    .aria_label("Mon profil")
                    .cursor_pointer()
                    .tooltip(|w, cx| {
                        Tooltip::new("Mon profil et mon modèle de message").build(w, cx)
                    })
                    .on_click(
                        cx.listener(|this, _, window, cx| this.ouvrir_profil(None, window, cx)),
                    ),
            )
    }

    /// Panneau d'accueil du tableau : bienvenue, indicateurs, extension en direct, rappels.
    pub(super) fn render_accueil(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.onglet != Onglet::Tableau
            || self.rows.is_empty()
            || window.viewport_size().height < px(HAUTEUR_ACCUEIL)
        {
            return None;
        }
        let r = &self.rows;
        let jour = chrono::Local::now().format("%Y-%m-%d").to_string();
        let saisir = r.iter().filter(|x| x.saisir).count();
        let rappels: Vec<&search_core::services::prospects::Prospect> =
            r.iter().filter(|x| x.rappel_du).collect();
        let nom = self
            .config
            .moi()
            .get("nom")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();

        let phrase = match (saisir, rappels.len()) {
            (0, 0) => "Rien d'urgent : aucune annonce à saisir ni rappel aujourd'hui.".to_string(),
            (s, 0) => format!("{s} annonce{} à saisir.", if s > 1 { "s" } else { "" }),
            (0, k) => format!(
                "{k} rappel{} pour aujourd'hui.",
                if k > 1 { "s" } else { "" }
            ),
            (s, k) => format!(
                "{s} annonce{} à saisir et {k} rappel{} pour aujourd'hui.",
                if s > 1 { "s" } else { "" },
                if k > 1 { "s" } else { "" }
            ),
        };
        let (action, filtre) = if saisir > 0 {
            ("Voir les annonces à saisir", Filtre::Saisir)
        } else if !rappels.is_empty() {
            ("Voir les rappels", Filtre::Rappel)
        } else {
            (
                "Voir les annonces à contacter",
                Filtre::Statut("À contacter"),
            )
        };

        let kpi = |v: usize, l: &'static str, couleur: u32, dernier: bool| {
            div()
                .flex_1()
                .px(px(18.))
                .when(!dernier, |d| d.border_r_1().border_color(theme::trait_()))
                .child(
                    div()
                        .font_family(theme::TITRE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(26.))
                        .line_height(px(30.))
                        .child(v.to_string()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .text_color(c(theme::MU))
                        .child(point(couleur, 6.))
                        .child(l),
                )
        };

        let heros = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(22.))
            .rounded(theme::R_PANNEAU)
            .border_1()
            .border_color(theme::trait_())
            .bg(linear_gradient(
                120.,
                linear_color_stop(a(theme::ORANGE, 0.22), 0.),
                linear_color_stop(a(theme::BLANC, 0.035), 0.75),
            ))
            .shadow(theme::ombre())
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(theme::TITRE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(30.))
                                    .line_height(px(36.))
                                    .child(if nom.is_empty() {
                                        "Bonjour".to_string()
                                    } else {
                                        format!("Bonjour {nom}")
                                    }),
                            )
                            .child(
                                div()
                                    .mt(px(4.))
                                    .text_size(px(15.))
                                    .text_color(c(theme::MU))
                                    .child(phrase),
                            ),
                    )
                    .child(
                        bouton("accueil-action", action, Genre::Vert).on_click(cx.listener(
                            move |this, _, window, cx| this.changer_filtre(filtre, window, cx),
                        )),
                    ),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .py(px(12.))
                    .rounded(theme::R_CARTE)
                    .bg(a(theme::NOIR, 0.22))
                    .border_1()
                    .border_color(theme::trait_())
                    .child(kpi(r.len(), "Annonces", theme::TX, false))
                    .child(kpi(
                        r.iter().filter(|x| x.date.starts_with(&jour)).count(),
                        "Aujourd'hui",
                        theme::BLEU,
                        false,
                    ))
                    .child(kpi(saisir, "À saisir", theme::ACCENT, false))
                    .child(kpi(rappels.len(), "Rappels", theme::ROUGE, false))
                    .child(kpi(self.nouveaux.len(), "Nouvelles", theme::VIO, true)),
            );

        let carte = || {
            div()
                .px(px(16.))
                .py(px(13.))
                .rounded(theme::R_PANNEAU)
                .border_1()
                .border_color(theme::trait_())
                .bg(theme::verre())
                .shadow(theme::ombre())
        };
        let (complet, _, etat_ext) = self.pastille();
        let courbe = par_heure(r);
        let total: usize = courbe.iter().sum();
        let direct = carte()
            .flex_1()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(point(etat_ext.couleur(), 8.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child("Extension en direct"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(c(theme::MU))
                            .child(format!("{total} en 24 h")),
                    ),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_size(px(13.))
                    .text_color(c(theme::MU))
                    .truncate()
                    .child(complet),
            )
            .child(courbe_24h(courbe).flex_1().min_h(px(24.)).mt(px(6.)));

        let rappel_ids: Vec<(i64, String)> = rappels
            .iter()
            .take(2)
            .map(|x| {
                let qui = if x.auteur.is_empty() {
                    x.reseau.clone()
                } else {
                    x.auteur.clone()
                };
                (x.id, qui)
            })
            .collect();
        let liste_fiche: Vec<i64> = rappels.iter().map(|x| x.id).collect();
        let carte_rappels = carte()
            .id("carte-rappels")
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icone("icons/s-alarm-clock.svg", 17., c(theme::ROUGE)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child("Rappels du jour"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(theme::TITRE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.))
                            .child(rappels.len().to_string()),
                    ),
            )
            .when(rappel_ids.is_empty(), |d| {
                d.child(commun::ext("Aucun rappel aujourd'hui.").mt(px(4.)))
            })
            .children(rappel_ids.into_iter().map(|(id, qui)| {
                let liste = liste_fiche.clone();
                div()
                    .id(("rappel", id as u64))
                    .role(Role::Button)
                    .aria_label(SharedString::from(qui.clone()))
                    .mt(px(3.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.5))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.text_color(c(theme::ACCENT)))
                    .child(div().flex_1().min_w_0().truncate().child(qui))
                    .child(icone("icons/s-mail.svg", 15., c(theme::MU)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.ouvrir_fiche(id, liste.clone(), window, cx)
                    }))
            }));

        Some(
            div()
                .flex()
                .gap(px(14.))
                .mb(px(14.))
                .h(px(222.))
                .flex_none()
                .child(heros)
                .child(
                    div()
                        .w(px(320.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(direct)
                        .child(carte_rappels),
                )
                .into_any_element(),
        )
    }

    /// Filtres du tableau (pilules avec compteurs).
    pub(super) fn render_filtres(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .child(self.repere("filtres"))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(Filtre::TOUS.iter().map(|(f, nom)| {
                let f = *f;
                let on = f == self.filtre;
                let compte = (f != Filtre::Ignorees && self.filtre != Filtre::Ignorees)
                    .then(|| self.rows.iter().filter(|r| f.garde(r)).count());
                commun::pilule(SharedString::from(format!("filtre-{nom}")), *nom)
                    .py(px(6.))
                    .px(px(12.))
                    .text_size(px(13.5))
                    .when(!on, |d| d.text_color(c(theme::MU)))
                    .when(on, |d| {
                        d.bg(c(theme::TX))
                            .text_color(c(theme::BG))
                            .border_color(a(theme::BLANC, 0.0))
                    })
                    .children(compte.map(|n| {
                        // Compteur à zéro : discret, pour alléger la barre.
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(!on && n > 0, |d| d.text_color(c(theme::TX)))
                            .when(!on && n == 0, |d| d.text_color(c(theme::DISCRET)))
                            .child(n.to_string())
                    }))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.changer_filtre(f, window, cx)),
                    )
            }))
    }

    /// Barre du changement de statut en lot (ajout P74, visible quand des lignes sont sélectionnées).
    pub(super) fn render_lot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.onglet != Onglet::Tableau || self.selection.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .mx(px(16.))
                .mb(px(10.))
                .px(px(14.))
                .py(px(8.))
                .rounded(theme::R_CARTE)
                .border_1()
                .border_color(a(theme::BLEU, 0.45))
                .bg(a(theme::BLEU, 0.10))
                .text_size(px(14.))
                .child(format!(
                    "{} annonce(s) sélectionnée(s) : passer en",
                    self.selection.len()
                ))
                .child(div().w(px(160.)).child(Select::new(&self.lot).small()))
                .child(
                    bouton("lot-ok", "Appliquer", Genre::Vert).on_click(
                        cx.listener(|this, _, window, cx| this.appliquer_lot(window, cx)),
                    ),
                )
                .child(
                    bouton("lot-x", "Tout désélectionner", Genre::Sobre).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.selection.clear();
                            cx.notify();
                        },
                    )),
                )
                .into_any_element(),
        )
    }
}

fn point_px(x: f32, y: f32) -> Point<Pixels> {
    gpui_kit::point(px(x), px(y))
}

/// Annonces par heure sur les 24 dernières heures (date de publication, sinon de détection).
fn par_heure(rows: &[search_core::services::prospects::Prospect]) -> Vec<usize> {
    let maintenant = chrono::Local::now().naive_local();
    let mut v = vec![0usize; 24];
    for r in rows {
        let Some(d) = r.date.get(..16) else { continue };
        let Ok(t) = chrono::NaiveDateTime::parse_from_str(d, "%Y-%m-%d %H:%M") else {
            continue;
        };
        let h = (maintenant - t).num_hours();
        if (0..24).contains(&h) {
            v[23 - h as usize] += 1;
        }
    }
    v
}

/// Courbe jaune citron des annonces par heure (aire légère sous la ligne).
fn courbe_24h(v: Vec<usize>) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let max = v.iter().copied().max().unwrap_or(0).max(1) as f32;
            let n = v.len().max(2) as f32 - 1.0;
            let (x0, y0, l, h) = (b.origin.x, b.origin.y, b.size.width, b.size.height);
            let pt = |i: usize, k: usize| {
                gpui_kit::point(
                    x0 + l * (i as f32 / n),
                    y0 + h - px(2.) - (h - px(6.)) * (k as f32 / max),
                )
            };
            let mut ligne = PathBuilder::stroke(px(2.));
            for (i, k) in v.iter().enumerate() {
                if i == 0 {
                    ligne.move_to(pt(i, *k));
                } else {
                    ligne.line_to(pt(i, *k));
                }
            }
            if let Ok(p) = ligne.build() {
                window.paint_path(p, c(theme::ACCENT));
            }
            let mut aire = PathBuilder::fill();
            aire.move_to(gpui_kit::point(x0, y0 + h));
            for (i, k) in v.iter().enumerate() {
                aire.line_to(pt(i, *k));
            }
            aire.line_to(gpui_kit::point(x0 + l, y0 + h));
            aire.close();
            if let Ok(p) = aire.build() {
                window.paint_path(p, a(theme::ACCENT, 0.10));
            }
        },
    )
}
