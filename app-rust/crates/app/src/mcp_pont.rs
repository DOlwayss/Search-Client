//! `Search.exe --mcp` : pont MCP en stdio pour Claude Desktop (qui lance un programme et lui
//! parle sur l'entrée / la sortie standard). Chaque ligne JSON-RPC est relayée à la route `/mcp`
//! de Search en cours d'exécution (lancé au besoin) ; rien n'est écrit sur la sortie hormis les
//! réponses JSON-RPC.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Port du Search en cours (même version), en le lançant s'il ne tourne pas.
fn trouver_port(lancer: bool) -> Option<u16> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let chercher = || {
        rt.block_on(async {
            for port in search_server::PORTS {
                if search_server::version_sur(port).await.as_deref() == Some(search_server::VERSION)
                {
                    return Some(port);
                }
            }
            None
        })
    };
    if let Some(p) = chercher() {
        return Some(p);
    }
    if !lancer {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    if let Err(e) = std::process::Command::new(exe).spawn() {
        tracing::error!("lancement de Search pour MCP impossible : {e}");
        return None;
    }
    let debut = Instant::now();
    while debut.elapsed() < Duration::from_secs(25) {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(p) = chercher() {
            return Some(p);
        }
    }
    None
}

fn relayer(
    agent: &ureq::Agent,
    port: u16,
    jeton: &str,
    ligne: &str,
) -> Result<Option<String>, String> {
    let mut rep = agent
        .post(format!("http://127.0.0.1:{port}/mcp"))
        .header("authorization", format!("Bearer {jeton}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .send(ligne)
        .map_err(|e| e.to_string())?;
    if rep.status().as_u16() == 202 {
        return Ok(None);
    }
    rep.body_mut()
        .read_to_string()
        .map(Some)
        .map_err(|e| e.to_string())
}

pub fn executer() {
    tracing::info!("pont MCP (stdio) démarré");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let jeton = search_core::paths::dossier_donnees()
        .and_then(|d| search_core::services::jeton::charger_ou_creer(&d).ok())
        .unwrap_or_default();
    let mut port = trouver_port(true);
    let entree = std::io::stdin();
    let mut sortie = std::io::stdout();
    for ligne in entree.lock().lines() {
        let Ok(ligne) = ligne else { break };
        let ligne = ligne.trim();
        if ligne.is_empty() {
            continue;
        }
        let id = serde_json::from_str::<Value>(ligne)
            .ok()
            .and_then(|v| v.get("id").cloned());
        let mut reponse = port.map(|p| relayer(&agent, p, &jeton, ligne));
        if !matches!(reponse, Some(Ok(_))) {
            // Search a été fermé entre-temps : on le relance une fois.
            port = trouver_port(true);
            reponse = port.map(|p| relayer(&agent, p, &jeton, ligne));
        }
        let texte = match reponse {
            Some(Ok(Some(t))) => t,
            Some(Ok(None)) => continue,
            _ => match id {
                Some(id) => json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": { "code": -32000, "message": "Search Clients ne répond pas : ouvre l'application puis réessaie." }
                })
                .to_string(),
                None => continue,
            },
        };
        let texte = texte.replace(['\r', '\n'], " ");
        if writeln!(sortie, "{texte}")
            .and_then(|_| sortie.flush())
            .is_err()
        {
            break;
        }
    }
    tracing::info!("pont MCP (stdio) arrêté");
}
