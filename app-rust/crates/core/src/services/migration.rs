//! Reprise des données de l'ancienne application Python (spec M8).
//!
//! L'ancienne app gardait `veille.db`, `config_v1.json` et `Sauvegardes\` à
//! côté de son script ou de son exe. Au premier lancement (dossier de données
//! vide), on cherche ce dossier, on en fait une copie de sécurité, puis on
//! reprend base, configuration et sauvegardes. **L'ancien dossier n'est
//! jamais modifié** : tout est lu ou copié.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use crate::services::db::{self, Base};
use crate::services::{config_store, sauvegarde};
use crate::{CoreError, Result};

/// Fichiers qui signalent l'ancienne application.
const PROGRAMMES: [&str; 2] = ["Search_Clients_V1.py", "Search.exe"];
/// Dossiers jamais parcourus pendant la recherche.
const IGNORES: [&str; 9] = [
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "node_modules",
    ".git",
];
/// Garde-fou : nombre maximal de dossiers examinés par lieu.
const MAX_DOSSIERS: usize = 20_000;

/// Vrai si le dossier de données ne contient encore ni configuration ni base.
pub fn est_vierge(donnees: &Path) -> bool {
    !donnees.join(config_store::NOM_FICHIER).exists() && !donnees.join(db::NOM_FICHIER).exists()
}

/// Vrai si `d` est un dossier de l'ancienne application.
pub fn est_ancien_dossier(d: &Path) -> bool {
    (d.join(db::NOM_FICHIER).is_file() || d.join(config_store::NOM_FICHIER).is_file())
        && PROGRAMMES.iter().any(|p| d.join(p).is_file())
}

/// Lieu de recherche et profondeur maximale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lieu {
    pub dossier: PathBuf,
    pub profondeur: usize,
}

/// Lieux examinés, dans l'ordre : dossier de l'exe, Bureau, Documents,
/// Téléchargements, puis racine des lecteurs (profondeur 3).
pub fn lieux_par_defaut(dossier_exe: Option<&Path>) -> Vec<Lieu> {
    let mut lieux = Vec::new();
    if let Some(d) = dossier_exe {
        lieux.push(Lieu {
            dossier: d.to_path_buf(),
            profondeur: 0,
        });
    }
    for d in [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
    ]
    .into_iter()
    .flatten()
    {
        lieux.push(Lieu {
            dossier: d,
            profondeur: 3,
        });
    }
    for lettre in b'A'..=b'Z' {
        let racine = PathBuf::from(format!("{}:\\", char::from(lettre)));
        if racine.is_dir() {
            lieux.push(Lieu {
                dossier: racine,
                profondeur: 3,
            });
        }
    }
    lieux
}

fn ignore(d: &Path) -> bool {
    d.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| IGNORES.contains(&n.to_lowercase().as_str()))
}

/// Vrai si les noms de fichiers d'un dossier signalent l'ancienne application
/// (même règle que [`est_ancien_dossier`], sans accès disque supplémentaire).
fn noms_d_ancien_dossier(fichiers: &[String]) -> bool {
    let a = |n: &str| fichiers.iter().any(|f| f.eq_ignore_ascii_case(n));
    (a(db::NOM_FICHIER) || a(config_store::NOM_FICHIER)) && PROGRAMMES.iter().any(|p| a(p))
}

/// Parcours en largeur d'un lieu : premier ancien dossier trouvé. Chaque dossier n'est lu
/// qu'une fois (fichiers et sous-dossiers). S'arrête à `fin` ou dès que `arret` est levé.
fn chercher_dans(lieu: &Lieu, exclu: &Path, fin: Instant, arret: &AtomicBool) -> Option<PathBuf> {
    let mut file = VecDeque::from([(lieu.dossier.clone(), 0_usize)]);
    let mut vus = 0;
    while let Some((d, prof)) = file.pop_front() {
        vus += 1;
        if vus > MAX_DOSSIERS || Instant::now() >= fin || arret.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entrees) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut fichiers = Vec::new();
        let mut sous = Vec::new();
        for e in entrees.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => sous.push(e.path()),
                Ok(t) if t.is_file() => fichiers.push(e.file_name().to_string_lossy().into_owned()),
                _ => {}
            }
        }
        if d != exclu && noms_d_ancien_dossier(&fichiers) {
            return Some(d);
        }
        if prof < lieu.profondeur {
            sous.retain(|p| !ignore(p));
            sous.sort();
            file.extend(sous.into_iter().map(|p| (p, prof + 1)));
        }
    }
    None
}

