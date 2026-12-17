//! Liens de recherche par réseau (`veille_clients.py:56-80`).

use super::text::normaliser;

/// Modèles d'URL par réseau, dans l'ordre Python (`veille_clients.py:56`).
pub const RESEAUX: [(&str, &str); 14] = [
    (
        "Facebook – publications",
        "https://www.facebook.com/search/posts/?q={q}",
    ),
    (
        "Facebook – groupes",
        "https://www.facebook.com/search/groups/?q={q}",
    ),
    (
        "Instagram – hashtag",
        "https://www.instagram.com/explore/tags/{tag}/",
    ),
    ("X (Twitter)", "https://x.com/search?q={q}&f=live"),
    ("TikTok", "https://www.tiktok.com/search?q={q}"),
    ("Reddit", "https://www.reddit.com/search/?q={q}&sort=new"),
    (
        "LinkedIn – publications",
        "https://www.linkedin.com/search/results/content/?keywords={q}",
    ),
    (
        "LinkedIn – offres d'emploi",
        "https://www.linkedin.com/jobs/search/?keywords={q}&f_TPR=r2592000",
    ),
    ("Indeed", "https://fr.indeed.com/jobs?q={q}&fromage=14"),
    (
        "HelloWork",
        "https://www.hellowork.com/fr-fr/emploi/recherche.html?k={q}",
    ),
    (
        "France Travail",
        "https://candidat.francetravail.fr/offres/recherche?motsCles={q}",
    ),
    (
        "Welcome to the Jungle",
        "https://www.welcometothejungle.com/fr/jobs?query={q}",
    ),
    (
        "Google (dernier mois)",
        "https://www.google.com/search?q={q}&tbs=qdr:m",
    ),
    (
        "Google – groupes Facebook",
        "https://www.google.com/search?q=site:facebook.com/groups+{q}&tbs=qdr:m",
    ),
];

/// Équivalent de `urllib.parse.quote_plus(s)` (safe vide) : UTF-8, octets
/// non réservés `A-Za-z0-9_.-~` conservés, espace → `+`, le reste en `%XX` majuscule.
pub fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(b))
            }
            b' ' => out.push('+'),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(b >> 4)]));
                out.push(char::from(HEX[usize::from(b & 0x0F)]));
            }
        }
    }
    out
}

