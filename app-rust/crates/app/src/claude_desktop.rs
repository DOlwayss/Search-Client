//! Branche Search sur Claude Desktop : ajoute (ou met à jour) l'entrée `search-clients` dans
//! `claude_desktop_config.json`, sans toucher aux autres serveurs ; copie `.bak` avant écriture.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

pub const NOM: &str = "search-clients";

/// Dossier de configuration de Claude Desktop (installation classique ou Microsoft Store).
pub fn dossier() -> Option<PathBuf> {
    let classique = dirs::config_dir()?.join("Claude");
    if classique.is_dir() {
        return Some(classique);
    }
    let paquets = dirs::data_local_dir()?.join("Packages");
    std::fs::read_dir(paquets)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("Claude_"))
        .map(|e| e.path().join("LocalCache").join("Roaming").join("Claude"))
        .find(|p| p.is_dir())
        .or(Some(classique))
}

/// `npx` est-il installé (Node.js) ? Cherché dans le PATH, puis dans Program Files.
pub fn npx_present() -> bool {
    let dans_path = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .any(|d| d.join("npx.cmd").is_file() || d.join("npx.exe").is_file())
        })
        .unwrap_or(false);
    dans_path
        || std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .is_some_and(|d| d.join("nodejs").join("npx.cmd").is_file())
}

/// Entrée MCP, au même format que les autres serveurs HTTP de Claude Desktop :
/// `npx -y mcp-remote <adresse> --header "Authorization: Bearer <jeton>"`.
pub fn entree_npx(adresse: &str, jeton: &str) -> Value {
    json!({
        "command": "npx",
        "args": ["-y", "mcp-remote", adresse, "--header", format!("Authorization: Bearer {jeton}")]
    })
}

/// Sans Node.js : ce `Search.exe` sert lui-même de pont stdio (il lit le jeton tout seul).
pub fn entree_exe(exe: &Path) -> Value {
    json!({ "command": exe.display().to_string(), "args": ["--mcp"] })
}

/// Configuration fusionnée : les autres réglages et serveurs sont gardés.
pub fn fusionner(existant: Option<&str>, entree: Value) -> Result<Value, String> {
    let mut racine = match existant.map(str::trim).filter(|t| !t.is_empty()) {
        None => Map::new(),
        Some(t) => match serde_json::from_str::<Value>(t) {
            Ok(Value::Object(m)) => m,
            _ => return Err("le fichier de configuration de Claude Desktop est illisible".into()),
        },
    };
    let serveurs = racine
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(serveurs) = serveurs else {
        return Err(
            "« mcpServers » n'est pas un objet dans la configuration de Claude Desktop".into(),
        );
    };
    serveurs.insert(NOM.into(), entree);
    Ok(Value::Object(racine))
}

/// Écrit la configuration ; renvoie le chemin du fichier modifié.
pub fn installer(entree: Value) -> Result<PathBuf, String> {
    let rep = dossier().ok_or("dossier de Claude Desktop introuvable")?;
    std::fs::create_dir_all(&rep).map_err(|e| e.to_string())?;
    let fichier = rep.join("claude_desktop_config.json");
    let existant = std::fs::read_to_string(&fichier).ok();
    let v = fusionner(existant.as_deref(), entree)?;
    if let Some(t) = &existant {
        std::fs::write(fichier.with_extension("json.bak"), t).map_err(|e| e.to_string())?;
    }
    let texte = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    std::fs::write(&fichier, texte).map_err(|e| e.to_string())?;
    Ok(fichier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fusion_garde_les_autres_serveurs() {
        let exe = Path::new(r"C:\Program Files\Search Clients é\Search.exe");
        let v = fusionner(
            Some(r#"{"theme":"dark","mcpServers":{"autre":{"command":"x"}}}"#),
            entree_exe(exe),
        )
        .unwrap_or_default();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["autre"]["command"], "x");
        assert_eq!(v["mcpServers"][NOM]["args"][0], "--mcp");
        assert_eq!(
            v["mcpServers"][NOM]["command"],
            r"C:\Program Files\Search Clients é\Search.exe"
        );
        assert!(fusionner(None, entree_exe(exe)).is_ok());
        assert!(fusionner(Some("pas du json"), entree_exe(exe)).is_err());
        assert!(fusionner(Some(r#"{"mcpServers":[]}"#), entree_exe(exe)).is_err());
        let n = entree_npx("http://127.0.0.1:8777/mcp", "abc");
        assert_eq!(n["command"], "npx");
        assert_eq!(n["args"][1], "mcp-remote");
        assert_eq!(n["args"][2], "http://127.0.0.1:8777/mcp");
        assert_eq!(n["args"][4], "Authorization: Bearer abc");
    }
}