/// Meilleure réponse connue, dans l'ordre des lieux : `None` tant qu'un lieu prioritaire
/// n'a pas fini, `Some(trouvé ou rien)` sinon.
fn meilleure(resultats: &[Option<Option<PathBuf>>]) -> Option<Option<PathBuf>> {
    for r in resultats {
        match r {
            None => return None,
            Some(Some(p)) => return Some(Some(p.clone())),
            Some(None) => {}
        }
    }
    Some(None)
}

/// Cherche l'ancien dossier dans les lieux. Tous sont parcourus en même temps : un disque lent
/// (externe en veille, réseau, dossier synchronisé) ne retarde plus les autres. À résultats
/// multiples, le premier lieu de la liste l'emporte, comme avant. Au bout de `limite`, la
/// meilleure réponse déjà trouvée est rendue sans attendre les lieux encore en cours.
/// Appel bloquant : hors du fil de l'interface.
pub fn chercher(lieux: &[Lieu], donnees: &Path, limite: Duration) -> Option<PathBuf> {
    let fin = Instant::now() + limite;
    let arret = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<(usize, Option<PathBuf>)>();
    let mut resultats: Vec<Option<Option<PathBuf>>> = vec![None; lieux.len()];
    for (i, lieu) in lieux.iter().cloned().enumerate() {
        let (tx, arret, exclu) = (tx.clone(), arret.clone(), donnees.to_path_buf());
        let lance = std::thread::Builder::new()
            .name(format!("recherche-{i}"))
            .spawn(move || {
                let r = chercher_dans(&lieu, &exclu, fin, &arret);
                let _ = tx.send((i, r));
            });
        if lance.is_err() {
            resultats[i] = Some(None);
        }
    }
    drop(tx);
    let reponse = loop {
        if let Some(r) = meilleure(&resultats) {
            break r;
        }
        match rx.recv_timeout(fin.saturating_duration_since(Instant::now())) {
            Ok((i, r)) => resultats[i] = Some(r),
            // Limite atteinte (ou plus aucun lieu en cours) : la meilleure réponse déjà connue.
            Err(_) => break resultats.into_iter().flatten().flatten().next(),
        }
    };
    arret.store(true, Ordering::Relaxed);
    reponse
}

/// Compte rendu affiché à l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rapport {
    pub source: String,
    /// Copie de sécurité de l'ancien dossier.
    pub copie: String,
    /// Résultat de `PRAGMA integrity_check` (`ok` si la base est saine).
    pub integrite: String,
    pub annonces: i64,
    pub sauvegardes: usize,
    pub cles: usize,
}

fn copier(de: &Path, vers: &Path) -> Result<()> {
    std::fs::copy(de, vers)
        .map(|_| ())
        .map_err(|e| CoreError::fichier(de, e))
}

fn creer(d: &Path) -> Result<()> {
    std::fs::create_dir_all(d).map_err(|e| CoreError::fichier(d, e))
}

fn sauvegardes_json(d: &Path) -> Vec<PathBuf> {
    let Ok(entrees) = std::fs::read_dir(d) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = entrees
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .collect();
    v.sort();
    v
}

/// Ouvre l'ancienne base en lecture seule.
fn lecture_seule(chemin: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        chemin,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}

