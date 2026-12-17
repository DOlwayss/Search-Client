//! Sauvegardes JSON (configuration + annonces).
//!
//! Port de `contenu_sauvegarde`, `ecrire_sauvegarde`, `liste_sauvegardes`,
//! `appliquer_sauvegarde`, `/api/restaurer`, `/api/export`
//! (`Search_Clients_V1.py:316-375, 600, 645`). Format inchangé : les
//! sauvegardes de l'ancienne application se restaurent, et l'inverse.
//!
//! Changements : le suivi (`note`, `rappel`, `contacte_le`) est inclus et
//! restauré (D1) ; écriture atomique ; restauration en une transaction, la
//! configuration n'étant remplacée qu'après l'ajout des annonces (B3).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Local, NaiveDateTime};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::models::config::{completer, Config};
use crate::py;
use crate::services::db::{Ligne, Nouvelle};
use crate::services::etat::{verrou, Etat};
use crate::services::ingest::Maintenant;
use crate::{CoreError, Result};

/// Marque d'une sauvegarde Search (`"app"`).
pub const APP: &str = "Search_Clients";
/// Dossier des sauvegardes, dans le dossier de données (D4).
pub const DOSSIER: &str = "Sauvegardes";
/// Fichier du dossier des données qui retient le dossier des sauvegardes choisi.
pub const FICHIER_EMPLACEMENT: &str = "dossier_sauvegardes.txt";
/// Préfixes des noms de fichiers.
pub const PREFIXE: &str = "Search";
pub const PREFIXE_AVANT_RESTAURATION: &str = "avant_restauration";
pub const PREFIXE_AVANT_VIDER: &str = "avant_vider";
pub const PREFIXE_AVANT_REINITIALISER: &str = "avant_remise_a_zero";
/// Nombre de sauvegardes listées.
pub const NB_LISTEES: usize = 40;

const MSG_PAS_SAUVEGARDE: &str = "Ce fichier n'est pas une sauvegarde Search.";
const MSG_INTROUVABLE: &str = "Sauvegarde introuvable.";
const MSG_ILLISIBLE: &str = "Fichier illisible.";

/// Sauvegarde écrite (`ecrire_sauvegarde`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InfoSauvegarde {
    pub ok: bool,
    pub nom: String,
    pub chemin: String,
    pub annonces: usize,
    pub taille: u64,
}

/// Sauvegarde présente dans le dossier (`liste_sauvegardes`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fichier {
    pub nom: String,
    pub taille: u64,
    pub date: String,
}

/// Résultat d'une restauration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Restauration {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annonces_ajoutees: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erreur: Option<String>,
}

impl Restauration {
    fn erreur(msg: &str) -> Self {
        Self {
            ok: false,
            annonces_ajoutees: None,
            erreur: Some(msg.to_string()),
        }
    }
}

fn annonce_json(l: Ligne) -> Value {
    let mut m = Map::new();
    m.insert("url".into(), l.url.into());
    m.insert("source".into(), l.source.into());
    m.insert("titre".into(), l.titre.into());
    m.insert("extrait".into(), l.extrait.into());
    m.insert("date_pub".into(), l.date_pub.into());
    m.insert("score".into(), l.score.into());
    m.insert("statut".into(), l.statut.into());
    m.insert("trouve_le".into(), l.trouve_le.into());
    m.insert(
        "reponses".into(),
        l.reponses.map_or(Value::Null, Value::from),
    );
    m.insert("auteur".into(), l.auteur.into());
    m.insert("profil".into(), l.profil.into());
    m.insert("note".into(), l.note.into());
    m.insert("rappel".into(), l.rappel.into());
    m.insert("contacte_le".into(), l.contacte_le.into());
    Value::Object(m)
}

/// Port de `contenu_sauvegarde`.
pub fn contenu(config: &Config, annonces: Option<Vec<Ligne>>, maintenant: NaiveDateTime) -> Value {
    let mut m = Map::new();
    m.insert("app".into(), APP.into());
    m.insert("version".into(), env!("CARGO_PKG_VERSION").into());
    m.insert(
        "date".into(),
        maintenant.format("%Y-%m-%d %H:%M:%S").to_string().into(),
    );
    m.insert("config".into(), Value::Object(config.as_map().clone()));
    if let Some(a) = annonces {
        m.insert(
            "annonces".into(),
            Value::Array(a.into_iter().map(annonce_json).collect()),
        );
    }
    Value::Object(m)
}

