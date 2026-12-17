//! Liste des annonces, fiche d'une annonce et bilan.
//!
//! Port de `prospects`, `fiche`, `_a_saisir`, `_age_min` et `bilan`
//! (`Search_Clients_V1.py:400-520`). Les champs calculés (visibilité, type,
//! tarifs, lieu, résumé) sont mis en cache par annonce et recalculés quand la
//! configuration d'analyse change (`CACHE`).

use std::collections::HashMap;

use chrono::NaiveDateTime;
use serde::Serialize;

use crate::engine::resume::{resumer, LONGUEUR_RESUME};
use crate::engine::rules::{Regles, AUCUN_TYPE};
use crate::engine::tarifs::extraire_tarifs;
use crate::engine::text::normaliser;
use crate::models::config::Config;
use crate::services::db::{Contactes, Ligne, LigneBilan, A_CONTACTER, FORMAT_DATE};

/// Champs calculés d'une annonce (`CACHE["lignes"][id]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calcul {
    pub visible: bool,
    pub type_: String,
    pub tarifs: Vec<String>,
    pub lieu: String,
    pub resume: String,
}

/// Une annonce visible avec affichage (`/api/prospects`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prospect {
    pub id: i64,
    pub score: i64,
    pub date: String,
    pub reseau: String,
    pub titre: String,
    pub url: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub tarifs: Vec<String>,
    pub tarif: String,
    pub lieu: String,
    pub resume: String,
    pub reponses: Option<i64>,
    pub auteur: String,
    pub publie: bool,
    pub statut: String,
    pub note: String,
    pub rappel: String,
    pub rappel_du: bool,
    pub contacte_le: String,
    pub deja: String,
    pub saisir: bool,
}

/// Fiche complète d'une annonce (`/api/fiche`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fiche {
    pub id: i64,
    pub score: i64,
    pub date: String,
    pub publie: bool,
    pub reseau: String,
    pub titre: String,
    pub texte: String,
    pub url: String,
    pub reponses: Option<i64>,
    pub auteur: String,
    pub profil: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub tarifs: Vec<String>,
    pub lieu: String,
    pub resume: String,
    pub statut: String,
    pub note: String,
    pub rappel: String,
    pub contacte_le: String,
    pub deja: String,
}

/// Cache des champs calculés, valable pour une signature de configuration.
#[derive(Debug, Default)]
pub struct Cache {
    signature: String,
    lignes: HashMap<i64, Calcul>,
}

impl Cache {
    /// Vide le cache (après « Vider la liste » ou une restauration).
    pub fn vider(&mut self) {
        self.lignes.clear();
    }

    fn preparer(&mut self, regles: &Regles) {
        if self.signature != regles.signature() {
            self.signature = regles.signature().to_string();
            self.lignes.clear();
        }
    }
}

/// Vrai si l'annonce passe les filtres : réseau actif, pas exclue, et un
/// mot-clé présent (sauf envoi manuel, jamais filtré par les mots-clés).
pub fn visible(source: &str, n: &str, regles: &Regles) -> bool {
    let manuel = source.to_lowercase().contains("manuel");
    regles.actif(source)
        && regles.exclu(n).is_empty()
        && (manuel || regles.cle(n))
        && crate::engine::lexique::domaine_video(source, n)
}

fn statut_ou_defaut(statut: &str) -> String {
    if statut.is_empty() {
        A_CONTACTER.to_string()
    } else {
        statut.to_string()
    }
}

/// Calcule les champs d'une annonce.
pub fn calculer(l: &Ligne, regles: &Regles, config: &Config) -> Calcul {
    let texte = l.texte();
    let n = normaliser(texte);
    let (devise, taux) = config.devtaux();
    Calcul {
        visible: visible(&l.source, &n, regles),
        type_: regles.type_de(&n),
        tarifs: extraire_tarifs(texte, devise, taux),
        lieu: regles.lieu(&n),
        resume: resumer(texte, LONGUEUR_RESUME, regles),
    }
}

/// Port de `_age_min` : minutes écoulées depuis une date `AAAA-MM-JJ HH:MM`.
fn age_minutes(s: &str, maintenant: NaiveDateTime) -> Option<f64> {
    let d: String = s.chars().take(16).collect();
    let t = NaiveDateTime::parse_from_str(&d, FORMAT_DATE).ok()?;
    // Précision suffisante : des minutes, sur quelques années au plus.
    #[allow(clippy::cast_precision_loss)]
    Some((maintenant - t).num_milliseconds() as f64 / 60_000.0)
}

