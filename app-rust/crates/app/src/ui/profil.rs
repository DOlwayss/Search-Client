//! Mon profil : type de vidéo en tête (compétences, projets, liens et modèle propres à chaque
//! type), identité, zone de la Carte, réglages, « Vider la liste ».

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::IndexPath;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::messages;
use search_core::models::config::{Config, PROFIL_A_CREER};
use search_core::services::photo;
use serde_json::{json, Map, Value};

use super::commun::{self, bouton, etiquette, parse_float_js, parse_int_js, Genre};
use super::ia_boutons::{self, EtatIa};
use super::Racine;
use crate::ia;

const CHAMPS: [(&str, &str, &str, usize); 2] = [
    (
        "nom",
        "Ton nom (ou nom de ta structure)",
        "Ex. : Dragks Production",
        0,
    ),
    ("metier", "Ce que tu fais", "Ex. : vidéaste et monteur", 0),
];

/// Champs propres à chaque type de vidéo (`moi.competences_types`, `moi.portfolios`,
/// `moi.liens_types`) ; un type pas encore réglé reprend le texte général de `moi`.
const PAR_TYPE: [(&str, &str, &str); 3] = [
    (
        "competences",
        "Compétences",
        "Ex. : montage Premiere Pro, étalonnage, prises de vue drone, captation mariage…",
    ),
    (
        "projets",
        "Mes projets (une ligne : Titre | lien)",
        "Clip « Nom » | https://youtube.com/...\nFilm de mariage | https://...",
    ),
    (
        "liens",
        "Mes liens (une ligne : Nom | lien)",
        "Portfolio | https://...\nInstagram | https://...",
    ),
];

/// Un champ propre au type : sa zone de texte et les valeurs enregistrées par type.
struct ParType {
    cle: &'static str,
    champ: Entity<TextareaState>,
    valeurs: Map<String, Value>,
}

enum Champ {
    Ligne(Entity<InputState>),
    Zone(Entity<TextareaState>),
}

impl Champ {
    fn valeur(&self, cx: &App) -> String {
        match self {
            Champ::Ligne(e) => e.read(cx).value().to_string(),
            Champ::Zone(e) => e.read(cx).value().to_string(),
        }
    }

    fn element(&self) -> AnyElement {
        match self {
            Champ::Ligne(e) => Input::new(e).into_any_element(),
            Champ::Zone(e) => Textarea::new(e).into_any_element(),
        }
    }
}

