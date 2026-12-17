//! Lecture et écriture de `config_v1.json`.
//!
//! Parité Python (`charger`/`sauver`, `Search_Clients_V1.py:118-131`) :
//! UTF-8 sans BOM, `indent=2`, caractères non ASCII écrits tels quels, fins de
//! ligne CRLF (fichier texte Python sous Windows).
//!
//! Correctif B2 : une configuration illisible n'est plus écrasée en silence ;
//! elle est mise de côté (`.corrupt-<date>`) et signalée à l'appelant.
//! L'écriture est atomique (fichier temporaire puis renommage) avec une copie
//! `.bak` de la version précédente.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::error::{CoreError, Result};
use crate::models::config::Config;

/// Nom du fichier, identique à l'application Python.
pub const NOM_FICHIER: &str = "config_v1.json";

/// Résultat d'un chargement.
#[derive(Debug)]
pub struct Chargement {
    pub config: Config,
    /// Fichier illisible mis de côté (chemin de la copie), à signaler à l'utilisateur.
    pub mis_de_cote: Option<PathBuf>,
}

/// Sérialise comme `json.dump(c, f, ensure_ascii=False, indent=2)` sous Windows.
pub fn serialiser(config: &Config) -> Result<String> {
    let texte = serde_json::to_string_pretty(config.as_map())?;
    Ok(texte.replace('\n', "\r\n"))
}

/// Interprète le contenu d'un fichier de configuration (BOM toléré).
pub fn interpreter(contenu: &str) -> Result<Config> {
    let sans_bom = contenu.strip_prefix('\u{FEFF}').unwrap_or(contenu);
    match serde_json::from_str::<Value>(sans_bom)? {
        Value::Object(m) => Ok(Config::depuis_objet(m)),
        _ => Err(CoreError::ValeurInvalide {
            cle: NOM_FICHIER.into(),
            attendu: "un objet JSON",
        }),
    }
}

fn horodatage() -> String {
    chrono::Local::now().format("%Y-%m-%d_%Hh%Mm%S").to_string()
}

fn avec_suffixe(chemin: &Path, suffixe: &str) -> PathBuf {
    let mut nom = chemin.as_os_str().to_owned();
    nom.push(suffixe);
    PathBuf::from(nom)
}

/// Charge la configuration ; un fichier absent donne la configuration par défaut.
pub fn charger(chemin: &Path) -> Result<Chargement> {
    let contenu = match fs::read_to_string(chemin) {
        Ok(c) => c,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok(Chargement {
                config: Config::depuis_objet(Map::new()),
                mis_de_cote: None,
            });
        }
        Err(e) if e.kind() == ErrorKind::InvalidData => String::new(), // UTF-8 invalide : traité comme illisible
        Err(e) => return Err(CoreError::fichier(chemin, e)),
    };
    match interpreter(&contenu) {
        Ok(config) => Ok(Chargement {
            config,
            mis_de_cote: None,
        }),
        Err(erreur) => {
            let copie = avec_suffixe(chemin, &format!(".corrupt-{}", horodatage()));
            fs::rename(chemin, &copie).map_err(|e| CoreError::fichier(chemin, e))?;
            tracing::warn!(%erreur, copie = %copie.display(), "configuration illisible mise de côté");
            Ok(Chargement {
                config: Config::default(),
                mis_de_cote: Some(copie),
            })
        }
    }
}

/// Écrit la configuration de façon atomique, en gardant l'ancienne version en `.bak`.
pub fn sauver(chemin: &Path, config: &Config) -> Result<()> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier).map_err(|e| CoreError::fichier(dossier, e))?;
    }
    let tmp = avec_suffixe(chemin, ".tmp");
    fs::write(&tmp, serialiser(config)?).map_err(|e| CoreError::fichier(&tmp, e))?;
    if chemin.exists() {
        let bak = avec_suffixe(chemin, ".bak");
        fs::copy(chemin, &bak).map_err(|e| CoreError::fichier(&bak, e))?;
    }
    fs::rename(&tmp, chemin).map_err(|e| CoreError::fichier(chemin, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dossier() -> std::result::Result<tempfile::TempDir, std::io::Error> {
        tempfile::Builder::new()
            .prefix("Search Clients é ")
            .tempdir()
    }

    #[test]
    fn absent_donne_le_defaut() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let d = dossier()?;
        let c = charger(&d.path().join(NOM_FICHIER))?;
        assert!(c.mis_de_cote.is_none());
        assert_eq!(c.config.devtaux(), ("€", 1.08));
        Ok(())
    }

    #[test]
    fn aller_retour_crlf_utf8() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let d = dossier()?;
        let chemin = d.path().join(NOM_FICHIER);
        let mut c = Config::default();
        c.appliquer(match json!({"fond": true, "mot_actif": "Événement"}) {
            Value::Object(m) => m,
            _ => Map::new(),
        })?;
        sauver(&chemin, &c)?;
        let brut = fs::read(&chemin)?;
        assert!(!brut.starts_with(&[0xEF, 0xBB, 0xBF]), "pas de BOM");
        let texte = String::from_utf8(brut)?;
        assert!(texte.contains("\r\n  \"regions\": {"));
        assert!(
            texte.contains("\"mot_actif\": \"Événement\""),
            "accents écrits tels quels"
        );
        assert_eq!(charger(&chemin)?.config, c);
        Ok(())
    }

    #[test]
    fn bak_de_la_version_precedente() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let d = dossier()?;
        let chemin = d.path().join(NOM_FICHIER);
        sauver(&chemin, &Config::default())?;
        let premier = fs::read_to_string(&chemin)?;
        let mut c = Config::default();
        c.appliquer(match json!({"son": false}) {
            Value::Object(m) => m,
            _ => Map::new(),
        })?;
        sauver(&chemin, &c)?;
        assert_eq!(fs::read_to_string(avec_suffixe(&chemin, ".bak"))?, premier);
        assert!(!avec_suffixe(&chemin, ".tmp").exists());
        Ok(())
    }

    #[test]
    fn bom_et_lf_toleres() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let c = interpreter("\u{FEFF}{\n \"son\": false\n}")?;
        assert!(!c.booleen("son"));
        Ok(())
    }

    #[test]
    fn illisible_mis_de_cote_pas_ecrase() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let d = dossier()?;
        let chemin = d.path().join(NOM_FICHIER);
        fs::write(&chemin, "{ pas du json")?;
        let c = charger(&chemin)?;
        let copie = c.mis_de_cote.ok_or("copie attendue")?;
        assert_eq!(fs::read_to_string(&copie)?, "{ pas du json");
        assert!(!chemin.exists());
        Ok(())
    }

    #[test]
    fn lit_la_config_python_reelle() -> std::result::Result<(), Box<dyn std::error::Error>> {
        // Fichier réel de l'application Python, s'il est présent à côté du projet.
        let reel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config_v1.json");
        if !reel.exists() {
            return Ok(());
        }
        let c = interpreter(&fs::read_to_string(&reel)?)?;
        assert!(!c.textes("types").is_empty());
        assert!(c.mots_du_type("Clip").contains(&"rap".to_string()));
        Ok(())
    }
}
