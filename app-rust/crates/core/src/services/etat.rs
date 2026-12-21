//! État partagé entre le serveur de l'extension et l'interface.
//!
//! Remplace les globales Python `CONF`, `RULES`, `EXT`, `JOURNAL`, `DATA` et
//! le flux SSE : chaque changement est signalé par un [`Evenement`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value};

use crate::engine::rules::Regles;
use crate::models::config::Config;
use crate::services::config_store;
use crate::services::db::{self, Base};
use crate::services::ingest::{self, Activite, Ajout, Analyse, Maintenant, Ping};
use crate::services::prospects::Cache;
use crate::Result;

/// Ce qui a changé (remplace `DATA["n"]`, `DATA["j"]` et le flux `/api/flux`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evenement {
    /// Les annonces ont changé : liste à rafraîchir.
    Annonces,
    /// Une analyse a été ajoutée au journal.
    Journal,
    /// L'extension a donné signe de vie (ON/OFF, page, compteurs).
    Extension,
    /// La configuration a changé.
    Config,
    /// Une seconde instance demande d'afficher la fenêtre.
    Afficher,
}

type Ecouteur = Box<dyn Fn(Evenement) + Send + Sync>;

/// Verrou qui survit à une panique d'un autre fil (les données restent cohérentes :
/// chaque opération modifie l'état en une fois).
pub(crate) fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Etat {
    pub(crate) dossier: PathBuf,
    pub(crate) config: Mutex<Config>,
    pub(crate) regles: Mutex<Arc<Regles>>,
    pub(crate) activite: Mutex<Activite>,
    pub(crate) base: Mutex<Base>,
    pub(crate) cache: Mutex<Cache>,
    ecouteur: Ecouteur,
}

impl Etat {
    /// Ouvre la configuration et la base du dossier de données.
    pub fn ouvrir(
        dossier: &Path,
        ecouteur: impl Fn(Evenement) + Send + Sync + 'static,
    ) -> Result<Self> {
        let chargement = config_store::charger(&dossier.join(config_store::NOM_FICHIER))?;
        if let Some(mis_de_cote) = &chargement.mis_de_cote {
            tracing::warn!(fichier = %mis_de_cote.display(), "configuration illisible mise de côté, valeurs par défaut");
        }
        let base = Base::ouvrir(&dossier.join(db::NOM_FICHIER))?;
        Ok(Self::avec(
            dossier.to_path_buf(),
            chargement.config,
            base,
            Box::new(ecouteur),
        ))
    }

    /// État en mémoire (tests) : la configuration n'est jamais écrite.
    pub fn en_memoire(
        config: Config,
        ecouteur: impl Fn(Evenement) + Send + Sync + 'static,
    ) -> Result<Self> {
        Ok(Self::avec(
            PathBuf::new(),
            config,
            Base::en_memoire()?,
            Box::new(ecouteur),
        ))
    }

    fn avec(dossier: PathBuf, config: Config, base: Base, ecouteur: Ecouteur) -> Self {
        let regles = Arc::new(Regles::depuis(&config));
        Self {
            dossier,
            config: Mutex::new(config),
            regles: Mutex::new(regles),
            activite: Mutex::new(Activite::default()),
            base: Mutex::new(base),
            cache: Mutex::new(Cache::default()),
            ecouteur,
        }
    }

    pub fn signaler(&self, e: Evenement) {
        (self.ecouteur)(e);
    }

    /// Copie de la configuration actuelle.
    pub fn config(&self) -> Config {
        verrou(&self.config).clone()
    }

    /// Applique des changements de configuration et l'enregistre (`POST /api/cfg`).
    pub fn modifier_config(&self, patch: Map<String, Value>) -> Result<()> {
        {
            let mut c = verrou(&self.config);
            let mut nouvelle = c.clone();
            nouvelle.appliquer(patch)?;
            if !self.dossier.as_os_str().is_empty() {
                config_store::sauver(&self.dossier.join(config_store::NOM_FICHIER), &nouvelle)?;
            }
            *c = nouvelle;
        }
        self.signaler(Evenement::Config);
        Ok(())
    }

    /// Remplace toute la configuration (restauration d'une sauvegarde).
    pub fn remplacer_config(&self, config: Config) -> Result<()> {
        {
            let mut c = verrou(&self.config);
            if !self.dossier.as_os_str().is_empty() {
                config_store::sauver(&self.dossier.join(config_store::NOM_FICHIER), &config)?;
            }
            *c = config;
        }
        self.signaler(Evenement::Config);
        Ok(())
    }

    /// Règles d'analyse, recalculées seulement si la configuration a changé (`regles()`).
    pub fn regles(&self) -> Arc<Regles> {
        let config = verrou(&self.config);
        let mut r = verrou(&self.regles);
        if !r.a_jour(&config) {
            *r = Arc::new(Regles::depuis(&config));
        }
        Arc::clone(&r)
    }

