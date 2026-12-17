//! Courte description d'une annonce (140 caractères).
//!
//! Port de `resumer` et `_nettoyer_tags` (`veille_clients.py:350-408`).
//! Les listes `MOTS_DEMANDE` et `MOTS_EVENT` sont celles enrichies par la
//! configuration (`Regles`), comme les globales modifiées en Python.

use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};

use super::lexique::{MOTS_CLIENT, MOTS_OFFRE, MOTS_VIDEO};
use super::rules::Regles;
use super::tarifs::extraire_tarifs;
use super::text::{a_mot, normaliser};

/// Longueur maximale par défaut (`resumer(texte, 140, …)`).
pub const LONGUEUR_RESUME: usize = 140;

struct Motifs {
    liens: Regex,
    lignes_de_tags: Regex,
    tags_apres_phrase: Regex,
    tags_fin_de_ligne: Regex,
    grappe: Regex,
    mot_tag: Regex,
    mentions: Regex,
    emojis: Regex,
    fin_de_phrase: Regex,
    blancs: Regex,
    bruit: Regex,
    numerique: Regex,
}

fn compiler(source: &str) -> Option<Regex> {
    Regex::new(source)
        .map_err(|erreur| tracing::error!(%erreur, source, "expression de résumé invalide"))
        .ok()
}

static MOTIFS: LazyLock<Option<Motifs>> = LazyLock::new(|| {
    Some(Motifs {
        liens: compiler(r"https?://\S+|\bwww\.\S+")?,
        lignes_de_tags: compiler(r"(?m)^[ \t]*(?:[#@]\w+[ \t]*)+$")?,
        tags_apres_phrase: compiler(r"(?m)(?<=[.!?…])[ \t]+(?:#\w+[ \t]*)+$")?,
        tags_fin_de_ligne: compiler(r"(?m)[ \t]+(?:#\w+[ \t]*){3,}$")?,
        grappe: compiler(r"(?:#\w+[ \t]*)+")?,
        mot_tag: compiler(r"#(\w+)")?,
        mentions: compiler(r"@\w+")?,
        emojis: compiler(
            "[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}\u{200d}\u{fe0f}]",
        )?,
        fin_de_phrase: compiler(r"(?<=[.!?…])\s+")?,
        blancs: compiler(r"\s+")?,
        bruit: compiler(
            r"(?i)^(facebook|instagram|j'aime|j’aime|commenter|partager|répondre|repondre|voir plus|suivre|s'abonner|\d+\s*(commentaires?|partages?|vues?|réponses?|likes?))$",
        )?,
        numerique: compiler(r"^[\d\s:hmin.,/-]+$")?,
    })
});

/// Port de `_nettoyer_tags` (`veille_clients.py:355`).
fn nettoyer_tags(m: &Motifs, t: &str) -> String {
    let t = m.lignes_de_tags.replace_all(t, " ");
    let t = m.tags_apres_phrase.replace_all(&t, " ");
    let t = m.tags_fin_de_ligne.replace_all(&t, " ");
    let t = m.grappe.replace_all(&t, |c: &Captures| {
        let mut gardes: Vec<String> = Vec::new();
        let bloc = c.get(0).map_or("", |g| g.as_str());
        for tag in m.mot_tag.captures_iter(bloc).flatten() {
            let Some(w) = tag.get(1).map(|g| g.as_str()) else {
                continue;
            };
            let wl = w.to_lowercase();
            if !gardes.iter().any(|g| wl.starts_with(&g.to_lowercase())) {
                gardes.push(w.to_string());
            }
        }
        format!(" {} ", gardes.join(" "))
    });
    m.mentions.replace_all(&t, " ").into_owned()
}

/// `re.split(r"(?<=[.!?…])\s+", ligne)`.
fn couper_phrases<'a>(m: &Motifs, ligne: &'a str) -> Vec<&'a str> {
    let mut morceaux = Vec::new();
    let mut debut = 0;
    for sep in m.fin_de_phrase.find_iter(ligne).flatten() {
        morceaux.push(&ligne[debut..sep.start()]);
        debut = sep.end();
    }
    morceaux.push(&ligne[debut..]);
    morceaux
}

fn correspond(rx: &Regex, s: &str) -> bool {
    rx.is_match(s).unwrap_or(false)
}

