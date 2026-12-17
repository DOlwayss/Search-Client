//! Onglet Carte (ajout, ADR-012) : carte épurée dessinée par Search (données OpenStreetMap), commerces autour de la zone de
//! prospection (Mon profil) ou de la position Windows (« Cibler »), fiche d'un commerce à droite
//! avec les contacts d'OpenStreetMap complétés par ceux trouvés sur son site.
//!
//! La vue vit toute la session : changer d'onglet ne perd ni la carte ni la recherche.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::carte::{self, Categorie, Commerce, Contacts};
use search_core::fond_carte::{TuileVecteur, ZOOM_MAX_DONNEES};
use search_core::services::etat::Etat;

use super::carte_dessin::{self, ImageAPeindre, Marqueur, Scene};
use super::commun::{bouton, pilule, Genre};
use super::Racine;
use crate::carte_net;
use crate::systeme;
use crate::theme::{self, a, c};

/// Tuiles téléchargées en même temps, au plus.
const TUILES_EN_VOL: usize = 8;
/// Tuiles peintes en image en même temps, au plus (hors de l'interface).
const IMAGES_EN_COURS: usize = 4;
/// Images de tuiles gardées en mémoire ; au-delà, celles loin de la vue sont libérées.
const MAX_IMAGES: usize = 160;
/// Zooms parents essayés pour remplacer une tuile pas encore peinte.
const REMPLACANTES: u8 = 4;
/// Commerces listés à droite, au plus (les plus proches d'abord).
const MAX_LISTE: usize = 300;
const ZOOM_MIN: u8 = 4;
const ZOOM_MAX: u8 = 19;

enum Tuile {
    Chargement,
    Prete(Arc<TuileVecteur>),
    Erreur,
}

#[derive(Clone, PartialEq)]
enum Recherche {
    /// Pas de zone dans Mon profil et pas de position.
    SansZone,
    Localisation,
    Geocodage,
    Commerces,
    Prete,
    Erreur(SharedString),
}

/// D'où vient le centre de la recherche.
#[derive(Clone, PartialEq)]
enum Origine {
    Profil { ville: String, code_postal: String },
    Position,
}

/// Ce dont dépend le tri des commerces visibles.
#[derive(PartialEq)]
struct CleIndices {
    texte: String,
    masquees: Vec<Categorie>,
    version: u64,
    centre: Option<(f64, f64)>,
}

enum Site {
    EnCours,
    Fait(Contacts),
    Echec(SharedString),
}

pub struct CarteVue {
    etat: Arc<Etat>,
    racine: WeakEntity<Racine>,
    origine: Option<Origine>,
    nom_lieu: String,
    centre: Option<(f64, f64)>,
    rayon_km: f64,
    zoom: u8,
    /// Centre de la vue en pixels « monde » au zoom courant.
    vue: (f64, f64),
    bornes: Rc<Cell<Bounds<Pixels>>>,
    /// Données des tuiles vectorielles (zoom ≤ `ZOOM_MAX_DONNEES`).
    tuiles: HashMap<(u8, u32, u32), Tuile>,
    en_vol: usize,
    /// Tuiles affichées déjà peintes en image, par (zoom, x, y) ; `None` = en cours ou ratée.
    images: HashMap<(u8, u32, u32), Option<Arc<RenderImage>>>,
    images_en_cours: usize,
    /// Échelle d'affichage (DPI) des images ; quand elle change, les images sont repeintes.
    echelle: f32,
    /// Change quand les images sont jetées : une image commencée avant n'est pas gardée.
    generation_images: u64,
    commerces: Vec<Commerce>,
    /// Change à chaque nouvelle liste de commerces (pour le tri en cache).
    version_commerces: u64,
    /// Commerces visibles triés (filtres, du plus proche au plus loin), recalculés seulement
    /// quand la liste, les filtres ou le centre changent — pas à chaque image du glisser.
    indices: Rc<Vec<usize>>,
    cle_indices: Option<CleIndices>,
    /// Âge de la liste quand elle vient du cache disque.
    age: Option<std::time::Duration>,
    recherche: Recherche,
    masquees: HashSet<Categorie>,
    filtre_nom: Entity<InputState>,
    choisi: Option<String>,
    sites: HashMap<String, Site>,
    glisse: Option<(Point<Pixels>, (f64, f64))>,
    /// La souris a bougé depuis l'appui (glisser, pas cliquer).
    a_glisse: bool,
    /// Où le bouton a été appuyé : un relâché tout près = un clic.
    appui: Option<Point<Pixels>>,
    /// Commerce sous la souris.
    survol: Option<String>,
    /// Marqueurs peints au dernier dessin (pour retrouver celui cliqué) et leurs commerces.
    marqueurs: Vec<Marqueur>,
    ids_marqueurs: Vec<String>,
    /// Adresses OpenStreetMap des commerces mis en favori (déjà dans les Annonces).
    favoris: HashSet<String>,
    message: Option<SharedString>,
    generation: u64,
    _tache: Task<()>,
    _abonnements: Vec<Subscription>,
}