/// Reprend les données de `ancien` dans `donnees`.
pub fn migrer(ancien: &Path, donnees: &Path, maintenant: NaiveDateTime) -> Result<Rapport> {
    creer(donnees)?;
    let dossier_sauv = donnees.join(sauvegarde::DOSSIER);
    let copie = dossier_sauv.join(format!(
        "avant_migration_{}",
        maintenant.format("%Y-%m-%d_%Hh%Mm%S")
    ));
    creer(&copie)?;

    // 1. Copie de sécurité exacte des fichiers d'origine
    let base_ancienne = ancien.join(db::NOM_FICHIER);
    let config_ancienne = ancien.join(config_store::NOM_FICHIER);
    for nom in [
        db::NOM_FICHIER,
        "veille.db-wal",
        "veille.db-shm",
        config_store::NOM_FICHIER,
    ] {
        let f = ancien.join(nom);
        if f.is_file() {
            copier(&f, &copie.join(nom))?;
        }
    }
    let anciennes_sauv = sauvegardes_json(&ancien.join(sauvegarde::DOSSIER));
    if !anciennes_sauv.is_empty() {
        creer(&copie.join(sauvegarde::DOSSIER))?;
        for f in &anciennes_sauv {
            if let Some(nom) = f.file_name() {
                copier(f, &copie.join(sauvegarde::DOSSIER).join(nom))?;
            }
        }
    }

    // 2. Base : vérification puis copie cohérente (VACUUM INTO), migrations appliquées à la copie
    let mut integrite = "absente".to_string();
    let mut annonces = 0;
    if base_ancienne.is_file() {
        let c = lecture_seule(&base_ancienne)?;
        integrite = c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?;
        let cible = donnees.join(db::NOM_FICHIER);
        if integrite == "ok" && !cible.exists() {
            c.execute("VACUUM INTO ?1", [cible.display().to_string()])?;
            annonces = Base::ouvrir(&cible)?.compter()?;
        } else if integrite != "ok" {
            tracing::warn!(%integrite, "ancienne base abîmée : non reprise, copie conservée");
        }
    }

    // 3. Configuration : copiée puis lue (lecture tolérante + completer sur la copie)
    let mut cles = 0;
    if config_ancienne.is_file() {
        let cible = donnees.join(config_store::NOM_FICHIER);
        if !cible.exists() {
            copier(&config_ancienne, &cible)?;
            let ch = config_store::charger(&cible)?;
            cles = ch.config.as_map().len();
            config_store::sauver(&cible, &ch.config)?;
        }
    }

    // 4. Anciennes sauvegardes, visibles dans la fenêtre Sauvegarde
    let mut sauvegardes = 0;
    for f in &anciennes_sauv {
        if let Some(nom) = f.file_name() {
            let cible = dossier_sauv.join(nom);
            if !cible.exists() {
                copier(f, &cible)?;
                sauvegardes += 1;
            }
        }
    }

    tracing::info!(source = %ancien.display(), annonces, sauvegardes, cles, "anciennes données reprises");
    Ok(Rapport {
        source: ancien.display().to_string(),
        copie: copie.display().to_string(),
        integrite,
        annonces,
        sauvegardes,
        cles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::db::FORMAT_DATE;

    fn tmp() -> Result<tempfile::TempDir> {
        tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| CoreError::fichier("tmp", e))
    }

    fn ecrire(p: &Path, contenu: &[u8]) -> Result<()> {
        std::fs::write(p, contenu).map_err(|e| CoreError::fichier(p, e))
    }

    /// Fichiers et date de modification d'un dossier (pour vérifier qu'il n'a pas bougé).
    fn empreinte(d: &Path) -> Vec<(String, u64, Option<std::time::SystemTime>)> {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .map(|e| {
                e.flatten()
                    .filter_map(|e| {
                        let m = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
                        Some((
                            e.file_name().to_string_lossy().into_owned(),
                            m.len(),
                            m.modified().ok(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn detection_et_recherche() -> Result<()> {
        let racine = tmp()?;
        let ancien = racine.path().join("Mes outils").join("Search_V2.13");
        creer(&ancien)?;
        ecrire(&ancien.join(config_store::NOM_FICHIER), b"{}")?;
        assert!(!est_ancien_dossier(&ancien), "sans programme, pas reconnu");
        ecrire(&ancien.join("Search_Clients_V1.py"), b"")?;
        assert!(est_ancien_dossier(&ancien));
        let lieux = [Lieu {
            dossier: racine.path().to_path_buf(),
            profondeur: 3,
        }];
        assert_eq!(
            chercher(&lieux, Path::new("Z:\\nulle part"), Duration::from_secs(60)),
            Some(ancien.clone())
        );
        let trop_court = [Lieu {
            dossier: racine.path().to_path_buf(),
            profondeur: 1,
        }];
        assert_eq!(
            chercher(&trop_court, Path::new("Z:\\"), Duration::from_secs(60)),
            None
        );
        // Recherche en parallèle : à résultats multiples, le premier lieu de la liste l'emporte.
        let autre = tmp()?;
        let second = autre.path().join("a").join("Search");
        creer(&second)?;
        ecrire(&second.join(db::NOM_FICHIER), b"")?;
        ecrire(&second.join("SEARCH.EXE"), b"")?;
        let deux = |premier: &Path, puis: &Path| {
            [premier, puis].map(|d| Lieu {
                dossier: d.to_path_buf(),
                profondeur: 3,
            })
        };
        let limite = Duration::from_secs(60);
        let z = Path::new("Z:\\");
        assert_eq!(
            chercher(&deux(autre.path(), racine.path()), z, limite),
            Some(second.clone())
        );
        assert_eq!(
            chercher(&deux(racine.path(), autre.path()), z, limite),
            Some(ancien.clone())
        );
        // Le dossier de données de la nouvelle version n'est jamais pris pour l'ancien.
        assert_eq!(
            chercher(&deux(autre.path(), racine.path()), &second, limite),
            Some(ancien)
        );
        // Lieu absent : ignoré sans attendre.
        let absent = [Lieu {
            dossier: PathBuf::from("Z:\\n'existe pas"),
            profondeur: 3,
        }];
        assert_eq!(chercher(&absent, z, limite), None);
        Ok(())
    }

    #[test]
    fn migration_complete_sans_toucher_l_original() -> Result<()> {
        let (src, dst) = (tmp()?, tmp()?);
        let ancien = src.path();
        {
            let b = Base::ouvrir(&ancien.join(db::NOM_FICHIER))?;
            b.inserer(&db::Nouvelle {
                url: "https://x.com/1".into(),
                trouve_le: "2026-01-01 10:00".into(),
                ..Default::default()
            })?;
        }
        // l'ancienne app n'utilisait pas WAL : on remet le journal classique pour simuler sa base
        Connection::open(ancien.join(db::NOM_FICHIER))?.pragma_update(
            None,
            "journal_mode",
            "DELETE",
        )?;
        ecrire(
            &ancien.join(config_store::NOM_FICHIER),
            "{\"devise\": \"$\", \"fond\": \"fixe\"}".as_bytes(),
        )?;
        ecrire(&ancien.join("Search.exe"), b"MZ")?;
        creer(&ancien.join(sauvegarde::DOSSIER))?;
        ecrire(
            &ancien
                .join(sauvegarde::DOSSIER)
                .join("Search_2026-01-01_10h00m00.json"),
            b"{}",
        )?;
        let avant = empreinte(ancien);

        let donnees = dst.path().join("SearchClients");
        assert!(est_vierge(&donnees));
        let t = NaiveDateTime::parse_from_str("2026-12-16 14:05", FORMAT_DATE).unwrap_or_default();
        let r = migrer(ancien, &donnees, t)?;
        assert_eq!(
            (r.integrite.as_str(), r.annonces, r.sauvegardes),
            ("ok", 1, 1)
        );
        assert!(r.cles >= 20, "configuration complétée");
        assert!(!est_vierge(&donnees));
        assert_eq!(empreinte(ancien), avant, "ancien dossier intact");

        let copie = PathBuf::from(&r.copie);
        assert!(copie.ends_with("avant_migration_2026-12-16_14h05m00"));
        assert!(
            copie.join(db::NOM_FICHIER).is_file()
                && copie.join(config_store::NOM_FICHIER).is_file()
        );
        assert!(copie
            .join(sauvegarde::DOSSIER)
            .join("Search_2026-01-01_10h00m00.json")
            .is_file());

        let etat = crate::services::etat::Etat::ouvrir(&donnees, |_| {})?;
        assert_eq!(etat.config().devtaux().0, "$");
        assert_eq!(
            etat.config().texte("fond"),
            "fixe",
            "clé inconnue conservée"
        );
        assert_eq!(etat.sauvegardes().len(), 1);
        assert_eq!(etat.avec_base(|b| b.version())?, db::VERSION_SCHEMA);
        Ok(())
    }

    #[test]
    fn vraie_installation_python_sur_copie() -> Result<()> {
        // Le dossier du projet est une vraie installation de l'ancienne app.
        let projet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        if !est_ancien_dossier(&projet) {
            return Ok(());
        }
        let dst = tmp()?;
        let avant = empreinte(&projet);
        let t = NaiveDateTime::parse_from_str("2026-12-16 14:05", FORMAT_DATE).unwrap_or_default();
        let r = migrer(&projet, &dst.path().join("SearchClients"), t)?;
        assert_eq!(r.integrite, "ok");
        assert!(r.annonces > 0);
        assert_eq!(empreinte(&projet), avant, "dossier du projet intact");
        Ok(())
    }
}
