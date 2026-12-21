//! Didacticiel (ajout 2026-12-19, refait le même jour à la demande de l'utilisateur : « il doit
//! cibler ce qu'il dit »). Chaque étape montre un seul élément de l'écran : le reste s'assombrit,
//! l'élément est entouré et la carte s'affiche juste à côté, sur la bonne page.
//!
//! Versions : chaque étape porte la version de Search qui l'a ajoutée (`depuis`).
//! - premier lancement, ou « Revoir le didacticiel » (Sauvegarde › Outils) : toutes les étapes ;
//! - après une mise à jour : seulement les étapes ajoutées depuis la version déjà vue
//!   (clé [`DIDACTICIEL_VERSION`]), présentées comme « Nouveau dans Search x.y.z ».
//!
//! **Pour une nouvelle fonction** : ajouter son étape dans [`ETAPES`], à sa place logique, avec
//! `depuis` = la version qui la publie (celle de `Cargo.toml`), et un repère
//! (`.child(self.repere("…"))`) sur l'élément qu'elle montre.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::models::config::DIDACTICIEL_VERSION;
use serde_json::{json, Map};

use super::commun::{self, bouton, Genre};
use super::{Onglet, Racine};
use crate::theme::{self, a, c, icone};

/// Version de cette application : retenue comme « vue » à la fin du didacticiel.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Une étape : un élément de l'écran (`cible`, posé par [`Racine::repere`]) et ce qu'il fait.
struct Etape {
    /// Version de Search qui a ajouté cette étape.
    depuis: &'static str,
    /// Repère de l'élément montré.
    cible: &'static str,
    icone: &'static str,
    titre: &'static str,
    texte: &'static str,
    /// Page affichée pendant l'étape.
    onglet: Onglet,
}

