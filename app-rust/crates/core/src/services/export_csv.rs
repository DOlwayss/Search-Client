//! Export CSV des annonces, repris de l'ancienne app Tkinter (D1-bis).
//!
//! Port de `exporter` (`veille_clients.py:680`) : séparateur `;`, UTF-8 avec
//! BOM (Excel), fins de ligne `\r\n`, guillemets seulement si nécessaire
//! (`csv.writer`, `QUOTE_MINIMAL`), annonces triées par score décroissant.

use std::path::Path;

use crate::services::db::Ligne;
use crate::services::etat::Etat;
use crate::{CoreError, Result};

/// Nom proposé dans la boîte « Enregistrer sous ».
pub const NOM_PROPOSE: &str = "prospects.csv";

const ENTETES: [&str; 7] = [
    "Score",
    "Date",
    "Source",
    "Titre",
    "Lien",
    "Statut",
    "Trouvé le",
];

/// Champ CSV : entre guillemets s'il contient `;`, `"`, `\r` ou `\n` (guillemets doublés).
fn champ(s: &str) -> String {
    if s.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn ligne_csv(valeurs: &[&str]) -> String {
    let mut l = valeurs
        .iter()
        .map(|v| champ(v))
        .collect::<Vec<_>>()
        .join(";");
    l.push_str("\r\n");
    l
}

/// Contenu du fichier CSV (BOM compris).
pub fn csv(mut lignes: Vec<Ligne>) -> String {
    // ORDER BY score DESC ; à score égal, ordre d'insertion
    lignes.sort_by_key(|l| std::cmp::Reverse(l.score));
    let mut out = String::from("\u{feff}");
    out.push_str(&ligne_csv(&ENTETES));
    for l in &lignes {
        let score = l.score.to_string();
        out.push_str(&ligne_csv(&[
            &score,
            &l.date_pub,
            &l.source,
            &l.titre,
            &l.url,
            &l.statut,
            &l.trouve_le,
        ]));
    }
    out
}

impl Etat {
    /// Écrit l'export CSV de toutes les annonces ; renvoie le nombre de lignes.
    pub fn exporter_csv(&self, chemin: &Path) -> Result<usize> {
        let lignes = self.avec_base(|b| b.toutes())?;
        let n = lignes.len();
        std::fs::write(chemin, csv(lignes)).map_err(|e| CoreError::fichier(chemin, e))?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(score: i64, titre: &str, statut: &str) -> Ligne {
        Ligne {
            score,
            titre: titre.into(),
            statut: statut.into(),
            url: "https://x".into(),
            source: "X (scan)".into(),
            trouve_le: "2026-12-16 10:00".into(),
            ..Ligne::default()
        }
    }

    #[test]
    fn format_excel() {
        let c = csv(vec![
            l(5, "simple", "À contacter"),
            l(10, "a;b \"c\"\nd", "Gagné"),
            l(10, "second", ""),
        ]);
        let attendu = "\u{feff}Score;Date;Source;Titre;Lien;Statut;Trouvé le\r\n\
                       10;;X (scan);\"a;b \"\"c\"\"\nd\";https://x;Gagné;2026-12-16 10:00\r\n\
                       10;;X (scan);second;https://x;;2026-12-16 10:00\r\n\
                       5;;X (scan);simple;https://x;À contacter;2026-12-16 10:00\r\n";
        assert_eq!(c, attendu);
    }

    #[test]
    fn fichier_ecrit() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))?;
        let etat = Etat::en_memoire(crate::models::config::Config::default(), |_| {})?;
        let chemin = dir.path().join("prospects é.csv");
        assert_eq!(etat.exporter_csv(&chemin)?, 0);
        let octets = std::fs::read(&chemin).map_err(|e| CoreError::fichier(&chemin, e))?;
        assert!(octets.starts_with(&[0xEF, 0xBB, 0xBF]), "BOM UTF-8");
        Ok(())
    }
}