pub struct ProfilVue {
    moi: Map<String, Value>,
    types: Vec<String>,
    champs: Vec<(&'static str, Champ)>,
    /// Zone de prospection de la Carte : ville, code postal, rayon (km).
    ville: Entity<InputState>,
    code_postal: Entity<InputState>,
    rayon: Entity<InputState>,
    type_: Entity<SelectState<Vec<SharedString>>>,
    cur: String,
    modele: Entity<TextareaState>,
    modeles: Map<String, Value>,
    par_type: Vec<ParType>,
    taux: Entity<InputState>,
    relance: Entity<InputState>,
    minutes: Entity<InputState>,
    reponses: Entity<InputState>,
    pub retour: Option<(i64, Vec<i64>)>,
    /// Premier lancement : accueil, nom obligatoire, pas de fermeture avant « Créer mon profil ».
    pub premier: bool,
    erreur: Option<SharedString>,
    racine: WeakEntity<Racine>,
    /// Dossier des données et nom de la photo de profil (`moi.photo`).
    dossier: std::path::PathBuf,
    photo: String,
    erreur_photo: Option<SharedString>,
    ia: EtatIa,
    initial: Vec<String>,
    _abonnements: Vec<Subscription>,
}

fn objet(v: Option<&Value>) -> Map<String, Value> {
    match v {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    }
}

fn texte(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

impl ProfilVue {
    pub fn new(
        config: Config,
        dossier: std::path::PathBuf,
        retour: Option<(i64, Vec<i64>)>,
        racine: WeakEntity<Racine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let moi = config.moi();
        let modeles = objet(moi.get("modeles"));
        let types = config.textes("types");
        let cur = types.first().cloned().unwrap_or_default();

        let champs = CHAMPS
            .iter()
            .map(|(k, _, ph, lignes)| {
                let v = texte(&moi, k);
                let champ = if *lignes == 0 {
                    Champ::Ligne(cx.new(|cx| {
                        InputState::new(window, cx)
                            .placeholder(*ph)
                            .default_value(v)
                    }))
                } else {
                    Champ::Zone(cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .rows(*lignes)
                            .placeholder(*ph)
                            .default_value(v)
                    }))
                };
                (*k, champ)
            })
            .collect();
        let items: Vec<SharedString> = types.iter().cloned().map(Into::into).collect();
        let type_ = cx.new(|cx| SelectState::new(items, Some(IndexPath::new(0)), window, cx));
        let modele = cx.new(|cx| TextareaState::new(window, cx).rows(9));
        let par_type = PAR_TYPE
            .iter()
            .map(|(cle, _, ph)| ParType {
                cle,
                champ: cx.new(|cx| TextareaState::new(window, cx).rows(3).placeholder(*ph)),
                valeurs: messages::objet_par_type(cle)
                    .map(|o| objet(moi.get(o)))
                    .unwrap_or_default(),
            })
            .collect();
        let nombre = |v: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(v))
        };
        let taux = match config.valeur("taux") {
            Some(Value::Number(n)) if n.as_f64().is_some_and(|x| x != 0.0) => n.to_string(),
            _ => "1.08".into(),
        };
        let taux = nombre(taux, window, cx);
        let relance = nombre(config.entier("relance_jours", 3).to_string(), window, cx);
        let minutes = nombre(config.entier("saisir_minutes", 60).to_string(), window, cx);
        let reponses = nombre(config.entier("saisir_reponses", 3).to_string(), window, cx);

        let abonnements = vec![cx.subscribe_in(
            &type_,
            window,
            |this, _, e: &SelectEvent<Vec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(t)) = e {
                    this.garder(cx);
                    this.cur = t.to_string();
                    this.charger(window, cx);
                }
            },
        )];
        let ligne = |v: String, ph: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let ville = ligne(texte(&moi, "ville"), "Ex. : Bordeaux", window, cx);
        let code_postal = ligne(texte(&moi, "code_postal"), "Ex. : 33000", window, cx);
        let rayon = ligne(
            search_core::carte::rayon_texte(search_core::carte::rayon_enregistre(
                moi.get("rayon_km"),
            )),
            "5",
            window,
            cx,
        );
        let moi_photo = moi.clone();
        let mut this = Self {
            moi,
            types,
            champs,
            ville,
            code_postal,
            rayon,
            type_,
            cur,
            modele,
            modeles,
            par_type,
            taux,
            relance,
            minutes,
            reponses,
            retour,
            premier: false,
            erreur: None,
            racine,
            photo: texte(&moi_photo, "photo"),
            dossier,
            erreur_photo: None,
            ia: EtatIa::default(),
            initial: Vec::new(),
            _abonnements: abonnements,
        };
        this.charger(window, cx);
        this.initial = this.instantane(cx);
        this
    }

    /// Modèle global (`moi.modele`, caché) ou modèle de la famille du type.
    fn modele_de_base(&self) -> String {
        match self.moi.get("modele").and_then(Value::as_str) {
            Some(m) if !m.is_empty() => m.to_string(),
            _ => messages::modele_defaut(&self.cur).to_string(),
        }
    }

    /// `charge()` : modèle, compétences, projets et liens du type courant.
    fn charger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = match self.modeles.get(&self.cur).and_then(Value::as_str) {
            Some(m) if !m.is_empty() => m.to_string(),
            _ => self.modele_de_base(),
        };
        self.modele.update(cx, |s, cx| s.set_value(m, window, cx));
        for p in &self.par_type {
            let v = match p.valeurs.get(&self.cur).and_then(Value::as_str) {
                Some(v) => v.to_string(),
                None => texte(&self.moi, p.cle),
            };
            p.champ.update(cx, |s, cx| s.set_value(v, window, cx));
        }
    }

    /// `garde()` : retient le modèle du type courant s'il diffère du défaut, et ses compétences,
    /// projets et liens dès qu'ils diffèrent du texte général (ou qu'il a déjà les siens) :
    /// modifier un type ne change jamais les autres.
    fn garder(&mut self, cx: &App) {
        let t = self.modele.read(cx).value().to_string();
        if messages::doit_enregistrer_modele(&self.moi, &self.cur, &t) {
            self.modeles.insert(self.cur.clone(), json!(t));
        } else {
            self.modeles.remove(&self.cur);
        }
        let moi = &self.moi;
        let cur = &self.cur;
        for p in &mut self.par_type {
            let v = p.champ.read(cx).value().to_string();
            if p.valeurs.contains_key(cur) || v != texte(moi, p.cle) {
                p.valeurs.insert(cur.clone(), json!(v));
            }
        }
    }

    fn instantane(&self, cx: &App) -> Vec<String> {
        let mut v: Vec<String> = self.champs.iter().map(|(_, c)| c.valeur(cx)).collect();
        for e in [&self.ville, &self.code_postal, &self.rayon] {
            v.push(e.read(cx).value().to_string());
        }
        for e in [&self.taux, &self.relance, &self.minutes, &self.reponses] {
            v.push(e.read(cx).value().to_string());
        }
        v.push(self.modele.read(cx).value().to_string());
        v.push(Value::Object(self.modeles.clone()).to_string());
        for p in &self.par_type {
            v.push(p.champ.read(cx).value().to_string());
            v.push(Value::Object(p.valeurs.clone()).to_string());
        }
        v.push(self.photo.clone());
        v
    }

    /// Vrai si quelque chose a changé depuis l'ouverture (avertissement à la fermeture).
    pub fn modifie(&self, cx: &App) -> bool {
        self.instantane(cx) != self.initial
    }

    fn enregistrer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nom_vide = self
            .champs
            .iter()
            .find(|(k, _)| *k == "nom")
            .is_some_and(|(_, c)| c.valeur(cx).trim().is_empty());
        if self.premier && nom_vide {
            self.erreur = Some("Indique au moins ton nom (ou celui de ta structure).".into());
            cx.notify();
            return;
        }
        self.erreur = None;
        self.garder(cx);
        let mut moi = self.moi.clone();
        for (k, champ) in &self.champs {
            moi.insert((*k).into(), json!(champ.valeur(cx)));
        }
        moi.insert("modeles".into(), Value::Object(self.modeles.clone()));
        for p in &self.par_type {
            if let Some(o) = messages::objet_par_type(p.cle) {
                moi.insert(o.into(), Value::Object(p.valeurs.clone()));
            }
        }
        moi.insert("ville".into(), json!(self.ville.read(cx).value().trim()));
        moi.insert(
            "code_postal".into(),
            json!(self.code_postal.read(cx).value().trim()),
        );
        moi.insert(
            "rayon_km".into(),
            json!(search_core::carte::rayon_km(&self.rayon.read(cx).value())),
        );
        moi.insert("photo".into(), json!(self.photo));
        photo::nettoyer(&self.dossier, &self.photo);
        let lire = |e: &Entity<InputState>| e.read(cx).value().to_string();
        // B7 : 0 est une valeur valable pour la relance et les minutes « à saisir ».
        let taux = parse_float_js(&lire(&self.taux))
            .filter(|x| *x != 0.0 && x.is_finite())
            .unwrap_or(1.08);
        let mut patch = Map::new();
        patch.insert("moi".into(), Value::Object(moi));
        patch.insert("taux".into(), json!(taux));
        patch.insert(
            "relance_jours".into(),
            json!(parse_int_js(&lire(&self.relance)).unwrap_or(3)),
        );
        patch.insert(
            "saisir_minutes".into(),
            json!(parse_int_js(&lire(&self.minutes)).unwrap_or(60)),
        );
        patch.insert(
            "saisir_reponses".into(),
            json!(parse_int_js(&lire(&self.reponses)).unwrap_or(3)),
        );
        let premier = self.premier;
        if premier {
            patch.insert(PROFIL_A_CREER.into(), json!(false));
            self.premier = false;
        }
        // Enregistré : plus rien de « modifié » à garder comme brouillon.
        self.initial = self.instantane(cx);
        let retour = self.retour.clone();
        let racine = self.racine.clone();
        // Après ce tour : ouvrir la fiche relit la fenêtre courante (Mon profil).
        window.defer(cx, move |window, cx| {
            let _ = racine.update(cx, |r, cx| {
                r.modifier_config(patch, window, cx);
                r.oublier_brouillon_profil();
                match retour {
                    // Premier lancement : didacticiel, puis installation de l'extension.
                    _ if premier => {
                        r.fermer_sans_question(window, cx);
                        r.ouvrir_didacticiel(true, window, cx);
                        r.lancer_transition(super::Transition::Profil, cx);
                    }
                    Some((id, liste)) => r.ouvrir_fiche(id, liste, window, cx),
                    None => r.fermer_sans_question(window, cx),
                }
            });
        });
    }
}