const ETAPES: &[Etape] = &[
    Etape {
        depuis: "5.1.4",
        cible: "nav-extension",
        icone: "icons/s-puzzle.svg",
        titre: "Installer l'extension",
        texte: "Ce bouton ouvre l'installation guidée de l'extension pour Chrome, Brave ou Edge. Elle lit les publications pendant que tu fais défiler les réseaux et envoie les annonces à Search, sur ce PC.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "ext-pastille",
        icone: "icons/s-activity.svg",
        titre: "L'extension en direct",
        texte: "Cette pastille dit si l'extension travaille et combien de publications elle a lues. « aucun signal » : recharge l'extension ou la page du réseau. Clique dessus pour ouvrir l'installation.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "site-liens",
        icone: "icons/s-link.svg",
        titre: "Les liens de recherche",
        texte: "Choisis un site dans ce menu : la liste ne garde que ses recherches toutes prêtes, et un bouton les ouvre toutes d'un coup. Fais défiler les résultats, l'extension repère les annonces.",
        onglet: Onglet::Liens,
    },
    Etape {
        depuis: "5.1.4",
        cible: "filtres",
        icone: "icons/s-layout-dashboard.svg",
        titre: "Trier tes annonces",
        texte: "Ces filtres trient les annonces arrivées : À contacter, « ⚡ À saisir » (récentes avec peu de réponses), Rappels, Contacté, Gagné… Le chiffre donne le nombre d'annonces de chaque filtre.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "menus",
        icone: "icons/s-chevron-down.svg",
        titre: "Choisir ce qui est gardé",
        texte: "Ces menus règlent ce que Search garde : les réseaux lus, tes mots-clés, tes types de vidéo, tes régions et les mots à exclure.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "col-lien",
        icone: "icons/s-mail.svg",
        titre: "Répondre à une annonce",
        texte: "Dans cette colonne, sur chaque annonce : ouvrir la publication, l'enveloppe pour la fiche (message déjà prêt, à choisir selon le type de vidéo, « Répondre », suivi, rappel, note) et ignorer.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "avatar",
        icone: "icons/s-user-round.svg",
        titre: "Mon profil",
        texte: "Ta photo ouvre Mon profil : choisis un type de vidéo en haut, puis écris tes compétences, tes projets, tes liens et ton modèle de message pour ce type. Chaque type garde les siens.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-carte",
        icone: "icons/s-map.svg",
        titre: "La carte des commerces",
        texte: "La Carte trouve les commerces autour de toi (restaurants, boutiques, salles…) pour leur proposer une vidéo. Garde les meilleurs en favoris : ils rejoignent tes annonces.",
        onglet: Onglet::Carte,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-activite",
        icone: "icons/s-activity.svg",
        titre: "Activité",
        texte: "Activité montre chaque publication lue par l'extension et pourquoi elle a été gardée, ignorée ou exclue. Utile pour régler tes mots-clés.",
        onglet: Onglet::Activite,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-bilan",
        icone: "icons/s-chart-column.svg",
        titre: "Bilan",
        texte: "Le Bilan compte les annonces suivies, contactées et gagnées, par type de vidéo et par réseau : tu vois ce qui te rapporte le plus.",
        onglet: Onglet::Bilan,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-ia",
        icone: "icons/s-wand-sparkles.svg",
        titre: "Assistant IA",
        texte: "Ici, tu règles les boutons IA (corriger, améliorer, générer un message) et tu connectes Claude à Search, pour qu'il lise tes annonces et réécrive tes modèles.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-sauvegarde",
        icone: "icons/s-save.svg",
        titre: "Sauvegarde",
        texte: "Garde une copie de toutes tes données, restaure-la ou importe-la sur un autre PC. Tu y trouves aussi « Revoir le didacticiel ».",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.4",
        cible: "nav-mise-a-jour",
        icone: "icons/s-download.svg",
        titre: "Mises à jour",
        texte: "Ce bouton installe les nouvelles versions de Search. Après chaque mise à jour, ce didacticiel te montre seulement ce qui est nouveau.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.5",
        cible: "nav-mise-a-jour",
        icone: "icons/s-download.svg",
        titre: "Nouvelle version : maintenant ou plus tard",
        texte: "Quand une nouvelle version sort, Search te propose de l'installer tout de suite ou plus tard. Avec « Plus tard », une pastille bleue reste sur ce bouton jusqu'à l'installation.",
        onglet: Onglet::Tableau,
    },
    Etape {
        depuis: "5.1.5",
        cible: "fermer",
        icone: "icons/window-close.svg",
        titre: "La croix garde Search ouvert",
        texte: "La croix range Search dans la zone de notification, à côté de l'horloge : l'extension continue d'y envoyer les annonces. Double-clic sur l'icône pour le rouvrir, clic droit › Quitter pour l'arrêter. Quand Claude démarre avec Windows, Search reste invisible.",
        onglet: Onglet::Tableau,
    },
];

/// `a` est-elle une version plus récente que `b` (« 5.10.0 » > « 5.9.1 ») ?
fn plus_recente(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Vec<u32> {
        s.split('.')
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect()
    };
    n(a) > n(b)
}

/// Étapes ajoutées après la version `vue` (toutes si `vue` est vide).
fn etapes_depuis(vue: &str) -> Vec<usize> {
    (0..ETAPES.len())
        .filter(|&i| vue.is_empty() || plus_recente(ETAPES[i].depuis, vue))
        .collect()
}

/// État du didacticiel ouvert.
pub struct Didacticiel {
    /// Étapes montrées (indices dans [`ETAPES`]), entre une carte d'accueil et une de fin.
    etapes: Vec<usize>,
    /// Carte affichée : 0 = accueil, 1..=n = étapes, n + 1 = fin.
    carte: usize,
    /// Seulement les nouveautés d'une mise à jour.
    nouveautes: bool,
    /// Premier lancement : la fin ouvre l'installation de l'extension.
    puis_extension: bool,
    /// Images attendues pour trouver l'élément de l'étape (abandon au-delà : carte centrée).
    attente: std::cell::Cell<u8>,
}

impl Didacticiel {
    fn etape(&self) -> Option<&'static Etape> {
        let i = self.carte.checked_sub(1)?;
        self.etapes.get(i).map(|&k| &ETAPES[k])
    }

    fn fin(&self) -> bool {
        self.carte == self.etapes.len() + 1
    }
}

