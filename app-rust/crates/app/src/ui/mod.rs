//! Écran principal : reproduction de `interface.html` (onglets, en-tête, indicateurs,
//! filtres, tableau, barre de menus, fenêtres).

pub mod ajout;
pub mod assistant;
pub mod cadre;
pub mod carte;
pub mod carte_dessin;
pub mod commun;
pub mod didacticiel;
pub mod entete;
pub mod extension;
pub mod fiche;
pub mod fond;
pub mod ia_boutons;
pub mod ia_vue;
pub mod menus;
pub mod mise_a_jour;
pub mod onglets;
pub mod profil;
pub mod sauvegarde;
pub mod tableau;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, WindowExt as _};
use gpui_kit::*;
use search_core::engine::links::{self, LienRecherche};
use search_core::models::config::Config;
use search_core::services::etat::{Etat, Evenement};
use search_core::services::ingest::EntreeJournal;
use search_core::services::prospects::{Bilan, Prospect};
use search_core::services::suivi::DemandeSuivi;
use serde_json::{json, Map, Value};

use crate::theme::{self, a, c, icone};
use crate::{maj, systeme, TITRE};
use cargo_packager_updater::Update;
use gpui_kit::prelude::FluentBuilder as _;

pub const STATUTS: [&str; 6] = [
    "À contacter",
    "Contacté",
    "Relancé",
    "Gagné",
    "Perdu",
    "Ignoré",
];
pub type StatutSelect = SelectState<Vec<&'static str>>;

/// Durée du flash vert d'une nouvelle annonce.
pub const FLASH: Duration = Duration::from_secs(5);
/// Écran de chargement : après la création du profil (premier lancement), puis à chaque lancement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Profil,
    Demarrage,
}

impl Transition {
    fn duree(self) -> Duration {
        match self {
            Transition::Profil => Duration::from_millis(1600),
            Transition::Demarrage => Duration::from_millis(1100),
        }
    }
}

/// Rafraîchissement de la pastille de l'extension (`setInterval(etat, 2000)`).
const TIC_ETAT: Duration = Duration::from_secs(2);
/// Nouveau rendu des « il y a … » (`setInterval(table, 60000)`).
const TIC_AGE: Duration = Duration::from_secs(60);
/// Recherche d'une nouvelle version : peu après l'ouverture (après l'écran de lancement), puis
/// régulièrement, Search pouvant rester des jours dans la zone de notification.
const MAJ_PREMIERE: Duration = Duration::from_secs(8);
const MAJ_INTERVALLE: Duration = Duration::from_secs(6 * 3600);

/// La fenêtre vient d'être affichée à la demande d'un autre lancement de Search.
pub struct Montree;

impl EventEmitter<Montree> for Racine {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Onglet {
    Tableau,
    Liens,
    Carte,
    Activite,
    Bilan,
}

impl Onglet {
    pub const TOUS: [(Onglet, &'static str); 5] = [
        (Onglet::Tableau, "TABLEAU"),
        (Onglet::Liens, "LIENS_RECHERCHE"),
        (Onglet::Carte, "CARTE"),
        (Onglet::Activite, "ACTIVITE"),
        (Onglet::Bilan, "BILAN"),
    ];
}

/// Filtres du TABLEAU (`FILTRES`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filtre {
    Tout,
    Statut(&'static str),
    Saisir,
    Rappel,
    Ignorees,
}

impl Filtre {
    pub const TOUS: [(Filtre, &'static str); 9] = [
        (Filtre::Tout, "Toutes"),
        (Filtre::Statut("À contacter"), "À contacter"),
        (Filtre::Saisir, "⚡ À saisir"),
        (Filtre::Rappel, "⏰ Rappels"),
        (Filtre::Statut("Contacté"), "Contacté"),
        (Filtre::Statut("Relancé"), "Relancé"),
        (Filtre::Statut("Gagné"), "Gagné"),
        (Filtre::Statut("Perdu"), "Perdu"),
        (Filtre::Ignorees, "Ignorées"),
    ];

    /// `test(f, r)`.
    pub fn garde(self, r: &Prospect) -> bool {
        match self {
            Filtre::Tout | Filtre::Ignorees => true,
            Filtre::Saisir => r.saisir,
            Filtre::Rappel => r.rappel_du,
            Filtre::Statut(s) => r.statut == s,
        }
    }
}

/// Fenêtre ouverte au-dessus de l'écran (`#mod`).
pub enum Fenetre {
    Fiche(Entity<fiche::FicheVue>),
    Profil(Entity<profil::ProfilVue>),
    Sauvegarde(Entity<sauvegarde::SauvegardeVue>),
    Ajout(Entity<ajout::AjoutVue>),
    Extension(Entity<extension::ExtensionVue>),
    Ia(Entity<ia_vue::IaVue>),
    MiseAJour(Entity<mise_a_jour::MiseAJourVue>),
}

impl Fenetre {
    fn vue(&self) -> AnyView {
        match self {
            Fenetre::Fiche(v) => v.clone().into(),
            Fenetre::Profil(v) => v.clone().into(),
            Fenetre::Sauvegarde(v) => v.clone().into(),
            Fenetre::Ajout(v) => v.clone().into(),
            Fenetre::Extension(v) => v.clone().into(),
            Fenetre::Ia(v) => v.clone().into(),
            Fenetre::MiseAJour(v) => v.clone().into(),
        }
    }

