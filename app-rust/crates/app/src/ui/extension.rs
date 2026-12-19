//! Fenêtre « Extension » : installation guidée de l'extension 3.2 dans Chrome, Brave ou Edge
//! (navigateurs Chromium détectés sur le PC) et état en direct.
//!
//! Chrome n'accepte pas qu'un programme ajoute lui-même une extension hors Chrome Web Store
//! (et `--load-extension` est ignoré par Google Chrome depuis la version 137) : Search ouvre
//! donc la bonne page, copie le chemin du dossier et confirme dès que l'extension répond.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::services::etat::Etat;

use super::commun::{self, bouton, Genre};
use super::Racine;
use crate::systeme;
use crate::theme::{self, a, c};

/// Un signal plus vieux que ce délai ne compte plus (comme la pastille de l'en-tête).
const RECENT: Duration = Duration::from_secs(20);

pub struct ExtensionVue {
    etat: Arc<Etat>,
    racine: WeakEntity<Racine>,
    message: SharedString,
    /// Navigateurs compatibles installés, et celui choisi.
    navs: Vec<systeme::Navigateur>,
    choisi: usize,
    _tic: Task<()>,
}

/// Où en est l'extension, d'après ses derniers signaux.
enum Statut {
    Attente,
    Off { page: String },
    Prete { page: String, version: String },
}

impl ExtensionVue {
    pub fn new(etat: Arc<Etat>, racine: WeakEntity<Racine>, cx: &mut Context<Self>) -> Self {
        // L'état affiché suit les signaux de l'extension, une fois par seconde.
        let tic = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        });
        Self {
            etat,
            racine,
            message: SharedString::default(),
            navs: systeme::navigateurs(),
            choisi: 0,
            _tic: tic,
        }
    }

    fn statut(&self) -> Statut {
        let x = self.etat.activite().ext;
        let now = Instant::now();
        let recent =
            |t: Option<Instant>| t.is_some_and(|t| now.saturating_duration_since(t) < RECENT);
        if !recent(x.ping) && !recent(x.derniere_analyse) {
            Statut::Attente
        } else if recent(x.ping) && !x.actif {
            Statut::Off { page: x.page }
        } else {
            Statut::Prete {
                page: x.page,
                version: x.v,
            }
        }
    }

    fn nav(&self) -> Option<&systeme::Navigateur> {
        self.navs.get(self.choisi)
    }

    /// Ouvre la page des extensions (`None`) ou un site dans le navigateur choisi.
    fn ouvrir(&mut self, site: Option<&str>, cx: &mut Context<Self>) {
        self.message = match self.nav() {
            Some(nav) => match systeme::lancer_navigateur(nav, site.unwrap_or(nav.page)) {
                Ok(()) => SharedString::default(),
                Err(e) => format!("✗ {e}").into(),
            },
            None => {
                "✗ Aucun navigateur compatible (Chrome, Brave ou Edge) n'a été trouvé sur ce PC."
                    .into()
            }
        };
        cx.notify();
    }

    fn copier_chemin(&mut self, cx: &mut Context<Self>) {
        self.message = match systeme::dossier_extension() {
            Some(d) => {
                cx.write_to_clipboard(ClipboardItem::new_string(d.display().to_string()));
                format!("✓ Chemin copié : {}", d.display()).into()
            }
            None => "✗ Dossier de l'extension introuvable à côté de Search.exe : réinstalle Search Clients.".into(),
        };
        cx.notify();
    }

    fn afficher_dossier(&mut self, cx: &mut Context<Self>) {
        match systeme::dossier_extension() {
            Some(d) => cx.open_with_system(&d),
            None => {
                self.message = "✗ Dossier de l'extension introuvable à côté de Search.exe : réinstalle Search Clients.".into();
                cx.notify();
            }
        }
    }
}