impl Render for ProfilVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut champs: Vec<AnyElement> = Vec::new();
        for ((_, lab, _, _), (_, champ)) in CHAMPS.iter().zip(&self.champs) {
            champs.push(etiquette(*lab).into_any_element());
            champs.push(champ.element());
        }
        let num = |lab: &'static str, e: &Entity<InputState>| {
            div().child(etiquette(lab)).child(Input::new(e))
        };
        let _ = &self.types;
        let par_type: Vec<AnyElement> = PAR_TYPE
            .iter()
            .zip(&self.par_type)
            .flat_map(|((_, lab, _), p)| {
                [
                    etiquette(format!("{lab} — {}", self.cur)).into_any_element(),
                    Textarea::new(&p.champ).into_any_element(),
                ]
            })
            .collect();
        div()
            .child(self.render_entete())
            // Le type en tête : tout ce qui lui est propre se règle en dessous.
            .child(etiquette("Type de vidéo"))
            .child(div().w(px(260.)).child(Select::new(&self.type_)))
            .child(commun::ext("Compétences, projets, liens et modèle de message sont propres à ce type : les changer ne touche pas les autres types. Un type pas encore réglé reprend tes textes de départ."))
            .child(div().mt(px(12.)).child(self.render_photo(cx)))
            .children(champs)
            .children(par_type)
            .child(div().mt(px(18.)).child(commun::titre("Ma zone de prospection")))
            .child(commun::ext("Utilisée par la Carte pour trouver les commerces autour de toi (bars, garages, restaurants…). Rayon de 1 à 50 km. Tu peux aussi appuyer sur « Cibler » dans la Carte pour te localiser."))
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(div().flex_1().child(etiquette("Ville")).child(Input::new(&self.ville)))
                    .child(div().w(px(130.)).child(etiquette("Code postal")).child(Input::new(&self.code_postal)))
                    .child(div().w(px(110.)).child(etiquette("Rayon (km)")).child(Input::new(&self.rayon))),
            )
            .child(div().mt(px(18.)).child(commun::titre(format!("Modèle de message — {}", self.cur))))
            .child(commun::ext("Sans réglage, le modèle de sa famille est utilisé : mariage, créateur (gaming, YouTube…), pro (entreprise, événement…) ou créatif (clip, film…). Variables : {prenom} {projet} {projet_tu} {lieu} {nom} {metier} {competences} {projets} {liens} {tarif}"))
            .child(div().mt(px(8.)).child(Textarea::new(&self.modele)))
            .child(ia_boutons::barre(
                "profil",
                &self.ia,
                self.modele.clone(),
                |v: &mut Self| &mut v.ia,
                Self::demander_ia,
                Self::ouvrir_reglages_ia,
                cx,
            ))
            .child(
                div().flex().mt(px(12.)).child(
                    bouton("rst", "Modèle par défaut de ce type", Genre::Sobre).on_click(cx.listener(
                        |t, _, w, cx| {
                            t.modeles.remove(&t.cur);
                            let m = t.modele_de_base();
                            t.modele.update(cx, |s, cx| s.set_value(m, w, cx));
                        },
                    )),
                ),
            )
            .child(div().mt(px(18.)).child(commun::titre("Réglages")))
            .child(num("Taux de change : 1 € = … $ (convertit les prix écrits dans l'autre devise)", &self.taux))
            .child(num("Relance automatique : nombre de jours après un contact", &self.relance))
            .child(num("« À saisir » : annonces de moins de … minutes", &self.minutes))
            .child(num("… avec au plus … réponses", &self.reponses))
            .child(self.render_pied(cx))
    }
}