    /// Dossier des données (vide pour un état en mémoire).
    pub fn dossier(&self) -> &std::path::Path {
        &self.dossier
    }

    /// Copie de l'activité (journal, compteurs de l'extension).
    pub fn activite(&self) -> Activite {
        verrou(&self.activite).clone()
    }

    /// État de l'extension seul, sans copier le journal : lu à chaque image de l'interface.
    pub fn extension(&self) -> crate::services::ingest::Extension {
        verrou(&self.activite).ext.clone()
    }

    /// Vrai si plus rien ne donne signe de vie depuis 180 s (extension, MCP) depuis `depuis`.
    pub fn inactive_depuis(&self, depuis: std::time::Instant) -> bool {
        verrou(&self.activite).inactive(Some(depuis), std::time::Instant::now())
    }

    /// Une requête MCP (Claude) vient d'arriver : signe de vie pour l'arrêt en arrière-plan.
    pub fn noter_mcp(&self) {
        verrou(&self.activite).mcp = Some(std::time::Instant::now());
    }

    /// Accès exclusif à la base. Appel bloquant : à faire hors du fil de l'interface.
    pub fn avec_base<R>(&self, f: impl FnOnce(&mut Base) -> R) -> R {
        f(&mut verrou(&self.base))
    }

    pub fn analyser(&self, d: &Map<String, Value>) -> Analyse {
        let regles = self.regles();
        let config = self.config();
        let res = ingest::analyser(
            d,
            &regles,
            &config,
            &mut verrou(&self.activite),
            Maintenant::now(),
        );
        self.signaler(Evenement::Journal);
        res
    }

    pub fn ajouter(&self, d: &Map<String, Value>) -> Result<Ajout> {
        let regles = self.regles();
        let avant = verrou(&self.activite).n;
        let res = {
            let base = verrou(&self.base);
            let mut act = verrou(&self.activite);
            ingest::ajouter(d, &base, &regles, &mut act, Maintenant::now())?
        };
        if verrou(&self.activite).n != avant {
            self.signaler(Evenement::Annonces);
        }
        Ok(res)
    }

    pub fn extping(&self, d: &Map<String, Value>) -> Ping {
        let regles = self.regles();
        let res = ingest::extping(d, &regles, &mut verrou(&self.activite), Maintenant::now());
        self.signaler(Evenement::Extension);
        res
    }

    /// Retire une annonce par son adresse (favori de la Carte).
    pub fn retirer_url(&self, url: &str) -> Result<bool> {
        let fait = verrou(&self.base).supprimer_url(url)?;
        if fait {
            self.annonces_changees();
        }
        Ok(fait)
    }

    /// Adresses des commerces de la Carte mis en favori (déjà dans la liste des annonces).
    pub fn favoris_carte(&self) -> Result<Vec<String>> {
        verrou(&self.base).urls_commencant_par(crate::carte::OSM)
    }

    /// Signale un changement des annonces fait par l'interface (suivi, vider, restauration…).
    pub fn annonces_changees(&self) {
        verrou(&self.activite).annonces_changees();
        self.signaler(Evenement::Annonces);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn m(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    #[test]
    fn evenements_et_regles_suivent_la_config() -> Result<()> {
        let annonces = Arc::new(AtomicUsize::new(0));
        let a2 = Arc::clone(&annonces);
        let etat = Etat::en_memoire(Config::default(), move |e| {
            if e == Evenement::Annonces {
                a2.fetch_add(1, Ordering::SeqCst);
            }
        })?;
        let d = m(json!({"url": "https://x.com/a/status/1", "texte": "Je cherche un monteur"}));
        assert_eq!(etat.ajouter(&d)?.nouveau, Some(true));
        assert_eq!(etat.ajouter(&d)?.nouveau, Some(false));
        assert_eq!(
            annonces.load(Ordering::SeqCst),
            1,
            "un seul changement réel"
        );

        let v1 = etat.regles().cfgv;
        etat.modifier_config(m(json!({"mots_exclus": ["monteur"]})))?;
        assert_ne!(etat.regles().cfgv, v1);
        let d2 = m(json!({"url": "https://x.com/a/status/2", "texte": "Je cherche un monteur"}));
        assert_eq!(etat.ajouter(&d2)?.exclu.as_deref(), Some("monteur"));
        Ok(())
    }

    #[test]
    fn config_enregistree_dans_le_dossier() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("Search Clients é")
            .tempdir()
            .map_err(|e| crate::CoreError::fichier("tmp", e))?;
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        etat.modifier_config(m(json!({"relance_jours": 0})))?;
        drop(etat);
        let etat = Etat::ouvrir(dir.path(), |_| {})?;
        assert_eq!(etat.config().entier("relance_jours", 3), 0);
        assert!(dir.path().join(db::NOM_FICHIER).exists());
        Ok(())
    }
}
