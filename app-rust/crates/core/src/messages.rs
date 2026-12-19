//! Message proposé pour répondre à une annonce, selon son type de vidéo.
//!
//! Port de `messageType`, `modeleDe`, `modeleDefaut` et `liste`
//! (`interface.html:243-259`), avec la sémantique JavaScript d'origine
//! (valeurs « vraies », `split(/\s+/)`, `\w` ASCII, remplacements uniques).

use serde_json::{Map, Value};

/// Projet au vouvoiement, par type (`PROJET`).
fn projet(t: &str) -> &'static str {
    match t {
        "Mariage" => "pour votre mariage",
        "Entreprise" => "pour votre entreprise",
        "Événement" => "pour votre événement",
        "Clip" => "pour votre clip",
        "Immobilier" => "pour vos biens immobiliers",
        "Gaming" => "pour votre contenu gaming",
        "YouTube" => "pour votre chaîne YouTube",
        "Vlog" => "pour vos vlogs",
        "Storytelling" => "pour votre projet de storytelling",
        "Documentaire" => "pour votre documentaire",
        "Court-métrage" => "pour votre court-métrage",
        "Série" => "pour votre série",
        "Film" => "pour votre film",
        "Publicité" => "pour votre publicité",
        "Interview" => "pour vos interviews",
        "Podcast" => "pour votre podcast",
        "Motion design" => "pour votre motion design",
        "Réseaux sociaux" => "pour vos réseaux sociaux",
        "Sport" => "pour votre événement sportif",
        "Drone" => "pour des prises de vue par drone",
        _ => "pour votre projet vidéo",
    }
}

/// Projet au tutoiement (`PROJET_TU`).
fn projet_tu(t: &str) -> &'static str {
    match t {
        "Gaming" => "pour ton contenu gaming",
        "YouTube" => "pour ta chaîne YouTube",
        "Vlog" => "pour tes vlogs",
        "Réseaux sociaux" => "pour tes réseaux sociaux",
        "Podcast" => "pour ton podcast",
        "Interview" => "pour tes interviews",
        _ => "pour ton projet vidéo",
    }
}

/// Famille de modèle (`FAMILLE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Famille {
    Mariage,
    Createur,
    Pro,
    Creatif,
}

pub fn famille(t: &str) -> Option<Famille> {
    Some(match t {
        "Mariage" => Famille::Mariage,
        "Gaming" | "YouTube" | "Vlog" | "Réseaux sociaux" | "Podcast" | "Interview" => {
            Famille::Createur
        }
        "Entreprise" | "Publicité" | "Immobilier" | "Événement" | "Sport" | "Drone" => {
            Famille::Pro
        }
        "Clip" | "Film" | "Court-métrage" | "Documentaire" | "Série" | "Storytelling"
        | "Motion design" => Famille::Creatif,
        _ => return None,
    })
}

/// Modèle général (`MODELE`).
pub const MODELE: &str = "Bonjour {prenom},\n\nJ'ai vu votre annonce : vous cherchez quelqu'un {projet}{lieu}. Ce type de projet est tout à fait dans mes cordes : je suis {nom}, {metier}.\n\n{competences}\n\n{projets}\n\n{liens}\n\n{tarif}\nSi vous le souhaitez, je peux vous envoyer un devis adapté ou en discuter par message ou par téléphone.\n\nBien cordialement,\n{nom}";

const MODELE_MARIAGE: &str = "Bonjour {prenom},\n\nFélicitations pour votre mariage ! J'ai vu votre annonce : vous cherchez quelqu'un {projet}{lieu}. Je suis {nom}, {metier}, et j'aime garder des souvenirs fidèles et émouvants de cette journée, de la cérémonie à la soirée.\n\n{competences}\n\n{projets}\n\n{liens}\n\n{tarif}\nSi vous le souhaitez, je peux vous présenter mes formules et vous préparer un devis adapté à votre date et à votre lieu.\n\nBien cordialement,\n{nom}";

const MODELE_CREATEUR: &str = "Salut {prenom},\n\nJ'ai vu ton annonce : tu cherches un monteur {projet_tu}. Je suis {nom}, {metier}, et j'aime les montages dynamiques qui gardent l'attention du début à la fin.\n\n{competences}\n\n{projets}\n\n{liens}\n\n{tarif}\nSi ça t'intéresse, envoie-moi quelques détails (durée des vidéos, style, rythme de publication) et je te propose un essai ou un devis.\n\n{nom}";