/// `json.dump(..., ensure_ascii=False, indent=1)`.
pub fn serialiser(v: &Value) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, fmt);
    serde::Serialize::serialize(v, &mut ser)?;
    Ok(out)
}

/// Nom proposé pour l'export (`Search_sauvegarde_AAAA-MM-JJ_HHhMM.json`).
pub fn nom_export(maintenant: NaiveDateTime) -> String {
    format!(
        "Search_sauvegarde_{}.json",
        maintenant.format("%Y-%m-%d_%Hh%M")
    )
}

/// Écriture atomique : fichier temporaire puis renommage.
fn ecrire_atomique(chemin: &Path, octets: &[u8]) -> Result<()> {
    let tmp = chemin.with_extension("json.tmp");
    std::fs::write(&tmp, octets).map_err(|e| CoreError::fichier(&tmp, e))?;
    std::fs::rename(&tmp, chemin).map_err(|e| CoreError::fichier(chemin, e))
}

/// `re.fullmatch(r"[A-Za-z0-9_\-.]+\.json", nom)` : pas de chemin, pas de « .. » hors du dossier.
fn nom_valide(nom: &str) -> bool {
    nom.len() > 5
        && nom.ends_with(".json")
        && nom
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

/// Port de `liste_sauvegardes` : les 40 plus récentes d'abord.
pub fn lister(dossier: &Path) -> Vec<Fichier> {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut fichiers: Vec<(SystemTime, Fichier)> = entrees
        .flatten()
        .filter_map(|e| {
            let nom = e.file_name().to_str()?.to_string();
            let meta = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            if !nom.ends_with(".json") {
                return None;
            }
            let modif = meta.modified().ok()?;
            let date = DateTime::<Local>::from(modif)
                .format("%Y-%m-%d %H:%M")
                .to_string();
            Some((
                modif,
                Fichier {
                    nom,
                    taille: meta.len(),
                    date,
                },
            ))
        })
        .collect();
    fichiers.sort_by_key(|f| std::cmp::Reverse(f.0));
    fichiers
        .into_iter()
        .take(NB_LISTEES)
        .map(|(_, f)| f)
        .collect()
}

/// Annonce d'une sauvegarde à réinsérer, ou `None` si elle n'a pas d'URL http.
fn annonce_restauree(a: &Value) -> Option<Nouvelle> {
    let a = a.as_object()?;
    let url = py::texte(a, "url", "");
    if !url.starts_with("http") {
        return None;
    }
    let t = |cle: &str| match a.get(cle) {
        None | Some(Value::Null) => String::new(),
        Some(_) => py::texte(a, cle, ""),
    };
    Some(Nouvelle {
        url,
        source: t("source"),
        titre: t("titre"),
        extrait: t("extrait"),
        date_pub: t("date_pub"),
        score: py::entier_ou(a, "score", 0),
        statut: py::texte_ou_vide(a, "statut"),
        trouve_le: t("trouve_le"),
        reponses: a
            .get("reponses")
            .filter(|v| !v.is_null())
            .and_then(|v| py::entier(Some(v))),
        auteur: t("auteur"),
        profil: t("profil"),
        note: t("note"),
        rappel: t("rappel"),
        contacte_le: t("contacte_le"),
    })
}

impl Etat {
    /// Dossier des sauvegardes (`%APPDATA%\SearchClients\Sauvegardes`).
    pub fn dossier_sauvegardes(&self) -> PathBuf {
        self.dossier_choisi()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| self.dossier_sauvegardes_defaut())
    }

    /// Dossier d'origine : `Sauvegardes` dans le dossier des données.
    pub fn dossier_sauvegardes_defaut(&self) -> PathBuf {
        self.dossier.join(DOSSIER)
    }

    /// Dossier choisi par l'utilisateur (ajout 2026-12-17), qu'il existe encore ou non.
    /// Gardé dans un fichier propre à ce PC : une restauration ne le change pas.
    pub fn dossier_choisi(&self) -> Option<PathBuf> {
        let t = std::fs::read_to_string(self.dossier.join(FICHIER_EMPLACEMENT)).ok()?;
        let d = PathBuf::from(t.trim());
        d.is_absolute().then_some(d)
    }

    /// Choisit le dossier des sauvegardes (`None` : retour au dossier d'origine). Le dossier est
    /// créé et un essai d'écriture vérifie qu'il est utilisable avant d'être retenu.
    pub fn choisir_dossier_sauvegardes(&self, dossier: Option<&Path>) -> Result<()> {
        let fichier = self.dossier.join(FICHIER_EMPLACEMENT);
        let Some(d) = dossier else {
            return match std::fs::remove_file(&fichier) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(CoreError::fichier(&fichier, e))
                }
                _ => Ok(()),
            };
        };
        if !d.is_absolute() {
            return Err(CoreError::ValeurInvalide {
                cle: "dossier des sauvegardes".into(),
                attendu: "un chemin complet",
            });
        }
        std::fs::create_dir_all(d).map_err(|e| CoreError::fichier(d, e))?;
        let essai = d.join(".search_essai");
        std::fs::write(&essai, b"ok").map_err(|e| CoreError::fichier(d, e))?;
        let _ = std::fs::remove_file(&essai);
        ecrire_atomique(&fichier, d.to_string_lossy().as_bytes())?;
        tracing::info!(dossier = %d.display(), "dossier des sauvegardes choisi");
        Ok(())
    }

    /// Contenu d'une sauvegarde (export, ou écriture dans le dossier).
    pub fn contenu_sauvegarde(&self, annonces: bool) -> Result<Value> {
        let config = self.config();
        let lignes = if annonces {
            Some(self.avec_base(|b| b.toutes())?)
        } else {
            None
        };
        Ok(contenu(&config, lignes, Maintenant::now().local))
    }

    /// Port de `ecrire_sauvegarde` : `<prefixe>_AAAA-MM-JJ_HHhMMmSS.json` dans le dossier.
    pub fn sauvegarder(&self, prefixe: &str, annonces: bool) -> Result<InfoSauvegarde> {
        let dossier = self.dossier_sauvegardes();
        std::fs::create_dir_all(&dossier).map_err(|e| CoreError::fichier(&dossier, e))?;
        let nom = format!(
            "{prefixe}_{}.json",
            Maintenant::now().local.format("%Y-%m-%d_%Hh%Mm%S")
        );
        let chemin = dossier.join(&nom);
        let data = self.contenu_sauvegarde(annonces)?;
        let nb = data
            .get("annonces")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let octets = serialiser(&data)?;
        ecrire_atomique(&chemin, &octets)?;
        tracing::info!(%nom, annonces = nb, "sauvegarde écrite");
        Ok(InfoSauvegarde {
            ok: true,
            nom,
            chemin: chemin.display().to_string(),
            annonces: nb,
            taille: u64::try_from(octets.len()).unwrap_or(u64::MAX),
        })
    }

    /// Sauvegardes du dossier, plus récentes d'abord.
    pub fn sauvegardes(&self) -> Vec<Fichier> {
        lister(&self.dossier_sauvegardes())
    }

    /// Port de `appliquer_sauvegarde` : la configuration est remplacée,
    /// les annonces absentes sont ajoutées. Une sauvegarde de l'état actuel est faite d'abord.
    pub fn appliquer_sauvegarde(&self, data: &Value) -> Result<Restauration> {
        let Some(m) = data.as_object() else {
            return Ok(Restauration::erreur(MSG_PAS_SAUVEGARDE));
        };
        let Some(cfg) = m
            .get("config")
            .and_then(Value::as_object)
            .filter(|_| m.get("app").and_then(Value::as_str) == Some(APP))
        else {
            return Ok(Restauration::erreur(MSG_PAS_SAUVEGARDE));
        };
        let config = Config::depuis_objet(completer(cfg.clone()));
        self.sauvegarder(PREFIXE_AVANT_RESTAURATION, true)?;
        let annonces: Vec<Nouvelle> = m
            .get("annonces")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(annonce_restauree).collect())
            .unwrap_or_default();
        let ajoutees = self.avec_base(|b| b.inserer_lot(&annonces))?;
        self.remplacer_config(config)?;
        verrou(&self.cache).vider();
        self.annonces_changees();
        Ok(Restauration {
            ok: true,
            annonces_ajoutees: Some(ajoutees),
            erreur: None,
        })
    }

    /// Port de `/api/restaurer` : restaure une sauvegarde du dossier par son nom.
    pub fn restaurer(&self, nom: &str) -> Result<Restauration> {
        let chemin = self.dossier_sauvegardes().join(nom);
        if !nom_valide(nom) || !chemin.is_file() {
            return Ok(Restauration::erreur(MSG_INTROUVABLE));
        }
        self.importer_fichier(&chemin)
    }

    /// Importe une sauvegarde choisie par l'utilisateur (`/api/importer`).
    pub fn importer_fichier(&self, chemin: &Path) -> Result<Restauration> {
        let Ok(octets) = std::fs::read(chemin) else {
            return Ok(Restauration::erreur(MSG_ILLISIBLE));
        };
        let texte = String::from_utf8_lossy(&octets);
        match serde_json::from_str::<Value>(texte.trim_start_matches('\u{feff}')) {
            Ok(v) => self.appliquer_sauvegarde(&v),
            Err(_) => Ok(Restauration::erreur(MSG_ILLISIBLE)),
        }
    }

    /// Exporte une sauvegarde vers un fichier choisi par l'utilisateur (`/api/export`).
    pub fn exporter(&self, chemin: &Path, annonces: bool) -> Result<u64> {
        let octets = serialiser(&self.contenu_sauvegarde(annonces)?)?;
        ecrire_atomique(chemin, &octets)?;
        Ok(u64::try_from(octets.len()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn etat(dir: &Path) -> Result<Etat> {
        Etat::ouvrir(dir, |_| {})
    }

    fn tmp() -> Result<tempfile::TempDir> {
        tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))
    }

    fn obj(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    #[test]
    fn dossier_des_sauvegardes_au_choix() -> Result<()> {
        let (d, ailleurs) = (tmp()?, tmp()?);
        let e = etat(d.path())?;
        let defaut = d.path().join(DOSSIER);
        assert_eq!(e.dossier_sauvegardes(), defaut);
        // Chemin avec espaces et accents, créé au choix.
        let choisi = ailleurs.path().join("Mes sauvegardes é");
        e.choisir_dossier_sauvegardes(Some(&choisi))?;
        assert_eq!(e.dossier_sauvegardes(), choisi);
        let info = e.sauvegarder(PREFIXE, true)?;
        assert!(choisi.join(&info.nom).is_file());
        assert_eq!(e.sauvegardes().len(), 1, "la liste lit le dossier choisi");
        assert!(e
            .choisir_dossier_sauvegardes(Some(Path::new("relatif")))
            .is_err());
        // Dossier choisi disparu (clé USB retirée) : retour au dossier d'origine.
        std::fs::remove_dir_all(&choisi).map_err(|x| CoreError::fichier(&choisi, x))?;
        assert_eq!(e.dossier_sauvegardes(), defaut);
        assert_eq!(e.dossier_choisi(), Some(choisi));
        e.choisir_dossier_sauvegardes(None)?;
        assert_eq!(e.dossier_choisi(), None);
        e.choisir_dossier_sauvegardes(None)?;
        Ok(())
    }

    #[test]
    fn aller_retour_avec_suivi() -> Result<()> {
        let (d1, d2) = (tmp()?, tmp()?);
        let source = etat(d1.path())?;
        source.ajouter(&obj(json!({"url": "https://x.com/a/status/1", "texte": "Je cherche un monteur", "auteur": "Zoé"})))?;
        source.suivi(
            1,
            &crate::services::suivi::DemandeSuivi {
                note: Some("à rappeler".into()),
                ..Default::default()
            },
        )?;
        source.modifier_config(obj(json!({"devise": "$"})))?;
        let info = source.sauvegarder(PREFIXE, true)?;
        assert_eq!(info.annonces, 1);
        let texte = std::fs::read_to_string(&info.chemin)
            .map_err(|e| CoreError::fichier(&info.chemin, e))?;
        assert!(
            texte.starts_with("{\n \"app\": \"Search_Clients\","),
            "indentation 1 comme Python"
        );
        assert!(
            texte.contains("\"auteur\": \"Zoé\""),
            "UTF-8 sans échappement"
        );

        let cible = etat(d2.path())?;
        let r = cible.importer_fichier(Path::new(&info.chemin))?;
        assert_eq!(
            r,
            Restauration {
                ok: true,
                annonces_ajoutees: Some(1),
                erreur: None
            }
        );
        assert_eq!(cible.config().devtaux().0, "$");
        assert_eq!(
            cible.fiche(1)?.map(|f| f.note),
            Some("à rappeler".to_string()),
            "suivi restauré (D1)"
        );
        assert_eq!(
            cible
                .importer_fichier(Path::new(&info.chemin))?
                .annonces_ajoutees,
            Some(0),
            "pas de doublon"
        );
        let noms: Vec<String> = cible.sauvegardes().into_iter().map(|f| f.nom).collect();
        assert!(
            noms.iter()
                .all(|n| n.starts_with(PREFIXE_AVANT_RESTAURATION)),
            "filet de sécurité avant chaque restauration"
        );
        Ok(())
    }

    #[test]
    fn ancienne_sauvegarde_python_et_refus() -> Result<()> {
        let d = tmp()?;
        let e = etat(d.path())?;
        let ancienne = json!({"app": "Search_Clients", "version": "5.0", "date": "2026-11-01 10:00:00",
        "config": {"devise": "€", "mots": ["monteur"]},
        "annonces": [
            {"url": "https://facebook.com/1", "source": "Facebook (scan)", "titre": "t", "extrait": "Je cherche un monteur",
             "date_pub": "", "score": 10, "statut": null, "trouve_le": "2026-11-01 09:00", "reponses": null,
             "auteur": null, "profil": null},
            {"url": "ftp://pas-http", "titre": "x"},
            {"url": "https://facebook.com/2", "score": "abc"}
        ]});
        let r = e.appliquer_sauvegarde(&ancienne)?;
        assert_eq!(r.annonces_ajoutees, Some(2));
        assert_eq!(
            e.fiche(1)?.map(|f| f.statut),
            Some("À contacter".to_string())
        );
        assert!(
            e.config().textes("types").len() >= 20,
            "configuration complétée"
        );

        assert_eq!(
            e.appliquer_sauvegarde(&json!({"app": "Autre", "config": {}}))?
                .erreur
                .as_deref(),
            Some(MSG_PAS_SAUVEGARDE)
        );
        assert_eq!(
            e.appliquer_sauvegarde(&json!([1]))?.erreur.as_deref(),
            Some(MSG_PAS_SAUVEGARDE)
        );
        assert_eq!(
            e.restaurer("../config_v1.json")?.erreur.as_deref(),
            Some(MSG_INTROUVABLE)
        );
        assert_eq!(
            e.restaurer("absente.json")?.erreur.as_deref(),
            Some(MSG_INTROUVABLE)
        );
        std::fs::write(e.dossier_sauvegardes().join("casse.json"), "{pas du json")
            .map_err(|er| CoreError::fichier("casse", er))?;
        assert_eq!(
            e.restaurer("casse.json")?.erreur.as_deref(),
            Some(MSG_ILLISIBLE)
        );
        Ok(())
    }

    #[test]
    fn export_sans_annonces_et_nom() -> Result<()> {
        let d = tmp()?;
        let e = etat(d.path())?;
        let chemin = d.path().join("export é.json");
        assert!(e.exporter(&chemin, false)? > 0);
        let v: Value = serde_json::from_slice(
            &std::fs::read(&chemin).map_err(|er| CoreError::fichier(&chemin, er))?,
        )?;
        assert!(v.get("annonces").is_none());
        let t = NaiveDateTime::parse_from_str("2026-12-16 14:05", crate::services::db::FORMAT_DATE)
            .unwrap_or_default();
        assert_eq!(nom_export(t), "Search_sauvegarde_2026-12-16_14h05.json");
        assert!(
            nom_valide("Search_2026-12-16_14h05m00.json")
                && !nom_valide("a b.json")
                && !nom_valide(".json")
        );
        Ok(())
    }
}
