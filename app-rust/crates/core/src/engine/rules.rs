//! Règles dérivées de la configuration (types, exclusions, mots-clés, lieux, réseaux).
//!
//! Port de `regles`, `cfg_collecte`, `_cle_n`, `_exclu_n`, `_type_n`, `actif`
//! et `_sig_conf` (`Search_Clients_V1.py:134-303`). En Python ces règles
//! modifient des listes globales du noyau (`core.MOTS_DEMANDE`…) ; ici elles
//! forment une valeur immuable, recalculée quand la signature change.
//!
//! Corrections validées (D3, option A) :
//! - B5 : le filtre Réseaux s'applique aussi aux annonces de l'extension
//!   (`"X (scan)"` n'est plus toujours actif) ;
//! - B6 : un lieu n'est reconnu que comme mot entier (« Agen » n'est plus
//!   trouvé dans « agence »), et le lieu affiché ne vient que des régions actives.

use std::collections::HashMap;

use fancy_regex::Regex;

use super::lexique::{MOTS_DEMANDE, MOTS_EVENT};
use super::text::{a_mot, contient_mot_entier, normaliser};
use crate::models::config::Config;

/// Seuil de score d'une demande valable (`cfg_collecte`, codé en dur en Python).
pub const SEUIL_SCORE: i64 = 3;

/// Type affiché quand aucun n'est reconnu.
pub const AUCUN_TYPE: &str = "—";

/// Clés de la configuration qui influencent l'analyse (`_sig_conf`).
const CLES_SIGNATURE: [&str; 11] = [
    "types",
    "types_mots",
    "types_actifs",
    "mots",
    "mots_exclus",
    "exclusions_actives",
    "regions",
    "regions_actives",
    "reseaux_actifs",
    "devise",
    "taux",
];

/// Signature de la configuration : change dès qu'une règle d'analyse change.
pub fn signature(config: &Config) -> String {
    let valeurs: Vec<serde_json::Value> = CLES_SIGNATURE
        .iter()
        .map(|k| config.valeur(k).cloned().unwrap_or(serde_json::Value::Null))
        .collect();
    serde_json::Value::Array(valeurs).to_string()
}

