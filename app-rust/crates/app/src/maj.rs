//! Mises à jour de l'application (ajout, demandé par l'utilisateur) : recherche de la dernière
//! version publiée sur GitHub Releases, téléchargement, vérification de la signature, puis
//! installation par l'installateur NSIS en mode passif (barre de progression seule) qui relance
//! Search à la fin.
//!
//! Sécurité : chaque installateur publié est signé (minisign) avec la clé privée de l'éditeur,
//! gardée hors du dépôt ; la signature est vérifiée avec la clé publique ci-dessous avant toute
//! installation. Une version non signée ou modifiée est refusée. Publication : `publier.ps1`.

use std::time::Duration;

use cargo_packager_updater::semver::Version;
use cargo_packager_updater::url::Url;
use cargo_packager_updater::{
    Config, Update, UpdaterBuilder, WindowsConfig, WindowsUpdateInstallMode,
};

/// Manifeste de la dernière version (fichier `latest.json` joint à chaque Release GitHub).
const ADRESSE: &str =
    "https://github.com/DOlwayss/Search-Client/releases/latest/download/latest.json";

/// Clé publique de signature (`cle-mise-a-jour.key.pub`, générée par `cargo packager signer`).
const CLE_PUBLIQUE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ2MjJGQjk3ODUyRDdGODgKUldTSWZ5MkZsL3NpUmdGaTl0aS8wTlNnK0dqUEdCZzhRTzg2SWJHcnJzVUErUlZjTlA2VStqVDgK";

pub fn version_actuelle() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Adresse du manifeste ; en version de développement seulement, `SEARCH_CLIENTS_MAJ_URL`
/// permet d'essayer le parcours complet sur un manifeste local.
fn adresse() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("SEARCH_CLIENTS_MAJ_URL") {
        return u;
    }
    ADRESSE.to_string()
}

fn config() -> Result<Config, String> {
    Ok(Config {
        endpoints: vec![Url::parse(&adresse()).map_err(|e| e.to_string())?],
        pubkey: CLE_PUBLIQUE.to_string(),
        windows: Some(WindowsConfig {
            installer_args: None,
            install_mode: Some(WindowsUpdateInstallMode::Passive),
        }),
    })
}

/// Message lisible pour les erreurs courantes (pas de connexion, rien de publié…).
fn lisible(e: cargo_packager_updater::Error) -> String {
    let brut = e.to_string();
    if brut.contains("valid release JSON") {
        "aucune version publiée trouvée sur GitHub pour le moment".into()
    } else if brut.contains("dns") || brut.contains("connect") || brut.contains("timed out") {
        format!("pas de connexion à GitHub ({brut})")
    } else if brut.contains("signature") || brut.contains("Signature") {
        format!("signature invalide : mise à jour refusée ({brut})")
    } else {
        brut
    }
}

/// Dernière version publiée, si elle est plus récente que celle-ci. Appel bloquant.
pub fn verifier() -> Result<Option<Update>, String> {
    let actuelle = Version::parse(version_actuelle()).map_err(|e| e.to_string())?;
    UpdaterBuilder::new(actuelle, config()?)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(lisible)?
        .check()
        .map_err(lisible)
}

/// Télécharge l'installateur et vérifie sa signature. `progression(reçu, total)` est appelé à
/// chaque morceau reçu. Appel bloquant.
pub fn telecharger(
    maj: &Update,
    progression: impl Fn(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    let recu = std::cell::Cell::new(0u64);
    maj.download_extended(
        |morceau, total| {
            recu.set(recu.get() + morceau as u64);
            progression(recu.get(), total);
        },
        || {},
    )
    .map_err(lisible)
}

/// Lance l'installateur (mode passif, relance de Search à la fin) puis quitte l'application :
/// ne revient qu'en cas d'erreur.
pub fn installer(maj: &Update, octets: Vec<u8>) -> Result<(), String> {
    tracing::info!(version = %maj.version, "installation de la mise à jour");
    maj.install(octets).map_err(lisible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_valide() {
        let c = config().map_err(|e| e.to_string());
        assert!(c.is_ok(), "{c:?}");
        assert!(Version::parse(version_actuelle()).is_ok());
        // La clé publique est bien une clé minisign encodée en base64.
        assert!(CLE_PUBLIQUE.starts_with("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6"));
    }

    /// Essai manuel sur un manifeste local (jamais d'installation : téléchargement et
    /// vérification de la signature seulement) :
    /// `SEARCH_CLIENTS_MAJ_URL=http://127.0.0.1:…/latest.json SIGNATURE_ATTENDUE=bonne|mauvaise
    ///  cargo test -p search-app maj::tests::signature_verifiee -- --ignored`
    #[test]
    #[ignore = "demande un serveur local de mise à jour"]
    fn signature_verifiee() {
        let maj = verifier().ok().flatten();
        assert!(
            maj.is_some(),
            "aucune mise à jour trouvée sur le manifeste d'essai"
        );
        if let Some(maj) = maj {
            let r = telecharger(&maj, |_, _| {});
            match std::env::var("SIGNATURE_ATTENDUE").as_deref() {
                Ok("mauvaise") => assert!(r.is_err(), "signature corrompue acceptée"),
                _ => assert!(r.is_ok(), "{:?}", r.err()),
            }
        }
    }
}