impl Racine {
    /// Repère d'un élément montré par le didacticiel : sa position est relevée à chaque image.
    /// À mettre en enfant d'un élément `relative()`.
    pub(super) fn repere(&self, cle: &'static str) -> impl IntoElement {
        let reperes = self.reperes.clone();
        canvas(
            move |b, _, _| {
                reperes.borrow_mut().insert(cle, b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Tout le didacticiel (premier lancement, « Revoir le didacticiel »).
    pub fn ouvrir_didacticiel(
        &mut self,
        puis_extension: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.lancer_didacticiel(etapes_depuis(""), false, puis_extension, window, cx);
    }

    /// Démarrage habituel : tout le didacticiel s'il n'a jamais été vu, sinon les étapes
    /// ajoutées depuis la version vue ; rien s'il n'y a rien de nouveau.
    pub fn didacticiel_au_demarrage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vue = self.config.texte(DIDACTICIEL_VERSION);
        let etapes = etapes_depuis(&vue);
        if !etapes.is_empty() {
            self.lancer_didacticiel(etapes, !vue.is_empty(), false, window, cx);
        }
    }

    fn lancer_didacticiel(
        &mut self,
        etapes: Vec<usize>,
        nouveautes: bool,
        puis_extension: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fenetre = None;
        self.laterale = false;
        self.didacticiel = Some(Didacticiel {
            etapes,
            carte: 0,
            nouveautes,
            puis_extension,
            attente: Default::default(),
        });
        self.montrer_page_etape(window, cx);
        cx.notify();
    }

    /// Carte suivante (`1`) ou précédente (`-1`) ; après la dernière, le didacticiel se ferme.
    pub fn avancer_didacticiel(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = &mut self.didacticiel else {
            return;
        };
        let Some(cible) = d.carte.checked_add_signed(delta) else {
            return;
        };
        if cible > d.etapes.len() + 1 {
            self.finir_didacticiel(window, cx);
            return;
        }
        d.carte = cible;
        d.attente.set(0);
        if let Some(e) = d.etape() {
            // Position relevée sur une autre page : elle sera reprise à la prochaine image.
            self.reperes.borrow_mut().remove(e.cible);
        }
        self.montrer_page_etape(window, cx);
        cx.notify();
    }

    /// Ferme le didacticiel (terminé ou passé) : cette version est retenue comme vue.
    pub fn finir_didacticiel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.didacticiel.take() else {
            return;
        };
        if self.onglet != Onglet::Tableau {
            self.changer_onglet(Onglet::Tableau, window, cx);
        }
        if self.config.texte(DIDACTICIEL_VERSION) != VERSION {
            let mut patch = Map::new();
            patch.insert(DIDACTICIEL_VERSION.into(), json!(VERSION));
            self.modifier_config(patch, window, cx);
        }
        if d.puis_extension {
            self.ouvrir_extension(window, cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn montrer_page_etape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let o = self
            .didacticiel
            .as_ref()
            .and_then(Didacticiel::etape)
            .map_or(Onglet::Tableau, |e| e.onglet);
        if o != self.onglet {
            self.changer_onglet(o, window, cx);
        }
    }

    /// Flèches, Entrée et Échap pendant le didacticiel ; `true` si la touche lui revenait.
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

    /// Didacticiel au-dessus de l'application : voile percé autour de l'élément de l'étape,
    /// cadre autour de lui et carte à côté (centrée pour l'accueil et la fin).
    pub fn render_didacticiel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.didacticiel.as_ref()?;
        let etape = d.etape();
        let zone = etape.and_then(|e| self.reperes.borrow().get(e.cible).copied());
        if etape.is_some() && zone.is_none() && d.attente.get() < 20 {
            // L'élément n'a pas encore été dessiné sur cette page : on attend l'image suivante.
            d.attente.set(d.attente.get() + 1);
            window.request_animation_frame();
            return Some(voile().into_any_element());
        }
        let carte = self.carte_didacticiel(d, cx);
        let carte = if self.animations {
            carte
                .with_animation(
                    ("dida-anim", d.carte as u64),
                    Animation::new(Duration::from_millis(240)).with_easing(ease_out_quint()),
                    |c, t| c.opacity(t),
                )
                .into_any_element()
        } else {
            carte.into_any_element()
        };
        let Some(b) = zone else {
            return Some(
                voile()
                    .bg(a(0x0a0806, 0.62))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(carte)
                    .into_any_element(),
            );
        };
        // Trou autour de l'élément (6 px de marge) et quatre bandes sombres autour.
        let ecran = window.viewport_size();
        let (lw, lh) = (f32::from(ecran.width), f32::from(ecran.height));
        let x0 = (f32::from(b.origin.x) - 6.).max(0.);
        let y0 = (f32::from(b.origin.y) - 6.).max(0.);
        let x1 = (f32::from(b.right()) + 6.).min(lw);
        let y1 = (f32::from(b.bottom()) + 6.).min(lh);
        let sombre = || div().absolute().bg(a(0x0a0806, 0.66));
        // Carte : à droite des boutons de la barre de gauche, sinon dessous, sinon dessus.
        const LARGEUR: f32 = 400.;
        const HAUTEUR: f32 = 300.;
        let centre_x = ((x0 + x1) / 2. - LARGEUR / 2.).clamp(16., (lw - LARGEUR - 16.).max(16.));
        let placee = if x1 < lw * 0.2 && x1 + 20. + LARGEUR <= lw {
            let haut = ((y0 + y1) / 2. - HAUTEUR / 2.).clamp(16., (lh - HAUTEUR - 16.).max(16.));
            div().absolute().left(px(x1 + 20.)).top(px(haut))
        } else if y1 + 16. + HAUTEUR <= lh {
            div().absolute().left(px(centre_x)).top(px(y1 + 16.))
        } else {
            div()
                .absolute()
                .left(px(centre_x))
                .bottom(px(lh - y0 + 16.))
        };
        Some(
            voile()
                .child(sombre().left_0().right_0().top_0().h(px(y0)))
                .child(sombre().left_0().right_0().top(px(y1)).bottom_0())
                .child(sombre().left_0().w(px(x0)).top(px(y0)).h(px(y1 - y0)))
                .child(sombre().left(px(x1)).right_0().top(px(y0)).h(px(y1 - y0)))
                .child(
                    div()
                        .absolute()
                        .left(px(x0))
                        .top(px(y0))
                        .w(px(x1 - x0))
                        .h(px(y1 - y0))
                        .rounded(px(12.))
                        .border_2()
                        .border_color(c(theme::ACCENT))
                        .shadow(vec![BoxShadow {
                            color: a(theme::ACCENT, 0.45),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(18.),
                            spread_radius: px(0.),
                            inset: false,
                        }]),
                )
                .child(placee.child(carte))
                .into_any_element(),
        )
    }

    fn carte_didacticiel(&self, d: &Didacticiel, cx: &mut Context<Self>) -> Stateful<Div> {
        let n = d.etapes.len();
        let (icone_carte, titre, texte): (Option<&str>, SharedString, SharedString) =
            match (d.etape(), d.fin(), d.nouveautes) {
                (Some(e), _, _) => (Some(e.icone), e.titre.into(), e.texte.into()),
                (None, false, false) => (
                    None,
                    "Bienvenue dans Search Clients".into(),
                    "Search repère les personnes qui cherchent un vidéaste ou un monteur sur les réseaux et les sites d'emploi, puis t'aide à leur répondre. Suis le guide : chaque étape te montre où cliquer.".into(),
                ),
                (None, false, true) => (
                    None,
                    format!("Nouveau dans Search {VERSION}").into(),
                    if n == 1 {
                        "Cette mise à jour ajoute une nouveauté. Voici où la trouver.".into()
                    } else {
                        format!("Cette mise à jour ajoute {n} nouveautés. Voici où les trouver.").into()
                    },
                ),
                (None, true, false) => (
                    None,
                    "C'est parti !".into(),
                    "Tu sais où tout se trouve. Tu pourras revoir ce didacticiel depuis Sauvegarde › Outils.".into(),
                ),
                (None, true, true) => (
                    None,
                    "C'est tout pour cette mise à jour".into(),
                    "Tout le didacticiel reste disponible dans Sauvegarde › Outils.".into(),
                ),
            };
        let suivant = match (d.fin(), d.puis_extension) {
            (true, true) => "Installer l'extension",
            (true, false) => "Terminer",
            _ if d.carte == 0 => "Commencer",
            _ => "Suivant",
        };
        let pastille = div()
            .size(px(46.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(15.))
            .bg(a(theme::ACCENT, 0.14))
            .border_1()
            .border_color(a(theme::ACCENT, 0.35))
            .child(match icone_carte {
                Some(i) => icone(i, 23., c(theme::ACCENT)).into_any_element(),
                None => img("images/logo.png").size(px(30.)).into_any_element(),
            });
        let points = div().flex().gap(px(5.)).children((0..n + 2).map(|i| {
            div()
                .h(px(7.))
                .w(px(if i == d.carte { 18. } else { 7. }))
                .rounded_full()
                .bg(if i == d.carte {
                    c(theme::ACCENT)
                } else if i < d.carte {
                    a(theme::ACCENT, 0.4)
                } else {
                    a(theme::BLANC, 0.16)
                })
        }));
        let derniere = d.fin();
        div()
            .id("didacticiel")
            .w(px(400.))
            .p(px(24.))
            .rounded(theme::R_PANNEAU)
            .bg(a(theme::FUMEE, 0.98))
            .border_1()
            .border_color(a(theme::BLANC, 0.12))
            .shadow(vec![BoxShadow {
                color: a(theme::NOIR, 0.6),
                offset: point(px(0.), px(24.)),
                blur_radius: px(70.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(pastille)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme::TITRE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(20.))
                            .child(titre),
                    ),
            )
            .child(
                div()
                    .mt(px(12.))
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .text_color(a(theme::TX, 0.88))
                    .child(texte),
            )
            .child(
                div()
                    .mt(px(18.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(points)
                    .when(d.etape().is_some(), |p| {
                        p.child(commun::ext(format!("{} / {n}", d.carte)))
                    }),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!derniere, |r| {
                        r.child(
                            div()
                                .id("dida-passer")
                                .role(Role::Button)
                                .cursor_pointer()
                                .text_size(px(14.))
                                .text_color(c(theme::MU))
                                .hover(|s| s.text_color(c(theme::TX)))
                                .child("Passer")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.finir_didacticiel(window, cx)
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .when(d.carte > 0, |r| {
                        r.child(bouton("dida-prec", "Précédent", Genre::Sobre).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.avancer_didacticiel(-1, window, cx)
                            }),
                        ))
                    })
                    .child(bouton("dida-suiv", suivant, Genre::Principal).on_click(
                        cx.listener(|this, _, window, cx| this.avancer_didacticiel(1, window, cx)),
                    )),
            )
    }
}

/// Calque du didacticiel : couvre tout, et rien derrière ne reçoit la souris ni la molette.
fn voile() -> Stateful<Div> {
    div().id("dida-voile").absolute().inset_0().occlude()
}

#[cfg(test)]
mod tests {
    use super::{etapes_depuis, plus_recente, ETAPES, VERSION};

    #[test]
    fn versions_comparees_par_nombres() {
        assert!(plus_recente("5.10.0", "5.9.1"));
        assert!(plus_recente("5.2.0", "5.1.4"));
        assert!(!plus_recente("5.1.4", "5.1.4"));
        assert!(!plus_recente("5.1.3", "5.1.4"));
    }

    #[test]
    fn nouveautes_seulement_apres_la_version_vue() {
        // Jamais vu : tout ; vu dans cette version : rien de nouveau.
        assert_eq!(etapes_depuis("").len(), ETAPES.len());
        assert!(etapes_depuis(VERSION).is_empty());
        // Vu dans une version antérieure à toutes les étapes : tout est nouveau.
        assert_eq!(etapes_depuis("5.0.0").len(), ETAPES.len());
    }

    #[test]
    fn etapes_jamais_plus_recentes_que_l_application() {
        for e in ETAPES {
            assert!(
                !plus_recente(e.depuis, VERSION),
                "« {} » : depuis {} > version {VERSION}",
                e.titre,
                e.depuis
            );
        }
    }
}
