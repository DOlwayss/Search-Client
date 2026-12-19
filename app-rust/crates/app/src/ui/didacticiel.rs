//! Didacticiel (ajout 2026-12-19, demande utilisateur) : quelques cartes qui expliquent comment
//! Search marche. Affiché après la création du profil (premier lancement), et une fois au
//! premier démarrage après la mise à jour pour ceux qui avaient déjà l'application
//! (clé [`DIDACTICIEL_VU`]). « Revoir le didacticiel » dans Sauvegarde › Outils.
//! Pendant chaque étape, la page concernée s'affiche derrière la carte.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::models::config::DIDACTICIEL_VU;
use serde_json::{json, Map};

use super::commun::{self, bouton, Genre};
use super::{Onglet, Racine};
use crate::theme::{self, a, c, icone};

/// Une carte du didacticiel.
struct Etape {
    /// Icône (`None` : logo de Search).
    icone: Option<&'static str>,
    titre: &'static str,
    texte: &'static str,
    /// Page affichée derrière la carte.
    onglet: Onglet,
}

const ETAPES: [Etape; 8] = [
    Etape {
        icone: None,
        titre: "Bienvenue dans Search Clients",
        texte: "Search repère pour toi les personnes qui cherchent un vidéaste ou un monteur sur les réseaux sociaux et les sites d'emploi, puis t'aide à leur répondre vite. Voici comment ça marche, en une minute.",
        onglet: Onglet::Tableau,
    },
    Etape {
        icone: Some("icons/s-puzzle.svg"),
        titre: "L'extension du navigateur",
        texte: "Elle lit les publications et les offres pendant que tu fais défiler Facebook, Instagram, X, LinkedIn, Indeed… dans Chrome, Brave ou Edge, et envoie les annonces à Search sur ce PC (rien ne part ailleurs). Clique sur le logo Search dans la barre du navigateur pour l'activer : en couleur, elle est activée ; en gris, elle est en pause.",
        onglet: Onglet::Tableau,
    },
    Etape {
        icone: Some("icons/s-link.svg"),
        titre: "Les liens de recherche",
        texte: "Des recherches toutes prêtes, site par site, faites à partir de tes types de vidéo et de tes régions. Choisis un site, puis ouvre ses recherches une par une ou toutes d'un coup : fais défiler les résultats, l'extension s'occupe du reste.",
        onglet: Onglet::Liens,
    },
    Etape {
        icone: Some("icons/s-layout-dashboard.svg"),
        titre: "Les annonces",
        texte: "Chaque annonce trouvée arrive ici en direct : réseau, type de vidéo, lieu, description, tarif. Les filtres (À contacter, À saisir, Rappels…) trient ta liste ; les menus Réseaux, Mots-clés, Types de vidéo, Régions et Exclusions règlent ce qui est gardé. « ⚡ à saisir » signale une annonce récente qui a encore peu de réponses.",
        onglet: Onglet::Tableau,
    },
    Etape {
        icone: Some("icons/s-mail.svg"),
        titre: "Répondre à un client",
        texte: "L'enveloppe d'une annonce ouvre sa fiche : un message est déjà prêt selon le type de vidéo, et tu peux en choisir un autre. « Répondre » copie le message, ouvre l'annonce et la passe en « Contacté ». Le suivi, un rappel et une note se règlent dans la même fiche.",
        onglet: Onglet::Tableau,
    },
    Etape {
        icone: Some("icons/s-user-round.svg"),
        titre: "Mon profil",
        texte: "Ta photo en haut à droite ouvre Mon profil. Choisis un type de vidéo en haut, puis écris tes compétences, tes projets, tes liens et ton modèle de message pour ce type : chaque type garde les siens. Les boutons IA aident à corriger ou à améliorer un modèle.",
        onglet: Onglet::Tableau,
    },
    Etape {
        icone: Some("icons/s-map.svg"),
        titre: "Et aussi",
        texte: "La Carte trouve les commerces autour de toi, Activité montre ce que l'extension a lu et Bilan tes résultats. Sauvegarde garde une copie de tes données, et le bouton Mises à jour, en bas de la barre de gauche, installe les nouvelles versions.",
        onglet: Onglet::Bilan,
    },
    Etape {
        icone: None,
        titre: "C'est parti !",
        texte: "Tu sais tout. Tu pourras revoir ce didacticiel à tout moment depuis Sauvegarde › Outils.",
        onglet: Onglet::Tableau,
    },
];

/// État du didacticiel ouvert.
pub struct Didacticiel {
    etape: usize,
    /// Premier lancement : la dernière étape ouvre l'installation de l'extension.
    puis_extension: bool,
}

impl Racine {
    /// Ouvre le didacticiel à sa première étape.
    pub fn ouvrir_didacticiel(
        &mut self,
        puis_extension: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fenetre = None;
        self.laterale = false;
        self.didacticiel = Some(Didacticiel {
            etape: 0,
            puis_extension,
        });
        self.montrer_page_etape(window, cx);
        cx.notify();
    }

    /// Étape suivante (`1`) ou précédente (`-1`) ; après la dernière, le didacticiel se ferme.
    pub fn avancer_didacticiel(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = &mut self.didacticiel else {
            return;
        };
        let cible = d.etape as isize + delta;
        if cible < 0 {
            return;
        }
        if cible as usize >= ETAPES.len() {
            self.finir_didacticiel(window, cx);
            return;
        }
        d.etape = cible as usize;
        self.montrer_page_etape(window, cx);
        cx.notify();
    }

