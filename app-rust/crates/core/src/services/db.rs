//! Base SQLite des annonces (`veille.db`, table `prospects`).
//!
//! Port de `ouvrir_base`, `inserer` (`veille_clients.py:135-166`) et des requêtes
//! de `Search_Clients_V1.py`. Le schéma et les formats de date sont inchangés :
//! la base reste lisible par l'ancienne application.
//!
//! Ajouts : journal WAL et attente de verrou (le serveur de l'extension et
//! l'interface écrivent en parallèle), migration v2 (index seulement),
//! restauration en une transaction (B3).

use std::path::Path;
use std::time::Duration;

use chrono::NaiveDateTime;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::engine::lexique::STATUTS;
use crate::{CoreError, Result};

/// Nom du fichier de base dans le dossier de données.
pub const NOM_FICHIER: &str = "veille.db";
/// Format des dates enregistrées (`%Y-%m-%d %H:%M`).
pub const FORMAT_DATE: &str = "%Y-%m-%d %H:%M";
/// Statut par défaut d'une annonce.
pub const A_CONTACTER: &str = "À contacter";
/// Version du schéma posée par cette application.
pub const VERSION_SCHEMA: i64 = 2;
/// Nombre de lignes renvoyées par la liste (`LIMIT 300`).
pub const LIMITE_LISTE: i64 = 300;
/// Nombre de lignes analysées par le bilan (`LIMIT 3000`).
pub const LIMITE_BILAN: i64 = 3000;

const COLONNES_AJOUTEES: [(&str, &str); 6] = [
    ("reponses", "INTEGER"),
    ("auteur", "TEXT"),
    ("profil", "TEXT"),
    ("note", "TEXT"),
    ("rappel", "TEXT"),
    ("contacte_le", "TEXT"),
];

const COLONNES_LIGNE: &str =
    "id,score,date_pub,source,titre,extrait,url,trouve_le,reponses,auteur,profil,statut,note,rappel,contacte_le";

/// Une annonce telle qu'enregistrée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ligne {
    pub id: i64,
    pub score: i64,
    pub date_pub: String,
    pub source: String,
    pub titre: String,
    pub extrait: String,
    pub url: String,
    pub trouve_le: String,
    pub reponses: Option<i64>,
    pub auteur: String,
    pub profil: String,
    /// Vide en base = « À contacter » (`st or "À contacter"`).
    pub statut: String,
    pub note: String,
    pub rappel: String,
    pub contacte_le: String,
}

impl Ligne {
    /// Texte analysé : l'extrait, sinon le titre (`ex or t`).
    pub fn texte(&self) -> &str {
        if self.extrait.is_empty() {
            &self.titre
        } else {
            &self.extrait
        }
    }

    /// Date affichée : publication, sinon détection (`d or tl`).
    pub fn date(&self) -> &str {
        if self.date_pub.is_empty() {
            &self.trouve_le
        } else {
            &self.date_pub
        }
    }
}

/// Annonce à insérer (extension, ajout manuel, restauration).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nouvelle {
    pub url: String,
    pub source: String,
    pub titre: String,
    pub extrait: String,
    pub date_pub: String,
    pub score: i64,
    pub statut: String,
    pub trouve_le: String,
    pub reponses: Option<i64>,
    pub auteur: String,
    pub profil: String,
    pub note: String,
    pub rappel: String,
    pub contacte_le: String,
}

/// Ligne lue par le bilan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneBilan {
    pub statut: String,
    pub source: String,
    pub titre: String,
    pub extrait: String,
}

/// Auteur déjà traité : (id de l'annonce, date du contact ou de détection).
pub type Contact = (i64, String);

/// Modifications de suivi d'une annonce (`None` = inchangé).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changements {
    pub statut: Option<String>,
    pub contacte_le: Option<String>,
    pub rappel: Option<String>,
    pub note: Option<String>,
}

impl Changements {
    pub fn est_vide(&self) -> bool {
        self.statut.is_none()
            && self.contacte_le.is_none()
            && self.rappel.is_none()
            && self.note.is_none()
    }
}

