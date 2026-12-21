//! Fenêtre unique de l'application : assistant de premier lancement ou écran principal,
//! icône de la zone de notification et cycle de vie.
//!
//! Fermer la fenêtre la cache dans la zone de notification (demande utilisateur 2026-12-21,
//! remplace D2 « quitter si l'extension n'est pas en marche » et l'arrêt après 180 s) : seul
//! « Quitter » du menu de l'icône arrête Search.
//!
//! Lancé par Claude (`--arriere-plan`, pont MCP) : ni fenêtre ni icône, pour que Search ne
//! semble pas s'ouvrir au démarrage de Windows ; arrêt après 180 s sans requête ni extension.
//! Dès que l'utilisateur ouvre Search, il devient une instance ordinaire.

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
use crate::theme::{self, c};
use crate::ui::assistant::Assistant;
use crate::ui::fond::Fond;
use crate::ui::{Montree, Racine, Transition};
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
    icone: Option<tray_icon::TrayIcon>,
    tx_icone: async_channel::Sender<String>,
    /// Lancé par Claude et jamais encore montré : sans icône, arrêt quand plus rien ne sert.
    arriere_plan: bool,
    lance: Instant,
    /// Vrai après l'assistant de premier lancement : la fenêtre « Extension Chrome » s'ouvre ensuite.
    premier_lancement: bool,
    _taches: Vec<Task<()>>,
    _abonnements: Vec<Subscription>,
}

pub fn ouvrir(
    donnees: PathBuf,
    rt: Arc<tokio::runtime::Runtime>,
    arriere_plan: bool,
    cx: &mut App,
) {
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
        show: !arriere_plan,
        focus: !arriere_plan,
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        let etat: Rc<RefCell<Option<Arc<Etat>>>> = Rc::default();
        window.on_window_should_close(cx, move |window, cx| {
            // Fermer = cacher dans la zone de notification ; « Quitter » de l'icône arrête Search.
            match systeme::hwnd(window) {
                Some(h) => {
                    tracing::info!("fenêtre cachée dans la zone de notification");
                    systeme::masquer(h);
                    false
                }
                None => {
                    cx.quit();
                    true
                }
            }
        });
        cx.new(|cx| Coquille::new(donnees, rt, etat, arriere_plan, window, cx))
    })
    .detach_and_log_err(cx);
}

impl Coquille {
    fn new(
        donnees: PathBuf,
        rt: Arc<tokio::runtime::Runtime>,
        etat: Rc<RefCell<Option<Arc<Etat>>>>,
        arriere_plan: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx_icone, rx_icone) = async_channel::unbounded::<String>();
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
            let Ok(quitter) = this.update(cx, |this, _| this.veille()) else {
                break;
            };
            if quitter {
                tracing::info!("lancé en arrière-plan, aucune requête depuis 180 s : arrêt");
                cx.update(|cx| cx.quit());
                break;
            }
        }));
        // Fond animé : seule la coquille est redessinée (l'écran principal est gardé en cache),
        // et rien du tout quand la fenêtre est cachée ou réduite.
        taches.push(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(crate::ui::fond::CADENCE_MS))
                .await;
            let fini = this
                .update(cx, |this, cx| {
                    if this.fond_a_animer(cx) {
                        cx.notify();
                    }
                })
                .is_err();
            if fini {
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
            icone: None,
            tx_icone,
            arriere_plan,
            lance: Instant::now(),
            premier_lancement: false,
            _taches: taches,
            _abonnements: Vec::new(),
        };
        if arriere_plan {
            tracing::info!("lancé en arrière-plan (Claude) : ni fenêtre ni icône");
        } else {
            this.mettre_icone();
        }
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

    /// Icône de la zone de notification (une seule fois).
    fn mettre_icone(&mut self) {
        if self.icone.is_some() {
            return;
        }
        match systeme::creer_icone(self.tx_icone.clone()) {
            Ok(i) => self.icone = Some(i),
            Err(e) => tracing::warn!("icône de notification indisponible : {e:#}"),
        }
    }

    /// La fenêtre a été montrée : Search devient une instance ordinaire.
    fn sortir_arriere_plan(&mut self) {
        if self.arriere_plan {
            tracing::info!("fenêtre ouverte : fin du mode arrière-plan");
            self.arriere_plan = false;
        }
        self.mettre_icone();
    }

    /// Toutes les 10 s : vrai s'il faut s'arrêter (lancé par Claude, jamais montré, et plus
    /// aucune requête MCP ni extension depuis 180 s).
    fn veille(&mut self) -> bool {
        if !self.arriere_plan {
            return false;
        }
        if self.hwnd.is_some_and(systeme::visible) {
            self.sortir_arriere_plan();
            return false;
        }
        self.etat
            .borrow()
            .as_ref()
            .is_some_and(|e| e.inactive_depuis(self.lance))
    }

    fn fond_a_animer(&self, cx: &App) -> bool {
        let Ecran::Principal(r) = &self.ecran else {
            return false;
        };
        self.hwnd.is_some_and(systeme::a_l_ecran) && r.read(cx).fond_anime()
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
        self._abonnements
            .push(cx.subscribe(&racine, |this, _, _: &Montree, _| {
                this.sortir_arriere_plan()
            }));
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
            // Après une mise à jour : les nouveautés du didacticiel (ou tout, s'il n'a jamais été vu).
            racine.update(cx, |r, cx| r.didacticiel_au_demarrage(window, cx));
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
            // Fond dessiné ici, derrière l'écran principal gardé en cache : les images du fond
            // animé ne recalculent pas tout l'écran (tableau, menus…), seulement le fond.
            Ecran::Principal(v) => {
                let (anime, debut) = {
                    let r = v.read(cx);
                    (r.fond_anime(), r.debut)
                };
                div()
                    .relative()
                    .size_full()
                    .bg(c(theme::BG))
                    .child(Fond::element(anime, debut, window))
                    .child(
                        AnyView::from(v.clone())
                            .cached(StyleRefinement::default().absolute().inset_0()),
                    )
                    .into_any_element()
            }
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