impl ProfilVue {
    /// Titre : « Mon profil », ou accueil du premier lancement.
    fn render_entete(&self) -> AnyElement {
        if !self.premier {
            return commun::titre("Mon profil").into_any_element();
        }
        div()
            .mb(px(14.))
            .child(commun::titre("Bienvenue dans Search Clients"))
            .child(commun::ext(
                "Avant de commencer, crée ton profil. Il sert à rédiger tes messages aux clients (ton nom, ton métier, tes projets, tes liens) et à la Carte pour chercher les commerces autour de toi. Seul ton nom est obligatoire : tu pourras tout compléter ou modifier plus tard dans Mon profil.",
            ))
            .into_any_element()
    }

    /// Boutons du bas : « Créer mon profil » au premier lancement, sinon Enregistrer, Vider, Fermer.
    fn render_pied(&self, cx: &mut Context<Self>) -> AnyElement {
        let erreur = self.erreur.clone().map(|e| {
            div()
                .mt(px(8.))
                .text_size(px(13.5))
                .text_color(crate::theme::c(crate::theme::C4))
                .child(e)
        });
        if self.premier {
            return div()
                .child(
                    div().flex().mt(px(16.)).child(
                        bouton("creer", "Créer mon profil", Genre::Vert)
                            .on_click(cx.listener(|t, _, w, cx| t.enregistrer(w, cx))),
                    ),
                )
                .children(erreur)
                .child(div().mt(px(8.)).child(commun::ext(
                    "Tout reste sur ton PC. Ensuite, Search t'aide à installer l'extension du navigateur.",
                )))
                .into_any_element();
        }
        div()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mt(px(12.))
                    .child(bouton("sv", "Enregistrer", Genre::Vert).on_click(cx.listener(|t, _, w, cx| t.enregistrer(w, cx))))
                    .child(bouton("vid", "Vider la liste des annonces", Genre::Danger).on_click(cx.listener(
                        |t, _, w, cx| {
                            let _ = t.racine.update(cx, |r, cx| {
                                r.confirmer(
                                    "Vider la liste",
                                    "Supprimer toutes les annonces et les noms enregistrés, et remettre l'activité à zéro ? Les annonces vidées ne reviendront pas par l'extension.".into(),
                                    w,
                                    cx,
                                    |r, w, cx| r.vider(w, cx),
                                );
                            });
                        },
                    )))
                    .child(bouton("fer", "Fermer", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                        // Après ce tour : la fermeture relit Mon profil (brouillon à garder).
                        let racine = t.racine.clone();
                        w.defer(cx, move |w, cx| {
                            let _ = racine.update(cx, |r, cx| r.fermer_fenetre(w, cx));
                        });
                    })))
                    .when(self.modifie(cx), |d| {
                        d.child(bouton("annul", "Annuler mes modifications", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                            let _ = t.racine.update(cx, |r, cx| {
                                r.oublier_brouillon_profil();
                                r.fermer_sans_question(w, cx);
                            });
                        })))
                    }),
            )
            .children(erreur)
            .child(div().mt(px(8.)).child(commun::ext(
                "Tout reste sur ton PC. Fermer garde ce que tu as saisi jusqu'à la fermeture de l'application ; « Enregistrer » l'applique. « Vider la liste » supprime aussi les noms d'auteurs enregistrés et remet l'activité à zéro ; les annonces vidées ne reviennent pas par l'extension. Une sauvegarde est faite juste avant.",
            )))
            .into_any_element()
    }
}