fn tronquer(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Texte lu sans échouer, quel que soit le type stocké (SQLite est souple).
fn texte(row: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(match row.get_ref(i)? {
        ValueRef::Null => String::new(),
        ValueRef::Integer(v) => v.to_string(),
        ValueRef::Real(v) => v.to_string(),
        ValueRef::Text(t) | ValueRef::Blob(t) => String::from_utf8_lossy(t).into_owned(),
    })
}

/// Entier lu sans échouer ; texte numérique accepté, sinon `None`.
fn entier(row: &Row<'_>, i: usize) -> rusqlite::Result<Option<i64>> {
    Ok(match row.get_ref(i)? {
        ValueRef::Integer(v) => Some(v),
        // Troncature voulue, comme `int()` sur un réel.
        #[allow(clippy::cast_possible_truncation)]
        ValueRef::Real(v) if v.is_finite() => Some(v as i64),
        ValueRef::Text(t) => std::str::from_utf8(t)
            .ok()
            .and_then(|s| s.trim().parse().ok()),
        _ => None,
    })
}

fn ligne(row: &Row<'_>) -> rusqlite::Result<Ligne> {
    Ok(Ligne {
        id: row.get(0)?,
        score: entier(row, 1)?.unwrap_or(0),
        date_pub: texte(row, 2)?,
        source: texte(row, 3)?,
        titre: texte(row, 4)?,
        extrait: texte(row, 5)?,
        url: texte(row, 6)?,
        trouve_le: texte(row, 7)?,
        reponses: entier(row, 8)?,
        auteur: texte(row, 9)?,
        profil: texte(row, 10)?,
        statut: texte(row, 11)?,
        note: texte(row, 12)?,
        rappel: texte(row, 13)?,
        contacte_le: texte(row, 14)?,
    })
}

/// Connexion ouverte sur la base.
pub struct Base {
    conn: Connection,
}

impl Base {
    /// Port de `ouvrir_base` : crée la table, ajoute les colonnes manquantes,
    /// applique les migrations. Idempotent.
    pub fn ouvrir(chemin: &Path) -> Result<Self> {
        if let Some(dossier) = chemin.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dossier).map_err(|e| CoreError::fichier(dossier, e))?;
        }
        let conn = Connection::open(chemin)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let base = Self { conn };
        base.migrer()?;
        Ok(base)
    }

    /// Base en mémoire (tests).
    pub fn en_memoire() -> Result<Self> {
        let base = Self {
            conn: Connection::open_in_memory()?,
        };
        base.migrer()?;
        Ok(base)
    }

    fn migrer(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS prospects (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT UNIQUE, source TEXT, titre TEXT, extrait TEXT,
            date_pub TEXT, score INTEGER, statut TEXT, trouve_le TEXT)",
            [],
        )?;
        // Adresses des annonces vidées : l'extension peut les renvoyer, elles ne reviennent plus.
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS ecartees (url TEXT PRIMARY KEY)",
            [],
        )?;
        let existantes: Vec<String> = {
            let mut st = self
                .conn
                .prepare("SELECT name FROM pragma_table_info('prospects')")?;
            let noms = st
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<_>>()?;
            noms
        };
        for (nom, genre) in COLONNES_AJOUTEES {
            if !existantes.iter().any(|e| e.eq_ignore_ascii_case(nom)) {
                self.conn.execute(
                    &format!("ALTER TABLE prospects ADD COLUMN {nom} {genre}"),
                    [],
                )?;
            }
        }
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            // anciennes versions : l'heure de « publication » était l'heure de détection
            self.conn.execute(
                "UPDATE prospects SET date_pub='' WHERE COALESCE(date_pub,'')<>'' AND substr(date_pub,1,16)=substr(trouve_le,1,16)",
                [],
            )?;
            self.conn.pragma_update(None, "user_version", 1)?;
        }
        if version < VERSION_SCHEMA {
            self.conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS prospects_statut ON prospects(statut);
                 CREATE INDEX IF NOT EXISTS prospects_auteur ON prospects(auteur);
                 CREATE INDEX IF NOT EXISTS prospects_profil ON prospects(profil);",
            )?;
            self.conn
                .pragma_update(None, "user_version", VERSION_SCHEMA)?;
        }
        Ok(())
    }

    /// Version du schéma (`PRAGMA user_version`).
    pub fn version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Port de `inserer` (`INSERT OR IGNORE`) : vrai si l'annonce est nouvelle.
    /// Titre limité à 300 caractères, extrait à 4000 ; statut vide = « À contacter ».
    pub fn inserer(&self, n: &Nouvelle) -> Result<bool> {
        Ok(inserer_avec(&self.conn, n)? > 0)
    }

    /// Complète auteur et profil s'ils étaient vides (`ajouter`, V1:172).
    pub fn completer_auteur(&self, url: &str, auteur: &str, profil: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE prospects SET auteur=CASE WHEN COALESCE(auteur,'')='' THEN ?1 ELSE auteur END, \
             profil=CASE WHEN COALESCE(profil,'')='' THEN ?2 ELSE profil END WHERE url=?3",
            params![auteur, profil, url],
        )?;
        Ok(())
    }

    /// Complète l'heure de publication si elle était inconnue ; vrai si modifiée.
    pub fn completer_date_pub(&self, url: &str, date_pub: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE prospects SET date_pub=?1 WHERE url=?2 AND COALESCE(date_pub,'')=''",
            params![date_pub, url],
        )?;
        Ok(n > 0)
    }

    /// Met à jour le nombre de réponses s'il a changé ; vrai si modifié.
    pub fn maj_reponses(&self, url: &str, reponses: i64) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE prospects SET reponses=?1 WHERE url=?2 AND (reponses IS NULL OR reponses != ?1)",
            params![reponses, url],
        )?;
        Ok(n > 0)
    }

    /// Requête de `prospects()` : 300 annonces, ignorées ou non, plus récentes d'abord.
    pub fn lignes(&self, ignorees: bool) -> Result<Vec<Ligne>> {
        let op = if ignorees { "=" } else { "!=" };
        let sql = format!(
            "SELECT {COLONNES_LIGNE} FROM prospects WHERE statut {op} 'Ignoré' \
             ORDER BY COALESCE(NULLIF(date_pub,''), trouve_le) DESC, score DESC LIMIT {LIMITE_LISTE}"
        );
        let mut st = self.conn.prepare(&sql)?;
        let lignes = st.query_map([], ligne)?.collect::<rusqlite::Result<_>>()?;
        Ok(lignes)
    }

    /// Une annonce par son id (`fiche`).
    pub fn ligne(&self, id: i64) -> Result<Option<Ligne>> {
        let sql = format!("SELECT {COLONNES_LIGNE} FROM prospects WHERE id=?1");
        Ok(self.conn.query_row(&sql, [id], ligne).optional()?)
    }

    /// Toutes les annonces, dans l'ordre d'insertion (sauvegarde, export CSV).
    pub fn toutes(&self) -> Result<Vec<Ligne>> {
        let sql = format!("SELECT {COLONNES_LIGNE} FROM prospects ORDER BY id");
        let mut st = self.conn.prepare(&sql)?;
        let lignes = st.query_map([], ligne)?.collect::<rusqlite::Result<_>>()?;
        Ok(lignes)
    }

    /// Nombre total d'annonces.
    pub fn compter(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM prospects", [], |r| r.get(0))?)
    }

    /// Port de `_contactes` : auteurs déjà traités, par profil puis par nom
    /// (minuscules, sans espaces autour). La dernière ligne lue l'emporte, comme le dict Python.
    pub fn contactes(&self) -> Result<Contactes> {
        let mut st = self.conn.prepare(
            "SELECT id,auteur,profil,COALESCE(NULLIF(contacte_le,''),trouve_le) FROM prospects \
             WHERE statut IN ('Contacté','Relancé','Gagné','Perdu') AND (COALESCE(auteur,'')<>'' OR COALESCE(profil,'')<>'')",
        )?;
        let mut c = Contactes::default();
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (id, auteur, profil, date): (i64, String, String, String) =
                (r.get(0)?, texte(r, 1)?, texte(r, 2)?, texte(r, 3)?);
            if !profil.is_empty() {
                c.par_profil.insert(profil, (id, date.clone()));
            }
            let nom = auteur.trim().to_lowercase();
            if !nom.is_empty() {
                c.par_nom.insert(nom, (id, date));
            }
        }
        Ok(c)
    }

    /// Statut actuel d'une annonce, `None` si elle n'existe pas (vide → chaîne vide).
    pub fn statut(&self, id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT statut FROM prospects WHERE id=?1", [id], |r| {
                texte(r, 0)
            })
            .optional()?)
    }

    /// Applique des changements de suivi ; vrai si une ligne a été modifiée.
    pub fn modifier(&self, id: i64, ch: &Changements) -> Result<bool> {
        Ok(modifier_avec(&self.conn, id, ch)? > 0)
    }

    /// Change le statut de plusieurs annonces en une transaction (D1-bis).
    /// `f` donne les changements à partir du statut actuel ; renvoie le nombre modifié.
    pub fn modifier_lot(
        &mut self,
        ids: &[i64],
        f: impl Fn(&str) -> Option<Changements>,
    ) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        for &id in ids {
            let actuel: Option<String> = tx
                .query_row("SELECT statut FROM prospects WHERE id=?1", [id], |r| {
                    texte(r, 0)
                })
                .optional()?;
            if let Some(ch) = actuel.and_then(|s| f(&s)).filter(|c| !c.est_vide()) {
                n += modifier_avec(&tx, id, &ch)?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Requête de `bilan()` : 3000 annonces non ignorées, plus récentes d'abord.
    pub fn lignes_bilan(&self) -> Result<Vec<LigneBilan>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT statut,source,titre,extrait FROM prospects WHERE statut!='Ignoré' ORDER BY id DESC LIMIT {LIMITE_BILAN}"
        ))?;
        let lignes = st
            .query_map([], |r| {
                Ok(LigneBilan {
                    statut: texte(r, 0)?,
                    source: texte(r, 1)?,
                    titre: texte(r, 2)?,
                    extrait: texte(r, 3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(lignes)
    }

    /// Ajoute les annonces absentes en une seule transaction (B3) ; renvoie le nombre ajouté.
    pub fn inserer_lot(&mut self, annonces: &[Nouvelle]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        for a in annonces {
            n += inserer_avec(&tx, a)?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// Supprime toutes les annonces (« Vider la liste ») et retient leurs adresses : renvoyées
    /// par l'extension, elles sont ignorées. Renvoie le nombre supprimé.
    pub fn vider(&mut self) -> Result<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO ecartees (url) SELECT url FROM prospects WHERE COALESCE(url,'')<>''",
            [],
        )?;
        let n = tx.execute("DELETE FROM prospects", [])?;
        tx.commit()?;
        Ok(n)
    }

    /// Vrai si l'annonce a été vidée (elle ne doit pas revenir par l'extension).
    pub fn est_ecartee(&self, url: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM ecartees WHERE url=?1", [url], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Supprime une annonce par son adresse (favori de la Carte retiré). Vrai si elle existait.
    pub fn supprimer_url(&self, url: &str) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM prospects WHERE url=?1", [url])?
            > 0)
    }

    /// Adresses des annonces qui commencent par `prefixe` (favoris de la Carte).
    pub fn urls_commencant_par(&self, prefixe: &str) -> Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT url FROM prospects WHERE substr(url, 1, length(?1)) = ?1")?;
        let v = st
            .query_map([prefixe], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Oublie les annonces vidées (« Recommencer à zéro »).
    pub fn oublier_ecartees(&self) -> Result<()> {
        self.conn.execute("DELETE FROM ecartees", [])?;
        Ok(())
    }
}

fn inserer_avec(conn: &Connection, n: &Nouvelle) -> Result<usize> {
    let statut = if n.statut.is_empty() {
        A_CONTACTER
    } else {
        n.statut.as_str()
    };
    let vide = |s: &str| -> Option<String> { (!s.is_empty()).then(|| s.to_string()) };
    Ok(conn.execute(
        "INSERT OR IGNORE INTO prospects \
         (url,source,titre,extrait,date_pub,score,statut,trouve_le,reponses,auteur,profil,note,rappel,contacte_le) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        params![
            n.url,
            n.source,
            tronquer(&n.titre, 300),
            tronquer(&n.extrait, 4000),
            n.date_pub,
            n.score,
            statut,
            n.trouve_le,
            n.reponses,
            vide(&n.auteur),
            vide(&n.profil),
            vide(&n.note),
            vide(&n.rappel),
            vide(&n.contacte_le),
        ],
    )?)
}

fn modifier_avec(conn: &Connection, id: i64, ch: &Changements) -> Result<usize> {
    let mut colonnes: Vec<&str> = Vec::new();
    let mut valeurs: Vec<&str> = Vec::new();
    for (col, v) in [
        ("statut", &ch.statut),
        ("contacte_le", &ch.contacte_le),
        ("rappel", &ch.rappel),
        ("note", &ch.note),
    ] {
        if let Some(v) = v {
            colonnes.push(col);
            valeurs.push(v);
        }
    }
    if colonnes.is_empty() {
        return Ok(0);
    }
    if let Some(s) = &ch.statut {
        if !STATUTS.contains(&s.as_str()) {
            return Err(CoreError::ValeurInvalide {
                cle: "statut".into(),
                attendu: "un statut connu",
            });
        }
    }
    let sets: Vec<String> = colonnes
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{c}=?{}", i + 1))
        .collect();
    let sql = format!(
        "UPDATE prospects SET {} WHERE id=?{}",
        sets.join(", "),
        colonnes.len() + 1
    );
    let mut p: Vec<&dyn rusqlite::ToSql> =
        valeurs.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    p.push(&id);
    Ok(conn.execute(&sql, p.as_slice())?)
}

/// Auteurs déjà traités (`_contactes`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contactes {
    pub par_profil: std::collections::HashMap<String, Contact>,
    pub par_nom: std::collections::HashMap<String, Contact>,
}

impl Contactes {
    /// Port de `_deja` : « déjà contacté le JJ/MM » pour une annonce à contacter
    /// dont l'auteur a déjà été traité dans une autre annonce.
    pub fn deja(&self, id: i64, statut: &str, auteur: &str, profil: &str) -> String {
        if statut != A_CONTACTER {
            return String::new();
        }
        let m = self
            .par_profil
            .get(profil)
            .filter(|_| !profil.is_empty())
            .or_else(|| self.par_nom.get(&auteur.trim().to_lowercase()));
        let Some((mid, dt)) = m else {
            return String::new();
        };
        if *mid == id {
            return String::new();
        }
        let d: String = dt.chars().take(10).collect();
        let jour_mois = if d.chars().count() == 10 {
            let c: Vec<char> = d.chars().collect();
            format!(" le {}{}/{}{}", c[8], c[9], c[5], c[6])
        } else {
            String::new()
        };
        format!("déjà contacté{jour_mois}")
    }
}

/// Date et heure au format de la base.
pub fn horodatage(t: NaiveDateTime) -> String {
    t.format(FORMAT_DATE).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(url: &str, statut: &str) -> Nouvelle {
        Nouvelle {
            url: url.into(),
            source: "Facebook".into(),
            titre: "t".into(),
            extrait: "e".into(),
            score: 10,
            statut: statut.into(),
            trouve_le: "2026-12-01 10:00".into(),
            ..Nouvelle::default()
        }
    }

    #[test]
    fn insertion_unique_et_troncature() -> Result<()> {
        let b = Base::en_memoire()?;
        let mut a = n("https://x/1", "");
        a.titre = "é".repeat(400);
        assert!(b.inserer(&a)?);
        assert!(!b.inserer(&a)?, "INSERT OR IGNORE");
        let l = b.lignes(false)?;
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].titre.chars().count(), 300);
        assert_eq!(l[0].statut, A_CONTACTER);
        assert_eq!(b.version()?, VERSION_SCHEMA);
        Ok(())
    }

    #[test]
    fn complements_et_reponses() -> Result<()> {
        let b = Base::en_memoire()?;
        b.inserer(&n("https://x/1", ""))?;
        b.completer_auteur("https://x/1", "Marie", "")?;
        b.completer_auteur("https://x/1", "Autre", "https://p")?;
        assert!(b.completer_date_pub("https://x/1", "2026-12-01 09:00")?);
        assert!(!b.completer_date_pub("https://x/1", "2026-12-01 08:00")?);
        assert!(b.maj_reponses("https://x/1", 4)?);
        assert!(!b.maj_reponses("https://x/1", 4)?);
        let l = b.ligne(1)?.ok_or(CoreError::ValeurInvalide {
            cle: "id".into(),
            attendu: "1",
        })?;
        assert_eq!(
            (l.auteur.as_str(), l.profil.as_str()),
            ("Marie", "https://p")
        );
        assert_eq!(
            (l.date_pub.as_str(), l.reponses),
            ("2026-12-01 09:00", Some(4))
        );
        Ok(())
    }

    #[test]
    fn tri_et_filtre_ignorees() -> Result<()> {
        let b = Base::en_memoire()?;
        let mut a = n("https://x/a", "");
        a.trouve_le = "2026-12-01 10:00".into();
        let mut c = n("https://x/c", "");
        c.date_pub = "2026-12-02 08:00".into();
        b.inserer(&a)?;
        b.inserer(&c)?;
        b.inserer(&n("https://x/i", "Ignoré"))?;
        let urls: Vec<String> = b.lignes(false)?.into_iter().map(|l| l.url).collect();
        assert_eq!(urls, ["https://x/c", "https://x/a"]);
        assert_eq!(b.lignes(true)?.len(), 1);
        Ok(())
    }

    #[test]
    fn deja_contacte() -> Result<()> {
        let b = Base::en_memoire()?;
        let mut a = n("https://x/1", "Contacté");
        a.auteur = " Marie ".into();
        a.contacte_le = "2026-11-05 14:00".into();
        b.inserer(&a)?;
        let c = b.contactes()?;
        assert_eq!(
            c.deja(2, A_CONTACTER, "marie", ""),
            "déjà contacté le 05/11"
        );
        assert_eq!(c.deja(1, A_CONTACTER, "marie", ""), "", "même annonce");
        assert_eq!(c.deja(2, "Contacté", "marie", ""), "");
        assert_eq!(c.deja(2, A_CONTACTER, "paul", ""), "");
        Ok(())
    }

    #[test]
    fn modifications_et_lot() -> Result<()> {
        let mut b = Base::en_memoire()?;
        b.inserer_lot(&[
            n("https://x/1", ""),
            n("https://x/2", ""),
            n("https://x/1", ""),
        ])?;
        assert_eq!(b.compter()?, 2);
        let ch = Changements {
            statut: Some("Gagné".into()),
            rappel: Some(String::new()),
            ..Changements::default()
        };
        assert!(b.modifier(1, &ch)?);
        assert!(b
            .modifier(
                1,
                &Changements {
                    statut: Some("Inconnu".into()),
                    ..Changements::default()
                }
            )
            .is_err());
        let n_mod = b.modifier_lot(&[1, 2, 99], |s| {
            (s != "Ignoré").then(|| Changements {
                statut: Some("Ignoré".into()),
                ..Changements::default()
            })
        })?;
        assert_eq!(n_mod, 2);
        assert_eq!(b.lignes(true)?.len(), 2);
        assert_eq!(b.vider()?, 2);
        Ok(())
    }

    #[test]
    fn migration_ancienne_base_et_vraie_base() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))?;
        let chemin = dir.path().join(NOM_FICHIER);
        {
            let c = Connection::open(&chemin)?;
            c.execute_batch(
                "CREATE TABLE prospects (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT UNIQUE, source TEXT, titre TEXT, \
                 extrait TEXT, date_pub TEXT, score INTEGER, statut TEXT, trouve_le TEXT);
                 INSERT INTO prospects (url,date_pub,trouve_le,score) VALUES ('u1','2026-01-01 10:00:33','2026-01-01 10:00','x');
                 INSERT INTO prospects (url,date_pub,trouve_le) VALUES ('u2','2025-12-31 09:00','2026-01-01 10:00');",
            )?;
        }
        let b = Base::ouvrir(&chemin)?;
        let toutes = b.toutes()?;
        assert_eq!(toutes[0].date_pub, "", "heure de détection effacée (v1)");
        assert_eq!(toutes[0].score, 0, "score illisible lu comme 0");
        assert_eq!(toutes[1].date_pub, "2025-12-31 09:00");
        drop(b);
        assert_eq!(
            Base::ouvrir(&chemin)?.version()?,
            VERSION_SCHEMA,
            "réouverture idempotente"
        );

        // Vraie base de l'utilisateur, ouverte sur une copie (l'original n'est pas touché).
        let vraie = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../veille.db");
        if vraie.exists() {
            let copie = dir.path().join("copie.db");
            std::fs::copy(&vraie, &copie).map_err(|e| CoreError::fichier(&vraie, e))?;
            let b = Base::ouvrir(&copie)?;
            assert!(b.compter()? > 0);
            assert!(b.lignes(false)?.len() + b.lignes(true)?.len() > 0);
        }
        Ok(())
    }
}