const MODELE_PRO: &str = "Bonjour {prenom},\n\nJ'ai pris connaissance de votre demande : vous recherchez un prestataire vidéo {projet}{lieu}. Je suis {nom}, {metier}, et j'accompagne des professionnels dans la création de contenus clairs et soignés.\n\n{competences}\n\n{projets}\n\n{liens}\n\n{tarif}\nJe peux vous envoyer une proposition chiffrée et un planning dès que nous aurons échangé sur vos objectifs.\n\nCordialement,\n{nom}";

const MODELE_CREATIF: &str = "Bonjour {prenom},\n\nVotre projet m'intéresse : vous cherchez quelqu'un {projet}{lieu}. Je suis {nom}, {metier}, et j'aime donner une vraie identité visuelle et un bon rythme à ce type de projet.\n\n{competences}\n\n{projets}\n\n{liens}\n\n{tarif}\nSi vous le souhaitez, parlons-en : je peux vous proposer un devis adapté et quelques idées de réalisation.\n\nBien cordialement,\n{nom}";

/// `modeleDefaut(t)` : modèle de la famille du type, sinon le modèle général.
pub fn modele_defaut(t: &str) -> &'static str {
    match famille(t) {
        Some(Famille::Mariage) => MODELE_MARIAGE,
        Some(Famille::Createur) => MODELE_CREATEUR,
        Some(Famille::Pro) => MODELE_PRO,
        Some(Famille::Creatif) => MODELE_CREATIF,
        None => MODELE,
    }
}

/// Texte « vrai » au sens JS (chaîne non vide) ; les non-chaînes comptent comme vides.
fn texte_vrai(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn sous_texte<'a>(moi: &'a Map<String, Value>, objet: &str, t: &str) -> Option<&'a str> {
    texte_vrai(moi.get(objet).and_then(|o| o.get(t)))
}

/// Objet de `moi` qui garde, par type de vidéo, les compétences, projets ou liens.
pub fn objet_par_type(cle: &str) -> Option<&'static str> {
    match cle {
        "competences" => Some("competences_types"),
        "projets" => Some("portfolios"),
        "liens" => Some("liens_types"),
        _ => None,
    }
}

