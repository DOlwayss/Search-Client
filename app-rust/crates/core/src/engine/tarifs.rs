//! Extraction des prix d'une annonce, avec leur description et leur conversion.
//!
//! Port de `extraire_tarifs`, `_contexte` et `_devise_de`
//! (`veille_clients.py:251-347`). Les expressions sont reprises telles quelles
//! et exécutées par `fancy-regex`, moteur à retour arrière comme `re` : les
//! correspondances (y compris leurs bizarreries) sont identiques.
//!
//! Écart connu et assumé : `\d` est limité aux chiffres ASCII (`[0-9]`), car
//! la conversion en nombre de Python accepte des chiffres Unicode que Rust ne
//! convertit pas ; ces chiffres n'apparaissent pas dans les annonces visées.

use std::sync::LazyLock;

use fancy_regex::Regex;

const NB: &str = r"([0-9]{1,3}(?:[ ,][0-9]{3})+|[0-9]+)(?:[.,][0-9]{1,2})?";
const DEV: &str = r"(?:€|euros?\b|eur\b|balles?\b|boules?\b|\$|dollars?\b|usd\b)";
const UNITES: &str =
    r"(?!\s?(?:personnes?|invit[ée]s?|ans?|jours?|minutes?|min\b|heures?|h\b|km|%|pers\b|mois\b))";

const MOTS_LIEN: [&str; 29] = [
    "et", "ou", "à", "a", "de", "d", "du", "des", "la", "le", "les", "un", "une", "pour", "en",
    "entre", "soit", "environ", "autour", "avec", "mais", "donc", "car", "si", "que", "qui", "sur",
    "au", "aux",
];
const UNITES_APRES: [&str; 29] = [
    "la", "le", "l", "par", "pièce", "piece", "chaque", "/", "ht", "ttc", "net", "brut", "min",
    "minimum", "max", "maximum", "maxi", "mini", "en", "pour", "selon", "de", "du", "au", "à", "a",
    "si", "hors", "soit",
];

/// Nombre maximal de prix renvoyés et longueur maximale d'une ligne.
const MAX_PRIX: usize = 15;
const MAX_LONGUEUR: usize = 130;

struct Motifs {
    fourchette: Regex,
    entre: Regex,
    simple: Regex,
    symbole_avant: Regex,
    budget: Regex,
    espaces: Regex,
    retours: Regex,
}

fn compiler(source: &str) -> Option<Regex> {
    Regex::new(source)
        .map_err(|erreur| tracing::error!(%erreur, source, "expression de tarif invalide"))
        .ok()
}

static MOTIFS: LazyLock<Option<Motifs>> = LazyLock::new(|| {
    Some(Motifs {
        fourchette: compiler(&format!(
            r"(?i){NB}\s?{DEV}?\s?(?:-|–|—|à|et|/)\s?{NB}\s?({DEV})"
        ))?,
        entre: compiler(&format!(r"(?i)entre\s+{NB}\s+et\s+{NB}{UNITES}"))?,
        simple: compiler(&format!(r"(?i){NB}\s?({DEV})"))?,
        symbole_avant: compiler(&format!(r"(?:US)?(€|\$)\s?{NB}"))?,
        budget: compiler(&format!(
            r"(?i)budget\s*(?:de|:|d'environ|autour de|max)?\s*{NB}(?!\s?(?:personnes|invit))"
        ))?,
        espaces: compiler(r"[ \t\u{00a0}]+")?,
        retours: compiler(r"\s*\n\s*")?,
    })
});