impl CarteVue {
    pub fn new(
        etat: Arc<Etat>,
        racine: WeakEntity<Racine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filtre_nom = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Rechercher un commerce par nom ou activité")
        });
        let abonnements = vec![cx.observe(&filtre_nom, |_, _, cx| cx.notify())];
        let mut this = Self {
            etat,
            racine,
            origine: None,
            nom_lieu: String::new(),
            centre: None,
            rayon_km: 5.0,
            zoom: 13,
            vue: carte::vers_pixels(46.6, 2.4, 13),
            bornes: Rc::new(Cell::new(Bounds::default())),
            tuiles: HashMap::new(),
            en_vol: 0,
            images: HashMap::new(),
            images_en_cours: 0,
            echelle: window.scale_factor(),
            generation_images: 0,
            commerces: Vec::new(),
            version_commerces: 0,
            indices: Rc::new(Vec::new()),
            cle_indices: None,
            age: None,
            recherche: Recherche::SansZone,
            masquees: HashSet::new(),
            filtre_nom,
            choisi: None,
            sites: HashMap::new(),
            glisse: None,
            a_glisse: false,
            appui: None,
            survol: None,
            marqueurs: Vec::new(),
            ids_marqueurs: Vec::new(),
            favoris: HashSet::new(),
            message: None,
            generation: 0,
            _tache: Task::ready(()),
            _abonnements: abonnements,
        };
        this.rafraichir_favoris();
        this.depuis_profil(cx);
        this
    }

    /// Relit les favoris (la liste des annonces a pu changer : vidée, restaurée…).
    pub fn rafraichir_favoris(&mut self) {
        match self.etat.favoris_carte() {
            Ok(v) => self.favoris = v.into_iter().collect(),
            Err(e) => tracing::warn!("favoris de la Carte illisibles : {e}"),
        }
    }

    /// Met le commerce en favori (annonce « Carte ») ou l'en retire.
    fn basculer_favori(&mut self, com: &Commerce, cx: &mut Context<Self>) {
        let url = carte::url_osm(com);
        let res = if self.favoris.contains(&url) {
            self.etat.retirer_url(&url).map(|_| {
                self.favoris.remove(&url);
                "Retiré des favoris et de la liste des annonces."
            })
        } else {
            self.etat.ajouter(&carte::annonce_favori(com)).map(|a| {
                if a.ok {
                    self.favoris.insert(url.clone());
                }
                "Ajouté aux favoris : retrouve-le dans Annonces, filtre « Carte »."
            })
        };
        self.message = Some(match res {
            Ok(m) => m.into(),
            Err(e) => format!("Favori impossible : {e}").into(),
        });
        cx.notify();
    }

    /// Zone de Mon profil (ville, code postal, rayon).
    fn zone_profil(&self) -> (String, String, f64) {
        let moi = self.etat.config().moi();
        let t = |k: &str| {
            moi.get(k)
                .map(|v| match v {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => String::new(),
                })
                .unwrap_or_default()
        };
        let rayon = carte::rayon_enregistre(moi.get("rayon_km"));
        (t("ville"), t("code_postal"), rayon)
    }

    /// Recherche autour de la zone de Mon profil (au premier affichage et quand elle change).
    pub fn depuis_profil(&mut self, cx: &mut Context<Self>) {
        let (ville, code_postal, rayon) = self.zone_profil();
        let origine = Origine::Profil {
            ville: ville.clone(),
            code_postal: code_postal.clone(),
        };
        if self.origine == Some(Origine::Position) && self.rayon_km != rayon {
            // Position Windows gardée, seul le rayon change.
            self.rayon_km = rayon;
            self.chercher_commerces(false, cx);
            return;
        }
        if self.origine == Some(origine.clone()) && self.rayon_km == rayon {
            return;
        }
        self.rayon_km = rayon;
        if ville.is_empty() && code_postal.is_empty() {
            if self.origine != Some(Origine::Position) {
                self.recherche = Recherche::SansZone;
                cx.notify();
            }
            return;
        }
        self.origine = Some(origine);
        self.recherche = Recherche::Geocodage;
        self.generation += 1;
        let generation = self.generation;
        cx.notify();
        self._tache = cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { carte_net::geocoder(&ville, &code_postal) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match r {
                    Ok((lat, lon, nom)) => {
                        this.nom_lieu = nom.split(',').next().unwrap_or("").trim().to_string();
                        this.placer(lat, lon);
                        this.chercher_commerces(false, cx);
                    }
                    Err(e) => {
                        this.recherche = Recherche::Erreur(e.to_string().into());
                        cx.notify();
                    }
                }
            });
        });
    }

    /// « Cibler » : position actuelle par la localisation Windows.
    fn cibler(&mut self, cx: &mut Context<Self>) {
        self.recherche = Recherche::Localisation;
        self.generation += 1;
        let generation = self.generation;
        cx.notify();
        self._tache = cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { carte_net::position() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match r {
                    Ok((lat, lon)) => {
                        this.origine = Some(Origine::Position);
                        this.nom_lieu = "ta position".into();
                        this.placer(lat, lon);
                        this.chercher_commerces(false, cx);
                    }
                    Err(e) => {
                        tracing::info!("localisation Windows refusée : {e}");
                        let repli = if this.centre.is_some() {
                            " La recherche précédente est gardée."
                        } else {
                            " Renseigne ta ville dans Mon profil."
                        };
                        this.recherche = Recherche::Erreur(format!("{e}.{repli}").into());
                        cx.notify();
                    }
                }
            });
        });
    }

    fn placer(&mut self, lat: f64, lon: f64) {
        self.centre = Some((lat, lon));
        let b = self.bornes.get();
        let cote = f64::from(b.size.width.min(b.size.height)).max(400.0);
        self.zoom = carte::zoom_pour_rayon(lat, self.rayon_km, cote);
        self.vue = carte::vers_pixels(lat, lon, self.zoom);
        self.choisi = None;
    }

    /// Commerces dans le cercle (Overpass).
    fn chercher_commerces(&mut self, forcer: bool, cx: &mut Context<Self>) {
        let Some((lat, lon)) = self.centre else {
            return;
        };
        let rayon = self.rayon_km;
        self.recherche = Recherche::Commerces;
        self.generation += 1;
        let generation = self.generation;
        cx.notify();
        self._tache = cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { carte_net::commerces(lat, lon, rayon, forcer) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match r {
                    Ok(res) => {
                        let mut liste = res.commerces;
                        this.age = res.age;
                        let centre = (lat, lon);
                        liste.retain(|x| {
                            carte::distance_m(centre, (x.lat, x.lon)) <= rayon * 1000.0
                        });
                        tracing::info!(nombre = liste.len(), rayon, "commerces trouvés");
                        this.commerces = liste;
                        this.version_commerces += 1;
                        this.recherche = Recherche::Prete;
                    }
                    Err(e) => this.recherche = Recherche::Erreur(e.to_string().into()),
                }
                cx.notify();
            });
        });
    }

    // ------------------------------------------------------------ carte

    fn zoomer(&mut self, delta: i8, autour: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let z = (i16::from(self.zoom) + i16::from(delta))
            .clamp(i16::from(ZOOM_MIN), i16::from(ZOOM_MAX));
        let z = u8::try_from(z).unwrap_or(self.zoom);
        if z == self.zoom {
            return;
        }
        let b = self.bornes.get();
        // Le point sous la souris reste sous la souris.
        let (dx, dy) = match autour {
            Some(p) => (
                f64::from(p.x - b.origin.x - b.size.width / 2.),
                f64::from(p.y - b.origin.y - b.size.height / 2.),
            ),
            None => (0.0, 0.0),
        };
        let (lat, lon) = carte::depuis_pixels(self.vue.0 + dx, self.vue.1 + dy, self.zoom);
        let (x, y) = carte::vers_pixels(lat, lon, z);
        self.zoom = z;
        self.vue = (x - dx, y - dy);
        cx.notify();
    }

    fn recentrer(&mut self, cx: &mut Context<Self>) {
        if let Some((lat, lon)) = self.centre {
            self.placer(lat, lon);
            cx.notify();
        }
    }

    /// Lance le téléchargement des tuiles visibles qui manquent (lecture hors de l'interface).
    fn demander_tuiles(&mut self, liste: &[(u8, u32, u32)], cx: &mut Context<Self>) {
        for &(z, x, y) in liste {
            if self.en_vol >= TUILES_EN_VOL {
                return;
            }
            if self.tuiles.contains_key(&(z, x, y)) {
                continue; // prête, en cours, ou en erreur (pas de nouvel essai en boucle)
            }
            self.tuiles.insert((z, x, y), Tuile::Chargement);
            self.en_vol += 1;
            cx.spawn(async move |this, cx| {
                let r = cx
                    .background_executor()
                    .spawn(async move {
                        carte_net::tuile_vecteur(z, x, y).and_then(|o| {
                            search_core::fond_carte::lire_tuile(&o).ok_or_else(|| {
                                carte_net::ErreurCarte::Reponse("tuile illisible".into())
                            })
                        })
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.en_vol = this.en_vol.saturating_sub(1);
                    let t = match r {
                        Ok(t) => Tuile::Prete(Arc::new(t)),
                        Err(e) => {
                            tracing::debug!(z, x, y, "tuile indisponible : {e}");
                            Tuile::Erreur
                        }
                    };
                    this.tuiles.insert((z, x, y), t);
                    if this.tuiles.len() > 400 {
                        let zt = this.zoom.min(ZOOM_MAX_DONNEES);
                        this.tuiles.retain(|k, _| k.0 == zt);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Pour chaque tuile affichée sans image (`manquantes`, au zoom courant, les plus proches du
    /// centre d'abord) : peint son image si ses données sont là, sinon demande les données.
    fn preparer_images(&mut self, manquantes: &[(u32, u32)], cx: &mut Context<Self>) {
        let z = self.zoom;
        let zt = z.min(ZOOM_MAX_DONNEES);
        let k = z - zt;
        let mut a_telecharger = Vec::new();
        for &(x, y) in manquantes {
            let cle_donnees = (zt, x >> k, y >> k);
            match self.tuiles.get(&cle_donnees) {
                Some(Tuile::Prete(d)) => {
                    if self.images_en_cours >= IMAGES_EN_COURS
                        || self.images.contains_key(&(z, x, y))
                    {
                        continue;
                    }
                    self.images.insert((z, x, y), None);
                    self.images_en_cours += 1;
                    let (d, echelle, generation) =
                        (d.clone(), self.echelle, self.generation_images);
                    cx.spawn(async move |this, cx| {
                        let image = cx
                            .background_executor()
                            .spawn(async move { carte_dessin::rasteriser(&d, z, x, y, echelle) })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            this.images_en_cours = this.images_en_cours.saturating_sub(1);
                            if this.generation_images == generation {
                                match image {
                                    Some(i) => {
                                        this.images.insert((z, x, y), Some(Arc::new(i)));
                                    }
                                    None => tracing::debug!(z, x, y, "tuile non peinte"),
                                }
                                this.elaguer_images();
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
                Some(_) => {}
                None => {
                    if !a_telecharger.contains(&cle_donnees) {
                        a_telecharger.push(cle_donnees);
                    }
                }
            }
        }
        self.demander_tuiles(&a_telecharger, cx);
    }

    /// Libère les images de tuiles loin de la vue (autre zoom, ou à plus d'un écran).
    fn elaguer_images(&mut self) {
        if self.images.len() <= MAX_IMAGES {
            return;
        }
        let b = self.bornes.get();
        let (w, h) = (
            f64::from(b.size.width).max(800.0),
            f64::from(b.size.height).max(600.0),
        );
        let (vx, vy, z) = (self.vue.0, self.vue.1, self.zoom);
        self.images.retain(|&(zk, x, y), _| {
            if zk.abs_diff(z) > 1 {
                return false;
            }
            let cote = carte::TUILE * 2f64.powi(i32::from(z) - i32::from(zk));
            let (cx, cy) = ((f64::from(x) + 0.5) * cote, (f64::from(y) + 0.5) * cote);
            (cx - vx).abs() <= w && (cy - vy).abs() <= h
        });
    }

    /// Image d'un autre zoom déjà peinte qui couvre la tuile `(tx, ty)` (coordonnées non
    /// repliées) en attendant la sienne : un parent agrandi, sinon ses quatre filles.
    fn remplacantes(
        &self,
        tx: i64,
        ty: i64,
        decoupe: Bounds<Pixels>,
        ecran: &dyn Fn(f64, f64) -> Point<Pixels>,
        sortie: &mut Vec<ImageAPeindre>,
    ) {
        let z = self.zoom;
        for j in 1..=REMPLACANTES.min(z) {
            let f = 1i64 << j;
            let (px_, py_) = (tx.div_euclid(f), ty.div_euclid(f));
            let n = 1i64 << (z - j);
            let cle = (
                z - j,
                u32::try_from(px_.rem_euclid(n)).unwrap_or(0),
                u32::try_from(py_).unwrap_or(0),
            );
            if let Some(Some(image)) = self.images.get(&cle) {
                let cote = carte::TUILE * f as f64;
                sortie.push(ImageAPeindre {
                    image: image.clone(),
                    cadre: Bounds::new(
                        ecran(px_ as f64 * cote, py_ as f64 * cote),
                        size(px(cote as f32), px(cote as f32)),
                    ),
                    decoupe,
                });
                return;
            }
        }
        if z >= ZOOM_MAX {
            return;
        }
        let n = 1i64 << (z + 1);
        let cote = carte::TUILE / 2.0;
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (fx, fy) = (tx * 2 + i, ty * 2 + j);
            let cle = (
                z + 1,
                u32::try_from(fx.rem_euclid(n)).unwrap_or(0),
                u32::try_from(fy).unwrap_or(0),
            );
            if let Some(Some(image)) = self.images.get(&cle) {
                let cadre = Bounds::new(
                    ecran(fx as f64 * cote, fy as f64 * cote),
                    size(px(cote as f32), px(cote as f32)),
                );
                sortie.push(ImageAPeindre {
                    image: image.clone(),
                    cadre,
                    decoupe: cadre,
                });
            }
        }
    }

    fn choisir(&mut self, id: String, cx: &mut Context<Self>) {
        self.message = None;
        let Some(com) = self.commerces.iter().find(|x| x.id == id) else {
            return;
        };
        let site = com.site.clone();
        self.choisi = Some(id.clone());
        if !site.is_empty() && !self.sites.contains_key(&id) {
            self.sites.insert(id.clone(), Site::EnCours);
            cx.spawn(async move |this, cx| {
                let r = cx
                    .background_executor()
                    .spawn(async move { carte_net::contacts_du_site(&site) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let s = match r {
                        Ok(c) => Site::Fait(c),
                        Err(e) => Site::Echec(e.to_string().into()),
                    };
                    this.sites.insert(id, s);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Indices des commerces visibles, recalculés seulement si un critère a changé.
    fn indices(&mut self, cx: &App) -> Rc<Vec<usize>> {
        let mut masquees: Vec<Categorie> = self.masquees.iter().copied().collect();
        masquees.sort();
        let cle = CleIndices {
            texte: self.filtre_nom.read(cx).value().trim().to_lowercase(),
            masquees,
            version: self.version_commerces,
            centre: self.centre,
        };
        if self.cle_indices.as_ref() != Some(&cle) {
            self.indices = Rc::new(self.calculer_indices(&cle.texte));
            self.cle_indices = Some(cle);
        }
        self.indices.clone()
    }

    /// Indices des commerces visibles (catégories et texte cherché), du plus proche au plus loin.
    fn calculer_indices(&self, q: &str) -> Vec<usize> {
        let mut v: Vec<(usize, f64)> = self
            .commerces
            .iter()
            .enumerate()
            .filter(|(_, x)| !self.masquees.contains(&x.categorie))
            .filter(|(_, x)| {
                q.is_empty()
                    || x.nom.to_lowercase().contains(q)
                    || x.genre.to_lowercase().contains(q)
                    || x.adresse.to_lowercase().contains(q)
            })
            .map(|(i, x)| {
                let d = self
                    .centre
                    .map_or(0.0, |p| carte::distance_m(p, (x.lat, x.lon)));
                (i, d)
            })
            .collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        v.into_iter().map(|(i, _)| i).collect()
    }

    fn ouvrir_profil(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racine = self.racine.clone();
        window.defer(cx, move |w, cx| {
            let _ = racine.update(cx, |r, cx| r.ouvrir_profil(None, w, cx));
        });
    }

    // ------------------------------------------------------------ rendu

    fn render_carte(&mut self, indices: &[usize], cx: &mut Context<Self>) -> AnyElement {
        let b = self.bornes.get();
        let (w, h) = (f64::from(b.size.width), f64::from(b.size.height));
        let z = self.zoom;
        let (gx, gy) = (self.vue.0 - w / 2.0, self.vue.1 - h / 2.0);
        let ecran = |x: f64, y: f64| {
            point(
                b.origin.x + px((x - gx) as f32),
                b.origin.y + px((y - gy) as f32),
            )
        };

        // Fond : une image par tuile affichée (256 px), peinte une seule fois hors de
        // l'interface ; au-delà du zoom 14, elle est tirée des données de la tuile 14.
        let cote = carte::TUILE;
        let n = 1i64 << z;
        let mut manquantes = Vec::new();
        let mut images = Vec::new();
        if w > 0.0 && h > 0.0 {
            let (x0, x1) = ((gx / cote).floor() as i64, ((gx + w) / cote).floor() as i64);
            let (y0, y1) = ((gy / cote).floor() as i64, ((gy + h) / cote).floor() as i64);
            for ty in y0.max(0)..=y1.min(n - 1) {
                for tx in x0..=x1 {
                    let xm = u32::try_from(tx.rem_euclid(n)).unwrap_or(0);
                    let ym = u32::try_from(ty).unwrap_or(0);
                    let cadre = Bounds::new(
                        ecran(tx as f64 * cote, ty as f64 * cote),
                        size(px(cote as f32), px(cote as f32)),
                    );
                    if let Some(Some(image)) = self.images.get(&(z, xm, ym)) {
                        images.push(ImageAPeindre {
                            image: image.clone(),
                            cadre,
                            decoupe: cadre,
                        });
                    } else {
                        self.remplacantes(tx, ty, cadre, &ecran, &mut images);
                        manquantes.push((xm, ym));
                    }
                }
            }
        }
        // Les plus proches du centre de la vue d'abord.
        let (cxv, cyv) = (self.vue.0 / cote, self.vue.1 / cote);
        manquantes.sort_by(|p, q| {
            let d = |t: &(u32, u32)| {
                (f64::from(t.0) + 0.5 - cxv).powi(2) + (f64::from(t.1) + 0.5 - cyv).powi(2)
            };
            d(p).total_cmp(&d(q))
        });
        self.preparer_images(&manquantes, cx);

        let zone = self.centre.map(|(lat, lon)| {
            let (x, y) = carte::vers_pixels(lat, lon, z);
            let r = self.rayon_km * 1000.0 / carte::metres_par_pixel(lat, z);
            (ecran(x, y), r as f32)
        });

        // Marqueurs visibles (un peu au-delà des bords pour ne pas les voir surgir), regroupés
        // en bulles quand ils sont trop serrés : la carte reste lisible.
        let mut visibles: Vec<(usize, f64, f64)> = Vec::new();
        for &i in indices {
            let com = &self.commerces[i];
            let (x, y) = carte::vers_pixels(com.lat, com.lon, z);
            let (sx, sy) = (x - gx, y - gy);
            if sx < -30.0 || sy < -30.0 || sx > w + 30.0 || sy > h + 40.0 {
                continue;
            }
            visibles.push((i, x, y));
        }
        let points: Vec<(f64, f64, bool)> = visibles
            .iter()
            .map(|&(i, x, y)| {
                let com = &self.commerces[i];
                let seul = self.choisi.as_deref() == Some(com.id.as_str())
                    || self.favoris.contains(&carte::url_osm(com));
                (x, y, seul)
            })
            .collect();
        let mut marqueurs = Vec::new();
        let mut ids = Vec::new();
        let mut nombres = Vec::new();
        for g in carte_dessin::regrouper(&points, z) {
            let n = g.len();
            let (sx, sy) = g.iter().fold((0.0, 0.0), |s, &k| {
                (s.0 + visibles[k].1, s.1 + visibles[k].2)
            });
            let (x, y) = (sx / n as f64, sy / n as f64);
            let com = &self.commerces[visibles[g[0]].0];
            let id = com.id.clone();
            let survole = self.survol.as_deref() == Some(id.as_str());
            marqueurs.push(Marqueur {
                pointe: ecran(x, y),
                categorie: com.categorie,
                actif: n == 1 && self.choisi.as_deref() == Some(id.as_str()),
                survole,
                favori: n == 1 && self.favoris.contains(&carte::url_osm(com)),
                n: u32::try_from(n).unwrap_or(u32::MAX),
            });
            if n > 1 {
                nombres.push((x - gx, y - gy, n));
            }
            ids.push(id);
        }
        self.marqueurs = marqueurs.clone();
        self.ids_marqueurs = ids;
        // Nombre affiché dans chaque bulle.
        let etiquettes = nombres.into_iter().map(|(x, y, n)| {
            div()
                .absolute()
                .left(px(x as f32 - 24.))
                .top(px(y as f32 - 9.))
                .w(px(48.))
                .h(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(theme::ACCENT))
                .child(if n > 999 {
                    "999+".to_string()
                } else {
                    n.to_string()
                })
        });

        let scene = Scene {
            zoom: z,
            images,
            zone,
            moi: zone.map(|(p, _)| p),
            marqueurs,
        };
        let bornes = self.bornes.clone();
        let survol = self.survol.is_some();
        div()
            .id("carte")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .rounded(theme::R_PANNEAU)
            .border_1()
            .border_color(theme::trait_())
            .bg(c(carte_dessin::SOL))
            .cursor(if self.glisse.is_some() && self.a_glisse {
                CursorStyle::ClosedHand
            } else if survol {
                CursorStyle::PointingHand
            } else {
                CursorStyle::OpenHand
            })
            .child(
                canvas(
                    move |b, _, _| {
                        bornes.set(b);
                        scene
                    },
                    |b, scene, window, cx| carte_dessin::peindre(b, &scene, window, cx),
                )
                .absolute()
                .inset_0(),
            )
            .children(etiquettes)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    this.glisse = Some((e.position, this.vue));
                    this.appui = Some(e.position);
                    this.a_glisse = false;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if let Some((depart, vue)) = this.glisse {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let d = e.position - depart;
                        if f32::from(d.x).abs() + f32::from(d.y).abs() > 4.0 {
                            this.a_glisse = true;
                        }
                        if this.a_glisse {
                            this.vue = (vue.0 - f64::from(d.x), vue.1 - f64::from(d.y));
                            cx.notify();
                        }
                        return;
                    }
                    this.glisse = None;
                }
                let sous = carte_dessin::marqueur_sous(e.position, &this.marqueurs, this.zoom)
                    .and_then(|i| this.ids_marqueurs.get(i).cloned());
                if sous != this.survol {
                    this.survol = sous;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    // Un clic (sans glisser) sur un marqueur ouvre la fiche du commerce.
                    let clic = this.appui.take().is_some_and(|p| {
                        let d = e.position - p;
                        f32::from(d.x).abs() + f32::from(d.y).abs() <= 5.0
                    });
                    if clic {
                        let sous =
                            carte_dessin::marqueur_sous(e.position, &this.marqueurs, this.zoom)
                                .and_then(|i| this.ids_marqueurs.get(i).cloned());
                        let groupe =
                            carte_dessin::marqueur_sous(e.position, &this.marqueurs, this.zoom)
                                .and_then(|i| this.marqueurs.get(i).copied())
                                .filter(|m| m.n > 1);
                        if let Some(m) = groupe {
                            // Bulle : on zoome dessus pour voir les commerces un par un.
                            this.zoomer(2, Some(m.pointe), cx);
                        } else if let Some(id) = sous {
                            this.choisir(id, cx);
                        }
                    }
                    this.glisse = None;
                    this.a_glisse = false;
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|this, dedans: &bool, _, cx| {
                if !*dedans && this.survol.is_some() {
                    this.survol = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let dy = f32::from(e.delta.pixel_delta(px(40.)).y);
                if dy.abs() > 0.5 {
                    this.zoomer(if dy > 0.0 { 1 } else { -1 }, Some(e.position), cx);
                }
            }))
            // Boutons de zoom et de recentrage.
            .child(
                div()
                    .absolute()
                    .top(px(14.))
                    .right(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        rond("zoom-plus", "＋", "Zoomer")
                            .on_click(cx.listener(|this, _, _, cx| this.zoomer(1, None, cx))),
                    )
                    .child(
                        rond("zoom-moins", "－", "Dézoomer")
                            .on_click(cx.listener(|this, _, _, cx| this.zoomer(-1, None, cx))),
                    )
                    .child(
                        rond("recentrer", "◎", "Recentrer sur la zone")
                            .on_click(cx.listener(|this, _, _, cx| this.recentrer(cx))),
                    ),
            )
            .child(
                div()
                    .id("osm-attribution")
                    .absolute()
                    .bottom(px(8.))
                    .right(px(10.))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .bg(a(theme::BG, 0.75))
                    .text_size(px(11.))
                    .text_color(c(theme::MU))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child("© OpenFreeMap © OpenMapTiles © les contributeurs d'OpenStreetMap")
                    .on_click(|_, _, cx| {
                        systeme::ouvrir_url("https://www.openstreetmap.org/copyright", cx);
                    }),
            )
            .into_any_element()
    }

    fn render_barre(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lieu = match &self.origine {
            Some(Origine::Position) => "ta position".to_string(),
            Some(Origine::Profil { ville, code_postal }) => {
                let v = if self.nom_lieu.is_empty() {
                    ville.clone()
                } else {
                    self.nom_lieu.clone()
                };
                if code_postal.is_empty() {
                    v
                } else {
                    format!("{v} ({code_postal})")
                }
            }
            None => String::new(),
        };
        let etat: SharedString = match &self.recherche {
            Recherche::SansZone => {
                "Aucune zone : renseigne ta ville dans Mon profil ou appuie sur Cibler.".into()
            }
            Recherche::Localisation => "Localisation en cours…".into(),
            Recherche::Geocodage => format!("Recherche de {lieu}…").into(),
            Recherche::Commerces => format!(
                "Recherche des commerces autour de {lieu} ({} km)… les serveurs publics d'OpenStreetMap peuvent mettre jusqu'à 2 minutes",
                carte::rayon_texte(self.rayon_km)
            )
            .into(),
            Recherche::Prete => {
                let quand = match self.age {
                    Some(d) if d.as_secs() >= 86_400 => {
                        format!(" · liste enregistrée il y a {} j", d.as_secs() / 86_400)
                    }
                    Some(d) if d.as_secs() >= 3_600 => {
                        format!(" · liste enregistrée il y a {} h", d.as_secs() / 3_600)
                    }
                    _ => String::new(),
                };
                let limite = if self.commerces.len() >= carte::MAX_COMMERCES {
                    " · limite atteinte : réduis le rayon pour tout voir"
                } else {
                    ""
                };
                format!(
                    "{} commerces autour de {lieu} · {} km{quand}{limite}",
                    self.commerces.len(),
                    carte::rayon_texte(self.rayon_km)
                )
                .into()
            }
            Recherche::Erreur(e) => e.clone(),
        };
        let erreur = matches!(self.recherche, Recherche::Erreur(_));
        let occupe = matches!(
            self.recherche,
            Recherche::Localisation | Recherche::Geocodage | Recherche::Commerces
        );
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .flex_none()
            .child(
                bouton("cibler", "◎  Cibler", Genre::Principal)
                    .on_click(cx.listener(|this, _, _, cx| this.cibler(cx))),
            )
            .child(
                bouton("zone-profil", "Ma zone (Mon profil)", Genre::Sobre)
                    .on_click(cx.listener(|this, _, window, cx| this.ouvrir_profil(window, cx))),
            )
            .when(self.centre.is_some() && !occupe, |d| {
                d.child(
                    bouton("relancer-carte", "Relancer la recherche", Genre::Sobre)
                        .on_click(cx.listener(|this, _, _, cx| this.chercher_commerces(true, cx))),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(c(if erreur { theme::ROUGE } else { theme::MU }))
                    .child(etat),
            )
    }

    fn render_categories(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut nb: HashMap<Categorie, usize> = HashMap::new();
        for x in &self.commerces {
            *nb.entry(x.categorie).or_default() += 1;
        }
        let pilules = Categorie::TOUTES
            .iter()
            .filter(|k| nb.contains_key(k))
            .map(|&k| {
                let masquee = self.masquees.contains(&k);
                pilule(
                    SharedString::from(format!("cat-{k:?}")),
                    format!("{} {}", k.nom(), nb.get(&k).copied().unwrap_or(0)),
                )
                .when(masquee, |d| d.opacity(0.4))
                .child(div().size(px(8.)).rounded_full().bg(c(k.couleur())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.masquees.remove(&k) {
                        this.masquees.insert(k);
                    }
                    cx.notify();
                }))
            });
        div().flex().flex_wrap().gap(px(6.)).children(pilules)
    }

    fn render_liste(&self, indices: &[usize], cx: &mut Context<Self>) -> AnyElement {
        if self.commerces.is_empty() {
            let texte = match &self.recherche {
                Recherche::Prete => "Aucun commerce trouvé dans cette zone. Agrandis le rayon dans Mon profil.",
                Recherche::SansZone => "Indique ta ville et ton code postal dans Mon profil, ou appuie sur « Cibler » pour te localiser.",
                Recherche::Erreur(_) => "La recherche n'a pas abouti. Vérifie ta connexion puis appuie sur « Relancer la recherche ».",
                _ => "Chargement des commerces…",
            };
            return div()
                .p(px(18.))
                .text_size(px(13.))
                .text_color(c(theme::MU))
                .child(texte)
                .into_any_element();
        }
        // Liste virtuelle : seules les lignes à l'écran sont construites, même pendant le
        // glisser de la carte.
        let nombre = indices.len().min(MAX_LISTE);
        let liste = uniform_list(
            "liste-commerces",
            nombre,
            cx.processor(|this, plage: std::ops::Range<usize>, _, cx| {
                let indices = this.indices.clone();
                indices
                    .get(plage)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|&i| this.commerces.get(i))
                    .map(|com| this.ligne_commerce(com, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0();
        let reste = indices.len().saturating_sub(MAX_LISTE);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(liste)
            .when(reste > 0, |d| {
                d.child(
                    div()
                        .flex_none()
                        .p(px(12.))
                        .text_size(px(12.))
                        .text_color(c(theme::DISCRET))
                        .child(format!("… et {reste} autres plus loin : affine avec la recherche ou les catégories.")),
                )
            })
            .into_any_element()
    }

    /// Une ligne de la liste des commerces.
    fn ligne_commerce(&self, com: &Commerce, cx: &mut Context<Self>) -> Stateful<Div> {
        let centre = self.centre;
        let id = com.id.clone();
        let distance = centre
            .map(|p| distance(carte::distance_m(p, (com.lat, com.lon))))
            .unwrap_or_default();
        div()
            .id(SharedString::from(format!("li-{}", com.id)))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::verre_fort()))
            .child(
                div()
                    .size(px(9.))
                    .flex_none()
                    .rounded_full()
                    .bg(c(com.categorie.couleur())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(13.5)).child(com.nom.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(c(theme::MU))
                            .child(if com.genre.is_empty() {
                                com.categorie.nom().to_string()
                            } else {
                                com.genre.clone()
                            }),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(c(theme::DISCRET))
                    .child(distance),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.choisir(id.clone(), cx);
                if let Some(com) = this.commerces.iter().find(|x| x.id == id) {
                    this.vue = carte::vers_pixels(com.lat, com.lon, this.zoom);
                }
            }))
    }

    fn render_fiche(&self, com: &Commerce, cx: &mut Context<Self>) -> AnyElement {
        let mut com = com.clone();
        let site_etat = self.sites.get(&com.id);
        if let Some(Site::Fait(trouves)) = site_etat {
            carte::completer(&mut com, trouves);
        }
        let autres_emails: Vec<String> = match site_etat {
            Some(Site::Fait(t)) => t
                .emails
                .iter()
                .filter(|e| **e != com.email)
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let couleur = com.categorie.couleur();
        let sous_titre = {
            let activite = if com.genre.is_empty() {
                com.categorie.nom().to_string()
            } else {
                premiere_majuscule(&com.genre)
            };
            match self.centre {
                Some(p) => format!(
                    "{activite} · à {}",
                    distance(carte::distance_m(p, (com.lat, com.lon)))
                ),
                None => activite,
            }
        };
        let osm = format!("https://www.openstreetmap.org/{}", com.id);
        let site = com.site.clone();
        let site_url = (!site.is_empty()).then(|| {
            if site.starts_with("http") {
                site.clone()
            } else {
                format!("https://{site}")
            }
        });

        // Coordonnées : une ligne par information connue (icône, libellé, valeur, actions).
        let mut lignes: Vec<AnyElement> = Vec::new();
        for (id, icone_, libelle, valeur, lien) in [
            (
                "adresse",
                "icons/carte/map-pin.svg",
                "Adresse",
                com.adresse.clone(),
                None,
            ),
            (
                "tel",
                "icons/carte/phone.svg",
                "Téléphone",
                com.telephone.clone(),
                None,
            ),
            (
                "email",
                "icons/carte/mail.svg",
                "Email",
                com.email.clone(),
                None,
            ),
            (
                "emails",
                "icons/carte/mail.svg",
                "Autres emails trouvés sur le site",
                autres_emails.join("\n"),
                None,
            ),
        ] {
            if !valeur.is_empty() {
                lignes.push(ligne_contact(
                    id,
                    icone_,
                    libelle,
                    valeur,
                    lien,
                    !lignes.is_empty(),
                ));
            }
        }
        let contacts = if lignes.is_empty() {
            encadre()
                .px(px(14.))
                .py(px(12.))
                .text_size(px(12.5))
                .text_color(c(theme::MU))
                .child("Aucune adresse, téléphone ni email connus sur OpenStreetMap.")
                .into_any_element()
        } else {
            encadre().children(lignes).into_any_element()
        };

        let horaires = carte::horaires_lisibles(&com.horaires);
        let bloc_horaires = (!horaires.is_empty()).then(|| {
            let brut = com.horaires.clone();
            encadre()
                .px(px(14.))
                .py(px(12.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(theme::icone("icons/carte/clock.svg", 15., c(theme::MU)))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.))
                                .text_color(c(theme::DISCRET))
                                .child("Horaires"),
                        )
                        .child(bouton_icone(
                            "copier-horaires",
                            "icons/carte/copy.svg",
                            "Copier les horaires",
                            move |cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(brut.clone()))
                            },
                        )),
                )
                .children(horaires.into_iter().map(|(jours, heures)| {
                    let ferme = heures == "fermé";
                    div()
                        .flex()
                        .gap(px(12.))
                        .text_size(px(13.))
                        .child(
                            div()
                                .w(px(110.))
                                .flex_none()
                                .text_color(c(theme::MU))
                                .child(jours),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(c(if ferme { theme::DISCRET } else { theme::TX }))
                                .child(heures),
                        )
                }))
        });

        let reseaux = com.reseaux.iter().enumerate().map(|(i, r)| {
            let url = r.url.clone();
            pilule(SharedString::from(format!("reseau-{i}")), r.nom).on_click(move |_, _, cx| {
                systeme::ouvrir_url(&url, cx);
            })
        });
        let etat_site: Option<SharedString> = match site_etat {
            Some(Site::EnCours) => Some("Lecture du site pour trouver email et réseaux…".into()),
            Some(Site::Echec(e)) => Some(format!("Site illisible : {e}").into()),
            Some(Site::Fait(_)) => Some("Contacts complétés avec le site du commerce.".into()),
            None if site.is_empty() => {
                Some("Pas de site connu : seules les infos d'OpenStreetMap sont affichées.".into())
            }
            None => None,
        };
        let tout = [
            com.nom.clone(),
            com.adresse.clone(),
            com.telephone.clone(),
            com.email.clone(),
            com.site.clone(),
        ]
        .into_iter()
        .chain(com.reseaux.iter().map(|r| r.url.clone()))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        let favori = self.favoris.contains(&carte::url_osm(&com));
        let cible = com.clone();

        div()
            .id("fiche-commerce")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(14.))
            // En-tête : pictogramme de la catégorie, nom, activité et distance.
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(46.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(14.))
                            .bg(a(couleur, 0.16))
                            .border_1()
                            .border_color(a(couleur, 0.45))
                            .child(theme::icone(
                                carte_dessin::icone(com.categorie),
                                22.,
                                c(couleur),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .font_family(theme::TITRE)
                                    .text_size(px(19.))
                                    .line_height(px(23.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(com.nom.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(c(theme::MU))
                                    .child(sous_titre),
                            )
                            .when(favori, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.))
                                        .pt(px(2.))
                                        .text_size(px(11.5))
                                        .text_color(c(theme::ACCENT))
                                        .child(theme::icone(
                                            "icons/carte/star.svg",
                                            12.,
                                            c(theme::ACCENT),
                                        ))
                                        .child("Favori · dans tes Annonces"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("fermer-fiche-commerce")
                            .flex_none()
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::verre_fort()))
                            .child(theme::icone("icons/s-x.svg", 15., c(theme::MU)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choisi = None;
                                cx.notify();
                            })),
                    ),
            )
            // Action principale, puis les secondaires côte à côte.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        bouton(
                            "favori",
                            if favori {
                                "★  Retirer des favoris"
                            } else {
                                "☆  Mettre en favori"
                            },
                            if favori {
                                Genre::Sobre
                            } else {
                                Genre::Principal
                            },
                        )
                        .w_full()
                        .flex()
                        .justify_center()
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.basculer_favori(&cible, cx)),
                        ),
                    )
                    .when_some(site_url, |d, url| d.child(bouton_site(&site, url)))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                bouton("copier-tout", "Copier les coordonnées", Genre::Sobre)
                                    .flex_1()
                                    .flex()
                                    .justify_center()
                                    .px(px(10.))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            tout.clone(),
                                        ));
                                    }),
                            )
                            .child(
                                bouton("voir-osm", "OpenStreetMap ↗", Genre::Sobre)
                                    .flex_1()
                                    .flex()
                                    .justify_center()
                                    .px(px(10.))
                                    .on_click(move |_, _, cx| {
                                        systeme::ouvrir_url(&osm, cx);
                                    }),
                            ),
                    ),
            )
            .when_some(self.message.clone(), |d, m| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(theme::ACCENT))
                        .child(m),
                )
            })
            .child(titre_section("Coordonnées"))
            .child(contacts)
            .when_some(bloc_horaires, |d, b| d.child(b))
            .when(!com.reseaux.is_empty(), |d| {
                d.child(titre_section("Réseaux sociaux"))
                    .child(div().flex().flex_wrap().gap(px(6.)).children(reseaux))
            })
            .when_some(etat_site, |d, t| {
                d.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .text_color(c(theme::DISCRET))
                        .child(div().pt(px(1.)).child(theme::icone(
                            "icons/carte/info.svg",
                            13.,
                            c(theme::DISCRET),
                        )))
                        .child(div().flex_1().min_w_0().child(t)),
                )
            })
            .into_any_element()
    }
}

