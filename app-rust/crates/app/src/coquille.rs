//! Fenêtre unique de l'application : assistant de premier lancement ou écran principal,
//! icône de la zone de notification et cycle de vie (D2 : masquage si l'extension est en
//! marche, arrêt après 180 s sans signal quand la fenêtre est masquée).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use search_core::services::etat::{Etat, Evenement};
use search_server::{Demarrage, Occupant, Serveur};

use crate::systeme;
use crate::ui::assistant::Assistant;
use crate::ui::{Racine, Transition};
use crate::TITRE;

/// Fréquence de la vérification d'inactivité quand la fenêtre est masquée.
const VEILLE: Duration = Duration::from_secs(10);

pub enum Ecran {
    Assistant(Entity<Assistant>),
    Principal(Entity<Racine>),
    Erreur(SharedString),
}

pub struct Coquille {
    donnees: PathBuf,
    rt: Arc<tokio::runtime::Runtime>,
    ecran: Ecran,
    hwnd: Option<isize>,
    etat: Rc<RefCell<Option<Arc<Etat>>>>,
    _serveur: Option<Serveur>,
    _icone: Option<tray_icon::TrayIcon>,
    /// Vrai après l'assistant de premier lancement : la fenêtre « Extension Chrome » s'ouvre ensuite.
    premier_lancement: bool,
    _taches: Vec<Task<()>>,
}

pub fn ouvrir(donnees: PathBuf, rt: Arc<tokio::runtime::Runtime>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1240.), px(800.)),
            cx,
        ))),
        window_min_size: Some(size(px(900.), px(560.))),
        // Pas de barre de titre Windows : l'interface dessine ses boutons et zones de
        // déplacement (`ui::cadre`), sans coupure entre la barre et le contenu.
        titlebar: Some(TitlebarOptions {
            title: Some(TITRE.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        app_owns_titlebar_drag: true,
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        let etat: Rc<RefCell<Option<Arc<Etat>>>> = Rc::default();
        let etat_fermeture = etat.clone();
        window.on_window_should_close(cx, move |window, cx| {
            // Fermer = masquer si l'extension est en marche (D2), sinon quitter.
            let en_marche = etat_fermeture
                .borrow()
                .as_ref()
                .is_some_and(|e| e.activite().extension_en_marche(Instant::now()));
            match systeme::hwnd(window) {
                Some(h) if en_marche => {
                    tracing::info!("fenêtre masquée : l'extension est en marche");
                    systeme::masquer(h);
                    false
                }
                _ => {
                    cx.quit();
                    true
                }
            }
        });
        cx.new(|cx| Coquille::new(donnees, rt, etat, window, cx))
    })
    .detach_and_log_err(cx);
}

