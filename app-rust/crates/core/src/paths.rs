//! Dossiers de l'application sous Windows.
//!
//! Données (configuration, base, sauvegardes) : `%APPDATA%\SearchClients` (D4).
//! Journaux : `%LOCALAPPDATA%\SearchClients\logs`. Jamais dans Program Files.
//! Les chemins avec espaces et accents sont gérés par `PathBuf` (UTF-16 natif).

use std::path::PathBuf;

/// Nom du dossier de l'application.
pub const NOM_DOSSIER: &str = "SearchClients";

/// Variable d'environnement pour utiliser un autre dossier de données (tests, portable).
pub const VAR_DOSSIER: &str = "SEARCH_CLIENTS_DATA";

/// `%APPDATA%\SearchClients`, ou le dossier donné par `SEARCH_CLIENTS_DATA`.
pub fn dossier_donnees() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os(VAR_DOSSIER).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    dirs::config_dir().map(|d| d.join(NOM_DOSSIER))
}

/// `%LOCALAPPDATA%\SearchClients\logs`.
pub fn dossier_journaux() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join(NOM_DOSSIER).join("logs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossiers_hors_program_files() {
        for d in [dossier_donnees(), dossier_journaux()]
            .into_iter()
            .flatten()
        {
            let s = d.display().to_string().to_lowercase();
            assert!(!s.contains("program files"), "{s}");
            assert!(s.contains("searchclients"), "{s}");
        }
    }
}
