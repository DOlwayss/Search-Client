//! Réception des annonces envoyées par l'extension : analyse en direct,
//! enregistrement, signal de vie, journal et compteurs.
//!
//! Port de `analyser`, `ajouter`, de la route `/api/extping` et des globales
//! `EXT`, `JOURNAL`, `DATA` (`Search_Clients_V1.py:80-90, 156-241, 672`).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::engine::lexique::{domaine_video, hors_demande};
use crate::engine::rules::{Regles, AUCUN_TYPE, SEUIL_SCORE};
use crate::engine::score::evaluer;
use crate::engine::tarifs::extraire_tarif;
use crate::engine::text::normaliser;
use crate::engine::url::{domaine_2_niveaux, nettoyer_url, nom_reseau};
use crate::models::config::Config;
use crate::py;
use crate::services::db::{horodatage, Base, Nouvelle, FORMAT_DATE};
use crate::Result;

/// Taille du journal des analyses (`deque(maxlen=80)`).
pub const TAILLE_JOURNAL: usize = 80;
/// Délai sans signal après lequel l'application s'arrête (`veille`, 180 s).
pub const DELAI_INACTIVITE: Duration = Duration::from_secs(180);

/// Moment présent : horloge monotone (délais) et heure locale (affichage).
#[derive(Debug, Clone, Copy)]
pub struct Maintenant {
    pub mono: Instant,
    pub local: NaiveDateTime,
}

impl Maintenant {
    pub fn now() -> Self {
        Self {
            mono: Instant::now(),
            local: chrono::Local::now().naive_local(),
        }
    }
}

/// Une ligne du journal des analyses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntreeJournal {
    pub t: String,
    pub verdict: &'static str,
    pub raison: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub score: i64,
    pub publie: String,
    pub texte: String,
}

/// État de l'extension (`EXT`).
#[derive(Debug, Clone, Default)]
pub struct Extension {
    /// Dernière analyse reçue.
    pub derniere_analyse: Option<Instant>,
    pub analysees: u64,
    pub pertinentes: u64,
    pub exclues: u64,
    pub envoyees: u64,
    /// Dernier signal de vie.
    pub ping: Option<Instant>,
    pub page: String,
    pub vus: i64,
    pub actif: bool,
    pub v: String,
}

/// Activité partagée entre le serveur et l'interface.
#[derive(Debug, Clone, Default)]
pub struct Activite {
    /// Change quand les annonces changent (`DATA["n"]`).
    pub n: u64,
    /// Change quand le journal change (`DATA["j"]`).
    pub j: u64,
    /// Plus récent d'abord.
    pub journal: VecDeque<EntreeJournal>,
    pub ext: Extension,
    /// Dernière requête MCP (Claude).
    pub mcp: Option<Instant>,
}

impl Activite {
    /// Signale un changement des annonces (liste à rafraîchir).
    pub fn annonces_changees(&mut self) {
        self.n += 1;
    }

    /// Port du test de `veille` : vrai si rien n'a donné signe de vie depuis 180 s.
    /// `fenetre` = dernier signe de la fenêtre (remplace `/api/ping`).
    pub fn inactive(&self, fenetre: Option<Instant>, now: Instant) -> bool {
        let ping = self.ext.ping.filter(|_| self.ext.actif);
        [fenetre, self.ext.derniere_analyse, ping, self.mcp]
            .into_iter()
            .flatten()
            .max()
            .is_some_and(|d| now.saturating_duration_since(d) > DELAI_INACTIVITE)
    }

    /// Vrai si l'extension est en marche et a donné signe de vie depuis moins de 180 s (D2).
    pub fn extension_en_marche(&self, now: Instant) -> bool {
        self.ext.actif
            && self
                .ext
                .ping
                .is_some_and(|p| now.saturating_duration_since(p) <= DELAI_INACTIVITE)
    }
}

/// Raison d'exclusion d'une offre d'emploi sans mot propre à la vidéo (voir `domaine_video`).
pub const HORS_VIDEO: &str = "offre d'emploi hors vidéo";

/// Version de l'extension livrée avec cette version de Search (`Extension_Navigateur/manifest.json`).
pub const VERSION_EXTENSION: &str = "3.9";