    fn large(&self) -> bool {
        matches!(self, Fenetre::Fiche(_))
    }

    /// Clé de la taille choisie à la souris (gardée jusqu'à la fermeture de l'application).
    fn cle(&self) -> &'static str {
        match self {
            Fenetre::Fiche(_) => "fiche",
            Fenetre::Profil(_) => "profil",
            Fenetre::Sauvegarde(_) => "sauvegarde",
            Fenetre::Ajout(_) => "ajout",
            Fenetre::Extension(_) => "extension",
            Fenetre::Ia(_) => "ia",
            Fenetre::MiseAJour(_) => "mise_a_jour",
        }
    }
}

enum Donnees {
    Annonces(search_core::Result<Vec<Prospect>>),
    Liens(Vec<LienRecherche>),
    Journal(Vec<EntreeJournal>),
    Bilan(search_core::Result<Bilan>),
}

pub struct Racine {
    pub etat: Arc<Etat>,
    pub config: Config,
    hwnd: Option<isize>,
    focus: FocusHandle,
    pub onglet: Onglet,
    pub filtre: Filtre,
    pub rows: Vec<Prospect>,
    /// Indices de `rows` visibles avec le filtre courant.
    pub visibles: Vec<usize>,
    pub liens: Vec<LienRecherche>,
    /// Liens de recherche : site choisi dans les filtres (`None` = tous).
    pub site_liens: Option<String>,
    pub journal: Vec<EntreeJournal>,
    pub bilan: Option<Bilan>,
    pub charge: bool,
    pub liste: ListState,
    seen: Option<HashSet<i64>>,
    pub nouveaux: HashMap<i64, Instant>,
    nb: usize,
    pub selects: HashMap<i64, Entity<StatutSelect>>,
    /// Sélection pour le changement de statut en lot (Ctrl+clic, P74).
    pub selection: BTreeSet<i64>,
    pub lot: Entity<StatutSelect>,
    pub fenetre: Option<Fenetre>,
    /// Didacticiel ouvert (carte au-dessus de tout, sauf l'écran de lancement).
    pub didacticiel: Option<didacticiel::Didacticiel>,
    /// Position à l'écran des éléments que le didacticiel montre (relevée à chaque image).
    pub reperes: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    pub entrees: menus::Entrees,
    pub avertissement: Option<SharedString>,
    pub erreur: Option<SharedString>,
    pub info: Option<SharedString>,
    pub animations: bool,
    pub debut: Instant,
    /// Barre latérale dépliée (survol) et compteur de bascules (relance l'animation).
    pub laterale: bool,
    pub laterale_bascule: u64,
    /// Barre latérale gardée ouverte par son bouton (pousse le contenu) et compteur d'animation.
    pub laterale_epinglee: bool,
    /// Port du serveur local (extension et MCP).
    pub port: u16,
    pub epingle_bascule: u64,
    /// Mon profil fermé sans enregistrer : le brouillon est gardé jusqu'à la fermeture de l'app.
    brouillon_profil: Option<Entity<profil::ProfilVue>>,
    /// Écran de chargement en cours (début, variante).
    transition: Option<(Instant, Transition)>,
    /// Onglet Carte, créé à la première ouverture et gardé toute la session.
    carte: Option<Entity<carte::CarteVue>>,
    /// Tailles des fenêtres choisies à la souris, redimensionnement en cours, bornes affichées.
    tailles: HashMap<&'static str, Size<Pixels>>,
    redim: Option<(&'static str, Point<Pixels>, Size<Pixels>)>,
    bornes_fenetre: Rc<Cell<Bounds<Pixels>>>,
    /// Nouvelle version publiée, pas encore installée : pastille bleue sur « Mises à jour ».
    pub maj_dispo: Option<Arc<Update>>,
    /// La fenêtre « maintenant ou plus tard » reste à montrer.
    maj_a_proposer: bool,
    generation: u64,
    en_cours: bool,
    encore: bool,
    _chargement: Task<()>,
    _abonnements: Vec<Subscription>,
    _taches: Vec<Task<()>>,
}

impl Racine {
    pub fn new(
        etat: Arc<Etat>,
        hwnd: Option<isize>,
        rx: async_channel::Receiver<Evenement>,
        avertissement: Option<String>,
        info: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut taches = Vec::new();
        taches.push(cx.spawn_in(window, async move |this, cx| {
            while let Ok(premier) = rx.recv().await {
                // Regroupe les rafales (une analyse = plusieurs événements).
                let mut lot = vec![premier];
                while let Ok(e) = rx.try_recv() {
                    if !lot.contains(&e) {
                        lot.push(e);
                    }
                }
                let fini = this
                    .update_in(cx, |this, window, cx| {
                        for e in lot {
                            this.evenement(e, window, cx);
                        }
                    })
                    .is_err();
                if fini {
                    break;
                }
            }
        }));
        taches.push(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TIC_ETAT).await;
            if this.update(cx, |this, cx| this.tic(cx)).is_err() {
                break;
            }
        }));
        taches.push(cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(TIC_AGE).await;
            let fini = this
                .update_in(cx, |this, window, cx| {
                    if this.onglet == Onglet::Tableau {
                        this.charger(window, cx);
                    }
                })
                .is_err();
            if fini {
                break;
            }
        }));

        let mut abonnements = Vec::new();
        abonnements.push(cx.observe_window_activation(window, |this, window, cx| {
            // `visibilitychange` : rechargement au retour sur la fenêtre.
            if window.is_window_active() {
                this.charger(window, cx);
            }
        }));
        let lot =
            cx.new(|cx| SelectState::new(STATUTS.to_vec(), Some(IndexPath::new(1)), window, cx));
        let entrees = menus::Entrees::new(window, cx, &mut abonnements);

        let config = etat.config();
        let mut this = Self {
            etat,
            config,
            hwnd,
            focus,
            onglet: Onglet::Tableau,
            filtre: Filtre::Tout,
            rows: Vec::new(),
            visibles: Vec::new(),
            liens: Vec::new(),
            site_liens: None,
            journal: Vec::new(),
            bilan: None,
            charge: false,
            liste: ListState::new(0, ListAlignment::Top, px(400.)),
            seen: None,
            nouveaux: HashMap::new(),
            nb: 0,
            selects: HashMap::new(),
            selection: BTreeSet::new(),
            lot,
            fenetre: None,
            didacticiel: None,
            reperes: Rc::default(),
            entrees,
            avertissement: avertissement.map(Into::into),
            erreur: None,
            info: info.map(Into::into),
            animations: !systeme::animations_reduites(),
            debut: Instant::now(),
            generation: 0,
            en_cours: false,
            encore: false,
            _chargement: Task::ready(()),
            _abonnements: abonnements,
            _taches: taches,
            laterale: false,
            laterale_bascule: 0,
            laterale_epinglee: false,
            port: search_server::PORTS.start().to_owned(),
            epingle_bascule: 0,
            brouillon_profil: None,
            transition: None,
            carte: None,
            tailles: HashMap::new(),
            redim: None,
            bornes_fenetre: Rc::new(Cell::new(Bounds::default())),
            maj_dispo: None,
            maj_a_proposer: false,
        };
        this.charger(window, cx);
        this._taches.push(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MAJ_PREMIERE).await;
            loop {
                let r = cx
                    .background_executor()
                    .spawn(async { maj::verifier() })
                    .await;
                let vivante = match r {
                    Ok(Some(u)) => this.update(cx, |t, cx| t.maj_trouvee(u, cx)).is_ok(),
                    Ok(None) => this.update(cx, |_, _| ()).is_ok(),
                    Err(e) => {
                        tracing::info!("recherche de mise à jour : {e}");
                        this.update(cx, |_, _| ()).is_ok()
                    }
                };
                if !vivante {
                    break;
                }
                cx.background_executor().timer(MAJ_INTERVALLE).await;
            }
        }));
        this
    }

    /// Nouvelle version trouvée : pastille bleue sur « Mises à jour », et une fois par session la
    /// fenêtre « maintenant ou plus tard » (dès qu'aucune autre fenêtre ni le didacticiel n'est
    /// ouvert).
    fn maj_trouvee(&mut self, u: Update, cx: &mut Context<Self>) {
        let deja = self
            .maj_dispo
            .as_ref()
            .is_some_and(|d| d.version == u.version);
        if !deja {
            tracing::info!(version = %u.version, "nouvelle version disponible");
            self.maj_dispo = Some(Arc::new(u));
            self.maj_a_proposer = true;
            self.proposer_maj(cx);
        }
        cx.notify();
    }

    fn proposer_maj(&mut self, cx: &mut Context<Self>) {
        let libre = self.fenetre.is_none()
            && self.didacticiel.is_none()
            && self.transition.is_none()
            && !self.config.profil_a_creer();
        let Some(u) = self
            .maj_dispo
            .clone()
            .filter(|_| self.maj_a_proposer && libre)
        else {
            return;
        };
        self.maj_a_proposer = false;
        let racine = cx.entity().downgrade();
        let v = cx.new(|cx| mise_a_jour::MiseAJourVue::proposer(racine, u, cx));
        self.poser_fenetre(Fenetre::MiseAJour(v), cx);
        cx.notify();
    }

    // ------------------------------------------------------------ données

    fn evenement(&mut self, e: Evenement, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            Evenement::Annonces => {
                if matches!(self.onglet, Onglet::Tableau | Onglet::Bilan) {
                    self.charger(window, cx);
                }
                if let Some(v) = &self.carte {
                    v.update(cx, |v, cx| {
                        v.rafraichir_favoris();
                        cx.notify();
                    });
                }
            }
            Evenement::Journal => {
                if self.onglet == Onglet::Activite {
                    self.charger(window, cx);
                }
            }
            Evenement::Extension => cx.notify(),
            Evenement::Config => {
                self.config = self.etat.config();
                if let Some(v) = &self.carte {
                    v.update(cx, |v, cx| v.depuis_profil(cx));
                }
                self.seen = None;
                self.charger(window, cx);
            }
            Evenement::Afficher => {
                if let Some(h) = self.hwnd {
                    systeme::montrer(h);
                }
                // Search lancé en arrière-plan (par Claude) : la coquille met son icône.
                cx.emit(Montree);
            }
        }
    }

    /// Fond animé : réglage « ✦ Fond animé » et préférence d'animation de Windows.
    pub fn fond_anime(&self) -> bool {
        self.animations && self.config.valeur("fond") != Some(&Value::Bool(false))
    }

    fn tic(&mut self, cx: &mut Context<Self>) {
        // Mise à jour trouvée pendant qu'une fenêtre était ouverte : proposée une fois libre.
        self.proposer_maj(cx);
        cx.notify();
    }

    /// `charger()` : recharge les données de l'onglet courant, hors du fil de l'interface.
    /// Une seule lecture à la fois : une demande pendant une lecture en relance une à la fin
    /// (les demandes rapprochées ne s'annulent jamais entre elles).
    pub fn charger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.onglet == Onglet::Carte {
            return;
        }
        if self.en_cours {
            self.encore = true;
            return;
        }
        self.en_cours = true;
        self.generation += 1;
        let generation = self.generation;
        let etat = self.etat.clone();
        let onglet = self.onglet;
        let ignorees = self.filtre == Filtre::Ignorees;
        self._chargement = cx.spawn_in(window, async move |this, cx| {
            let donnees = cx
                .background_executor()
                .spawn(async move {
                    match onglet {
                        Onglet::Tableau => Donnees::Annonces(etat.prospects(ignorees)),
                        Onglet::Liens => {
                            Donnees::Liens(links::tableau(&etat.config(), &etat.regles()))
                        }
                        Onglet::Activite => {
                            Donnees::Journal(etat.activite().journal.into_iter().collect())
                        }
                        Onglet::Bilan => Donnees::Bilan(etat.bilan()),
                        Onglet::Carte => Donnees::Bilan(etat.bilan()),
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.en_cours = false;
                let a_jour = this.generation == generation
                    && this.onglet == onglet
                    && (this.filtre == Filtre::Ignorees) == ignorees;
                if a_jour {
                    this.recevoir(donnees, window, cx);
                }
                if this.encore || !a_jour {
                    this.encore = false;
                    this.charger(window, cx);
                }
            });
        });
    }

    fn recevoir(&mut self, d: Donnees, window: &mut Window, cx: &mut Context<Self>) {
        self.charge = true;
        match d {
            Donnees::Annonces(Ok(rows)) => self.recevoir_annonces(rows, window, cx),
            Donnees::Annonces(Err(e)) | Donnees::Bilan(Err(e)) => self.signaler_erreur(e),
            Donnees::Liens(l) => {
                let avant = self.liste.item_count();
                self.liens = l;
                if let Some(s) = &self.site_liens {
                    if !self.liens.iter().any(|x| &x.reseau == s) {
                        self.site_liens = None;
                    }
                }
                let apres = self.liens_affiches().count();
                self.maj_liste(avant, apres);
            }
            Donnees::Journal(j) => self.journal = j,
            Donnees::Bilan(Ok(b)) => self.bilan = Some(b),
        }
        cx.notify();
    }

    fn recevoir_annonces(
        &mut self,
        rows: Vec<Prospect>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: HashSet<i64> = rows.iter().map(|r| r.id).collect();
        if let Some(seen) = &self.seen {
            let neufs: Vec<i64> = ids.iter().filter(|i| !seen.contains(i)).copied().collect();
            if !neufs.is_empty() {
                let t = Instant::now();
                for i in &neufs {
                    self.nouveaux.insert(*i, t);
                }
                self.nb += neufs.len();
                window.set_window_title(&format!("({}) {TITRE}", self.nb));
                if self.config.valeur("son") != Some(&Value::Bool(false)) {
                    systeme::bip();
                }
            }
        }
        self.seen = Some(ids.clone());
        // Listes de statut : synchronisées sans être recréées (une liste ouverte reste ouverte).
        self.selects.retain(|id, _| ids.contains(id));
        for r in &rows {
            if let Some(s) = self.selects.get(&r.id) {
                let actuel = s.read(cx).selected_value().copied();
                if actuel != Some(r.statut.as_str()) {
                    let ix = STATUTS
                        .iter()
                        .position(|x| *x == r.statut)
                        .map(IndexPath::new);
                    s.update(cx, |s, cx| s.set_selected_index(ix, window, cx));
                }
            }
        }
        self.selection.retain(|id| ids.contains(id));
        self.rows = rows;
        self.refiltrer(false);
    }

    /// Recalcule les lignes visibles ; `debut` remonte en haut de la liste.
    fn refiltrer(&mut self, debut: bool) {
        let avant = self.liste.item_count();
        self.visibles = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| self.filtre.garde(r))
            .map(|(i, _)| i)
            .collect();
        if debut {
            self.liste.reset(self.visibles.len());
        } else {
            self.maj_liste(avant, self.visibles.len());
        }
    }

    fn maj_liste(&mut self, avant: usize, apres: usize) {
        // Liste en haut (ou vide) : elle y reste, pour qu'une annonce arrivée en tête (favori de
        // la Carte, nouvelle annonce) soit entièrement visible — sinon la mesure de sa vraie
        // hauteur décalait la liste et la cachait à moitié.
        let en_haut = self.liste.logical_scroll_top().item_ix == 0;
        if avant == apres {
            self.liste.remeasure();
        } else {
            self.liste.splice(0..avant, apres);
        }
        if en_haut {
            self.liste.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
        }
    }

    pub fn signaler_erreur(&mut self, e: impl std::fmt::Display) {
        tracing::error!("{e}");
        self.erreur = Some(format!("{e}").into());
    }

    // ------------------------------------------------------------ actions

    pub fn changer_onglet(&mut self, o: Onglet, window: &mut Window, cx: &mut Context<Self>) {
        self.onglet = o;
        if o == Onglet::Carte && self.carte.is_none() {
            let etat = self.etat.clone();
            let racine = cx.entity().downgrade();
            self.carte = Some(cx.new(|cx| carte::CarteVue::new(etat, racine, window, cx)));
        }
        self.nouveaux.clear();
        self.nb = 0;
        self.selection.clear();
        window.set_window_title(TITRE);
        self.liste.reset(0);
        self.charger(window, cx);
        cx.notify();
    }

    pub fn changer_filtre(&mut self, f: Filtre, window: &mut Window, cx: &mut Context<Self>) {
        let recharger = f == Filtre::Ignorees || self.filtre == Filtre::Ignorees;
        self.filtre = f;
        self.seen = None;
        self.selection.clear();
        self.refiltrer(true);
        if recharger {
            self.charger(window, cx);
        }
        cx.notify();
    }

    /// `POST /api/cfg` : enregistre une partie de la configuration puis recharge.
    pub fn modifier_config(
        &mut self,
        patch: Map<String, Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.etat.modifier_config(patch) {
            Ok(()) => {
                self.config = self.etat.config();
                self.seen = None;
                self.charger(window, cx);
            }
            Err(e) => self.signaler_erreur(format!("Réglage non enregistré : {e}")),
        }
        cx.notify();
    }

    pub fn suivi(
        &mut self,
        id: i64,
        d: DemandeSuivi,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<search_core::services::suivi::Suivi> {
        match self.etat.suivi(id, &d) {
            Ok(r) => {
                self.charger(window, cx);
                r
            }
            Err(e) => {
                self.signaler_erreur(format!("Suivi non enregistré : {e}"));
                cx.notify();
                None
            }
        }
    }

    pub fn changer_statut(
        &mut self,
        id: i64,
        statut: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rows.iter().any(|r| r.id == id && r.statut == statut) {
            return;
        }
        self.suivi(
            id,
            DemandeSuivi {
                statut: Some(statut.to_string()),
                ..DemandeSuivi::default()
            },
            window,
            cx,
        );
    }

    pub fn appliquer_lot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(statut) = self.lot.read(cx).selected_value().copied() else {
            return;
        };
        let ids: Vec<i64> = self.selection.iter().copied().collect();
        match self.etat.statut_lot(&ids, statut) {
            Ok(n) => self.info = Some(format!("{n} annonce(s) passée(s) en « {statut} ».").into()),
            Err(e) => self.signaler_erreur(format!("Changement de statut impossible : {e}")),
        }
        self.selection.clear();
        self.charger(window, cx);
        cx.notify();
    }

    /// Liste de statut d'une ligne, créée une seule fois puis gardée (persistante).
    pub fn select_statut(
        &mut self,
        id: i64,
        statut: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StatutSelect> {
        if let Some(s) = self.selects.get(&id) {
            return s.clone();
        }
        let ix = STATUTS
            .iter()
            .position(|x| *x == statut)
            .map(IndexPath::new);
        let s = cx.new(|cx| SelectState::new(STATUTS.to_vec(), ix, window, cx));
        self._abonnements.push(cx.subscribe_in(
            &s,
            window,
            move |this, _, e: &SelectEvent<Vec<&'static str>>, window, cx| {
                if let SelectEvent::Confirm(Some(v)) = e {
                    let v = *v;
                    this.changer_statut(id, v, window, cx);
                }
            },
        ));
        self.selects.insert(id, s.clone());
        s
    }

    pub fn ouvrir_fiche(
        &mut self,
        id: i64,
        liste: Vec<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let racine = cx.entity().downgrade();
        match self.etat.fiche(id) {
            Ok(Some(f)) => {
                let moi = self.config.moi();
                let types = self.config.textes("types");
                let v = cx.new(|cx| fiche::FicheVue::new(f, liste, moi, types, racine, window, cx));
                self.poser_fenetre(Fenetre::Fiche(v), cx);
            }
            Ok(None) => {}
            Err(e) => self.signaler_erreur(e),
        }
        cx.notify();
    }

    /// Mon profil ; `retour` = fiche à rouvrir après l'enregistrement.
    pub fn ouvrir_profil(
        &mut self,
        retour: Option<(i64, Vec<i64>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Un brouillon fermé sans enregistrer est repris tel quel.
        let v = match self.brouillon_profil.take() {
            Some(v) => {
                v.update(cx, |p, _| p.retour = retour);
                v
            }
            None => {
                let racine = cx.entity().downgrade();
                let config = self.config.clone();
                let dossier = self.etat.dossier().to_path_buf();
                cx.new(|cx| profil::ProfilVue::new(config, dossier, retour, racine, window, cx))
            }
        };
        self.poser_fenetre(Fenetre::Profil(v), cx);
        cx.notify();
    }

    pub fn ouvrir_sauvegarde(
        &mut self,
        message: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let racine = cx.entity().downgrade();
        let etat = self.etat.clone();
        let v = cx.new(|cx| sauvegarde::SauvegardeVue::new(etat, message, racine, window, cx));
        self.poser_fenetre(Fenetre::Sauvegarde(v), cx);
        cx.notify();
    }

    pub fn ouvrir_ajout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racine = cx.entity().downgrade();
        let v = cx.new(|cx| ajout::AjoutVue::new(racine, window, cx));
        self.poser_fenetre(Fenetre::Ajout(v), cx);
        cx.notify();
    }

    /// Fenêtre « Extension Chrome » : installation guidée et état en direct.
    /// Affiche une fenêtre ; si Mon profil était ouvert avec des modifications, son brouillon
    /// est gardé (il revient à la prochaine ouverture de Mon profil).
    fn poser_fenetre(&mut self, f: Fenetre, cx: &mut Context<Self>) {
        // Barre de survol repliée : derrière la fenêtre, elle ne voit plus la souris partir.
        self.laterale = false;
        if let Some(Fenetre::Profil(v)) = &self.fenetre {
            if v.read(cx).modifie(cx) || v.read(cx).premier {
                self.brouillon_profil = Some(v.clone());
            }
        }
        self.fenetre = Some(f);
    }

    /// Court écran de chargement, puis l'application : après la création du profil du premier
    /// lancement, ou à chaque ouverture de Search. Les données se chargent pendant ce temps.
    pub fn lancer_transition(&mut self, genre: Transition, cx: &mut Context<Self>) {
        self.transition = Some((Instant::now(), genre));
        cx.notify();
    }

    /// Écran de transition : logo, titre, barre de progression, puis fondu.
    /// `p` : avancement de 0 à 1.
    fn render_transition(&self, genre: Transition, p: f32) -> AnyElement {
        // Départ rapide puis ralenti (ease-out), et fondu sur la fin.
        let barre = 1.0 - (1.0 - (p / 0.85).min(1.0)).powi(3);
        let opacite = if p > 0.85 {
            1.0 - (p - 0.85) / 0.15
        } else {
            (p / 0.12).min(1.0)
        };
        let etapes = match genre {
            Transition::Profil => [
                "Profil enregistré ✓",
                "Préparation de tes annonces et de la Carte…",
                "C'est prêt !",
            ],
            Transition::Demarrage => [
                "Ouverture de ta base…",
                "Chargement de tes annonces…",
                "C'est prêt !",
            ],
        };
        let etape = if p < 0.35 {
            etapes[0]
        } else if p < 0.7 {
            etapes[1]
        } else {
            etapes[2]
        };
        let prenom = self
            .config
            .moi()
            .get("nom")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        let nom = match (genre, prenom) {
            (Transition::Profil, Some(n)) => format!("Bienvenue, {n} !"),
            (Transition::Profil, None) => "Bienvenue !".to_string(),
            (Transition::Demarrage, _) => "Search Clients".to_string(),
        };
        let pulse = 1.0 + 0.04 * (p * std::f32::consts::TAU * 1.5).sin();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(c(theme::TX))
            .font_family(theme::POLICE)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(18.))
                    .opacity(opacite)
                    .child(img("images/logo.png").size(px(72. * pulse)))
                    .child(
                        div()
                            .font_family(theme::TITRE)
                            .text_size(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(nom),
                    )
                    .child(
                        div()
                            .w(px(280.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(a(theme::BLANC, 0.08))
                            .child(
                                div()
                                    .h_full()
                                    .w(px(280. * barre))
                                    .rounded_full()
                                    .bg(c(theme::ACCENT)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(c(theme::MU))
                            .child(etape),
                    ),
            )
            .into_any_element()
    }

    /// Premier lancement : Mon profil en mode accueil (repris tel quel s'il a été remplacé un
    /// instant par une autre fenêtre, par exemple les réglages de l'IA).
    pub fn ouvrir_premier_profil(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let v = match self.brouillon_profil.take() {
            Some(v) => v,
            None => {
                let racine = cx.entity().downgrade();
                let config = self.config.clone();
                let dossier = self.etat.dossier().to_path_buf();
                cx.new(|cx| profil::ProfilVue::new(config, dossier, None, racine, window, cx))
            }
        };
        v.update(cx, |p, _| {
            p.premier = true;
            p.retour = None;
        });
        self.poser_fenetre(Fenetre::Profil(v), cx);
        cx.notify();
    }

    pub fn ouvrir_ia(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racine = cx.entity().downgrade();
        let dossier = self.etat.dossier().to_path_buf();
        let port = self.port;
        let v = cx.new(|cx| ia_vue::IaVue::new(dossier, port, racine, window, cx));
        self.poser_fenetre(Fenetre::Ia(v), cx);
        cx.notify();
    }

    pub fn ouvrir_mise_a_jour(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let racine = cx.entity().downgrade();
        let v = cx.new(|cx| mise_a_jour::MiseAJourVue::new(racine, cx));
        self.poser_fenetre(Fenetre::MiseAJour(v), cx);
        cx.notify();
    }

    pub fn ouvrir_extension(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let racine = cx.entity().downgrade();
        let etat = self.etat.clone();
        let v = cx.new(|cx| extension::ExtensionVue::new(etat, racine, cx));
        self.poser_fenetre(Fenetre::Extension(v), cx);
        cx.notify();
    }

    /// Ferme la fenêtre ouverte (Échap, clic à côté, « Fermer »).
    pub fn fermer_fenetre(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.fenetre {
            Some(Fenetre::Fiche(v)) => {
                // La note est enregistrée aussi à la fermeture.
                if let Some((id, note)) = v.read(cx).note_modifiee(cx) {
                    let d = DemandeSuivi {
                        note: Some(note),
                        ..DemandeSuivi::default()
                    };
                    self.suivi(id, d, window, cx);
                }
            }
            // Premier lancement : le profil doit être créé (croix, clic à côté, Échap sans effet).
            Some(Fenetre::Profil(v)) if v.read(cx).premier => return,
            Some(Fenetre::Profil(v)) => {
                // Fermer (croix, clic à côté, Échap) garde ce qui a été saisi.
                if v.read(cx).modifie(cx) {
                    self.brouillon_profil = Some(v.clone());
                }
            }
            _ => {}
        }
        self.fermer_sans_question(window, cx);
    }

    /// Mon profil enregistré ou ses modifications annulées : le brouillon est oublié.
    pub fn oublier_brouillon_profil(&mut self) {
        self.brouillon_profil = None;
    }

    /// « Vider la liste » : sauvegarde `avant_vider` puis suppression (B9).
    pub fn vider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.etat.vider() {
            Ok(v) => {
                self.info = Some(
                    format!(
                        "Liste vidée : {} annonce(s) supprimée(s). Copie de sécurité : {}",
                        v.supprimees, v.sauvegarde.nom
                    )
                    .into(),
                );
                self.selects.clear();
                self.fermer_sans_question(window, cx);
                self.charger(window, cx);
            }
            Err(e) => self.signaler_erreur(format!("La liste n'a pas été vidée : {e}")),
        }
        cx.notify();
    }

    /// Liens de recherche affichés : ceux du site choisi, ou tous.
    pub fn liens_affiches(&self) -> impl Iterator<Item = &LienRecherche> {
        self.liens
            .iter()
            .filter(|l| self.site_liens.as_ref().is_none_or(|s| *s == l.reseau))
    }

    /// Filtre de la liste de recherche par site (`None` = tous).
    pub fn choisir_site_liens(&mut self, site: Option<String>, cx: &mut Context<Self>) {
        self.site_liens = site;
        self.liste.reset(self.liens_affiches().count());
        cx.notify();
    }

    /// Retire des liens de la liste de recherche (mémorisé dans les réglages).
    pub fn retirer_liens(
        &mut self,
        urls: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut retires = self.config.textes("liens_retires");
        for u in urls {
            if !retires.contains(&u) {
                retires.push(u);
            }
        }
        let mut patch = Map::new();
        patch.insert("liens_retires".into(), json!(retires));
        self.modifier_config(patch, window, cx);
    }

    /// « Rétablir les liens retirés ».
    pub fn retablir_liens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut patch = Map::new();
        patch.insert("liens_retires".into(), json!([]));
        self.modifier_config(patch, window, cx);
    }

    /// « Tout effacer et recommencer à zéro » (après confirmation) : copie de sécurité complète
    /// d'abord, puis annonces, réglages, Mon profil et journal remis à l'état d'origine.
    pub fn recommencer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.etat.reinitialiser() {
            Ok(v) => {
                self.info = Some(
                    format!(
                        "Tout a été effacé : {} annonce(s) supprimée(s), réglages d'origine rétablis. Copie de sécurité : {}",
                        v.supprimees, v.sauvegarde.nom
                    )
                    .into(),
                );
                self.nouveaux.clear();
                self.selection.clear();
                self.fermer_sans_question(window, cx);
                self.tout_recharger(window, cx);
            }
            Err(e) => self.signaler_erreur(format!("Rien n'a été effacé : {e}")),
        }
        cx.notify();
    }

    pub fn fermer_sans_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fenetre = None;
        // Profil du premier lancement pas encore créé : toute autre fenêtre y ramène.
        if self.config.profil_a_creer() {
            self.ouvrir_premier_profil(window, cx);
            return;
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Recharge tout après une restauration ou un import (`location.reload()`).
    pub fn tout_recharger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brouillon_profil = None;
        self.config = self.etat.config();
        self.seen = None;
        self.selects.clear();
        self.charger(window, cx);
        cx.notify();
    }

    pub fn confirmer(
        &self,
        titre: &'static str,
        texte: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Racine, &mut Window, &mut Context<Racine>) + 'static,
    ) {
        let racine = cx.entity().downgrade();
        let action = std::rc::Rc::new(action);
        window.open_alert_dialog(cx, move |alerte, _, _| {
            let racine = racine.clone();
            let action = action.clone();
            alerte
                .confirm()
                .title(titre)
                .description(texte.clone())
                .ok_text("OK")
                .cancel_text("Annuler")
                .on_ok(move |_, window, cx| {
                    let action = action.clone();
                    let _ = racine.update(cx, |r, cx| action(r, window, cx));
                    true
                })
        });
    }

    /// Poignée en bas à droite : la fenêtre reste centrée, elle grandit donc de deux fois le
    /// déplacement. Bornée entre 420 × 300 px et la fenêtre de l'application.
    fn redimensionner(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((cle, depart, taille)) = self.redim else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.redim = None;
            return;
        }
        let max = window.viewport_size();
        let d = e.position - depart;
        let w = (taille.width + d.x * 2.).clamp(px(420.), max.width - px(32.));
        let h = (taille.height + d.y * 2.).clamp(px(300.), max.height - px(32.));
        self.tailles.insert(cle, size(w, h));
        cx.notify();
    }

    fn touche(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.touche_didacticiel(e, window, cx) {
            return;
        }
        if e.keystroke.key == "escape" && self.fenetre.is_some() && !window.has_active_dialog(cx) {
            self.fermer_fenetre(window, cx);
        }
    }
}

