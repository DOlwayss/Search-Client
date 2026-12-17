//! Photo de profil : copiée dans le dossier des données (`photos/`), jamais lue ailleurs.
//! Le nom enregistré dans `moi.photo` change à chaque import (l'affichage ne garde pas
//! l'ancienne image en cache) ; les anciennes copies sont supprimées après enregistrement.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{CoreError, Result};

const DOSSIER: &str = "photos";
/// Taille maximale acceptée (une photo d'appareil reste bien en dessous).
pub const TAILLE_MAX: u64 = 15 * 1024 * 1024;

/// Format reconnu d'après les premiers octets (l'extension seule ne suffit pas).
fn format(octets: &[u8]) -> Option<&'static str> {
    match octets {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [b'B', b'M', ..] => Some("bmp"),
        _ => None,
    }
}

/// Copie l'image choisie dans `photos/` et renvoie le nom à enregistrer dans `moi.photo`.
pub fn importer(dossier: &Path, source: &Path) -> Result<String> {
    let taille = fs::metadata(source)
        .map_err(|e| CoreError::fichier(source, e))?
        .len();
    if taille > TAILLE_MAX {
        return Err(CoreError::ValeurInvalide {
            cle: "photo".into(),
            attendu: "une image de 15 Mo au plus",
        });
    }
    let octets = fs::read(source).map_err(|e| CoreError::fichier(source, e))?;
    let ext = format(&octets).ok_or(CoreError::ValeurInvalide {
        cle: "photo".into(),
        attendu: "une image PNG, JPEG, WebP, GIF ou BMP",
    })?;
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let nom = format!("photo_{ms}.{ext}");
    let rep = dossier.join(DOSSIER);
    fs::create_dir_all(&rep).map_err(|e| CoreError::fichier(&rep, e))?;
    let cible = rep.join(&nom);
    fs::write(&cible, &octets).map_err(|e| CoreError::fichier(&cible, e))?;
    Ok(nom)
}

/// Chemin de la photo enregistrée, si le nom est sûr (pas de chemin) et le fichier présent.
pub fn chemin(dossier: &Path, nom: &str) -> Option<PathBuf> {
    let sur = !nom.is_empty()
        && nom.starts_with("photo_")
        && !nom.contains(['/', '\\', ':'])
        && !nom.contains("..");
    let p = dossier.join(DOSSIER).join(nom);
    (sur && p.is_file()).then_some(p)
}

/// Supprime les photos qui ne sont plus utilisées (toutes sauf `garder`).
pub fn nettoyer(dossier: &Path, garder: &str) {
    let Ok(entrees) = fs::read_dir(dossier.join(DOSSIER)) else {
        return;
    };
    for e in entrees.flatten() {
        let nom = e.file_name().to_string_lossy().to_string();
        if nom.starts_with("photo_") && nom != garder {
            if let Err(err) = fs::remove_file(e.path()) {
                tracing::warn!("ancienne photo non supprimée ({nom}) : {err}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];

    #[test]
    fn importe_controle_et_nettoie() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))?;
        let src = dir.path().join("ma photo.png");
        fs::write(&src, PNG).map_err(|e| CoreError::fichier(&src, e))?;
        let nom = importer(dir.path(), &src)?;
        assert!(nom.starts_with("photo_") && nom.ends_with(".png"));
        assert!(chemin(dir.path(), &nom).is_some());

        let faux = dir.path().join("texte.png");
        fs::write(&faux, b"pas une image").map_err(|e| CoreError::fichier(&faux, e))?;
        assert!(importer(dir.path(), &faux).is_err());

        assert!(chemin(dir.path(), "../veille.db").is_none());
        assert!(chemin(dir.path(), "photo_..\\x").is_none());
        assert!(chemin(dir.path(), "").is_none());

        std::thread::sleep(std::time::Duration::from_millis(3));
        let nom2 = importer(dir.path(), &src)?;
        nettoyer(dir.path(), &nom2);
        assert!(chemin(dir.path(), &nom).is_none());
        assert!(chemin(dir.path(), &nom2).is_some());
        Ok(())
    }
}