/// Port de `resumer` (`veille_clients.py:373`).
pub fn resumer(texte: &str, max_len: usize, regles: &Regles) -> String {
    let Some(m) = MOTIFS.as_ref() else {
        return String::new();
    };
    let sans_liens = m.liens.replace_all(texte, " ");
    let t = nettoyer_tags(m, &sans_liens);
    let t = m.emojis.replace_all(&t, " ");

    let mut morceaux: Vec<String> = Vec::new();
    for ligne in t.split('\n') {
        for p in couper_phrases(m, ligne) {
            let p = m.blancs.replace_all(p, " ");
            let p = p.trim_matches([' ', '-', '–', '—', '•', '·', '|', ':', ';', ',']);
            if p.chars().count() >= 12 && !correspond(&m.bruit, p) && !correspond(&m.numerique, p) {
                morceaux.push(p.to_string());
            }
        }
    }
    if morceaux.is_empty() {
        return String::new();
    }

    let note = |i: usize, p: &str| -> f64 {
        let n = normaliser(p);
        let mut base = 0_i32;
        if a_mot(&n, &regles.mots_demande) {
            base += 3;
        }
        if a_mot(&n, MOTS_VIDEO) {
            base += 2;
        }
        if a_mot(&n, &regles.mots_event) {
            base += 1;
        }
        if a_mot(&n, MOTS_CLIENT) {
            base += 1;
        }
        if !extraire_tarifs(p, "€", 1.08).is_empty() {
            base += 1;
        }
        if a_mot(&n, MOTS_OFFRE) {
            base -= 3;
        }
        #[allow(clippy::cast_precision_loss)] // indices de phrases : petits entiers
        let i = i as f64;
        f64::from(base) - 0.1 * i
    };
    let notes: Vec<f64> = morceaux
        .iter()
        .enumerate()
        .map(|(i, p)| note(i, p))
        .collect();

    // max(range, key=…) : premier indice maximal.
    let premier_max = |indices: &mut dyn Iterator<Item = usize>,
                       cle: &dyn Fn(usize) -> (f64, i64)| {
        let mut best: Option<(usize, (f64, i64))> = None;
        for i in indices {
            let k = cle(i);
            if best.is_none_or(|(_, b)| k > b) {
                best = Some((i, k));
            }
        }
        best.map(|(i, _)| i)
    };
    let Some(meilleur) = premier_max(&mut (0..morceaux.len()), &|i| (notes[i], 0)) else {
        return String::new();
    };
    let mut choisis = vec![meilleur];
    if morceaux[meilleur].chars().count() < 70 {
        let mut autres = (0..morceaux.len()).filter(|&i| i != meilleur && notes[i] >= 1.0);
        let distance = |i: usize| -> i64 {
            let d = i.abs_diff(meilleur);
            -i64::try_from(d).unwrap_or(i64::MAX)
        };
        if let Some(voisine) = premier_max(&mut autres, &|i| (notes[i], distance(i))) {
            choisis.push(voisine);
        }
    }
    choisis.sort_unstable();
    let mut res = choisis
        .iter()
        .map(|&i| morceaux[i].as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let lettres: Vec<char> = res.chars().filter(|c| c.is_alphabetic()).collect();
    let majuscules = lettres.iter().filter(|c| c.is_uppercase()).count();
    #[allow(clippy::cast_precision_loss)] // longueurs de phrases
    let trop_de_majuscules = !lettres.is_empty() && majuscules as f64 > 0.6 * lettres.len() as f64;
    if trop_de_majuscules {
        let bas = res.to_lowercase();
        let mut chars = bas.chars();
        res = match chars.next() {
            Some(c) => c.to_uppercase().chain(chars).collect(),
            None => bas,
        };
        res = regles.remettre_majuscules_lieux(&res);
    }

    if res.chars().count() > max_len {
        let coupe: String = res.chars().take(max_len).collect();
        let avant_espace = coupe.rsplit_once(' ').map_or(coupe.as_str(), |(a, _)| a);
        res = format!("{}…", avant_espace.trim_end_matches([',', ';', ':', ' ']));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::config::Config;

    fn r() -> Regles {
        Regles::depuis(&Config::default())
    }

    #[test]
    fn vide_si_rien_d_utile() {
        assert_eq!(resumer("", LONGUEUR_RESUME, &r()), "");
        assert_eq!(
            resumer("J'aime\nCommenter\n12 commentaires", LONGUEUR_RESUME, &r()),
            ""
        );
        assert_eq!(resumer("12:30 - 14h00, 15/06", LONGUEUR_RESUME, &r()), "");
    }

    #[test]
    fn garde_la_phrase_de_demande() {
        let t = "Bonjour à tous ! Je cherche un vidéaste pour notre mariage en juin à Bordeaux. Merci d'avance pour vos retours.";
        assert_eq!(
            resumer(t, LONGUEUR_RESUME, &r()),
            "Je cherche un vidéaste pour notre mariage en juin à Bordeaux."
        );
    }

    #[test]
    fn phrase_courte_plus_la_voisine_utile() {
        // la meilleure fait moins de 70 caractères : on ajoute la phrase notée ≥ 1 la plus proche
        let t =
            "Je cherche un monteur vidéo. Budget 300 € pour la vidéo. Bonne journée à vous tous.";
        assert_eq!(
            resumer(t, LONGUEUR_RESUME, &r()),
            "Je cherche un monteur vidéo. Budget 300 € pour la vidéo."
        );
    }

    #[test]
    fn retire_liens_tags_mentions_emojis() {
        let t = "Je recherche un #monteur #monteurvideo dispo 😀 @paul voir https://exemple.fr/x\n#video #montage #youtube";
        assert_eq!(
            resumer(t, LONGUEUR_RESUME, &r()),
            "Je recherche un monteur dispo voir"
        );
    }

    #[test]
    fn majuscules_remises_en_casse_phrase_avec_villes() {
        let t = "JE CHERCHE UN VIDEASTE POUR MON MARIAGE A BORDEAUX";
        assert_eq!(
            resumer(t, LONGUEUR_RESUME, &r()),
            "Je cherche un videaste pour mon mariage a Bordeaux"
        );
    }

    #[test]
    fn coupe_a_140_au_dernier_espace() {
        let t = format!(
            "Je cherche un vidéaste {}",
            "pour un très long projet de mariage, ".repeat(6)
        );
        let res = resumer(&t, LONGUEUR_RESUME, &r());
        assert!(res.ends_with('…'));
        assert!(res.chars().count() <= LONGUEUR_RESUME + 1);
        assert!(!res.contains(", …"));
    }
}