/// Vrai si la version `v` annoncée par l'extension est au moins [`VERSION_EXTENSION`].
/// Une version vide (extension trop ancienne pour l'annoncer) ou illisible n'est pas à jour.
pub fn extension_a_jour(v: &str) -> bool {
    let nums =
        |s: &str| -> Option<Vec<u32>> { s.split('.').map(|p| p.trim().parse().ok()).collect() };
    match (nums(v), nums(VERSION_EXTENSION)) {
        (Some(a), Some(b)) => a >= b,
        _ => false,
    }
}

/// Réponse de `/api/analyser`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Analyse {
    pub ok: bool,
    pub cfgv: u32,
    pub exclu: String,
    pub score: i64,
    pub pertinent: bool,
    #[serde(rename = "type")]
    pub type_: String,
    pub cle: bool,
    pub tarif: String,
    pub lieu: String,
}

/// Port de `analyser` : analyse un texte lu par l'extension pendant le défilement.
pub fn analyser(
    d: &Map<String, Value>,
    regles: &Regles,
    config: &Config,
    act: &mut Activite,
    now: Maintenant,
) -> Analyse {
    let texte = py::debut(&py::texte(d, "texte", ""), 4000);
    let n = normaliser(&texte);
    // Offre d'un site d'emploi (adresse envoyée depuis l'extension 3.5) : un mot propre à la vidéo
    // est exigé, sinon elle est exclue (étiquette rouge sur la carte, comme à l'enregistrement).
    let url = py::texte_ou_vide(d, "url");
    let exclu = if trop_ancienne(d, now.local) {
        TROP_ANCIENNE.to_string()
    } else if !url.is_empty() && !domaine_video(&source_de(&url, true), &n) {
        HORS_VIDEO.to_string()
    } else if let Some(r) = hors_demande(&n) {
        r.to_string()
    } else {
        regles.exclu(&n)
    };
    let type_ = regles.type_de(&n);
    let mut score = evaluer("", &texte, regles);
    let cle = regles.cle(&n);
    let valide = score >= SEUIL_SCORE;
    if valide && type_ != AUCUN_TYPE {
        score += 2; // un type de vidéo reconnu renforce la pertinence
    }
    let pertinent = exclu.is_empty() && cle && valide;
    let raison = if !exclu.is_empty() {
        format!("exclu : {exclu}")
    } else if valide && !cle {
        "aucun mot clé de ta liste (Mots_Clés)".to_string()
    } else if valide {
        String::new()
    } else {
        "pas une demande de client".to_string()
    };
    act.ext.derniere_analyse = Some(now.mono);
    act.ext.analysees += 1;
    act.ext.exclues += u64::from(!exclu.is_empty());
    act.ext.pertinentes += u64::from(pertinent);
    let verdict = if !exclu.is_empty() {
        "Exclue"
    } else if pertinent {
        "Pertinente"
    } else {
        "Ignorée"
    };
    act.journal.push_front(EntreeJournal {
        t: now.local.format("%H:%M:%S").to_string(),
        verdict,
        raison,
        type_: type_.clone(),
        score,
        publie: py::texte_ou_vide(d, "publie"),
        texte: py::debut(&texte, 110),
    });
    act.journal.truncate(TAILLE_JOURNAL);
    act.j += 1;
    let (devise, taux) = config.devtaux();
    Analyse {
        ok: true,
        cfgv: regles.cfgv,
        exclu,
        score,
        pertinent,
        type_,
        cle,
        tarif: extraire_tarif(&texte, devise, taux),
        lieu: regles.lieu_analyse(&n),
    }
}

/// Réponse de `/api/ajouter`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ajout {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nouveau: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclu: Option<String>,
}

/// Heure de publication lue sur la page, si elle est au format `AAAA-MM-JJ HH:MM` et valide.
fn date_publication(d: &Map<String, Value>) -> Option<String> {
    let s = py::texte_ou_vide(d, "publie");
    let b = s.as_bytes();
    let forme = b.len() == 16
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    if !forme {
        return None;
    }
    NaiveDateTime::parse_from_str(&s, FORMAT_DATE)
        .ok()
        .map(horodatage)
}

