//! Jeton d'accès MCP : 32 octets aléatoires (générateur du système), en hexadécimal, créé au
//! premier besoin dans `mcp_jeton.txt` du dossier des données. Les clients MCP l'envoient dans
//! `Authorization: Bearer <jeton>` ; sans lui, `/mcp` répond 401.

use std::fs;
use std::path::Path;

use crate::{CoreError, Result};

pub const FICHIER: &str = "mcp_jeton.txt";

fn valide(j: &str) -> bool {
    j.len() == 64 && j.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Jeton existant, ou nouveau jeton enregistré.
pub fn charger_ou_creer(dossier: &Path) -> Result<String> {
    let chemin = dossier.join(FICHIER);
    if let Ok(t) = fs::read_to_string(&chemin) {
        let t = t.trim().to_string();
        if valide(&t) {
            return Ok(t);
        }
    }
    let mut octets = [0u8; 32];
    getrandom::fill(&mut octets).map_err(|e| CoreError::ValeurInvalide {
        cle: format!("jeton ({e})"),
        attendu: "un générateur aléatoire du système",
    })?;
    let jeton: String = octets.iter().map(|b| format!("{b:02x}")).collect();
    fs::create_dir_all(dossier).map_err(|e| CoreError::fichier(dossier, e))?;
    fs::write(&chemin, &jeton).map_err(|e| CoreError::fichier(&chemin, e))?;
    Ok(jeton)
}

/// Compare l'en-tête `Authorization` reçu au jeton, en temps constant.
pub fn autorise(entete: &str, jeton: &str) -> bool {
    let Some(recu) = entete.trim().strip_prefix("Bearer ") else {
        return false;
    };
    let (a, b) = (recu.trim().as_bytes(), jeton.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_stable_et_controle() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))?;
        let j = charger_ou_creer(dir.path())?;
        assert!(valide(&j));
        assert_eq!(
            charger_ou_creer(dir.path())?,
            j,
            "même jeton à chaque lancement"
        );
        assert!(autorise(&format!("Bearer {j}"), &j));
        // Dernier caractère changé (toujours différent de l'original).
        let dernier = if j.ends_with('0') { '1' } else { '0' };
        assert!(!autorise(&format!("Bearer {}{dernier}", &j[..63]), &j));
        assert!(!autorise(&j, &j));
        assert!(!autorise("", &j));
        Ok(())
    }
}