/// Étape numérotée : pastille, titre, explication et boutons.
fn etape(n: &str, titre: &str, texte: &str, fait: bool) -> Div {
    let couleur = if fait { theme::VERT } else { theme::ACCENT };
    div()
        .flex()
        .gap(px(12.))
        .mt(px(14.))
        .child(
            div()
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(a(couleur, 0.7))
                .bg(a(couleur, 0.12))
                .text_size(px(13.))
                .child(if fait {
                    "✓".to_string()
                } else {
                    n.to_string()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(14.5))
                        .child(titre.to_string()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_color(c(theme::MU))
                        .text_size(px(13.5))
                        .child(texte.to_string()),
                ),
        )
}

fn boutons() -> Div {
    div().flex().flex_wrap().gap(px(8.)).mt(px(8.)).ml(px(36.))
}

impl Render for ExtensionVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let statut = self.statut();
        let connectee = !matches!(statut, Statut::Attente);
        let (texte, couleur) = match &statut {
            Statut::Attente => (
                "⏳ En attente de l'extension… Une fois chargée, ouvre ou recharge une page Facebook, Instagram, X ou d'un site d'emploi.".to_string(),
                theme::MU,
            ),
            Statut::Off { page } => (
                format!("✓ Extension installée et connectée ({page}) — elle est sur OFF : clique sur son icône pour la passer au vert."),
                theme::C3,
            ),
            Statut::Prete { page, version } => (
                format!(
                    "✓ Tout est prêt : extension ON sur {page}{}. Les annonces arrivent dans le tableau.",
                    if version.is_empty() { String::new() } else { format!(" (v{version})") }
                ),
                theme::VERT,
            ),
        };
        let dossier = systeme::dossier_extension()
            .map(|d| d.display().to_string())
            .unwrap_or_else(|| "introuvable".into());
        let (nom, page) = self
            .nav()
            .map(|n| (n.nom, n.page))
            .unwrap_or(("Chrome", "chrome://extensions/"));
        let charger = if nom == "Edge" {
            "Charger l'élément décompressé"
        } else {
            "Charger l'extension non empaquetée"
        };
        let choix = self.navs.iter().enumerate().map(|(i, n)| {
            commun::pilule(SharedString::from(format!("nav-{i}")), n.nom)
                .when(i == self.choisi, |d| {
                    d.border_color(a(theme::VERT, 0.7)).bg(a(theme::VERT, 0.12))
                })
                .on_click(cx.listener(move |t, _, _, cx| {
                    t.choisi = i;
                    cx.notify();
                }))
        });
        let navigateur = if self.navs.is_empty() {
            div().ml(px(36.)).mt(px(8.)).child(commun::ext(
                "✗ Aucun navigateur compatible trouvé : installe Google Chrome (ou Brave / Edge), puis rouvre cette fenêtre.",
            ))
        } else {
            boutons()
                .items_center()
                .child(commun::ext("Navigateur où tu es connecté à tes réseaux :"))
                .children(choix)
        };

        div()
            .child(commun::titre("Extension du navigateur"))
            .child(commun::ext(
                "L'extension lit les publications et les offres pendant que tu fais défiler Facebook, Instagram, X, LinkedIn, Indeed, HelloWork, France Travail ou Welcome to the Jungle dans ton navigateur \
                 (Chrome, Brave ou Edge), puis les envoie à Search sur ce PC (rien ne part ailleurs). \
                 Le navigateur demande de l'ajouter soi-même, une seule fois :",
            ))
            .child(navigateur)
            .child(etape(
                "1",
                &format!("Ouvre la page des extensions de {nom}"),
                "Puis active « Mode développeur » (interrupteur sur la page).",
                connectee,
            ))
            .child(boutons().child(
                bouton("x-ouvrir", format!("Ouvrir {page}"), Genre::Vert)
                    .on_click(cx.listener(|t, _, _, cx| t.ouvrir(None, cx))),
            ))
            .child(etape(
                "2",
                "Charge le dossier de l'extension",
                &format!("Clique « {charger} », colle le chemin copié (Ctrl+V) dans la barre d'adresse de la fenêtre, puis « Sélectionner un dossier »."),
                connectee,
            ))
            .child(
                boutons()
                    .child(
                        bouton("x-copier", "Copier le chemin du dossier", Genre::Principal)
                            .on_click(cx.listener(|t, _, _, cx| t.copier_chemin(cx))),
                    )
                    .child(
                        bouton("x-dossier", "Afficher le dossier", Genre::Sobre)
                            .on_click(cx.listener(|t, _, _, cx| t.afficher_dossier(cx))),
                    ),
            )
            .child(div().ml(px(36.)).mt(px(4.)).child(commun::ext(format!("Dossier : {dossier}"))))
            .child(etape(
                "3",
                "Épingle l'icône et passe-la sur ON",
                "Dans le navigateur, clique sur la pièce de puzzle 🧩 à droite de la barre d'adresse, épingle « Search », puis clique sur son logo : en couleur, elle est activée (en gris, en pause).",
                matches!(statut, Statut::Prete { .. }),
            ))
            .child(etape(
                "4",
                "Ouvre un réseau et fais défiler",
                "Les annonces repérées arrivent en direct dans le tableau.",
                matches!(statut, Statut::Prete { .. }),
            ))
            .child(
                boutons()
                    .child(
                        bouton("x-fb", "Facebook", Genre::Sobre)
                            .on_click(cx.listener(|t, _, _, cx| t.ouvrir(Some("https://www.facebook.com/"), cx))),
                    )
                    .child(
                        bouton("x-ig", "Instagram", Genre::Sobre)
                            .on_click(cx.listener(|t, _, _, cx| t.ouvrir(Some("https://www.instagram.com/"), cx))),
                    )
                    .child(
                        bouton("x-x", "X", Genre::Sobre)
                            .on_click(cx.listener(|t, _, _, cx| t.ouvrir(Some("https://x.com/"), cx))),
                    ),
            )
            .child(
                div()
                    .mt(px(18.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(a(couleur, 0.5))
                    .bg(a(couleur, 0.08))
                    .text_color(c(couleur))
                    .text_size(px(13.5))
                    .child(texte),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .mt(px(14.))
                    .child(bouton("x-fermer", "Fermer", Genre::Sobre).on_click(cx.listener(
                        |t, _, w, cx| {
                            let _ = t.racine.update(cx, |r, cx| r.fermer_sans_question(w, cx));
                        },
                    )))
                    .child(commun::ext(self.message.clone())),
            )
    }
}