impl Render for Racine {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Le fond (animé ou fixe) est dessiné derrière par la coquille (`coquille.rs`) : cette vue
        // n'est pas redessinée à chaque image du fond.
        if let Some((t0, genre)) = self.transition {
            let p = t0.elapsed().as_secs_f32() / genre.duree().as_secs_f32();
            if p < 1.0 {
                window.request_animation_frame();
                return self.render_transition(genre, p);
            }
            self.transition = None;
        }
        // Premier lancement : la page du profil seule ; le reste de l'application n'apparaît
        // qu'une fois le profil validé.
        if let Some(Fenetre::Profil(v)) = &self.fenetre {
            if v.read(cx).premier {
                return div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .text_color(c(theme::TX))
                    .font_family(theme::POLICE)
                    .text_size(px(15.))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .id("premier-profil")
                                    .w(px(760.))
                                    .max_w(relative(0.92))
                                    .max_h(relative(0.92))
                                    .overflow_y_scroll()
                                    .px(px(30.))
                                    .py(px(26.))
                                    .rounded(theme::R_PANNEAU)
                                    .border_1()
                                    .border_color(theme::trait_())
                                    .bg(a(theme::FUMEE, 0.94))
                                    .child(v.clone()),
                            ),
                    )
                    .into_any_element();
            }
        }
        let contenu = match self.onglet {
            Onglet::Tableau | Onglet::Liens => self.render_tableau(window, cx).into_any_element(),
            Onglet::Activite => self.render_activite(cx).into_any_element(),
            Onglet::Bilan => self.render_bilan(cx).into_any_element(),
            Onglet::Carte => match &self.carte {
                Some(v) => v.clone().into_any_element(),
                None => div().into_any_element(),
            },
        };
        let fenetre = self.fenetre.as_ref().map(|f| {
            let cle = f.cle();
            let largeur = if f.large() { 1040. } else { 700. };
            let taille = self.tailles.get(cle).copied();
            let bornes = self.bornes_fenetre.clone();
            // Profil du premier lancement : pas de croix (il doit être créé).
            let verrouillee = matches!(f, Fenetre::Profil(v) if v.read(cx).premier);
            div()
                .id("mod")
                .absolute()
                .inset_0()
                // Rien derrière la fenêtre ne reçoit la souris (molette comprise : la liste des
                // annonces ne défile plus en même temps).
                .occlude()
                .bg(a(0x0a0806, 0.62))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.fermer_fenetre(window, cx)),
                )
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                    this.redimensionner(e, window, cx)
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.redim.take().is_some() {
                            cx.notify();
                        }
                    }),
                )
                .child(
                    div()
                        .id("mbox")
                        .relative()
                        .map(|d| match taille {
                            Some(t) => d.w(t.width).h(t.height),
                            None => d.w(px(largeur)).max_w(relative(0.95)).max_h(relative(0.92)),
                        })
                        .flex()
                        .flex_col()
                        .bg(a(theme::FUMEE, 0.97))
                        .border_1()
                        .border_color(a(theme::BLANC, 0.10))
                        .rounded(theme::R_PANNEAU)
                        .shadow(vec![BoxShadow {
                            color: a(theme::NOIR, 0.6),
                            offset: point(px(0.), px(30.)),
                            blur_radius: px(90.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            canvas(move |b, _, _| bornes.set(b), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .child(
                            div()
                                .id("mbox-defil")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(px(26.))
                                .py(px(24.))
                                .child(f.vue()),
                        )
                        .when(!verrouillee, |d| {
                            d.child(
                                div()
                                    .id("mbox-fermer")
                                    .role(Role::Button)
                                    .aria_label("Fermer")
                                    .absolute()
                                    .top(px(14.))
                                    .right(px(14.))
                                    .size(px(32.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(theme::verre())
                                    .hover(|s| s.bg(a(theme::BRAISE, 0.85)))
                                    .child(icone("icons/s-x.svg", 17., c(theme::TX)))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.fermer_fenetre(window, cx)
                                    })),
                            )
                        })
                        .child(
                            div()
                                .id("mbox-taille")
                                .absolute()
                                .bottom(px(4.))
                                .right(px(4.))
                                .size(px(18.))
                                .cursor(CursorStyle::ResizeUpLeftDownRight)
                                .child(icone("icons/s-redim.svg", 16., c(theme::DISCRET)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        let b = this.bornes_fenetre.get();
                                        this.redim = Some((cle, e.position, b.size));
                                    }),
                                ),
                        ),
                )
        });
        div()
            .id("racine")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, e: &KeyDownEvent, window, cx| this.touche(e, window, cx)),
            )
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(c(theme::TX))
            .font_family(theme::POLICE)
            .text_size(px(15.))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .gap(px(16.))
                    .p(px(16.))
                    .child(self.render_espace_laterale())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .pr(px(6.))
                            .child(self.render_entete(cx))
                            .children(self.render_bandeaux(cx))
                            .children(self.render_accueil(window, cx))
                            .child(div().flex_1().min_h_0().flex().flex_col().child(contenu)),
                    ),
            )
            .child(self.render_laterale(cx))
            // Repère du didacticiel sur la croix de la fenêtre (dessinée par la coquille).
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(cadre::LARGEUR_BOUTONS / 3.))
                    .h(px(cadre::HAUTEUR))
                    .child(self.repere("fermer")),
            )
            .children(fenetre)
            .children(self.render_didacticiel(window, cx))
            .into_any_element()
    }
}
