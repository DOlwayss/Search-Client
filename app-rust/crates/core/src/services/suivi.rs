//! Suivi des annonces et opérations de l'interface sur la liste.
//!
//! Port de `suivi` (`Search_Clients_V1.py:430`), de `/api/vider` et de
//! `changer_statut` de l'ancienne app Tkinter (`veille_clients.py:666`, D1-bis),
//! plus les points d'entrée `prospects`, `fiche`, `bilan` pour l'interface.

use chrono::{Duration, NaiveDateTime};
use serde::Serialize;

use crate::engine::lexique::STATUTS;
use crate::models::config::Config;
use crate::services::db::{horodatage, Changements};
use crate::services::etat::{verrou, Etat};
use crate::services::ingest::Maintenant;
use crate::services::prospects::{self, Bilan, Fiche, Prospect};
use crate::services::sauvegarde::{self, InfoSauvegarde};
use crate::Result;

/// Longueur maximale d'une note.
pub const LONGUEUR_NOTE: usize = 2000;

/// Ce que l'interface demande de changer (`None` = champ non envoyé).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemandeSuivi {
    pub statut: Option<String>,
    /// Date de relance `AAAA-MM-JJ` ; toute autre valeur l'efface.
    pub rappel: Option<String>,
    pub note: Option<String>,
}

/// État de suivi après modification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suivi {
    pub ok: bool,
    pub statut: String,
    pub rappel: String,
    pub contacte_le: String,
    pub note: String,
}

fn date_valide(v: &str) -> bool {
    let b = v.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

/// Règle de `suivi` : changements à appliquer à une annonce dont le statut est `actuel`.
/// Contacté / Relancé : date du contact et relance automatique dans `relance_jours`
/// jours (B7 : 0 respecté) ; autre statut : plus de relance.
pub fn changements(
    actuel: &str,
    d: &DemandeSuivi,
    config: &Config,
    maintenant: NaiveDateTime,
) -> Changements {
    let mut ch = Changements::default();
    if let Some(st) = d
        .statut
        .as_deref()
        .filter(|s| STATUTS.contains(s) && *s != actuel)
    {
        ch.statut = Some(st.to_string());
        if matches!(st, "Contacté" | "Relancé") {
            ch.contacte_le = Some(horodatage(maintenant));
            if d.rappel.is_none() {
                let jours = config.entier("relance_jours", 3);
                ch.rappel = Some(
                    (maintenant + Duration::days(jours))
                        .format("%Y-%m-%d")
                        .to_string(),
                );
            }
        } else {
            ch.rappel = Some(String::new());
        }
    }
    if let Some(v) = &d.rappel {
        ch.rappel = Some(if date_valide(v) {
            v.clone()
        } else {
            String::new()
        });
    }
    if let Some(n) = &d.note {
        ch.note = Some(n.chars().take(LONGUEUR_NOTE).collect());
    }
    ch
}

/// Résultat de « Vider la liste ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Vidage {
    pub ok: bool,
    pub supprimees: usize,
    /// Sauvegarde faite juste avant (B9).
    pub sauvegarde: InfoSauvegarde,
}

impl Etat {
    /// Annonces visibles (ou ignorées), avec leurs champs calculés.
    pub fn prospects(&self, ignorees: bool) -> Result<Vec<Prospect>> {
        let regles = self.regles();
        let config = self.config();
        let (lignes, contactes) =
            self.avec_base(|b| -> Result<_> { Ok((b.lignes(ignorees)?, b.contactes()?)) })?;
        let mut cache = verrou(&self.cache);
        Ok(prospects::prospects(
            lignes,
            &contactes,
            &regles,
            &config,
            &mut cache,
            Maintenant::now().local,
        ))
    }

    /// Fiche d'une annonce, `None` si elle n'existe plus.
    pub fn fiche(&self, id: i64) -> Result<Option<Fiche>> {
        let regles = self.regles();
        let config = self.config();
        let (ligne, contactes) =
            self.avec_base(|b| -> Result<_> { Ok((b.ligne(id)?, b.contactes()?)) })?;
        Ok(ligne.map(|l| prospects::fiche(l, &contactes, &regles, &config)))
    }