/// Âge maximal d'une publication trouvée par l'extension (ajout 2026-12-21, demande
/// utilisateur) : au-delà, l'offre n'est plus disponible.
pub const AGE_MAX_JOURS: i64 = 80;

/// Raison d'exclusion d'une publication plus ancienne que [`AGE_MAX_JOURS`].
pub const TROP_ANCIENNE: &str = "publiée il y a plus de 80 jours";

/// Vrai si la date de publication connue a plus de [`AGE_MAX_JOURS`] jours. Sans date lue,
/// la publication est gardée.
pub fn trop_ancienne(d: &Map<String, Value>, now: NaiveDateTime) -> bool {
    date_publication(d)
        .and_then(|p| NaiveDateTime::parse_from_str(&p, FORMAT_DATE).ok())
        .is_some_and(|p| (now - p).num_days() > AGE_MAX_JOURS)
}

/// Source d'une annonce : « Facebook (scan) », « X (manuel) », ou « Scan » / « Manuel ».
pub fn source_de(url: &str, scan: bool) -> String {
    let suffixe = if scan { "scan" } else { "manuel" };
    match nom_reseau(&domaine_2_niveaux(url)) {
        Some(nom) => format!("{nom} ({suffixe})"),
        None if scan => "Scan".into(),
        None => "Manuel".into(),
    }
}

/// Port de `ajouter` : enregistre une annonce envoyée par l'extension.
pub fn ajouter(
    d: &Map<String, Value>,
    base: &Base,
    regles: &Regles,
    act: &mut Activite,
    now: Maintenant,
) -> Result<Ajout> {
    let url = nettoyer_url(&py::texte(d, "url", ""));
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Ok(Ajout {
            ok: false,
            nouveau: None,
            exclu: None,
        });
    }
    let scan = d.get("mode").and_then(Value::as_str) == Some("scan");
    let source = source_de(&url, scan);
    let titre = py::texte(d, "titre", "");
    let texte = py::texte(d, "texte", "");
    // Un favori de la Carte est choisi par l'utilisateur : jamais exclu par les mots-clés.
    let favori = d.get("mode").and_then(Value::as_str) == Some("carte");
    let n = normaliser(&format!("{titre} {texte}"));
    let exclu = if favori {
        String::new()
    } else if scan && trop_ancienne(d, now.local) {
        // Trouvée par l'extension mais publiée il y a plus de 80 jours : plus disponible.
        TROP_ANCIENNE.to_string()
    } else if !domaine_video(&source, &n) {
        // Offre d'un site d'emploi sans mot propre à la vidéo : refusée ici aussi, quelle que
        // soit la version de l'extension (avant 3.5, l'analyse ne connaissait pas le site).
        HORS_VIDEO.to_string()
    } else if let Some(r) = hors_demande(&n).filter(|_| scan) {
        // Prestataire qui cherche des clients, ou autre métier : seulement pour ce que l'extension
        // trouve seule (un lien ajouté à la main est gardé).
        r.to_string()
    } else {
        regles.exclu(&n)
    };
    if !exclu.is_empty() {
        return Ok(Ajout {
            ok: true,
            nouveau: Some(false),
            exclu: Some(exclu),
        });
    }
    // Annonce vidée par l'utilisateur : renvoyée par l'extension, elle ne revient pas.
    if scan && base.est_ecartee(&url)? {
        return Ok(Ajout {
            ok: true,
            nouveau: Some(false),
            exclu: None,
        });
    }
    let publie = date_publication(d);
    let nouveau = base.inserer(&Nouvelle {
        url: url.clone(),
        source,
        titre: if titre.is_empty() { url.clone() } else { titre },
        extrait: texte,
        date_pub: publie.clone().unwrap_or_default(),
        score: py::entier_ou(d, "score", 10),
        trouve_le: horodatage(now.local),
        ..Nouvelle::default()
    })?;
    let auteur = py::debut(py::texte_ou_vide(d, "auteur").trim(), 80);
    let profil_brut = py::texte_ou_vide(d, "profil");
    let profil = if profil_brut.starts_with("http") {
        py::debut(&nettoyer_url(&profil_brut), 300)
    } else {
        String::new()
    };
    if !auteur.is_empty() || !profil.is_empty() {
        base.completer_auteur(&url, &auteur, &profil)?;
    }
    let mut change = false;
    if let Some(p) = &publie {
        change = base.completer_date_pub(&url, p)?;
    }
    if let Some(rep) = d
        .get("reponses")
        .filter(|v| !v.is_null())
        .and_then(|v| py::entier(Some(v)))
    {
        change = base.maj_reponses(&url, rep)? || change;
    }
    if nouveau || change {
        act.annonces_changees();
    }
    if nouveau && scan {
        act.ext.envoyees += 1;
    }
    Ok(Ajout {
        ok: true,
        nouveau: Some(nouveau),
        exclu: None,
    })
}