impl Coquille {
    fn new(
        donnees: PathBuf,
        rt: Arc<tokio::runtime::Runtime>,
        etat: Rc<RefCell<Option<Arc<Etat>>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx_icone, rx_icone) = async_channel::unbounded();
        let icone = match systeme::creer_icone(tx_icone) {
            Ok(i) => Some(i),
            Err(e) => {
                tracing::warn!("icône de notification indisponible : {e:#}");
                None
            }
        };
        let mut taches = Vec::new();
        taches.push(cx.spawn_in(window, async move |this, cx| {
            while let Ok(id) = rx_icone.recv().await {
                let fini = this
                    .update_in(cx, |this, _, cx| match id.as_str() {
                        systeme::MENU_OUVRIR => this.montrer(),
                        systeme::MENU_QUITTER => cx.quit(),
                        _ => {}
                    })
                    .is_err();
                if fini {
                    break;
                }
            }
        }));
        taches.push(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(VEILLE).await;
            let Ok(quitter) = this.update(cx, |this, _| this.inactif()) else {
                break;
            };
            if quitter {
                tracing::info!("fenêtre masquée et aucun signal depuis 180 s : arrêt");
                cx.update(|cx| cx.quit());
                break;
            }
        }));

        let mut this = Self {
            donnees,
            rt,
            ecran: Ecran::Erreur(SharedString::default()),
            hwnd: systeme::hwnd(window),
            etat,
            _serveur: None,
            _icone: icone,
            premier_lancement: false,
            _taches: taches,
        };
        if search_core::services::migration::est_vierge(&this.donnees) {
            let vue = cx.entity().downgrade();
            let donnees = this.donnees.clone();
            this.premier_lancement = true;
            this.ecran = Ecran::Assistant(cx.new(|cx| Assistant::new(donnees, vue, window, cx)));
        } else {
            this.demarrer(None, None, window, cx);
        }
        this
    }

    fn montrer(&self) {
        if let Some(h) = self.hwnd {
            systeme::montrer(h);
        }
    }

    /// Vrai si la fenêtre est masquée et que plus rien ne donne signe de vie (P04).
    fn inactif(&self) -> bool {
        let masquee = self.hwnd.is_some_and(|h| !systeme::visible(h));
        masquee
            && self
                .etat
                .borrow()
                .as_ref()
                .is_some_and(|e| e.activite().inactive(None, Instant::now()))
    }

    /// Ouvre l'état, démarre le serveur de l'extension et affiche l'écran principal.
    /// `message` : compte rendu de migration ou d'import à afficher.
    pub fn demarrer(
        &mut self,
        message: Option<String>,
        import: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.lancer(message, import, window, cx) {
            Ok(Some(ecran)) => self.ecran = ecran,
            Ok(None) => {
                // Search de la même version répond déjà : on lui laisse la main.
                cx.quit();
            }
            Err(e) => {
                tracing::error!("démarrage : {e:#}");
                self.ecran = Ecran::Erreur(format!("{e:#}").into());
            }
        }
        cx.notify();
    }

    fn lancer(
        &mut self,
        mut message: Option<String>,
        import: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Option<Ecran>> {
        std::fs::create_dir_all(&self.donnees)?;
        let (tx, rx) = async_channel::unbounded::<Evenement>();
        let etat = Arc::new(Etat::ouvrir(&self.donnees, move |e| {
            let _ = tx.try_send(e);
        })?);
        let demarrage = self
            .rt
            .block_on(search_server::demarrer_sur(
                etat.clone(),
                crate::systeme::ports(),
            ))
            .map_err(|e| anyhow::anyhow!("Le serveur de l'extension n'a pas pu démarrer : {e}"))?;
        let (port, avant) = match demarrage {
            Demarrage::Lance {
                port,
                avant,
                serveur,
            } => {
                self._serveur = Some(serveur);
                (port, avant)
            }
            Demarrage::DejaLance { port } => {
                let rt = self.rt.clone();
                rt.block_on(search_server::demander_affichage(port));
                return Ok(None);
            }
        };
        tracing::info!(port, "serveur de l'extension prêt");
        *self.etat.borrow_mut() = Some(etat.clone());
        if let Some(f) = import {
            message = Some(match etat.importer_fichier(&f) {
                Ok(r) if r.ok => "✓ Sauvegarde importée.".to_string(),
                Ok(r) => format!("✗ Import impossible : {}", r.erreur.unwrap_or_default()),
                Err(e) => format!("✗ Import impossible : {e}"),
            });
        }
        let avertissement = avertissement_ports(&avant);
        let hwnd = self.hwnd;
        let config = etat.config();
        let racine = cx.new(|cx| Racine::new(etat, hwnd, rx, avertissement, message, window, cx));
        racine.update(cx, |r, _| r.port = port);
        // Premier lancement sans profil repris de l'ancienne version : le profil est à créer.
        // Retenu dans la configuration, il revient au démarrage suivant si Search est quitté avant.
        let a_creer = config.profil_a_creer() || (self.premier_lancement && config.profil_vide());
        if a_creer && !config.profil_a_creer() {
            let mut patch = serde_json::Map::new();
            patch.insert(
                search_core::models::config::PROFIL_A_CREER.into(),
                serde_json::Value::Bool(true),
            );
            racine.update(cx, |r, cx| r.modifier_config(patch, window, cx));
        }
        if a_creer {
            racine.update(cx, |r, cx| r.ouvrir_premier_profil(window, cx));
        } else if self.premier_lancement {
            // Profil repris de l'ancienne version : didacticiel, puis installation de l'extension.
            racine.update(cx, |r, cx| r.ouvrir_didacticiel(true, window, cx));
        } else {
            // Ouverture habituelle : court écran de lancement pendant le chargement des données.
            racine.update(cx, |r, cx| r.lancer_transition(Transition::Demarrage, cx));
            // Déjà utilisateur avant le didacticiel (mise à jour) : il s'affiche une fois.
            if !config.booleen(search_core::models::config::DIDACTICIEL_VU) {
                racine.update(cx, |r, cx| r.ouvrir_didacticiel(false, window, cx));
            }
        }
        Ok(Some(Ecran::Principal(racine)))
    }
}

/// Bandeau si d'autres programmes occupent les ports de l'extension avant le nôtre :
/// l'extension parle au premier qui répond (B14).
fn avertissement_ports(avant: &[Occupant]) -> Option<String> {
    if avant.is_empty() {
        return None;
    }
    if avant.iter().any(|o| o.version.is_some()) {
        Some(
            "L'ancienne version de Search (Python) est encore ouverte : ferme-la (fenêtre ou \
             Gestionnaire des tâches), sinon l'extension continue d'envoyer les annonces dans \
             l'ancienne base."
                .into(),
        )
    } else {
        let ports: Vec<String> = avant.iter().map(|o| o.port.to_string()).collect();
        Some(format!(
            "Le port {} est occupé par un autre programme : l'extension risque de ne pas joindre \
             Search. Ferme ce programme puis relance Search.",
            ports.join(", ")
        ))
    }
}

impl Render for Coquille {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ecran = match &self.ecran {
            Ecran::Assistant(v) => v.clone().into_any_element(),
            Ecran::Principal(v) => v.clone().into_any_element(),
            Ecran::Erreur(texte) => div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_8()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .child(div().text_lg().child("Search Clients n'a pas pu démarrer"))
                .child(
                    div()
                        .max_w(px(640.))
                        .text_color(cx.theme().muted_foreground)
                        .child(texte.clone()),
                )
                .into_any_element(),
        };
        // Cadre de fenêtre dessiné par l'interface : bande de déplacement en haut, boutons à droite.
        div()
            .relative()
            .size_full()
            .child(ecran)
            .child(
                crate::ui::cadre::glisser()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(px(crate::ui::cadre::LARGEUR_BOUTONS))
                    .h(px(14.)),
            )
            .child(crate::ui::cadre::boutons(window))
    }
}
