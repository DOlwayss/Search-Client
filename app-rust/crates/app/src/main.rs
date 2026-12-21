// Application fenêtrée : jamais de console Windows, même en debug (les journaux vont dans un fichier).
#![windows_subsystem = "windows"]

//! Search Clients — application Windows native (Rust + GPUI).
//!
//! Démarrage : journaux → instance unique → dossier de données (migration au premier
//! lancement) → état + serveur local de l'extension → fenêtre et icône de notification.

mod carte_net;
mod claude_desktop;
mod coquille;
mod ia;
mod journaux;
mod maj;
mod mcp_pont;
mod ressources;
mod systeme;
mod theme;
mod ui;

use std::sync::Arc;

pub const TITRE: &str = "Search Clients";

/// Argument du lancement par le pont MCP : Search démarre sans se montrer.
pub const ARRIERE_PLAN: &str = "--arriere-plan";

fn main() {
    let _journal = journaux::initialiser();

    // Pont MCP pour Claude Desktop : pas de fenêtre, pas d'instance unique.
    if std::env::args().any(|a| a == "--mcp") {
        mcp_pont::executer();
        return;
    }

    // Lancé par le pont MCP (Claude) : sans fenêtre ni icône (voir `coquille.rs`).
    let arriere_plan = std::env::args().any(|a| a == ARRIERE_PLAN);

    let Some(instance) = systeme::Instance::prendre() else {
        // Une instance tourne déjà : on lui demande d'afficher sa fenêtre, puis on s'arrête
        // (sauf pour Claude, qui n'a besoin que de son serveur, déjà là).
        if !arriere_plan {
            tracing::info!("instance déjà lancée : demande d'affichage");
            afficher_instance_existante();
        }
        return;
    };

    let Some(donnees) = search_core::paths::dossier_donnees() else {
        systeme::erreur(TITRE, "Le dossier des données (%APPDATA%) est introuvable.");
        return;
    };
    // Ancienne entrée Claude Desktop (`npx mcp-remote`, adresse figée) ou exécutable déplacé :
    // remplacée par le pont `Search.exe --mcp`. Jamais pour un dossier de données d'essai.
    if std::env::var_os(search_core::paths::VAR_DOSSIER).is_none() {
        std::thread::spawn(|| {
            match std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|e| claude_desktop::reparer(&e))
            {
                Ok(true) => {
                    tracing::info!("entrée MCP de Claude Desktop réparée (pont Search.exe --mcp)")
                }
                Ok(false) => {}
                Err(e) => tracing::warn!("entrée MCP de Claude Desktop non réparée : {e}"),
            }
        });
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("search-serveur")
        .enable_all()
        .build()
    {
        Ok(rt) => Arc::new(rt),
        Err(e) => {
            tracing::error!("runtime Tokio : {e}");
            systeme::erreur(TITRE, &format!("Démarrage impossible : {e}"));
            return;
        }
    };

    gpui_kit::application()
        .with_assets(ressources::Ressources)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale("fr");
            theme::appliquer(cx);
            coquille::ouvrir(donnees, rt, arriere_plan, cx);
        });
    drop(instance);
}

/// Second lancement : trouve notre serveur sur la plage de ports et lui demande d'afficher la fenêtre.
fn afficher_instance_existante() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    rt.block_on(async {
        for port in crate::systeme::ports() {
            if search_server::version_sur(port).await.as_deref() == Some(search_server::VERSION)
                && search_server::demander_affichage(port).await
            {
                return;
            }
        }
        tracing::warn!("instance existante introuvable sur les ports de l'extension");
    });
}