/// Réponse de `/api/extping`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ping {
    pub ok: bool,
    pub cfgv: u32,
}

/// Port de `/api/extping` : signal de vie de l'extension.
pub fn extping(
    d: &Map<String, Value>,
    regles: &Regles,
    act: &mut Activite,
    now: Maintenant,
) -> Ping {
    act.ext.ping = Some(now.mono);
    act.ext.page = py::debut(&py::texte(d, "page", ""), 40);
    act.ext.vus = py::entier_ou(d, "vus", 0);
    act.ext.actif = py::vrai(d.get("actif"));
    act.ext.v = py::debut(&py::texte(d, "v", ""), 10);
    Ping {
        ok: true,
        cfgv: regles.cfgv,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn m(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    fn now() -> Maintenant {
        let local =
            NaiveDateTime::parse_from_str("2026-12-16 14:05", FORMAT_DATE).unwrap_or_default();
        Maintenant {
            mono: Instant::now(),
            local,
        }
    }

    fn contexte() -> (Config, Regles, Activite) {
        let c = Config::default();
        let r = Regles::depuis(&c);
        (c, r, Activite::default())
    }

    #[test]
    fn analyse_pertinente_journalisee() {
        let (c, r, mut a) = contexte();
        let d = m(
            json!({"texte": "Je cherche un vidéaste pour mon mariage à Bordeaux, budget 800€", "publie": null}),
        );
        let res = analyser(&d, &r, &c, &mut a, now());
        assert!(res.pertinent && res.cle);
        assert_eq!(res.type_, "Mariage");
        assert_eq!(res.score, 13, "11 + 2 pour le type reconnu");
        assert_eq!(res.lieu, "Bordeaux");
        assert_eq!(res.tarif, "budget 800 €");
        assert_eq!((a.ext.analysees, a.ext.pertinentes, a.j), (1, 1, 1));
        let e = &a.journal[0];
        assert_eq!(
            (e.t.as_str(), e.verdict, e.publie.as_str()),
            ("14:05:00", "Pertinente", "")
        );
    }

    #[test]
    fn offres_d_emploi_hors_video_ecartees() {
        let (c, r, mut a) = contexte();
        let industriel = "Monteur industriel (H/F). Nous recherchons un monteur en tuyauterie pour notre client, montage de structures métalliques.";
        let video = "Monteur vidéo (H/F). Nous recherchons un monteur pour nos vidéos YouTube, montage sur Premiere Pro.";
        let ft = "https://candidat.francetravail.fr/offres/recherche/detail/9460556";
        let d = m(json!({"texte": industriel, "url": ft}));
        let res = analyser(&d, &r, &c, &mut a, now());
        assert!(!res.pertinent, "monteur industriel : hors du domaine");
        assert_eq!(
            res.exclu, HORS_VIDEO,
            "exclue : étiquette rouge sur la carte"
        );
        assert_eq!(a.journal[0].raison, format!("exclu : {HORS_VIDEO}"));
        let d = m(json!({"texte": video, "url": ft}));
        assert!(analyser(&d, &r, &c, &mut a, now()).pertinent);
        // Même texte ambigu sur X : règle d'origine inchangée.
        let d = m(json!({"texte": industriel, "url": "https://x.com/a/status/1"}));
        let x = analyser(&d, &r, &c, &mut a, now());
        let d = m(json!({"texte": industriel}));
        assert_eq!(x.pertinent, analyser(&d, &r, &c, &mut a, now()).pertinent);
    }

    #[test]
    fn version_de_l_extension() {
        let manifeste = include_str!("../../../../../Extension_Navigateur/manifest.json");
        assert!(
            manifeste.contains(&format!("\"version\": \"{VERSION_EXTENSION}\"")),
            "VERSION_EXTENSION doit suivre manifest.json"
        );
        assert!(extension_a_jour(VERSION_EXTENSION));
        assert!(extension_a_jour("3.10"));
        assert!(extension_a_jour("4.0"));
        assert!(!extension_a_jour("3.6"));
        assert!(!extension_a_jour(""));
        assert!(!extension_a_jour("abc"));
    }

    #[test]
    fn offre_hors_video_refusee_a_l_enregistrement() -> crate::Result<()> {
        let dir = tempfile::tempdir().map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let base = Base::ouvrir(&dir.path().join("veille.db"))?;
        let (_, r, mut a) = contexte();
        let industriel = m(json!({"mode": "scan",
            "url": "https://candidat.francetravail.fr/offres/recherche/detail/9649929",
            "titre": "Monteur industriel (H/F)", "texte": "Nous recherchons un monteur en brasage fort."}));
        let res = ajouter(&industriel, &base, &r, &mut a, now())?;
        assert_eq!(res.exclu.as_deref(), Some("offre d'emploi hors vidéo"));
        let video = m(json!({"mode": "scan",
            "url": "https://candidat.francetravail.fr/offres/recherche/detail/9017133",
            "titre": "Monteur vidéo & motion designer", "texte": "Nous recherchons un monteur vidéo."}));
        assert_eq!(
            ajouter(&video, &base, &r, &mut a, now())?.nouveau,
            Some(true)
        );
        // Ajout manuel (clic droit) : jamais filtré par le domaine.
        let mut manuel = industriel.clone();
        manuel.remove("mode");
        assert_eq!(
            ajouter(&manuel, &base, &r, &mut a, now())?.nouveau,
            Some(true)
        );
        Ok(())
    }

    /// Demande 2026-12-21 : une publication de plus de 80 jours n'est plus prise (offre passée).
    #[test]
    fn publication_de_plus_de_80_jours_ecartee() -> Result<()> {
        let (c, r, mut a) = contexte();
        let demande = "Je cherche un vidéaste pour mon mariage à Bordeaux, budget 800€";
        // now() = 2026-12-16 14:05 : 80 jours avant = 2026-09-27.
        for (publie, gardee) in [
            ("2026-09-27 14:05", true),
            ("2026-09-26 14:04", false),
            ("2023-09-09 14:03", false),
            ("", true),
        ] {
            let d = m(json!({"texte": demande, "publie": publie}));
            let res = analyser(&d, &r, &c, &mut a, now());
            assert_eq!(res.pertinent, gardee, "{publie}");
            assert_eq!(res.exclu.is_empty(), gardee, "{publie}");
            if !gardee {
                assert_eq!(res.exclu, TROP_ANCIENNE);
            }
        }
        // À l'enregistrement : refusée si trouvée par l'extension, gardée si ajoutée à la main.
        let b = Base::en_memoire()?;
        let mut d = m(json!({"url": "https://x.com/a/status/1", "mode": "scan",
            "titre": "Mariage", "texte": demande, "publie": "2026-01-02 10:00"}));
        let res = ajouter(&d, &b, &r, &mut a, now())?;
        assert_eq!(res.exclu.as_deref(), Some(TROP_ANCIENNE));
        d.remove("mode");
        assert_eq!(ajouter(&d, &b, &r, &mut a, now())?.nouveau, Some(true));
        Ok(())
    }

    #[test]
    fn analyse_non_demande_et_journal_borne() {
        let (c, r, mut a) = contexte();
        let d = m(json!({"texte": "Superbe coucher de soleil"}));
        for _ in 0..(TAILLE_JOURNAL + 5) {
            let res = analyser(&d, &r, &c, &mut a, now());
            assert!(!res.pertinent);
        }
        assert_eq!(a.journal.len(), TAILLE_JOURNAL);
        assert_eq!(a.journal[0].raison, "pas une demande de client");
        assert_eq!(a.journal[0].verdict, "Ignorée");
    }

    #[test]
    fn ajout_complet_puis_mise_a_jour() -> Result<()> {
        let (_, r, mut a) = contexte();
        let b = Base::en_memoire()?;
        let d = m(
            json!({"url": "https://www.facebook.com/groups/1/posts/2?__cft__=x&utm_source=y", "mode": "scan",
                         "titre": "", "texte": "Je cherche un monteur", "publie": "2026-12-16 13:00",
                         "auteur": "  Marie Dupont ", "profil": "https://facebook.com/marie?fbclid=z", "reponses": "2"}),
        );
        let res = ajouter(&d, &b, &r, &mut a, now())?;
        assert_eq!(
            res,
            Ajout {
                ok: true,
                nouveau: Some(true),
                exclu: None
            }
        );
        let l = b.ligne(1)?.unwrap_or_default();
        assert_eq!(l.url, "https://www.facebook.com/groups/1/posts/2");
        assert_eq!(l.source, "Facebook (scan)");
        assert_eq!(l.titre, l.url, "titre vide remplacé par l'URL");
        assert_eq!(
            (l.date_pub.as_str(), l.trouve_le.as_str()),
            ("2026-12-16 13:00", "2026-12-16 14:05")
        );
        assert_eq!(
            (l.auteur.as_str(), l.profil.as_str(), l.reponses),
            ("Marie Dupont", "https://facebook.com/marie", Some(2))
        );
        assert_eq!((a.n, a.ext.envoyees), (1, 1));

        let maj = m(
            json!({"url": "https://www.facebook.com/groups/1/posts/2", "reponses": 5, "mode": "manuel"}),
        );
        assert_eq!(ajouter(&maj, &b, &r, &mut a, now())?.nouveau, Some(false));
        assert_eq!(a.n, 2, "nombre de réponses modifié");
        assert_eq!(ajouter(&maj, &b, &r, &mut a, now())?.nouveau, Some(false));
        assert_eq!(a.n, 2, "rien de changé");
        Ok(())
    }

    #[test]
    fn ajout_refuse_ou_exclu() -> Result<()> {
        let (_, r, mut a) = contexte();
        let b = Base::en_memoire()?;
        assert!(
            !ajouter(
                &m(json!({"url": "javascript:alert(1)"})),
                &b,
                &r,
                &mut a,
                now()
            )?
            .ok
        );
        let mot = Config::default()
            .textes("mots_exclus")
            .first()
            .cloned()
            .unwrap_or_default();
        let d = m(json!({"url": "https://x.com/a/status/1", "texte": format!("annonce {mot}")}));
        let res = ajouter(&d, &b, &r, &mut a, now())?;
        assert_eq!(res.exclu.as_deref(), Some(mot.as_str()));
        assert_eq!(b.compter()?, 0);
        Ok(())
    }

    #[test]
    fn sources_et_dates() {
        assert_eq!(
            source_de("https://mobile.twitter.com/a", false),
            "X (manuel)"
        );
        assert_eq!(source_de("https://exemple.fr/a", true), "Scan");
        assert_eq!(source_de("https://exemple.fr/a", false), "Manuel");
        assert_eq!(
            date_publication(&m(json!({"publie": "2026-13-01 10:00"}))),
            None
        );
        assert_eq!(
            date_publication(&m(json!({"publie": "2026-12-01T10:00"}))),
            None
        );
        assert_eq!(
            date_publication(&m(json!({"publie": "2026-12-01 10:00"}))).as_deref(),
            Some("2026-12-01 10:00")
        );
    }

    #[test]
    fn ping_et_inactivite() {
        let (_, r, mut a) = contexte();
        let t0 = now();
        let p = extping(
            &m(json!({"page": "facebook", "vus": "12", "actif": true, "v": "3.1"})),
            &r,
            &mut a,
            t0,
        );
        assert!(p.ok);
        assert_eq!(
            (a.ext.vus, a.ext.actif, a.ext.v.as_str()),
            (12, true, "3.1")
        );
        assert!(a.extension_en_marche(t0.mono));
        let plus_tard = t0.mono + DELAI_INACTIVITE + Duration::from_secs(1);
        assert!(a.inactive(None, plus_tard));
        assert!(
            !a.inactive(Some(plus_tard), plus_tard),
            "la fenêtre est encore là"
        );
        assert!(
            !Activite::default().inactive(None, plus_tard),
            "aucun signal reçu : pas d'arrêt"
        );
    }
}