/// `int(s.replace(" ", "").replace(",", ""))` ; `None` si le nombre dépasse u128.
fn val(s: &str) -> Option<u128> {
    s.chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

/// `"{:,}".format(v).replace(",", " ")` : milliers séparés par une espace.
pub fn fmt(v: u128) -> String {
    let chiffres = v.to_string();
    let mut out = String::with_capacity(chiffres.len() + chiffres.len() / 3);
    for (i, c) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// `round(x)` de Python : arrondi au plus proche, à égalité vers le pair.
pub fn round_python(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        2.0 * (x / 2.0).round()
    } else {
        r
    }
}

fn arrondi_entier(x: f64) -> u128 {
    let r = round_python(x);
    if r.is_finite() && r >= 0.0 {
        // Conversion saturante voulue : les montants sont bornés par `val`.
        r as u128
    } else {
        0
    }
}

/// Port de `_devise_de` (`veille_clients.py:285`).
fn devise_de(symbole: &str, defaut: &'static str) -> &'static str {
    let s = symbole.to_lowercase();
    if s.contains('$') || s.contains("dollar") || s.contains("usd") {
        "$"
    } else if s.contains('€') || s.contains("euro") || s.contains("eur") {
        "€"
    } else {
        defaut
    }
}

fn sans_apostrophes(w: &str) -> String {
    w.to_lowercase().trim_matches(['\'', '’']).to_string()
}

fn lien(w: &str) -> bool {
    MOTS_LIEN.contains(&sans_apostrophes(w).as_str())
}

/// Longueur (octets) consommée par `\s*w1\s+w2…` au début de `texte`, ou 0.
fn consomme(texte: &str, mots: &[&str]) -> usize {
    let mut pos = texte.len() - texte.trim_start().len();
    for (k, mot) in mots.iter().enumerate() {
        if k > 0 {
            let reste = &texte[pos..];
            let blancs = reste.len() - reste.trim_start().len();
            if blancs == 0 {
                return 0;
            }
            pos += blancs;
        }
        if !texte[pos..].starts_with(mot) {
            return 0;
        }
        pos += mot.len();
    }
    pos
}

/// Port de `_contexte` (`veille_clients.py:262`) : (avant, après, octets consommés après).
fn contexte(avant_txt: &str, apres_txt: &str) -> (String, String, usize) {
    let dernier = avant_txt
        .rsplit(['.', ';', '!', '?', '\n', '•', '|', ','])
        .next()
        .unwrap_or("");
    let mots: Vec<&str> = dernier.split_whitespace().collect();
    let mut avant: Vec<&str> = mots[mots.len().saturating_sub(6)..].to_vec();

    let premier = apres_txt
        .split(['.', ';', '!', '?', '\n', '•', '|', ',', '(', ')'])
        .next()
        .unwrap_or("");
    let brut: Vec<&str> = premier.split_whitespace().collect();
    let mut apres: Vec<&str> = Vec::new();
    if brut
        .first()
        .is_some_and(|w| UNITES_APRES.contains(&sans_apostrophes(w).as_str()))
    {
        for (k, w) in brut.iter().take(5).enumerate() {
            if w.ends_with(':') || brut.get(k + 1) == Some(&":") {
                break;
            }
            apres.push(w);
        }
    }
    while avant.last().is_some_and(|w| lien(w)) {
        avant.pop();
    }
    if avant.len() >= 2 {
        if let Some(k) = (0..avant.len() - 1)
            .rev()
            .find(|&k| avant[k].ends_with(':'))
        {
            avant = avant[k + 1..].to_vec();
        }
    }
    while avant
        .first()
        .is_some_and(|w| lien(w) || matches!(*w, ":" | "-" | "–"))
    {
        avant.remove(0);
    }
    while apres.last().is_some_and(|w| lien(w)) {
        apres.pop();
    }
    let conso = if apres.is_empty() {
        0
    } else {
        consomme(apres_txt, &apres)
    };
    (avant.join(" "), apres.join(" "), conso)
}

#[derive(Debug, Clone, Copy)]
struct Zone {
    debut: usize,
    fin: usize,
    bas: u128,
    haut: u128,
    devise: &'static str,
}

fn ajoute(zones: &mut Vec<Zone>, debut: usize, fin: usize, a: u128, b: u128, devise: &'static str) {
    if !zones.iter().any(|z| debut < z.fin && fin > z.debut) {
        zones.push(Zone {
            debut,
            fin,
            bas: a.min(b),
            haut: a.max(b),
            devise,
        });
    }
}

fn devise_choisie(devise: &str) -> &'static str {
    if devise == "$" {
        "$"
    } else {
        "€"
    }
}

/// Port de `extraire_tarifs` (`veille_clients.py:294`) : tous les prix du texte,
/// chacun avec sa description (15 au plus). `taux` = nombre de $ pour 1 €.
pub fn extraire_tarifs(texte: &str, devise: &str, taux: f64) -> Vec<String> {
    let Some(m) = MOTIFS.as_ref() else {
        return Vec::new();
    };
    let devise = devise_choisie(devise);
    let t1 = m.espaces.replace_all(texte, " ");
    let t2 = m.retours.replace_all(&t1, "\n");
    let t = t2.trim();

    let mut zones: Vec<Zone> = Vec::new();
    for c in m.fourchette.captures_iter(t).flatten() {
        if let (Some(g0), Some(g1), Some(g2), Some(g3)) = (c.get(0), c.get(1), c.get(2), c.get(3)) {
            if let (Some(a), Some(b)) = (val(g1.as_str()), val(g2.as_str())) {
                if a.max(b) >= 10 {
                    ajoute(
                        &mut zones,
                        g0.start(),
                        g0.end(),
                        a,
                        b,
                        devise_de(g3.as_str(), devise),
                    );
                }
            }
        }
    }
    for c in m.entre.captures_iter(t).flatten() {
        if let (Some(g0), Some(g1), Some(g2)) = (c.get(0), c.get(1), c.get(2)) {
            if let (Some(a), Some(b)) = (val(g1.as_str()), val(g2.as_str())) {
                if a.min(b) >= 10 && a.max(b) <= 100_000 {
                    ajoute(&mut zones, g1.start(), g0.end(), a, b, devise);
                }
            }
        }
    }
    for c in m.simple.captures_iter(t).flatten() {
        if let (Some(g0), Some(g1), Some(g2)) = (c.get(0), c.get(1), c.get(2)) {
            if let Some(a) = val(g1.as_str()).filter(|a| *a >= 10) {
                ajoute(
                    &mut zones,
                    g0.start(),
                    g0.end(),
                    a,
                    a,
                    devise_de(g2.as_str(), devise),
                );
            }
        }
    }
    for c in m.symbole_avant.captures_iter(t).flatten() {
        if let (Some(g0), Some(g1), Some(g2)) = (c.get(0), c.get(1), c.get(2)) {
            if let Some(a) = val(g2.as_str()).filter(|a| *a >= 10) {
                let dev = if g1.as_str() == "$" { "$" } else { "€" };
                ajoute(&mut zones, g0.start(), g0.end(), a, a, dev);
            }
        }
    }
    for c in m.budget.captures_iter(t).flatten() {
        if let (Some(g0), Some(g1)) = (c.get(0), c.get(1)) {
            if let Some(a) = val(g1.as_str()).filter(|a| *a >= 50) {
                ajoute(&mut zones, g1.start(), g0.end(), a, a, devise);
            }
        }
    }

    zones.sort_by_key(|z| (z.debut, z.fin, z.bas, z.haut));
    let mut sortie: Vec<String> = Vec::new();
    let mut borne = 0;
    for (i, z) in zones.iter().enumerate() {
        let suivant = zones.get(i + 1).map_or(t.len(), |s| s.debut);
        let avant_txt = t.get(borne.min(z.debut)..z.debut).unwrap_or("");
        let apres_txt = t.get(z.fin..suivant.max(z.fin)).unwrap_or("");
        let (avant, apres, conso) = contexte(avant_txt, apres_txt);
        borne = z.fin + conso;
        let mut prix = if z.haut != z.bas {
            format!("{}–{} {}", fmt(z.bas), fmt(z.haut), z.devise)
        } else {
            format!("{} {}", fmt(z.bas), z.devise)
        };
        if z.devise != devise && taux > 0.0 {
            let k = if z.devise == "$" { 1.0 / taux } else { taux };
            #[allow(clippy::cast_precision_loss)] // montants d'annonces : bien en deçà de 2^53
            let (a, b) = (
                arrondi_entier(z.bas as f64 * k),
                arrondi_entier(z.haut as f64 * k),
            );
            let conv = if z.haut != z.bas {
                format!("{}–{}", fmt(a), fmt(b))
            } else {
                fmt(a)
            };
            prix.push_str(&format!(" (≈ {conv} {devise})"));
        }
        let ligne: String = [avant.as_str(), prix.as_str(), apres.as_str()]
            .iter()
            .filter(|x| !x.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_LONGUEUR)
            .collect();
        if !sortie.contains(&ligne) {
            sortie.push(ligne);
        }
    }
    sortie.truncate(MAX_PRIX);
    sortie
}

/// Port de `extraire_tarif` : premier prix trouvé, ou "".
pub fn extraire_tarif(texte: &str, devise: &str, taux: f64) -> String {
    extraire_tarifs(texte, devise, taux)
        .into_iter()
        .next()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eur(t: &str) -> Vec<String> {
        extraire_tarifs(t, "€", 1.08)
    }

    #[test]
    fn budget_sans_symbole() {
        assert_eq!(eur("Budget 1500"), vec!["Budget 1 500 €"]);
        assert_eq!(
            eur("budget de 40"),
            Vec::<String>::new(),
            "budget < 50 ignoré"
        );
    }

    #[test]
    fn fourchette_avec_contexte() {
        assert_eq!(
            eur("Mariage le 12 juin, budget entre 800 et 1200€"),
            vec!["budget 800–1 200 €"]
        );
        assert_eq!(eur("90€ - 150€"), vec!["90–150 €"]);
    }

    #[test]
    fn grille_tarifaire_docstring() {
        assert_eq!(
            eur("Shorts : 20 € pièce, Clips (3 min) : 200 € HT"),
            vec!["Shorts : 20 € pièce", "Clips (3 min) : 200 € HT"]
        );
    }

    #[test]
    fn conversion_dollar_vers_euro() {
        assert_eq!(
            eur("Paying $500 for a video"),
            vec!["Paying 500 $ (≈ 463 €)"]
        );
        assert_eq!(eur("US$200"), vec!["200 $ (≈ 185 €)"]);
    }

    #[test]
    fn arrondi_bancaire() {
        assert_eq!(round_python(52.5), 52.0);
        assert_eq!(round_python(53.5), 54.0);
        assert_eq!(round_python(-0.4), -0.0);
        assert_eq!(extraire_tarifs("35 €", "$", 1.5), vec!["35 € (≈ 52 $)"]);
    }

    #[test]
    fn formats_de_nombres() {
        assert_eq!(eur("1,500 euros"), vec!["1 500 €"]);
        assert_eq!(eur("150,50 €"), vec!["150 €"]);
        assert_eq!(eur("1 200 000 €"), vec!["1 200 000 €"]);
        assert_eq!(eur("5 €"), Vec::<String>::new(), "moins de 10 ignoré");
    }

    #[test]
    fn balles_prend_la_devise_choisie() {
        assert_eq!(extraire_tarifs("100 balles", "$", 1.08), vec!["100 $"]);
        assert_eq!(eur("100 balles"), vec!["100 €"]);
    }

    #[test]
    fn doublons_retires() {
        assert_eq!(eur("100€ 100€"), vec!["100 €"]);
    }

    #[test]
    fn entre_avec_unites_exclues() {
        assert_eq!(eur("entre 20 et 30 personnes"), Vec::<String>::new());
        // Parité Python (bizarrerie du retour arrière, signalée B15) : « 150 invités »
        // fait reculer `\d+` jusqu'à « 15 », et « entre 100 et 15 » est pris pour un prix.
        assert_eq!(eur("entre 100 et 150 invités"), vec!["15–100 €"]);
    }

    #[test]
    fn retours_a_la_ligne_coupent_le_contexte() {
        assert_eq!(eur("Bonjour\nTarif : 300 €"), vec!["Tarif : 300 €"]);
    }

    #[test]
    fn premier_tarif() {
        assert_eq!(extraire_tarif("rien", "€", 1.08), "");
        assert_eq!(extraire_tarif("50 € puis 80 €", "€", 1.08), "50 €");
    }

    #[test]
    fn fmt_milliers() {
        assert_eq!(fmt(0), "0");
        assert_eq!(fmt(999), "999");
        assert_eq!(fmt(1000), "1 000");
        assert_eq!(fmt(1_234_567), "1 234 567");
    }
}