/// Port de `generer_liens` (`veille_clients.py:76`) : `[(réseau, url)]` pour une recherche.
pub fn generer_liens(recherche: &str) -> Vec<(&'static str, String)> {
    let q = quote_plus(recherche);
    let tag: String = normaliser(recherche)
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect();
    RESEAUX
        .iter()
        .map(|(nom, modele)| (*nom, modele.replace("{q}", &q).replace("{tag}", &tag)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_plus_comme_python() {
        assert_eq!(
            quote_plus("vidéaste mariage Bordeaux"),
            "vid%C3%A9aste+mariage+Bordeaux"
        );
        assert_eq!(quote_plus("a/b&c=d"), "a%2Fb%26c%3Dd");
        assert_eq!(quote_plus("Saint-Émilion_~."), "Saint-%C3%89milion_~.");
    }

    #[test]
    fn liens_dans_l_ordre() {
        let liens = generer_liens("vidéaste mariage Saint-Émilion");
        assert_eq!(liens.len(), 14);
        assert_eq!(
            liens[8].1,
            "https://fr.indeed.com/jobs?q=vid%C3%A9aste+mariage+Saint-%C3%89milion&fromage=14"
        );
        assert_eq!(liens[11].0, "Welcome to the Jungle");
        assert_eq!(
            liens[0].1,
            "https://www.facebook.com/search/posts/?q=vid%C3%A9aste+mariage+Saint-%C3%89milion"
        );
        assert_eq!(
            liens[2].1,
            "https://www.instagram.com/explore/tags/videastemariagesaintemilion/"
        );
        assert_eq!(
            liens[13].1,
            "https://www.google.com/search?q=site:facebook.com/groups+vid%C3%A9aste+mariage+Saint-%C3%89milion&tbs=qdr:m"
        );
    }
}

/// Une ligne de l'onglet LIENS_RECHERCHE.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LienRecherche {
    pub reseau: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub lieu: String,
    pub url: String,
}

/// Port de `tableau` (`Search_Clients_V1.py:196`) : une recherche
/// `"[mot_actif] vidéaste <type> <ville>"` par type actif et ville des régions
/// actives, déclinée sur les réseaux actifs, triée (stable) par réseau.
pub fn tableau(
    config: &crate::models::config::Config,
    regles: &super::rules::Regles,
) -> Vec<LienRecherche> {
    let regions = config.regions();
    let lieux: Vec<String> = config
        .textes("regions_actives")
        .iter()
        .flat_map(|r| {
            regions
                .iter()
                .find(|(nom, _)| nom == r)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        })
        .collect();
    let mot_actif = config.texte("mot_actif");
    let mut out = Vec::new();
    for t in config.textes("types_actifs") {
        let type_bas = t.to_lowercase();
        for l in &lieux {
            let q = [
                mot_actif.as_str(),
                "vidéaste",
                type_bas.as_str(),
                l.as_str(),
            ]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
            out.extend(
                generer_liens(&q)
                    .into_iter()
                    .filter(|(n, _)| regles.actif(n))
                    .map(|(n, url)| LienRecherche {
                        reseau: n.to_string(),
                        type_: t.clone(),
                        lieu: l.clone(),
                        url,
                    }),
            );
        }
    }
    // Liens retirés par l'utilisateur (« Retirer ce lien », « Vider la liste de recherche »).
    let retires = config.textes("liens_retires");
    out.retain(|l| !retires.contains(&l.url));
    out.sort_by(|a, b| a.reseau.cmp(&b.reseau));
    out
}

#[cfg(test)]
mod tests_tableau {
    use super::*;
    use crate::engine::rules::Regles;
    use crate::models::config::Config;
    use serde_json::{json, Value};

    #[test]
    fn produit_types_villes_reseaux_trie() {
        let mut c = Config::default();
        let patch = match json!({
            "types_actifs": ["Mariage", "Clip"],
            "regions_actives": ["Landes"],
            "reseaux_actifs": ["Facebook", "X"],
            "mot_actif": "urgent"
        }) {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        assert!(c.appliquer(patch).is_ok());
        let r = Regles::depuis(&c);
        let liens = tableau(&c, &r);
        // 2 types × 3 villes × (2 Facebook + 1 X) = 18
        assert_eq!(liens.len(), 18);
        // Liens retirés : absents de la liste.
        let mut c2 = c.clone();
        let mut retrait = serde_json::Map::new();
        retrait.insert(
            "liens_retires".into(),
            json!([liens[0].url.clone(), liens[1].url.clone()]),
        );
        assert!(c2.appliquer(retrait).is_ok());
        let restants = tableau(&c2, &Regles::depuis(&c2));
        assert_eq!(restants.len(), 16);
        assert!(!restants.iter().any(|l| l.url == liens[0].url));
        assert!(liens.windows(2).all(|w| w[0].reseau <= w[1].reseau));
        assert_eq!(liens[0].reseau, "Facebook – groupes");
        assert_eq!(
            liens[0].url,
            "https://www.facebook.com/search/groups/?q=urgent+vid%C3%A9aste+mariage+Mont-de-Marsan"
        );
        // tri stable : à réseau égal, l'ordre type puis ville est conservé
        assert_eq!(
            (liens[0].type_.as_str(), liens[0].lieu.as_str()),
            ("Mariage", "Mont-de-Marsan")
        );
        assert_eq!(liens.last().map(|l| l.reseau.as_str()), Some("X (Twitter)"));
    }
}