/// Port de `_a_saisir` : ⚡ annonce récente, avec peu de réponses, pas encore contactée.
/// B7 : un réglage à 0 est respecté.
pub fn a_saisir(
    statut: &str,
    reponses: Option<i64>,
    date: &str,
    config: &Config,
    maintenant: NaiveDateTime,
) -> bool {
    if statut != A_CONTACTER {
        return false;
    }
    let minutes = config.entier("saisir_minutes", 60);
    let max_reponses = config.entier("saisir_reponses", 3);
    #[allow(clippy::cast_precision_loss)]
    let recent = age_minutes(date, maintenant).is_some_and(|age| age <= minutes as f64);
    recent && reponses.is_none_or(|r| r <= max_reponses)
}

/// Port de `prospects` : annonces visibles, dans l'ordre de la base.
pub fn prospects(
    lignes: Vec<Ligne>,
    contactes: &Contactes,
    regles: &Regles,
    config: &Config,
    cache: &mut Cache,
    maintenant: NaiveDateTime,
) -> Vec<Prospect> {
    cache.preparer(regles);
    let aujourdhui = maintenant.format("%Y-%m-%d").to_string();
    let mut out = Vec::new();
    for l in lignes {
        let calc = cache
            .lignes
            .entry(l.id)
            .or_insert_with(|| calculer(&l, regles, config));
        if !calc.visible {
            continue;
        }
        let statut = statut_ou_defaut(&l.statut);
        out.push(Prospect {
            id: l.id,
            score: l.score,
            date: l.date().to_string(),
            reseau: l.source.clone(),
            url: l.url.clone(),
            type_: calc.type_.clone(),
            tarif: calc.tarifs.first().cloned().unwrap_or_default(),
            tarifs: calc.tarifs.clone(),
            lieu: calc.lieu.clone(),
            resume: calc.resume.clone(),
            reponses: l.reponses,
            publie: !l.date_pub.is_empty(),
            rappel_du: !l.rappel.is_empty() && l.rappel <= aujourdhui,
            deja: contactes.deja(l.id, &statut, &l.auteur, &l.profil),
            saisir: a_saisir(&statut, l.reponses, l.date(), config, maintenant),
            statut,
            titre: l.titre,
            auteur: l.auteur,
            note: l.note,
            rappel: l.rappel,
            contacte_le: l.contacte_le,
        });
    }
    out
}

/// Port de `fiche` : toutes les informations d'une annonce, visible ou non.
pub fn fiche(l: Ligne, contactes: &Contactes, regles: &Regles, config: &Config) -> Fiche {
    let c = calculer(&l, regles, config);
    let statut = statut_ou_defaut(&l.statut);
    Fiche {
        id: l.id,
        score: l.score,
        date: l.date().to_string(),
        publie: !l.date_pub.is_empty(),
        reseau: l.source.clone(),
        texte: l.texte().to_string(),
        url: l.url.clone(),
        reponses: l.reponses,
        type_: c.type_,
        tarifs: c.tarifs,
        lieu: c.lieu,
        resume: c.resume,
        deja: contactes.deja(l.id, &statut, &l.auteur, &l.profil),
        statut,
        titre: l.titre,
        auteur: l.auteur,
        profil: l.profil,
        note: l.note,
        rappel: l.rappel,
        contacte_le: l.contacte_le,
    }
}

/// Une ligne du bilan (par type de vidéo ou par réseau).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LigneTaux {
    pub nom: String,
    pub total: u64,
    pub contactes: u64,
    pub gagnes: u64,
    pub perdus: u64,
    pub taux: Option<f64>,
}

/// Résultat de `bilan` : entonnoir global et taux de gain.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bilan {
    pub types: Vec<LigneTaux>,
    pub reseaux: Vec<LigneTaux>,
    pub total: u64,
    pub contactes: u64,
    pub gagnes: u64,
    pub perdus: u64,
}

const TRAITES: [&str; 4] = ["Contacté", "Relancé", "Gagné", "Perdu"];
/// Nom du groupe des annonces sans type reconnu.
pub const SANS_TYPE: &str = "Autre / non classé";

/// Groupes dans l'ordre de première apparition (dict Python).
#[derive(Default)]
struct Groupes {
    ordre: Vec<LigneTaux>,
    index: HashMap<String, usize>,
}

impl Groupes {
    fn ajouter(&mut self, nom: &str, statut: &str) -> &LigneTaux {
        let i = *self.index.entry(nom.to_string()).or_insert_with(|| {
            self.ordre.push(LigneTaux {
                nom: nom.to_string(),
                total: 0,
                contactes: 0,
                gagnes: 0,
                perdus: 0,
                taux: None,
            });
            self.ordre.len() - 1
        });
        let x = &mut self.ordre[i];
        x.total += 1;
        x.contactes += u64::from(TRAITES.contains(&statut));
        x.gagnes += u64::from(statut == "Gagné");
        x.perdus += u64::from(statut == "Perdu");
        x
    }