/// Bloc encadré de la fiche (coordonnées, horaires).
fn encadre() -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(theme::R_CARTE)
        .bg(a(theme::BLANC, 0.03))
        .border_1()
        .border_color(theme::trait_())
}

fn titre_section(texte: &'static str) -> impl IntoElement {
    div()
        .pt(px(2.))
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(theme::DISCRET))
        .child(texte)
}

/// Petit bouton rond avec une icône (copier, ouvrir).
fn bouton_icone(
    id: impl Into<ElementId>,
    icone_: &'static str,
    aide: &'static str,
    action: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(aide)
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(theme::verre_fort()))
        .child(theme::icone(icone_, 14., c(theme::MU)))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            action(cx);
        })
}

/// Une ligne de coordonnées : icône, libellé, valeur, boutons Copier (et Ouvrir pour un lien).
fn ligne_contact(
    id: &'static str,
    icone_: &'static str,
    libelle: &'static str,
    valeur: String,
    lien: Option<String>,
    separateur: bool,
) -> AnyElement {
    let copie = valeur.clone();
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .py(px(10.))
        .when(separateur, |d| {
            d.border_t_1().border_color(a(theme::BLANC, 0.05))
        })
        .child(
            div()
                .size(px(30.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(a(theme::BLANC, 0.05))
                .child(theme::icone(icone_, 15., c(theme::MU))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(c(theme::DISCRET))
                        .child(libelle),
                )
                .child(div().text_size(px(13.5)).child(valeur)),
        )
        .when_some(lien, |d, url| {
            d.child(bouton_icone(
                SharedString::from(format!("ouvrir-{id}")),
                "icons/carte/external-link.svg",
                "Ouvrir",
                move |cx| {
                    systeme::ouvrir_url(&url, cx);
                },
            ))
        })
        .child(bouton_icone(
            SharedString::from(format!("copier-{id}")),
            "icons/carte/copy.svg",
            "Copier",
            move |cx| cx.write_to_clipboard(ClipboardItem::new_string(copie.clone())),
        ))
        .into_any_element()
}

/// Bouton « Site web » : ouvre le site du commerce, son adresse courte en dessous.
fn bouton_site(site: &str, url: String) -> Stateful<Div> {
    let court = site
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_end_matches('/')
        .to_string();
    div()
        .id("ouvrir-site")
        .role(Role::Button)
        .aria_label("Ouvrir le site web")
        .w_full()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(14.))
        .py(px(8.))
        .rounded_full()
        .border_1()
        .border_color(theme::trait_())
        .bg(theme::verre())
        .cursor_pointer()
        .hover(|s| s.bg(theme::verre_fort()))
        .child(theme::icone("icons/carte/globe.svg", 16., c(theme::ACCENT)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Site web"),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(c(theme::MU))
                        .child(court),
                ),
        )
        .child(theme::icone(
            "icons/carte/external-link.svg",
            14.,
            c(theme::MU),
        ))
        .on_click(move |_, _, cx| {
            systeme::ouvrir_url(&url, cx);
        })
}

/// « cave » → « Cave ».
fn premiere_majuscule(s: &str) -> String {
    let mut it = s.chars();
    it.next()
        .map(|p| p.to_uppercase().chain(it).collect())
        .unwrap_or_default()
}

/// Bouton rond posé sur la carte.
fn rond(id: &'static str, texte: &'static str, aide: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(aide)
        .size(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(a(theme::FUMEE, 0.92))
        .border_1()
        .border_color(theme::trait_())
        .text_size(px(16.))
        .cursor_pointer()
        .hover(|s| s.bg(c(0x3a2c20)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(texte)
}

fn distance(m: f64) -> String {
    if m < 1000.0 {
        format!("{:.0} m", (m / 10.0).round() * 10.0)
    } else {
        format!("{:.1} km", m / 1000.0).replace('.', ",")
    }
}

impl Render for CarteVue {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Écran plus ou moins dense (DPI) : images des tuiles repeintes à la nouvelle échelle.
        let echelle = window.scale_factor();
        if (echelle - self.echelle).abs() > 0.01 {
            self.echelle = echelle;
            self.images.clear();
            self.generation_images += 1;
        }
        let indices = self.indices(cx);
        let carte_el = self.render_carte(&indices, cx);
        let n_visibles = indices.len();
        let choisi = self
            .choisi
            .as_ref()
            .and_then(|id| self.commerces.iter().find(|x| &x.id == id))
            .cloned();
        let panneau_contenu = match choisi {
            Some(com) => self.render_fiche(&com, cx),
            None => {
                let liste = self.render_liste(&indices, cx);
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(10.))
                    .child(Input::new(&self.filtre_nom))
                    .child(self.render_categories(cx))
                    .when(!self.commerces.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .text_color(c(theme::DISCRET))
                                .child(format!(
                                    "{n_visibles} affichés, du plus proche au plus loin"
                                )),
                        )
                    })
                    .child(liste)
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(12.))
            .child(self.render_barre(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(12.))
                    .child(carte_el)
                    .child(
                        div()
                            .w(px(360.))
                            .flex_none()
                            .h_full()
                            .flex()
                            .flex_col()
                            .p(px(16.))
                            .rounded(theme::R_PANNEAU)
                            .bg(theme::verre())
                            .border_1()
                            .border_color(theme::trait_())
                            .child(panneau_contenu),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::distance;

    #[test]
    fn distances_lisibles() {
        assert_eq!(distance(84.0), "80 m");
        assert_eq!(distance(1530.0), "1,5 km");
    }
}