/// Hachage FNV-1a 32 bits, stable d'un lancement à l'autre.
fn fnv1a32(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// `(?<![a-z0-9])(m1|m2…)[sx]?(?![a-z0-9])`, mots les plus longs d'abord
/// (`motif`, `Search_Clients_V1.py:264`). `None` si la liste est vide.
fn motif_mot_entier<S: AsRef<str>>(mots: &[S]) -> Option<Regex> {
    let mut normalises: Vec<String> = mots
        .iter()
        .map(|m| m.as_ref())
        .filter(|m| !m.trim().is_empty())
        .map(|m| normaliser(m).trim().to_string())
        .collect();
    normalises.sort();
    normalises.dedup();
    // Python : sorted(set, key=len, reverse=True) — l'ordre entre mots de même
    // longueur n'influence pas le résultat (aucun n'est préfixe d'un autre de même longueur).
    normalises.sort_by_key(|m| std::cmp::Reverse(m.chars().count()));
    if normalises.is_empty() {
        return None;
    }
    let alternatives: Vec<String> = normalises
        .iter()
        .map(|m| fancy_regex::escape(m).into_owned())
        .collect();
    let source = format!(
        r"(?<![a-z0-9])({})[sx]?(?![a-z0-9])",
        alternatives.join("|")
    );
    match Regex::new(&source) {
        Ok(rx) => Some(rx),
        Err(erreur) => {
            tracing::error!(%erreur, "motif de mots invalide");
            None
        }
    }
}

/// Règles d'analyse précalculées pour une configuration donnée.
#[derive(Debug)]
pub struct Regles {
    signature: String,
    /// Valeur renvoyée à l'extension (`cfgv`) : change quand la configuration d'analyse change.
    pub cfgv: u32,
    types: Vec<(String, Option<Regex>)>,
    exclu_rx: Option<Regex>,
    exclu_orig: HashMap<String, String>,
    cles: Vec<String>,
    reseaux_actifs: Vec<String>,
    /// `core.MOTS_DEMANDE` après `cfg_collecte` : base + mots-clés utilisateur.
    pub mots_demande: Vec<String>,
    /// `core.MOTS_EVENT` après `cfg_collecte` : base + types actifs et leurs mots.
    pub mots_event: Vec<String>,
    /// Lieux du score (`cfg_collecte` : villes actives + régions actives hors Perso + villes Perso).
    pub lieux_score: Vec<String>,
    /// Lieux affichés `(nom, normalisé)` — B6 : régions actives seulement.
    lieux_affiches: Vec<(String, String)>,
    /// Toutes les villes et régions (hors Perso), pour remettre les majuscules dans les résumés.
    pub lieux_resume: Vec<String>,
    /// `\b<lieu>\b` insensible à la casse, dans l'ordre de `lieux_resume`.
    lieux_resume_rx: Vec<(Regex, String)>,
}

impl Regles {
    pub fn depuis(config: &Config) -> Self {
        let signature = signature(config);
        let cfgv = fnv1a32(&signature);
        let regions = config.regions();
        let actives = config.textes("regions_actives");
        let types_actifs = config.textes("types_actifs");

        let types = config
            .textes("types")
            .into_iter()
            .map(|t| {
                let mut mots = vec![t.clone()];
                mots.extend(config.mots_du_type(&t));
                let rx = motif_mot_entier(&mots);
                (t, rx)
            })
            .collect();

        let exclus = config.textes("mots_exclus");
        let exclu_rx = if config.booleen("exclusions_actives") {
            motif_mot_entier(&exclus)
        } else {
            None
        };
        let exclu_orig = exclus
            .iter()
            .map(|m| (normaliser(m).trim().to_string(), m.clone()))
            .collect();

        let cles = config
            .textes("mots")
            .iter()
            .filter(|m| !m.trim().is_empty())
            .map(|m| normaliser(m).trim().to_string())
            .collect();

        let mut mots_demande: Vec<String> = MOTS_DEMANDE.iter().map(|m| (*m).to_string()).collect();
        mots_demande.extend(config.textes("mots").iter().map(|m| normaliser(m)));
        let mut mots_event: Vec<String> = MOTS_EVENT.iter().map(|m| (*m).to_string()).collect();
        for t in &types_actifs {
            mots_event.push(normaliser(t));
            mots_event.extend(config.mots_du_type(t).iter().map(|m| normaliser(m)));
        }

        let villes_de = |nom: &str| {
            regions
                .iter()
                .find(|(r, _)| r == nom)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let villes_actives: Vec<String> = actives.iter().flat_map(|r| villes_de(r)).collect();
        let mut lieux_score = villes_actives.clone();
        lieux_score.extend(actives.iter().filter(|r| r.as_str() != "Perso").cloned());
        lieux_score.extend(villes_de("Perso"));

        let mut lieux_actifs = villes_actives;
        lieux_actifs.extend(actives.iter().filter(|r| r.as_str() != "Perso").cloned());
        let lieux_affiches = lieux_actifs
            .into_iter()
            .map(|x| {
                let n = normaliser(&x);
                (x, n)
            })
            .collect();

        let mut lieux_resume: Vec<String> = regions.iter().flat_map(|(_, v)| v.clone()).collect();
        lieux_resume.extend(
            regions
                .iter()
                .filter(|(r, _)| r != "Perso")
                .map(|(r, _)| r.clone()),
        );
        let lieux_resume_rx = lieux_resume
            .iter()
            .filter(|l| !l.is_empty())
            .filter_map(|l| {
                let source = format!(r"(?i)\b{}\b", fancy_regex::escape(l));
                Regex::new(&source).ok().map(|rx| (rx, l.clone()))
            })
            .collect();

        Self {
            signature,
            cfgv,
            types,
            exclu_rx,
            exclu_orig,
            cles,
            reseaux_actifs: config.textes("reseaux_actifs"),
            mots_demande,
            mots_event,
            lieux_score,
            lieux_affiches,
            lieux_resume,
            lieux_resume_rx,
        }
    }

    /// Remet la majuscule d'origine aux villes et régions connues, dans l'ordre
    /// (`re.sub(r"\b" + re.escape(lieu) + r"\b", lieu, res, flags=re.I)`, `veille_clients.py:404`).
    pub fn remettre_majuscules_lieux(&self, texte: &str) -> String {
        self.lieux_resume_rx
            .iter()
            .fold(texte.to_string(), |acc, (rx, lieu)| {
                rx.replace_all(&acc, |_: &fancy_regex::Captures| lieu.clone())
                    .into_owned()
            })
    }

    /// Signature de la configuration d'analyse (`_sig_conf`), clé des caches.
    pub fn signature(&self) -> &str {
        &self.signature
    }

    /// Vrai si ces règles correspondent encore à `config`.
    pub fn a_jour(&self, config: &Config) -> bool {
        self.signature == signature(config)
    }

    /// Port de `_cle_n` : un mot-clé prioritaire est présent (liste vide : tout passe).
    pub fn cle(&self, n: &str) -> bool {
        self.cles.is_empty() || a_mot(n, &self.cles)
    }

    /// Port de `_exclu_n` : premier mot exclu trouvé (expression d'origine), sinon "".
    pub fn exclu(&self, n: &str) -> String {
        let Some(rx) = &self.exclu_rx else {
            return String::new();
        };
        match rx.captures(n) {
            Ok(Some(c)) => c.get(1).map_or_else(String::new, |m| {
                let trouve = m.as_str();
                self.exclu_orig
                    .get(trouve)
                    .cloned()
                    .unwrap_or_else(|| trouve.to_string())
            }),
            Ok(None) => String::new(),
            Err(erreur) => {
                tracing::warn!(%erreur, "recherche d'exclusion interrompue");
                String::new()
            }
        }
    }

    /// Port de `_type_n` : le type dont on trouve le plus de mots distincts
    /// (YouTube compte 0,5 de moins), puis la plus grande longueur cumulée.
    pub fn type_de(&self, n: &str) -> String {
        let mut meilleur = AUCUN_TYPE.to_string();
        // (2 × nombre de mots − pénalité YouTube, longueur cumulée) : entiers, comparaison exacte.
        let mut best = (0_i64, 0_usize);
        for (t, rx) in &self.types {
            let Some(rx) = rx else { continue };
            let mut trouves: Vec<&str> = rx
                .captures_iter(n)
                .filter_map(|c| c.ok().and_then(|c| c.get(1)).map(|m| m.as_str()))
                .collect();
            trouves.sort_unstable();
            trouves.dedup();
            if trouves.is_empty() {
                continue;
            }
            let nb = i64::try_from(trouves.len()).unwrap_or(i64::MAX / 4);
            let cle = (
                2 * nb - i64::from(t == "YouTube"),
                trouves.iter().map(|x| x.chars().count()).sum::<usize>(),
            );
            if cle > best {
                meilleur = t.clone();
                best = cle;
            }
        }
        meilleur
    }

    /// Lieu affiché (B6 : mot entier, régions actives), sinon `—`.
    pub fn lieu(&self, n: &str) -> String {
        self.lieux_affiches
            .iter()
            .find(|(_, xn)| contient_mot_entier(n, xn))
            .map_or_else(|| AUCUN_TYPE.to_string(), |(x, _)| x.clone())
    }

    /// Lieu renvoyé à l'extension par `analyser` (lieux du score, mot entier — B6).
    pub fn lieu_analyse(&self, n: &str) -> String {
        self.lieux_score
            .iter()
            .find(|x| contient_mot_entier(n, &normaliser(x)))
            .cloned()
            .unwrap_or_else(|| AUCUN_TYPE.to_string())
    }

    /// Vrai si un lieu du score apparaît (mot entier, B6) — bonus de `evaluer`.
    pub fn a_un_lieu(&self, n: &str) -> bool {
        self.lieux_score
            .iter()
            .any(|x| contient_mot_entier(n, &normaliser(x)))
    }

    /// Port de `actif` (`Search_Clients_V1.py:134`), B5 corrigé : `"Manuel"` et
    /// `"Scan"` (site non reconnu) restent toujours actifs ; les autres sources
    /// et réseaux ne le sont que si leur réseau est coché.
    pub fn actif(&self, nom: &str) -> bool {
        matches!(nom, "Manuel" | "Scan")
            || self
                .reseaux_actifs
                .iter()
                .any(|t| nom == t || nom.starts_with(&format!("{t} ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map, Value};

    fn config(patch: Value) -> Config {
        let mut c = Config::default();
        let m = match patch {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        assert!(c.appliquer(m).is_ok());
        c
    }

    #[test]
    fn cfgv_stable_et_sensible() {
        let a = Regles::depuis(&Config::default());
        let b = Regles::depuis(&Config::default());
        assert_eq!(a.cfgv, b.cfgv);
        let c = Regles::depuis(&config(json!({"mots": ["urgent"]})));
        assert_ne!(a.cfgv, c.cfgv);
        // une clé hors signature ne change pas cfgv
        let d = Regles::depuis(&config(json!({"son": false})));
        assert_eq!(a.cfgv, d.cfgv);
        assert!(a.a_jour(&Config::default()));
    }

    #[test]
    fn exclusions_mot_entier_et_pluriel() {
        let r = Regles::depuis(&Config::default());
        assert_eq!(r.exclu(&normaliser("Projet free, merci")), "free");
        assert_eq!(r.exclu(&normaliser("Je suis freelance")), "");
        assert_eq!(r.exclu(&normaliser("C'est GRATUIT")), "gratuit");
        assert_eq!(
            r.exclu(&normaliser("mission sans rémunération")),
            "sans rémunération",
            "expression d'origine"
        );
        assert_eq!(
            r.exclu(&normaliser("les gratuits")),
            "gratuit",
            "[sx]? accepte le pluriel"
        );
    }

    #[test]
    fn exclusions_desactivees() {
        let r = Regles::depuis(&config(json!({"exclusions_actives": false})));
        assert_eq!(r.exclu("free"), "");
    }

    #[test]
    fn type_le_plus_de_mots() {
        let r = Regles::depuis(&Config::default());
        assert_eq!(
            r.type_de(&normaliser("Cherche vidéaste pour notre mariage")),
            "Mariage"
        );
        assert_eq!(
            r.type_de(&normaliser("montage gameplay minecraft pour youtube")),
            "Gaming"
        );
        assert_eq!(
            r.type_de(&normaliser("vidéo pour ma chaîne YouTube")),
            "YouTube"
        );
        assert_eq!(r.type_de(&normaliser("rien à voir")), AUCUN_TYPE);
        // mots entiers : « filmer » ne déclenche pas Film
        assert_eq!(r.type_de(&normaliser("filmer")), AUCUN_TYPE);
        assert_eq!(r.type_de(&normaliser("des films")), "Film");
    }

    #[test]
    fn youtube_perd_a_egalite() {
        // 1 mot YouTube (1 - 0,5) contre 1 mot Clip (1) : Clip l'emporte
        let r = Regles::depuis(&Config::default());
        assert_eq!(r.type_de(&normaliser("clip youtube")), "Clip");
    }

    #[test]
    fn mots_cles_prioritaires() {
        let r = Regles::depuis(&Config::default());
        assert!(r.cle(&normaliser("Je cherche un vidéaste")));
        assert!(!r.cle(&normaliser("Super vidéo")));
        let vide = Regles::depuis(&config(json!({"mots": []})));
        assert!(vide.cle("n'importe quoi"));
    }

    #[test]
    fn listes_du_noyau_enrichies() {
        let r = Regles::depuis(&config(
            json!({"mots": ["Urgent"], "types_actifs": ["Clip"]}),
        ));
        assert!(r.mots_demande.contains(&"urgent".to_string()));
        assert!(r.mots_event.contains(&"clip".to_string()));
        assert!(r.mots_event.contains(&"rappeur".to_string()));
        assert!(!r.mots_event.contains(&"wedding".to_string()) || MOTS_EVENT.contains(&"wedding"));
    }

    #[test]
    fn lieux_score_comme_cfg_collecte() {
        let r = Regles::depuis(&config(json!({
            "regions_actives": ["Landes"],
            "regions": {"Landes": ["Dax"], "Perso": ["Biarritz"]}
        })));
        assert_eq!(
            r.lieux_score,
            vec!["Dax", "Landes", "Biarritz"],
            "villes Perso toujours incluses"
        );
    }

    #[test]
    fn lieu_mot_entier_b6() {
        let r = Regles::depuis(&config(json!({"regions_actives": ["Lot-et-Garonne"]})));
        assert_eq!(r.lieu(&normaliser("notre agence cherche")), AUCUN_TYPE);
        assert_eq!(r.lieu(&normaliser("mariage à Agen")), "Agen");
        // région inactive : non affichée (B6)
        assert_eq!(r.lieu(&normaliser("à Bordeaux")), AUCUN_TYPE);
        assert!(!r.a_un_lieu(&normaliser("agenda")));
    }

    #[test]
    fn filtre_reseau_b5() {
        let r = Regles::depuis(&config(json!({"reseaux_actifs": ["Facebook", "Google"]})));
        assert!(r.actif("Facebook (scan)"));
        assert!(!r.actif("X (scan)"), "B5 : X décoché masque les annonces X");
        assert!(!r.actif("Instagram (manuel)"));
        assert!(r.actif("Manuel"));
        assert!(r.actif("Scan"));
        assert!(r.actif("Facebook – groupes"));
        assert!(r.actif("Google (dernier mois)"));
        assert!(!r.actif("X (Twitter)"));
    }
}
