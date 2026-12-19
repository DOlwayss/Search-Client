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

/// Entrée MCP : ce `Search.exe` sert de pont stdio. Il lance Search s'il est fermé, trouve son
/// port et lit le jeton lui-même : rien de figé dans la configuration de Claude.
/// (Révision 2026-12-19 : l'ancien `npx mcp-remote http://127.0.0.1:<port>/mcp` échouait pour
/// de bon quand Search était fermé au démarrage de Claude, ou sur un autre port.)
pub fn entree_exe(exe: &Path) -> Value {
    json!({ "command": exe.display().to_string(), "args": ["--mcp"] })
}

/// Entrée `search-clients` à refaire : ancien format `npx mcp-remote`, ou pont dont
/// l'exécutable n'existe plus (Search déplacé ou réinstallé ailleurs).
pub fn a_reparer(entree: &Value) -> bool {
    let commande = entree.get("command").and_then(Value::as_str).unwrap_or("");
    let pont = entree
        .get("args")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() == 1 && a[0] == "--mcp");
    !pont || !Path::new(commande).is_file()
}

/// Au démarrage de Search : si Claude Desktop a déjà une entrée `search-clients` à refaire,
/// elle est remplacée par le pont (copie `.bak` avant). Rien n'est ajouté si l'entrée n'existe
/// pas : seul le bouton « Ajouter Search à Claude Desktop » le fait.
pub fn reparer(exe: &Path) -> Result<bool, String> {
    let Some(rep) = dossier() else {
        return Ok(false);
    };
    let Ok(texte) = std::fs::read_to_string(rep.join("claude_desktop_config.json")) else {
        return Ok(false);
    };
    let Ok(v) = serde_json::from_str::<Value>(&texte) else {
        return Ok(false);
    };
    match v.get("mcpServers").and_then(|s| s.get(NOM)) {
        Some(e) if a_reparer(e) => installer(entree_exe(exe)).map(|_| true),
        _ => Ok(false),
    }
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
    }

    #[test]
    fn ancienne_entree_npx_a_reparer() {
        let npx = json!({
            "command": "npx",
            "args": ["-y", "mcp-remote", "http://127.0.0.1:8777/mcp", "--header", "Authorization: Bearer abc"]
        });
        assert!(a_reparer(&npx));
        assert!(a_reparer(&entree_exe(Path::new(
            r"Z:\nulle part\Search.exe"
        ))));
        let exe = std::env::current_exe().unwrap_or_default();
        assert!(!a_reparer(&entree_exe(&exe)));
    }
}