    /// Bilan des contacts par type de vidéo et par réseau.
    pub fn bilan(&self) -> Result<Bilan> {
        let regles = self.regles();
        let lignes = self.avec_base(|b| b.lignes_bilan())?;
        Ok(prospects::bilan(&lignes, &regles))
    }

    /// Port de `suivi` : statut, note, date de relance. `None` si l'annonce n'existe pas.
    pub fn suivi(&self, id: i64, d: &DemandeSuivi) -> Result<Option<Suivi>> {
        let config = self.config();
        let maintenant = Maintenant::now().local;
        let (modifie, apres) = self.avec_base(|b| -> Result<_> {
            let Some(actuel) = b.statut(id)? else {
                return Ok((false, None));
            };
            let ch = changements(&actuel, d, &config, maintenant);
            let modifie = !ch.est_vide() && b.modifier(id, &ch)?;
            Ok((modifie, b.ligne(id)?))
        })?;
        if modifie {
            self.annonces_changees();
        }
        Ok(apres.map(|l| Suivi {
            ok: true,
            statut: l.statut,
            rappel: l.rappel,
            contacte_le: l.contacte_le,
            note: l.note,
        }))
    }

    /// Change le statut de plusieurs annonces (D1-bis), avec les règles de `suivi`.
    pub fn statut_lot(&self, ids: &[i64], statut: &str) -> Result<usize> {
        let config = self.config();
        let maintenant = Maintenant::now().local;
        let d = DemandeSuivi {
            statut: Some(statut.to_string()),
            ..DemandeSuivi::default()
        };
        let n = self.avec_base(|b| {
            b.modifier_lot(ids, |actuel| {
                Some(changements(actuel, &d, &config, maintenant))
            })
        })?;
        if n > 0 {
            self.annonces_changees();
        }
        Ok(n)
    }

    /// « Vider la liste » : sauvegarde complète d'abord (B9), puis suppression de toutes les annonces.
    pub fn vider(&self) -> Result<Vidage> {
        let info = self.sauvegarder(sauvegarde::PREFIXE_AVANT_VIDER, true)?;
        let supprimees = self.avec_base(|b| b.vider())?;
        verrou(&self.cache).vider();
        {
            // Activité, compteurs de l'extension : remis à zéro avec la liste.
            let mut act = verrou(&self.activite);
            act.journal.clear();
            act.j += 1;
            let ext = &mut act.ext;
            ext.analysees = 0;
            ext.pertinentes = 0;
            ext.exclues = 0;
            ext.envoyees = 0;
        }
        self.annonces_changees();
        Ok(Vidage {
            ok: true,
            supprimees,
            sauvegarde: info,
        })
    }