impl ProfilVue {
    /// Enregistre tout de suite la photo de profil (sans attendre « Enregistrer ») : elle ne doit
    /// jamais se perdre, même si Mon profil est fermé ou l'application quittée sans enregistrer.
    fn appliquer_photo(&mut self, nom: String, window: &mut Window, cx: &mut Context<Self>) {
        self.photo = nom.clone();
        self.moi.insert("photo".into(), json!(nom));
        if let Some(dernier) = self.initial.last_mut() {
            *dernier = nom.clone();
        }
        let Some(racine) = self.racine.upgrade() else {
            return;
        };
        let mut moi = racine.read(cx).etat.config().moi();
        moi.insert("photo".into(), json!(nom));
        let mut patch = Map::new();
        patch.insert("moi".into(), Value::Object(moi));
        let dossier = self.dossier.clone();
        window.defer(cx, move |window, cx| {
            racine.update(cx, |r, cx| r.modifier_config(patch, window, cx));
            photo::nettoyer(&dossier, &nom);
        });
        cx.notify();
    }

    /// « Choisir une photo… » : l'image est copiée dans le dossier des données et enregistrée
    /// aussitôt comme photo de profil.
    fn choisir_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chemins))) = rx.await else {
                return;
            };
            let Some(source) = chemins.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |t, window, cx| {
                match photo::importer(&t.dossier, &source) {
                    Ok(nom) => {
                        t.erreur_photo = None;
                        t.appliquer_photo(nom, window, cx);
                    }
                    Err(e) => t.erreur_photo = Some(format!("Photo non ajoutée : {e}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_photo(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nom = self
            .champs
            .first()
            .map(|(_, c)| c.valeur(cx))
            .unwrap_or_default();
        let actuelle = photo::chemin(&self.dossier, &self.photo);
        let a_photo = actuelle.is_some();
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .mt(px(6.))
            .mb(px(4.))
            .child(commun::avatar(actuelle, &commun::initiale(&nom), 72.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                bouton(
                                    "photo",
                                    if a_photo {
                                        "Changer de photo…"
                                    } else {
                                        "Choisir une photo…"
                                    },
                                    Genre::Sobre,
                                )
                                .on_click(cx.listener(|t, _, w, cx| t.choisir_photo(w, cx))),
                            )
                            .when(a_photo, |d| {
                                d.child(
                                    bouton("sans-photo", "Retirer la photo", Genre::Sobre)
                                        .on_click(cx.listener(|t, _, w, cx| {
                                            t.appliquer_photo(String::new(), w, cx);
                                        })),
                                )
                            }),
                    )
                    .child(match &self.erreur_photo {
                        Some(e) => div()
                            .text_size(px(13.5))
                            .text_color(crate::theme::c(crate::theme::ROUGE))
                            .child(e.clone()),
                        None => commun::ext(
                            "PNG, JPEG, WebP, GIF ou BMP, 15 Mo au plus. Elle reste sur ton PC.",
                        ),
                    }),
            )
    }
}

impl ProfilVue {
    /// Profil donné à l'IA : nom et métier, plus compétences, projets et liens du type affiché.
    fn profil_ia(&self, cx: &App) -> ia::Profil {
        let champ = |k: &str| {
            self.champs
                .iter()
                .find(|(c, _)| *c == k)
                .map(|(_, ch)| ch.valeur(cx))
                .unwrap_or_default()
        };
        let du_type = |k: &str| {
            self.par_type
                .iter()
                .find(|p| p.cle == k)
                .map(|p| p.champ.read(cx).value().to_string())
                .unwrap_or_default()
        };
        ia::Profil {
            nom: champ("nom"),
            metier: champ("metier"),
            competences: du_type("competences"),
            projets: du_type("projets"),
            liens: du_type("liens"),
        }
    }

    fn demander_ia(&mut self, action: ia::Action, window: &mut Window, cx: &mut Context<Self>) {
        let demande = ia::Demande {
            action,
            cible: ia::Cible::Modele,
            type_video: self.cur.clone(),
            texte: self.modele.read(cx).value().to_string(),
            profil: self.profil_ia(cx),
        };
        let cle = ia::moteur(&self.dossier);
        let champ = self.modele.clone();
        ia_boutons::lancer(
            self,
            |v: &mut Self| &mut v.ia,
            champ,
            cle,
            demande,
            window,
            cx,
        );
    }

    fn ouvrir_reglages_ia(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racine = self.racine.clone();
        window.defer(cx, move |w, cx| {
            let _ = racine.update(cx, |r, cx| r.ouvrir_ia(w, cx));
        });
    }
}
