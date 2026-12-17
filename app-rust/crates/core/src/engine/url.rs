//! Nettoyage d'URL (clé de dédoublonnage) et nom du réseau.
//!
//! Port fidèle de `nettoyer_url` (`Search_Clients_V1.py:142`) et des fonctions
//! de `urllib.parse` qu'elle utilise (`urlsplit`, `parse_qsl`, `urlencode`,
//! `urlunsplit`). Toute divergence casserait le dédoublonnage des données
//! existantes : chaque comportement est couvert par un test.

use super::links::quote_plus;

/// Composants d'une URL au sens de `urllib.parse.urlsplit`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UrlParts {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

fn est_char_schema(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
}

/// Équivalent de `urllib.parse.urlsplit(url)` (Python 3.14, chaînes str).
pub fn urlsplit(url: &str) -> UrlParts {
    // Python retire les caractères de contrôle C0 et l'espace en tête/fin, puis tab/CR/LF partout.
    let nettoye: String = url
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut reste = nettoye.as_str();
    let mut parts = UrlParts::default();

    if let Some(i) = reste.find(':') {
        let candidat = &reste[..i];
        if i > 0
            && candidat.starts_with(|c: char| c.is_ascii_alphabetic())
            && candidat.chars().all(est_char_schema)
        {
            parts.scheme = candidat.to_ascii_lowercase();
            reste = &reste[i + 1..];
        }
    }
    if let Some(apres) = reste.strip_prefix("//") {
        let fin = apres.find(['/', '?', '#']).unwrap_or(apres.len());
        parts.netloc = apres[..fin].to_string();
        reste = &apres[fin..];
    }
    if let Some((avant, frag)) = reste.split_once('#') {
        parts.fragment = frag.to_string();
        reste = avant;
    }
    if let Some((avant, q)) = reste.split_once('?') {
        parts.query = q.to_string();
        reste = avant;
    }
    parts.path = reste.to_string();
    parts
}