/// Compétences, projets ou liens d'un type : sa valeur propre si elle existe (même vide :
/// le type a été réglé à part), sinon le texte général de `moi` (valeur de départ).
pub fn champ_du_type(moi: &Map<String, Value>, cle: &str, t: &str) -> String {
    let propre = objet_par_type(cle)
        .and_then(|o| moi.get(o))
        .and_then(|o| o.get(t))
        .and_then(Value::as_str);
    propre
        .or_else(|| moi.get(cle).and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

/// `modeleDe(t)` : modèle propre au type, sinon `moi.modele`, sinon le modèle par défaut.
pub fn modele_de(moi: &Map<String, Value>, t: &str) -> String {
    sous_texte(moi, "modeles", t)
        .or_else(|| texte_vrai(moi.get("modele")))
        .unwrap_or_else(|| modele_defaut(t))
        .to_string()
}

/// Modèle de référence pour décider s'il faut enregistrer un modèle édité
/// (`garde`, `interface.html:313`) : `moi.modele` ou le modèle par défaut.
pub fn doit_enregistrer_modele(moi: &Map<String, Value>, t: &str, texte: &str) -> bool {
    let reference = texte_vrai(moi.get("modele")).unwrap_or_else(|| modele_defaut(t));
    let saisi = trim_js(texte);
    !saisi.is_empty() && saisi != trim_js(reference)
}

/// Blancs de `String.prototype.trim` (espaces Unicode, fins de ligne, BOM).
fn blanc_js(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(blanc_js)
}

/// `liste(s, titre)` : lignes « Titre | lien » en puces « - Titre : lien ».
fn liste(s: &str, titre: &str) -> String {
    let lignes: Vec<String> = s
        .split('\n')
        .map(trim_js)
        .filter(|x| !x.is_empty())
        .map(|x| {
            let mut morceaux = x.split('|').map(trim_js);
            let a = morceaux.next().unwrap_or("");
            match morceaux.next().filter(|b| !b.is_empty()) {
                Some(b) => format!("- {a} : {b}"),
                None => format!("- {a}"),
            }
        })
        .collect();
    if lignes.is_empty() {
        String::new()
    } else {
        format!("{titre}\n{}", lignes.join("\n"))
    }
}

/// `(auteur||'').split(/\s+/)[0]||''` : vide si l'auteur commence par un blanc.
fn prenom(auteur: &str) -> String {
    auteur.split(blanc_js).next().unwrap_or("").to_string()
}

/// Données d'une annonce utiles au message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annonce<'a> {
    pub type_: &'a str,
    pub auteur: &'a str,
    pub lieu: &'a str,
    pub tarifs: &'a [String],
}

fn variable(cle: &str, a: &Annonce<'_>, moi: &Map<String, Value>) -> Option<String> {
    let t = a.type_;
    Some(match cle {
        "prenom" => prenom(a.auteur),
        "projet" => projet(t).to_string(),
        "projet_tu" => projet_tu(t).to_string(),
        "lieu" if !a.lieu.is_empty() && a.lieu != "—" => format!(" à {}", a.lieu),
        "lieu" => String::new(),
        "nom" => texte_vrai(moi.get("nom"))
            .unwrap_or("[votre nom]")
            .to_string(),
        "metier" => texte_vrai(moi.get("metier"))
            .unwrap_or("vidéaste")
            .to_string(),
        "competences" => match champ_du_type(moi, "competences", t) {
            c if c.is_empty() => String::new(),
            c => format!("Mes compétences : {c}"),
        },
        "projets" => liste(
            &champ_du_type(moi, "projets", t),
            "Quelques-unes de mes réalisations :",
        ),
        "liens" => liste(&champ_du_type(moi, "liens", t), "Pour voir mon travail :"),
        "tarif" if !a.tarifs.is_empty() => format!(
            "Bien noté pour le budget indiqué ({}).",
            a.tarifs.join(" ; ")
        ),
        "tarif" => String::new(),
        _ => return None,
    })
}

/// `.replace(/\{(\w+)\}/g, …)` en un seul passage ; clé inconnue laissée telle quelle.
fn remplacer_variables(modele: &str, a: &Annonce<'_>, moi: &Map<String, Value>) -> String {
    let mut out = String::with_capacity(modele.len() * 2);
    let mut reste = modele;
    while let Some(ouv) = reste.find('{') {
        out.push_str(&reste[..ouv]);
        let apres = &reste[ouv + 1..];
        let longueur = apres
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if longueur > 0 && apres.as_bytes().get(longueur) == Some(&b'}') {
            let cle = &apres[..longueur];
            match variable(cle, a, moi) {
                Some(v) => out.push_str(&v),
                None => {
                    out.push('{');
                    out.push_str(cle);
                    out.push('}');
                }
            }
            reste = &apres[longueur + 1..];
        } else {
            out.push('{');
            reste = apres;
        }
    }
    out.push_str(reste);
    out
}

/// Port de `messageType(f)` (`interface.html:255`).
pub fn message(a: &Annonce<'_>, moi: &Map<String, Value>) -> String {
    let mut s = remplacer_variables(&modele_de(moi, a.type_), a, moi);
    // .replace(/(Bonjour|Salut) ,/, '$1,') : première occurrence seulement
    let premiere = ["Bonjour ,", "Salut ,"]
        .iter()
        .filter_map(|m| s.find(m).map(|i| (i, *m)))
        .min();
    if let Some((i, motif)) = premiere {
        s.replace_range(i..i + motif.len(), &motif.replace(" ,", ","));
    }
    // .replace(/[ \t]+\n/g, '\n')
    let lignes: Vec<&str> = s.split('\n').collect();
    let dernier = lignes.len().saturating_sub(1);
    let s: String = lignes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i < dernier {
                l.trim_end_matches([' ', '\t'])
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    // .replace(/\n{3,}/g, '\n\n')
    let mut compacte = String::with_capacity(s.len());
    let mut sauts = 0;
    for c in s.chars() {
        if c == '\n' {
            sauts += 1;
            if sauts <= 2 {
                compacte.push(c);
            }
        } else {
            sauts = 0;
            compacte.push(c);
        }
    }
    trim_js(&compacte).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn moi(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    #[test]
    fn profil_vide_modele_general() {
        let a = Annonce {
            type_: "—",
            auteur: "",
            lieu: "—",
            tarifs: &[],
        };
        assert_eq!(
            message(&a, &Map::new()),
            "Bonjour,\n\nJ'ai vu votre annonce : vous cherchez quelqu'un pour votre projet vidéo. Ce type de projet est tout à fait dans mes cordes : je suis [votre nom], vidéaste.\n\nSi vous le souhaitez, je peux vous envoyer un devis adapté ou en discuter par message ou par téléphone.\n\nBien cordialement,\n[votre nom]"
        );
    }

    #[test]
    fn mariage_complet() {
        let tarifs = vec!["budget 800–1 200 €".to_string()];
        let a = Annonce {
            type_: "Mariage",
            auteur: "Marie Dupont",
            lieu: "Bordeaux",
            tarifs: &tarifs,
        };
        let m = moi(
            json!({"nom": "Dragks", "metier": "monteur vidéo", "competences": "drone, 4K",
                           "projets": "Mariage A | https://a.fr\nTeaser", "liens": "Site | https://d.fr"}),
        );
        assert_eq!(
            message(&a, &m),
            "Bonjour Marie,\n\nFélicitations pour votre mariage ! J'ai vu votre annonce : vous cherchez quelqu'un pour votre mariage à Bordeaux. Je suis Dragks, monteur vidéo, et j'aime garder des souvenirs fidèles et émouvants de cette journée, de la cérémonie à la soirée.\n\nMes compétences : drone, 4K\n\nQuelques-unes de mes réalisations :\n- Mariage A : https://a.fr\n- Teaser\n\nPour voir mon travail :\n- Site : https://d.fr\n\nBien noté pour le budget indiqué (budget 800–1 200 €).\nSi vous le souhaitez, je peux vous présenter mes formules et vous préparer un devis adapté à votre date et à votre lieu.\n\nBien cordialement,\nDragks"
        );
    }

    #[test]
    fn competences_projets_liens_propres_au_type() {
        let m = moi(json!({
            "competences": "général", "projets": "Défaut | x", "liens": "Site | s",
            "competences_types": {"Gaming": "OBS, montage rapide", "Vlog": ""},
            "liens_types": {"Gaming": "Twitch | t"},
        }));
        assert_eq!(
            champ_du_type(&m, "competences", "Gaming"),
            "OBS, montage rapide"
        );
        // Type jamais réglé : il reprend les textes généraux.
        assert_eq!(champ_du_type(&m, "competences", "YouTube"), "général");
        assert_eq!(champ_du_type(&m, "projets", "YouTube"), "Défaut | x");
        // Type vidé à part : il reste vide, sans reprendre le texte général.
        assert_eq!(champ_du_type(&m, "competences", "Vlog"), "");
        let a = |t| Annonce {
            type_: t,
            auteur: "Léo",
            lieu: "—",
            tarifs: &[],
        };
        let g = message(&a("Gaming"), &m);
        assert!(g.contains("Mes compétences : OBS, montage rapide"), "{g}");
        assert!(
            g.contains("- Twitch : t") && !g.contains("- Site : s"),
            "{g}"
        );
        let y = message(&a("YouTube"), &m);
        assert!(
            y.contains("Mes compétences : général") && y.contains("- Site : s"),
            "{y}"
        );
        assert!(!message(&a("Vlog"), &m).contains("Mes compétences"));
    }

    #[test]
    fn createur_tutoie_et_portfolio_du_type() {
        let a = Annonce {
            type_: "Gaming",
            auteur: " Léo",
            lieu: "—",
            tarifs: &[],
        };
        let m =
            moi(json!({"projets": "Défaut | x", "portfolios": {"Gaming": "Frag | https://g.fr"}}));
        let s = message(&a, &m);
        assert!(
            s.starts_with(
                "Salut,\n\nJ'ai vu ton annonce : tu cherches un monteur pour ton contenu gaming."
            ),
            "{s}"
        );
        assert!(s.contains("- Frag : https://g.fr"));
        assert!(!s.contains("Défaut"));
    }

    #[test]
    fn priorites_des_modeles() {
        let m =
            moi(json!({"modele": "Global {nom}", "modeles": {"Clip": "Clip {inconnu} {prenom}"}}));
        assert_eq!(modele_de(&m, "Clip"), "Clip {inconnu} {prenom}");
        assert_eq!(modele_de(&m, "Mariage"), "Global {nom}");
        assert_eq!(modele_de(&Map::new(), "Clip"), MODELE_CREATIF);
        let a = Annonce {
            type_: "Clip",
            auteur: "Zoé",
            lieu: "",
            tarifs: &[],
        };
        assert_eq!(
            message(&a, &m),
            "Clip {inconnu} Zoé",
            "clé inconnue conservée"
        );
    }

    #[test]
    fn enregistrement_seulement_si_different() {
        let m = Map::new();
        assert!(!doit_enregistrer_modele(
            &m,
            "Mariage",
            &format!("  {MODELE_MARIAGE}\n")
        ));
        assert!(!doit_enregistrer_modele(&m, "Mariage", "   "));
        assert!(doit_enregistrer_modele(&m, "Mariage", "Mon modèle"));
    }

    #[test]
    fn familles_completes() {
        for t in crate::models::config::TYPES {
            assert!(famille(t).is_some(), "{t} sans famille");
            assert_ne!(projet(t), "pour votre projet vidéo", "{t} sans projet");
        }
    }
}
