//! Erreurs du cœur.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("accès au fichier {chemin} impossible : {source}")]
    Fichier {
        chemin: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("base de données : {0}")]
    Base(#[from] rusqlite::Error),
    #[error("JSON invalide : {0}")]
    Json(#[from] serde_json::Error),
    #[error("valeur invalide pour « {cle} » : {attendu} attendu")]
    ValeurInvalide { cle: String, attendu: &'static str },
}

impl CoreError {
    pub fn fichier(chemin: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Fichier {
            chemin: chemin.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