    /// « Tout effacer et recommencer à zéro » : sauvegarde complète d'abord (annonces et réglages,
    /// dans `Sauvegardes`, qui est conservé), puis suppression de toutes les annonces, réglages
    /// d'origine (Mon profil compris) et journal d'activité vidé.
    pub fn reinitialiser(&self) -> Result<Vidage> {
        let info = self.sauvegarder(sauvegarde::PREFIXE_AVANT_REINITIALISER, true)?;
        let supprimees = self.avec_base(|b| b.vider())?;
        self.avec_base(|b| b.oublier_ecartees())?;
        verrou(&self.cache).vider();
        self.remplacer_config(Config::depuis_objet(serde_json::Map::new()))?;
        verrou(&self.activite).journal.clear();
        self.annonces_changees();
        Ok(Vidage {
            ok: true,
            supprimees,
            sauvegarde: info,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::db::A_CONTACTER;
    use crate::services::db::FORMAT_DATE;
    use serde_json::{json, Map, Value};

    fn quand(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, FORMAT_DATE).unwrap_or_default()
    }

    fn statut(s: &str) -> DemandeSuivi {
        DemandeSuivi {
            statut: Some(s.into()),
            ..DemandeSuivi::default()
        }
    }

    #[test]
    fn regles_de_suivi() {
        let c = Config::default();
        let t = quand("2026-12-16 14:05");
        let ch = changements(A_CONTACTER, &statut("Contacté"), &c, t);
        assert_eq!(ch.statut.as_deref(), Some("Contacté"));
        assert_eq!(ch.contacte_le.as_deref(), Some("2026-12-16 14:05"));
        assert_eq!(
            ch.rappel.as_deref(),
            Some("2026-12-19"),
            "relance dans 3 jours"
        );

        let ch = changements("Contacté", &statut("Gagné"), &c, t);
        assert_eq!(
            (ch.rappel.as_deref(), ch.contacte_le),
            (Some(""), None),
            "plus de relance"
        );

        assert!(
            changements("Gagné", &statut("Gagné"), &c, t).est_vide(),
            "même statut"
        );
        assert!(changements("Gagné", &statut("Inconnu"), &c, t).est_vide());

        let d = DemandeSuivi {
            statut: Some("Relancé".into()),
            rappel: Some("2027-01-05".into()),
            note: Some("é".repeat(2100)),
        };
        let ch = changements(A_CONTACTER, &d, &c, t);
        assert_eq!(
            ch.rappel.as_deref(),
            Some("2027-01-05"),
            "rappel donné : pas de relance auto"
        );
        assert_eq!(ch.note.map(|n| n.chars().count()), Some(LONGUEUR_NOTE));
        let effacer = DemandeSuivi {
            rappel: Some("demain".into()),
            ..DemandeSuivi::default()
        };
        assert_eq!(
            changements(A_CONTACTER, &effacer, &c, t).rappel.as_deref(),
            Some("")
        );

        let mut c0 = Config::default();
        if let Value::Object(m) = json!({"relance_jours": 0}) {
            let _ = c0.appliquer(m);
        }
        assert_eq!(
            changements(A_CONTACTER, &statut("Contacté"), &c0, t)
                .rappel
                .as_deref(),
            Some("2026-12-16"),
            "B7 : 0 jour"
        );
    }

    #[test]
    fn suivi_lot_et_vider() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        for i in 1..=3 {
            let d: Map<String, Value> = match json!({"url": format!("https://x.com/a/status/{i}"), "texte": "Je cherche un monteur"})
            {
                Value::Object(m) => m,
                _ => Map::new(),
            };
            etat.ajouter(&d)?;
        }
        assert_eq!(etat.prospects(false)?.len(), 3);
        let s = etat
            .suivi(1, &statut("Contacté"))?
            .ok_or(crate::CoreError::ValeurInvalide {
                cle: "id".into(),
                attendu: "1",
            })?;
        assert_eq!(s.statut, "Contacté");
        assert!(!s.contacte_le.is_empty() && !s.rappel.is_empty());
        assert_eq!(etat.suivi(99, &statut("Gagné"))?, None);

        assert_eq!(etat.statut_lot(&[1, 2, 3], "Ignoré")?, 3);
        assert_eq!(etat.prospects(false)?.len(), 0);
        assert_eq!(etat.prospects(true)?.len(), 3);
        assert_eq!(etat.fiche(2)?.map(|f| f.statut), Some("Ignoré".to_string()));

        let v = etat.vider()?;
        assert_eq!((v.supprimees, v.sauvegarde.annonces), (3, 3));
        assert!(v.sauvegarde.nom.starts_with("avant_vider_"));
        assert!(std::path::Path::new(&v.sauvegarde.chemin).exists());
        assert_eq!(etat.prospects(true)?.len(), 0);
        Ok(())
    }

    #[test]
    fn favori_de_la_carte_dans_les_annonces() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        let json = r#"{"elements":[{"type":"node","id":42,"lat":44.8,"lon":-0.5,"tags":{"name":"Bar Spam","amenity":"bar","phone":"05 56 00 00 00","website":"https://bar.fr"}}]}"#;
        let c = crate::carte::lire_commerces(json)
            .unwrap_or_default()
            .remove(0);
        // Même avec un mot exclu dans son nom (« spam » ici, si l'utilisateur l'exclut), le favori est gardé.
        let a = etat.ajouter(&crate::carte::annonce_favori(&c))?;
        assert_eq!((a.ok, a.nouveau, a.exclu), (true, Some(true), None));
        let p = etat.prospects(false)?;
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].reseau, "Carte (manuel)");
        assert_eq!(p[0].url, "https://www.openstreetmap.org/node/42");
        assert_eq!(p[0].titre, "Bar Spam");
        assert_eq!(
            etat.favoris_carte()?,
            vec!["https://www.openstreetmap.org/node/42".to_string()]
        );
        assert!(etat.retirer_url("https://www.openstreetmap.org/node/42")?);
        assert!(etat.favoris_carte()?.is_empty());
        Ok(())
    }

    #[test]
    fn vider_empeche_le_retour_par_l_extension() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        let obj = |v: Value| match v {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        let scan = obj(
            json!({"url": "https://x.com/a/status/7", "texte": "Je cherche un monteur", "mode": "scan"}),
        );
        assert_eq!(etat.ajouter(&scan)?.nouveau, Some(true));
        assert_eq!(etat.vider()?.supprimees, 1);
        assert!(verrou(&etat.activite).journal.is_empty());
        // Renvoyée par l'extension : ignorée ; ajoutée à la main : acceptée.
        assert_eq!(etat.ajouter(&scan)?.nouveau, Some(false));
        assert_eq!(etat.avec_base(|b| b.compter())?, 0);
        let nouvelle = obj(
            json!({"url": "https://x.com/a/status/8", "texte": "Cherche vidéaste", "mode": "scan"}),
        );
        assert_eq!(etat.ajouter(&nouvelle)?.nouveau, Some(true));
        let main =
            obj(json!({"url": "https://x.com/a/status/7", "texte": "Je cherche un monteur"}));
        assert_eq!(etat.ajouter(&main)?.nouveau, Some(true));
        // Recommencer à zéro oublie tout, y compris les annonces vidées.
        etat.reinitialiser()?;
        assert_eq!(etat.ajouter(&scan)?.nouveau, Some(true));
        Ok(())
    }

    #[test]
    fn photo_de_profil_gardee_apres_redemarrage() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let image = dir.path().join("moi é.png");
        std::fs::write(&image, [0x89, b'P', b'N', b'G', 0, 0, 0, 0])
            .map_err(|e| crate::CoreError::fichier(&image, e))?;
        {
            let etat = Etat::ouvrir(dir.path(), |_| {})?;
            let nom = crate::services::photo::importer(dir.path(), &image)?;
            // Ce que fait Mon profil au choix de la photo : moi complet + photo.
            let mut moi = etat.config().moi();
            moi.insert("photo".into(), json!(nom));
            let mut patch = Map::new();
            patch.insert("moi".into(), Value::Object(moi));
            etat.modifier_config(patch)?;
        }
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        let moi = etat.config().moi();
        let nom = moi.get("photo").and_then(Value::as_str).unwrap_or("");
        assert!(
            crate::services::photo::chemin(dir.path(), nom).is_some(),
            "photo perdue : {nom:?}"
        );
        assert_eq!(
            moi.get("metier").and_then(Value::as_str),
            Some("vidéaste monteur")
        );
        Ok(())
    }

    #[test]
    fn remise_a_zero_avec_sauvegarde() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        let d: Map<String, Value> = match json!({"url": "https://x.com/a/status/7", "texte": "Je cherche un monteur"})
        {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        etat.ajouter(&d)?;
        etat.modifier_config(
            match json!({"moi": {"nom": "Dragks"}, "mots_exclus": ["test"]}) {
                Value::Object(m) => m,
                _ => Map::new(),
            },
        )?;
        let v = etat.reinitialiser()?;
        assert_eq!((v.supprimees, v.sauvegarde.annonces), (1, 1));
        assert!(v.sauvegarde.nom.starts_with("avant_remise_a_zero_"));
        assert!(std::path::Path::new(&v.sauvegarde.chemin).exists());
        assert_eq!(etat.prospects(true)?.len(), 0);
        assert_eq!(
            etat.config()
                .moi()
                .get("nom")
                .and_then(Value::as_str)
                .unwrap_or(""),
            ""
        );
        assert_eq!(
            etat.config(),
            crate::models::config::Config::depuis_objet(Map::new())
        );
        // La remise à zéro est enregistrée : une réouverture la retrouve.
        drop(etat);
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        assert_eq!(
            etat.config(),
            crate::models::config::Config::depuis_objet(Map::new())
        );
        Ok(())
    }
}
