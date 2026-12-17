//! Normalisation de texte et recherche de mots en début de mot.

use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;

/// Minuscules, sans accents, apostrophes et tirets remplacés par des espaces.
///
/// Port de `normaliser` (`veille_clients.py:69`) : NFD, suppression de la seule
/// catégorie Unicode `Mn`, `lower()`, puis `[’'`-]` → espace.
pub fn normaliser(texte: &str) -> String {
    texte
        .nfd()
        .filter(|c| get_general_category(*c) != GeneralCategory::NonspacingMark)
        .collect::<String>()
        .to_lowercase()
        .chars()
        .map(|c| {
            if matches!(c, '’' | '\'' | '`' | '-') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// `(?<![a-z0-9])` : vrai si l'octet qui précède `debut` n'est pas `[a-z0-9]` ASCII.
fn debut_de_mot(texte: &str, debut: usize) -> bool {
    texte[..debut]
        .chars()
        .next_back()
        .is_none_or(|c| !alnum_ascii(c))
}

/// Positions (en octets) de toutes les occurrences de `mot`, y compris chevauchantes.
pub fn positions<'a>(texte: &'a str, mot: &'a str) -> impl Iterator<Item = usize> + 'a {
    let mut depart = 0;
    std::iter::from_fn(move || {
        if mot.is_empty() || depart > texte.len() {
            return None;
        }
        let pos = depart + texte[depart..].find(mot)?;
        depart = pos + texte[pos..].chars().next().map_or(1, char::len_utf8);
        Some(pos)
    })
}

fn alnum_ascii(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

/// Vrai si `mot` apparaît dans `texte` au début d'un mot : équivalent exact
/// d'une recherche regex `(?<![a-z0-9])mot` (occurrences chevauchantes comprises).
pub fn contient_debut_de_mot(texte: &str, mot: &str) -> bool {
    // Python : un motif vide trouve une correspondance en position 0.
    mot.is_empty() || positions(texte, mot).any(|p| debut_de_mot(texte, p))
}

/// Vrai si `mot` apparaît comme mot entier : `(?<![a-z0-9])mot(?![a-z0-9])`.
/// Un mot vide ne correspond jamais.
pub fn contient_mot_entier(texte: &str, mot: &str) -> bool {
    positions(texte, mot).any(|p| {
        debut_de_mot(texte, p)
            && texte[p + mot.len()..]
                .chars()
                .next()
                .is_none_or(|c| !alnum_ascii(c))
    })
}

/// Port de `_a_mot` (`veille_clients.py:108`) : vrai si un des mots commence
/// un mot du texte (`texte` doit déjà être normalisé). Liste vide → faux.
pub fn a_mot<S: AsRef<str>>(texte: &str, mots: &[S]) -> bool {
    mots.iter()
        .any(|m| contient_debut_de_mot(texte, m.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliser_accents_et_casse() {
        assert_eq!(
            normaliser("Vidéaste à Saint-Émilion"),
            "videaste a saint emilion"
        );
        assert_eq!(normaliser("ÉVÉNEMENT"), "evenement");
        assert_eq!(normaliser("Ça"), "ca");
    }

    #[test]
    fn normaliser_apostrophes_et_tirets() {
        assert_eq!(normaliser("quelqu’un"), "quelqu un");
        assert_eq!(normaliser("quelqu'un"), "quelqu un");
        assert_eq!(normaliser("a`b"), "a b");
        assert_eq!(normaliser("court-métrage"), "court metrage");
    }

    #[test]
    fn normaliser_conserve_le_reste() {
        assert_eq!(normaliser("1 200 € !"), "1 200 € !");
        assert_eq!(normaliser("😀 ok"), "😀 ok");
        assert_eq!(normaliser(""), "");
        // œ n'est pas décomposé par NFD (comme en Python)
        assert_eq!(normaliser("Œuvre"), "œuvre");
    }

    #[test]
    fn debut_de_mot_seulement() {
        // « cherche » ne se trouve plus dans « recherche » (commentaire Python l.109)
        assert!(!a_mot("je recherche", &["cherch"]));
        assert!(a_mot("je cherche", &["cherch"]));
        assert!(a_mot("cherchons", &["cherch"]));
        // pas de contrainte de fin de mot
        assert!(a_mot("videastes", &["videaste"]));
        // ponctuation et non-ASCII valent séparateur
        assert!(a_mot("(video)", &["video"]));
        assert!(a_mot("évideo", &["video"]), "é n'est pas [a-z0-9]");
        assert!(!a_mot("2video", &["video"]));
    }

    #[test]
    fn occurrences_chevauchantes() {
        // 1re occurrence invalide (précédée de x), 2e chevauchante valide
        assert!(contient_debut_de_mot("xb b b", "b b"));
    }

    #[test]
    fn liste_vide() {
        let vide: [&str; 0] = [];
        assert!(!a_mot("video", &vide));
    }
}

#[cfg(test)]
mod tests_mot_entier {
    use super::*;

    #[test]
    fn mot_entier() {
        assert!(contient_mot_entier("mariage a agen", "agen"));
        assert!(!contient_mot_entier("notre agence", "agen"));
        assert!(!contient_mot_entier("xagen", "agen"));
        assert!(!contient_mot_entier("agen", ""));
        // occurrence chevauchante valide après une invalide
        assert!(contient_mot_entier("xla la la", "la la"));
    }
}