    fn trier(mut self) -> Vec<LigneTaux> {
        for x in &mut self.ordre {
            #[allow(clippy::cast_precision_loss)] // compteurs d'annonces
            let taux = (x.contactes > 0).then(|| x.gagnes as f64 / x.contactes as f64);
            x.taux = taux;
        }
        // tri stable, comme `sorted` : gagnés, puis contactés, puis total, décroissants
        self.ordre.sort_by(|a, b| {
            (b.gagnes, b.contactes, b.total).cmp(&(a.gagnes, a.contactes, a.total))
        });
        self.ordre
    }
}

/// Port de `bilan` : entonnoir et taux de gain par type de vidéo et par réseau.
pub fn bilan(lignes: &[LigneBilan], regles: &Regles) -> Bilan {
    let mut types = Groupes::default();
    let mut reseaux = Groupes::default();
    let (mut total, mut contactes, mut gagnes, mut perdus) = (0, 0, 0, 0);
    for l in lignes {
        let texte = if l.extrait.is_empty() {
            &l.titre
        } else {
            &l.extrait
        };
        let n = normaliser(texte);
        if !visible(&l.source, &n, regles) {
            continue;
        }
        let tp = regles.type_de(&n);
        let nom = if tp == AUCUN_TYPE {
            SANS_TYPE
        } else {
            tp.as_str()
        };
        types.ajouter(nom, &l.statut);
        total += 1;
        contactes += u64::from(TRAITES.contains(&l.statut.as_str()));
        gagnes += u64::from(l.statut == "Gagné");
        perdus += u64::from(l.statut == "Perdu");
        reseaux.ajouter(l.source.split(' ').next().unwrap_or(""), &l.statut);
    }
    Bilan {
        types: types.trier(),
        reseaux: reseaux.trier(),
        total,
        contactes,
        gagnes,
        perdus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::db::{Base, Nouvelle};
    use crate::Result;
    use serde_json::{json, Map, Value};

    fn quand(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, FORMAT_DATE).unwrap_or_default()
    }

    fn nv(url: &str, source: &str, texte: &str, statut: &str, date: &str) -> Nouvelle {
        Nouvelle {
            url: url.into(),
            source: source.into(),
            titre: "titre".into(),
            extrait: texte.into(),
            score: 10,
            statut: statut.into(),
            trouve_le: date.into(),
            ..Nouvelle::default()
        }
    }

    fn config(patch: Value) -> Config {
        let mut c = Config::default();
        if let Value::Object(m) = patch {
            let _ = c.appliquer(m);
        } else {
            let _ = c.appliquer(Map::new());
        }
        c
    }

    #[test]
    fn liste_filtree_et_calculee() -> Result<()> {
        let b = Base::en_memoire()?;
        let demande = "Je cherche un vidéaste pour mon mariage à Bordeaux, budget 800€";
        b.inserer(&nv(
            "https://facebook.com/1",
            "Facebook (scan)",
            demande,
            "",
            "2026-12-16 13:40",
        ))?;
        b.inserer(&nv(
            "https://facebook.com/2",
            "Facebook (scan)",
            "Rien à voir avec la vidéo",
            "",
            "2026-12-16 13:00",
        ))?;
        b.inserer(&nv(
            "https://exemple.fr/3",
            "Manuel",
            "Rien à voir",
            "",
            "2026-12-16 12:00",
        ))?;
        b.inserer(&nv(
            "https://tiktok.com/4",
            "TikTok (scan)",
            demande,
            "",
            "2026-12-16 11:00",
        ))?;
        let c = config(json!({"reseaux_actifs": ["Facebook"]}));
        let r = Regles::depuis(&c);
        let mut cache = Cache::default();
        let p = prospects(
            b.lignes(false)?,
            &b.contactes()?,
            &r,
            &c,
            &mut cache,
            quand("2026-12-16 14:00"),
        );
        let ids: Vec<i64> = p.iter().map(|x| x.id).collect();
        assert_eq!(
            ids,
            [1, 3],
            "sans mot-clé masqué ; manuel toujours là ; TikTok décoché (B5)"
        );
        let x = &p[0];
        assert_eq!(
            (x.type_.as_str(), x.lieu.as_str(), x.tarif.as_str()),
            ("Mariage", "Bordeaux", "budget 800 €")
        );
        assert_eq!(
            (x.statut.as_str(), x.saisir, x.publie),
            (A_CONTACTER, true, false)
        );
        assert!(!p[1].saisir, "détectée il y a 2 h : plus à saisir");
        assert_eq!(cache.lignes.len(), 4);

        let c2 = config(json!({"reseaux_actifs": ["Facebook", "TikTok"]}));
        let r2 = Regles::depuis(&c2);
        let p2 = prospects(
            b.lignes(false)?,
            &b.contactes()?,
            &r2,
            &c2,
            &mut cache,
            quand("2026-12-16 14:00"),
        );
        assert_eq!(p2.len(), 3, "cache recalculé quand la configuration change");
        Ok(())
    }

    #[test]
    fn saisir_rappel_et_fiche() -> Result<()> {
        let b = Base::en_memoire()?;
        let mut a = nv(
            "https://facebook.com/1",
            "Facebook (scan)",
            "Je cherche un monteur",
            "Contacté",
            "2026-12-10 10:00",
        );
        a.rappel = "2026-12-16".into();
        a.auteur = "Marie".into();
        b.inserer(&a)?;
        let mut a2 = nv(
            "https://facebook.com/2",
            "Facebook (manuel)",
            "Je cherche un monteur",
            "",
            "2026-12-16 13:59",
        );
        a2.auteur = "marie ".into();
        a2.reponses = Some(5);
        b.inserer(&a2)?;
        let c = Config::default();
        let r = Regles::depuis(&c);
        let p = prospects(
            b.lignes(false)?,
            &b.contactes()?,
            &r,
            &c,
            &mut Cache::default(),
            quand("2026-12-16 14:00"),
        );
        let contacte = p
            .iter()
            .find(|x| x.id == 1)
            .ok_or(crate::CoreError::ValeurInvalide {
                cle: "id".into(),
                attendu: "1",
            })?;
        assert!(contacte.rappel_du);
        let nouvelle = p
            .iter()
            .find(|x| x.id == 2)
            .ok_or(crate::CoreError::ValeurInvalide {
                cle: "id".into(),
                attendu: "2",
            })?;
        assert_eq!(nouvelle.deja, "déjà contacté le 10/12");
        assert!(!nouvelle.saisir, "5 réponses > 3");
        assert!(a_saisir(
            A_CONTACTER,
            Some(5),
            "2026-12-16 13:59",
            &config(json!({"saisir_reponses": 5})),
            quand("2026-12-16 14:00")
        ));
        assert!(
            !a_saisir(
                A_CONTACTER,
                None,
                "2026-12-16 13:59",
                &config(json!({"saisir_minutes": 0})),
                quand("2026-12-16 14:00")
            ),
            "B7 : 0 respecté"
        );

        let l = b.ligne(2)?.unwrap_or_default();
        let f = fiche(l, &b.contactes()?, &r, &c);
        assert_eq!(
            (f.texte.as_str(), f.statut.as_str()),
            ("Je cherche un monteur", A_CONTACTER)
        );
        Ok(())
    }

    #[test]
    fn bilan_par_type_et_reseau() -> Result<()> {
        let b = Base::en_memoire()?;
        let mariage = "Je cherche un vidéaste pour mon mariage";
        let clip = "Je cherche un vidéaste pour mon clip de rap";
        b.inserer(&nv(
            "https://facebook.com/1",
            "Facebook (scan)",
            mariage,
            "Gagné",
            "2026-12-01 10:00",
        ))?;
        b.inserer(&nv(
            "https://facebook.com/2",
            "Facebook (scan)",
            mariage,
            "Contacté",
            "2026-12-01 10:00",
        ))?;
        b.inserer(&nv(
            "https://x.com/3",
            "X (scan)",
            clip,
            "",
            "2026-12-01 10:00",
        ))?;
        b.inserer(&nv(
            "https://x.com/4",
            "X (scan)",
            "Je cherche un vidéaste",
            "Perdu",
            "2026-12-01 10:00",
        ))?;
        b.inserer(&nv(
            "https://x.com/5",
            "X (scan)",
            mariage,
            "Ignoré",
            "2026-12-01 10:00",
        ))?;
        let r = Regles::depuis(&Config::default());
        let bl = bilan(&b.lignes_bilan()?, &r);
        assert_eq!((bl.total, bl.contactes, bl.gagnes, bl.perdus), (4, 3, 1, 1));
        let noms: Vec<&str> = bl.types.iter().map(|t| t.nom.as_str()).collect();
        assert_eq!(noms, ["Mariage", SANS_TYPE, "Clip"]);
        assert_eq!(bl.types[0].taux, Some(0.5));
        assert_eq!(bl.types[2].taux, None);
        let res: Vec<(&str, u64)> = bl
            .reseaux
            .iter()
            .map(|x| (x.nom.as_str(), x.total))
            .collect();
        assert_eq!(res, [("Facebook", 2), ("X", 2)]);
        Ok(())
    }
}