    /// Ferme le didacticiel (terminé ou passé) : il ne revient plus tout seul.
    pub fn finir_didacticiel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.didacticiel.take() else {
            return;
        };
        if self.onglet != Onglet::Tableau {
            self.changer_onglet(Onglet::Tableau, window, cx);
        }
        if !self.config.booleen(DIDACTICIEL_VU) {
            let mut patch = Map::new();
            patch.insert(DIDACTICIEL_VU.into(), json!(true));
            self.modifier_config(patch, window, cx);
        }
        if d.puis_extension {
            self.ouvrir_extension(window, cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn montrer_page_etape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.didacticiel else {
            return;
        };
        let o = ETAPES[d.etape].onglet;
        if o != self.onglet {
            self.changer_onglet(o, window, cx);
        }
    }

    /// Flèches et Échap pendant le didacticiel ; `true` si la touche lui revenait.
    pub fn touche_didacticiel(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.didacticiel.is_none() {
            return false;
        }
        match e.keystroke.key.as_str() {
            "right" | "enter" => self.avancer_didacticiel(1, window, cx),
            "left" => self.avancer_didacticiel(-1, window, cx),
            "escape" => self.finir_didacticiel(window, cx),
            _ => {}
        }
        true
    }

    /// Carte du didacticiel au-dessus de l'application (la page reste visible derrière).
    pub fn render_didacticiel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.didacticiel.as_ref()?;
        let n = d.etape;
        let e = &ETAPES[n];
        let derniere = n + 1 == ETAPES.len();
        let suivant = match (derniere, d.puis_extension) {
            (true, true) => "Installer l'extension",
            (true, false) => "Commencer",
            _ if n == 0 => "C'est parti",
            _ => "Suivant",
        };
        let pastille = div()
            .size(px(56.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(18.))
            .bg(a(theme::ACCENT, 0.14))
            .border_1()
            .border_color(a(theme::ACCENT, 0.35))
            .child(match e.icone {
                Some(i) => icone(i, 28., c(theme::ACCENT)).into_any_element(),
                None => img("images/logo.png").size(px(36.)).into_any_element(),
            });
        let points = div()
            .flex()
            .gap(px(6.))
            .children((0..ETAPES.len()).map(|i| {
                div()
                    .h(px(8.))
                    .w(px(if i == n { 22. } else { 8. }))
                    .rounded_full()
                    .bg(if i == n {
                        c(theme::ACCENT)
                    } else if i < n {
                        a(theme::ACCENT, 0.4)
                    } else {
                        a(theme::BLANC, 0.16)
                    })
            }));
        let carte = div()
            .id("didacticiel")
            .w(px(560.))
            .max_w(relative(0.92))
            .p(px(30.))
            .rounded(theme::R_PANNEAU)
            .bg(a(theme::FUMEE, 0.98))
            .border_1()
            .border_color(a(theme::BLANC, 0.10))
            .shadow(vec![BoxShadow {
                color: a(theme::NOIR, 0.6),
                offset: point(px(0.), px(30.)),
                blur_radius: px(90.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(pastille)
                    .when(n > 0 && !derniere, |d| {
                        d.child(commun::ext(format!("Étape {n} sur {}", ETAPES.len() - 2)))
                    }),
            )
            .child(
                div()
                    .mt(px(18.))
                    .font_family(theme::TITRE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(24.))
                    .child(e.titre),
            )
            .child(
                div()
                    .mt(px(10.))
                    .text_size(px(15.))
                    .line_height(px(23.))
                    .text_color(a(theme::TX, 0.86))
                    .child(e.texte),
            )
            .child(div().mt(px(22.)).child(points))
            .child(
                div()
                    .mt(px(22.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(!derniere, |d| {
                        d.child(
                            div()
                                .id("dida-passer")
                                .role(Role::Button)
                                .cursor_pointer()
                                .text_size(px(14.))
                                .text_color(c(theme::MU))
                                .hover(|s| s.text_color(c(theme::TX)))
                                .child("Passer le didacticiel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.finir_didacticiel(window, cx)
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .when(n > 0, |d| {
                        d.child(bouton("dida-prec", "Précédent", Genre::Sobre).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.avancer_didacticiel(-1, window, cx)
                            }),
                        ))
                    })
                    .child(bouton("dida-suiv", suivant, Genre::Principal).on_click(
                        cx.listener(|this, _, window, cx| this.avancer_didacticiel(1, window, cx)),
                    )),
            );
        let carte = if self.animations {
            carte
                .with_animation(
                    ("dida-anim", n as u64),
                    Animation::new(Duration::from_millis(260)).with_easing(ease_out_quint()),
                    |d, t| d.opacity(t).mt(px(12. * (1. - t))),
                )
                .into_any_element()
        } else {
            carte.into_any_element()
        };
        Some(
            div()
                .id("dida-voile")
                .absolute()
                .inset_0()
                // Rien derrière la carte ne reçoit la souris ni la molette.
                .occlude()
                .bg(a(0x0a0806, 0.5))
                .flex()
                .items_center()
                .justify_center()
                .child(carte)
                .into_any_element(),
        )
    }
}