/// Équivalent de `urllib.parse.urlunsplit` pour les URL avec `netloc`.
pub fn urlunsplit(p: &UrlParts) -> String {
    let mut url = p.path.clone();
    if !p.netloc.is_empty() {
        if !url.is_empty() && !url.starts_with('/') {
            url.insert(0, '/');
        }
        url = format!("//{}{}", p.netloc, url);
    } else if url.starts_with("//")
        || matches!(
            p.scheme.as_str(),
            "http" | "https" | "ftp" | "ws" | "wss" | "file"
        ) && (url.is_empty() || url.starts_with('/'))
    {
        url = format!("//{url}");
    }
    if !p.scheme.is_empty() {
        url = format!("{}:{url}", p.scheme);
    }
    if !p.query.is_empty() {
        url.push('?');
        url.push_str(&p.query);
    }
    if !p.fragment.is_empty() {
        url.push('#');
        url.push_str(&p.fragment);
    }
    url
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Équivalent de `unquote_plus(s)` (utf-8, errors="replace").
pub fn unquote_plus(s: &str) -> String {
    let src = s.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < src.len() => match (hex(src[i + 1]), hex(src[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Équivalent de `parse_qsl(qs)` (keep_blank_values=False, séparateur `&`).
pub fn parse_qsl(qs: &str) -> Vec<(String, String)> {
    qs.split('&')
        .filter(|morceau| !morceau.is_empty())
        .filter_map(|morceau| {
            let (k, v) = morceau.split_once('=')?;
            (!v.is_empty()).then(|| (unquote_plus(k), unquote_plus(v)))
        })
        .collect()
}

/// Équivalent de `urlencode(paires)` (quote_plus, safe vide).
pub fn urlencode(paires: &[(String, String)]) -> String {
    paires
        .iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn parametre_de_suivi(cle: &str) -> bool {
    cle.starts_with("__")
        || cle.starts_with("utm_")
        || matches!(cle, "fbclid" | "igshid" | "mibextid" | "ref")
}

/// Port de `nettoyer_url` (`Search_Clients_V1.py:142`) : retire les paramètres
/// de suivi et le fragment (sauf `#search-…`, URL synthétique de l'extension).
pub fn nettoyer_url(u: &str) -> String {
    let mut p = urlsplit(u.trim());
    let q: Vec<_> = parse_qsl(&p.query)
        .into_iter()
        .filter(|(k, _)| !parametre_de_suivi(k))
        .collect();
    p.query = urlencode(&q);
    if !p.fragment.starts_with("search-") {
        p.fragment.clear();
    }
    urlunsplit(&p)
}

/// Équivalent de `urlsplit(url).hostname` : hôte en minuscules, sans identifiants ni port.
pub fn hostname(url: &str) -> Option<String> {
    let netloc = urlsplit(url).netloc;
    let hote = netloc.rsplit_once('@').map_or(netloc.as_str(), |(_, h)| h);
    let hote = if let Some(apres) = hote.strip_prefix('[') {
        apres.split_once(']').map_or(apres, |(h, _)| h)
    } else {
        hote.split_once(':').map_or(hote, |(h, _)| h)
    };
    (!hote.is_empty()).then(|| hote.to_lowercase())
}

/// Table `NOMS` (`Search_Clients_V1.py:138`) : domaine à 2 niveaux → réseau.
pub fn nom_reseau(domaine: &str) -> Option<&'static str> {
    Some(match domaine {
        "facebook.com" => "Facebook",
        "instagram.com" => "Instagram",
        "x.com" | "twitter.com" => "X",
        "tiktok.com" => "TikTok",
        "linkedin.com" => "LinkedIn",
        "indeed.com" => "Indeed",
        "hellowork.com" => "HelloWork",
        "francetravail.fr" => "France Travail",
        "welcometothejungle.com" => "Welcome to the Jungle",
        "openstreetmap.org" => "Carte",
        "reddit.com" => "Reddit",
        _ => return None,
    })
}

/// Domaine réduit à ses deux derniers niveaux (`Search_Clients_V1.py:155`).
pub fn domaine_2_niveaux(url: &str) -> String {
    let hote = hostname(url).unwrap_or_default();
    let morceaux: Vec<&str> = hote.split('.').collect();
    morceaux[morceaux.len().saturating_sub(2)..].join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retire_les_parametres_de_suivi() {
        assert_eq!(
            nettoyer_url("https://www.facebook.com/groups/1/posts/2/?__cft__[0]=AZ&__tn__=R&fbclid=abc&utm_source=x&ref=share&mibextid=q&igshid=z"),
            "https://www.facebook.com/groups/1/posts/2/"
        );
    }

    #[test]
    fn garde_les_autres_parametres_reencodes() {
        assert_eq!(
            nettoyer_url(
                "https://www.facebook.com/permalink.php?story_fbid=123&id=456&utm_medium=a"
            ),
            "https://www.facebook.com/permalink.php?story_fbid=123&id=456"
        );
        // espaces → +, accents encodés en majuscules, valeurs vides supprimées
        assert_eq!(
            nettoyer_url("https://x.com/search?q=vid%C3%A9aste mariage&f=&src=typed"),
            "https://x.com/search?q=vid%C3%A9aste+mariage&src=typed"
        );
        assert_eq!(
            nettoyer_url("https://a.com/p?q=a%2fb"),
            "https://a.com/p?q=a%2Fb"
        );
        // clé sans « = » ignorée, « + » décodé puis réencodé
        assert_eq!(
            nettoyer_url("https://a.com/p?flag&q=a+b"),
            "https://a.com/p?q=a+b"
        );
    }

    #[test]
    fn fragment() {
        assert_eq!(
            nettoyer_url("https://x.com/home#search-1a2b"),
            "https://x.com/home#search-1a2b"
        );
        assert_eq!(nettoyer_url("https://x.com/home#top"), "https://x.com/home");
    }

    #[test]
    fn schema_en_minuscules_hote_inchange() {
        assert_eq!(
            nettoyer_url("  HTTPS://WWW.Facebook.com/Page  "),
            "https://WWW.Facebook.com/Page"
        );
    }

    #[test]
    fn idempotent() {
        let u = "https://www.instagram.com/p/AbC/?q=%C3%A9t%C3%A9+2026";
        assert_eq!(nettoyer_url(&nettoyer_url(u)), nettoyer_url(u));
    }

    #[test]
    fn pourcent_invalide_conserve() {
        assert_eq!(unquote_plus("100%"), "100%");
        assert_eq!(unquote_plus("%zz"), "%zz");
        assert_eq!(unquote_plus("%C3%A9"), "é");
        assert_eq!(unquote_plus("%FF"), "\u{FFFD}");
    }

    #[test]
    fn hote_et_reseau() {
        assert_eq!(
            hostname("https://user:pw@M.Facebook.com:443/x").as_deref(),
            Some("m.facebook.com")
        );
        assert_eq!(
            domaine_2_niveaux("https://m.facebook.com/x"),
            "facebook.com"
        );
        assert_eq!(
            nom_reseau(&domaine_2_niveaux("https://mobile.twitter.com/x")),
            Some("X")
        );
        assert_eq!(nom_reseau(&domaine_2_niveaux("https://exemple.fr/")), None);
        for (url, nom) in [
            ("https://fr.indeed.com/viewjob?jk=1", "Indeed"),
            (
                "https://www.hellowork.com/fr-fr/emplois/1.html",
                "HelloWork",
            ),
            (
                "https://candidat.francetravail.fr/offres/recherche/detail/1",
                "France Travail",
            ),
            (
                "https://www.welcometothejungle.com/fr/companies/a/jobs/b",
                "Welcome to the Jungle",
            ),
            ("https://www.linkedin.com/jobs/view/1/", "LinkedIn"),
        ] {
            assert_eq!(nom_reseau(&domaine_2_niveaux(url)), Some(nom));
        }
        assert_eq!(domaine_2_niveaux("pas une url"), "");
    }
}
