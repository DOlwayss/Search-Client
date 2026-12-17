//! Journaux de l'application : fichier quotidien dans `%LOCALAPPDATA%\SearchClients\logs`,
//! 14 jours conservés (P06). Jamais de console (ADR-003).

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

/// Nombre de fichiers quotidiens gardés.
pub const JOURS_GARDES: usize = 14;

/// Branche `tracing` sur un fichier tournant. Le garde doit vivre jusqu'à la fin du programme
/// (il vide le tampon à sa destruction). `None` si le dossier n'est pas accessible : l'application
/// fonctionne alors sans journal plutôt que de refuser de démarrer.
pub fn initialiser() -> Option<WorkerGuard> {
    let dossier = search_core::paths::dossier_journaux()?;
    std::fs::create_dir_all(&dossier).ok()?;
    let fichier = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("search")
        .filename_suffix("log")
        .max_log_files(JOURS_GARDES)
        .build(&dossier)
        .ok()?;
    let (ecrivain, garde) = tracing_appender::non_blocking(fichier);
    let filtre = EnvFilter::try_from_env("SEARCH_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filtre)
        .with_writer(ecrivain)
        .with_ansi(false)
        .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
        .try_init()
        .ok()?;
    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panique : {info}");
    }));
    tracing::info!(
        version = search_server::VERSION,
        "démarrage de Search Clients"
    );
    Some(garde)
}
