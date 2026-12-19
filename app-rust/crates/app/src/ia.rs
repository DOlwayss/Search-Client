//! Assistant IA (Claude, API Anthropic) : corriger l'orthographe, améliorer ou générer un modèle
//! de message ou le message d'une annonce. Seul accès Internet de l'application, uniquement quand
//! l'utilisateur appuie sur un bouton, et uniquement vers `api.anthropic.com` (HTTPS).
//!
//! La clé API est chiffrée avec DPAPI (liée à la session Windows) dans `ia.json`, hors des
//! réglages : elle n'entre jamais dans les sauvegardes ni dans les journaux.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

const URL: &str = "https://api.anthropic.com/v1/messages";
/// Modèle utilisé (le plus récent de la gamme Opus).
pub const MODELE: &str = "claude-opus-5-5";
const FICHIER_CLE: &str = "ia.json";
const MAX_TEXTE: usize = 20_000;

#[derive(Debug, thiserror::Error)]
pub enum ErreurIa {
    #[error("Claude n'est pas disponible : installe Claude Code (connecté à ton compte) ou ajoute une clé API dans Assistant IA")]
    SansCle,
    #[error("la clé API est refusée (vérifie-la dans Assistant IA)")]
    CleRefusee,
    #[error("crédit API épuisé : recharge le compte sur console.anthropic.com")]
    Credit,
    #[error("trop de demandes en peu de temps : réessaie dans une minute")]
    Limite,
    #[error("le service Claude est surchargé : réessaie dans un instant")]
    Surcharge,
    #[error("Claude a refusé cette demande")]
    Refus,
    #[error("texte trop long ({MAX_TEXTE} caractères au plus)")]
    TropLong,
    #[error("connexion à Claude impossible : {0}")]
    Reseau(String),
    #[error("réponse inattendue de Claude : {0}")]
    Reponse(String),
    #[error("clé API non enregistrée : {0}")]
    Stockage(String),
}

/// Ce que l'utilisateur demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Corriger,
    Ameliorer,
    Generer,
}

/// Le texte travaillé : un modèle (avec variables) ou le message d'une annonce précise.
#[derive(Debug, Clone)]
pub enum Cible {
    // Boutons IA du modèle retirés de Mon profil (2026-12-19) : l'utilisateur veut les remettre ailleurs.
    #[allow(dead_code)]
    Modele,
    /// Message prêt à envoyer : texte de l'annonce et tarifs / budgets qu'on y a repérés.
    Message {
        annonce: String,
        tarifs: Vec<String>,
    },
}

/// Profil du vidéaste, donné en contexte.
#[derive(Debug, Clone, Default)]
pub struct Profil {
    pub nom: String,
    pub metier: String,
    pub competences: String,
    pub projets: String,
    pub liens: String,
}

#[derive(Debug, Clone)]
pub struct Demande {
    pub action: Action,
    pub cible: Cible,
    pub type_video: String,
    pub texte: String,
    pub profil: Profil,
}

const SYSTEME: &str = "Tu aides un vidéaste / monteur indépendant à répondre, en français, à des \
annonces de personnes qui cherchent un vidéaste (mariage, YouTube, clip, entreprise…). Les messages \
sont envoyés en message privé (Facebook, Instagram, X, LinkedIn) ou en réponse à une offre d'emploi : ton naturel, chaleureux et professionnel, \
court, sans formules creuses. Dans un modèle, les variables entre accolades ({prenom} {projet} \
{projet_tu} {lieu} {nom} {metier} {competences} {projets} {liens} {tarif}) sont remplacées pour chaque \
annonce : garde-les exactement telles quelles, sans en inventer d'autres. N'invente ni projet, ni lien, \
ni prix. N'écris aucun texte entre parenthèses. Réponds uniquement par le texte final, sans \
introduction, sans guillemets ni balises.";

fn consigne(d: &Demande) -> String {
    let modele = matches!(d.cible, Cible::Modele);
    match d.action {
        Action::Corriger => "Corrige l'orthographe, la grammaire, la ponctuation et les accents du texte \
             entre <texte>. Ne change ni le ton, ni la structure, ni le sens, ni les variables ; rends le \
             texte complet corrigé."
            .into(),
        Action::Ameliorer => format!(
            "Améliore le {} entre <texte> : plus clair, plus chaleureux et plus convaincant, sans le \
             rallonger inutilement (environ 120 mots au plus). Garde les informations et les variables.",
            if modele { "modèle de message" } else { "message" }
        ),
        Action::Generer if modele => format!(
            "Écris un modèle de message pour répondre aux annonces de type « {} », sur le même plan \
             que le modèle de référence entre <reference> : il salue {{prenom}}, montre qu'on a lu \
             l'annonce ({{projet}}{{lieu}}), présente {{nom}} et {{metier}}, puis met chacune de ces \
             variables seule sur sa ligne : {{competences}}, {{projets}}, {{liens}}, {{tarif}} (le \
             budget de l'annonce, quand il y en a un) ; ensuite il propose d'envoyer un devis ou les \
             tarifs adaptés, et finit par {{nom}}. Si un texte est fourni entre <texte>, inspire-t'en.\n\n\
             <reference>\n{}\n</reference>",
            d.type_video,
            search_core::messages::modele_defaut(&d.type_video)
        ),
        Action::Generer => "Écris le message de réponse à l'annonce entre <annonce>, en t'appuyant sur le \
             profil : compétences, projets et liens s'il y en a. Parle des tarifs : si un budget ou \
             un tarif est repéré dans l'annonce, montre que tu l'as bien noté ; propose dans tous \
             les cas d'envoyer un devis ou tes tarifs adaptés au projet. N'invente aucun montant. Pas \
             de variables entre accolades : le message est prêt à envoyer. Si un brouillon est fourni \
             entre <texte>, inspire-t'en."
            .into(),
    }
}

fn contenu(d: &Demande) -> String {
    let p = &d.profil;
    let mut s = format!(
        "<profil>\nNom : {}\nMétier : {}\nCompétences : {}\nProjets : {}\nLiens : {}\n</profil>\n\
         Type de vidéo : {}\n\n",
        p.nom, p.metier, p.competences, p.projets, p.liens, d.type_video
    );
    if let Cible::Message { annonce, tarifs } = &d.cible {
        s.push_str(&format!("<annonce>\n{annonce}\n</annonce>\n\n"));
        if !tarifs.is_empty() {
            s.push_str(&format!(
                "Tarifs / budget repérés dans l'annonce : {}\n\n",
                tarifs.join(" ; ")
            ));
        }
    }
    if !d.texte.trim().is_empty() {
        s.push_str(&format!("<texte>\n{}\n</texte>\n\n", d.texte));
    }
    s.push_str(&consigne(d));
    s
}

/// Corps de la requête Messages API.
fn corps(d: &Demande) -> Value {
    let effort = if d.action == Action::Corriger {
        "low"
    } else {
        "medium"
    };
    json!({
        "model": MODELE,
        "max_tokens": 16000,
        "system": SYSTEME,
        "messages": [{ "role": "user", "content": contenu(d) }],
        "output_config": { "effort": effort },
        "fallbacks": "default",
    })
}

/// Texte de la réponse, ou l'erreur correspondante.
fn lire_reponse(statut: u16, texte: &str) -> Result<String, ErreurIa> {
    let v: Value = serde_json::from_str(texte).unwrap_or(Value::Null);
    let message_erreur = v["error"]["message"].as_str().unwrap_or("").to_lowercase();
    match statut {
        200 => {}
        401 | 403 => return Err(ErreurIa::CleRefusee),
        429 => return Err(ErreurIa::Limite),
        529 | 503 => return Err(ErreurIa::Surcharge),
        400 if message_erreur.contains("credit") => return Err(ErreurIa::Credit),
        _ => {
            return Err(ErreurIa::Reponse(format!(
                "HTTP {statut} {}",
                v["error"]["message"].as_str().unwrap_or("")
            )))
        }
    }
    if v["stop_reason"] == "refusal" {
        return Err(ErreurIa::Refus);
    }
    let sortie: String = v["content"]
        .as_array()
        .map(|blocs| {
            blocs
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    let sortie = sortie.trim().to_string();
    if sortie.is_empty() {
        return Err(ErreurIa::Reponse("réponse vide".into()));
    }
    Ok(sortie)
}

/// Appel bloquant (à lancer hors du fil de l'interface).
pub fn demander(cle: &str, d: &Demande) -> Result<String, ErreurIa> {
    if cle.trim().is_empty() {
        return Err(ErreurIa::SansCle);
    }
    if d.texte.chars().count() > MAX_TEXTE {
        return Err(ErreurIa::TropLong);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();
    let mut rep = agent
        .post(URL)
        .header("x-api-key", cle.trim())
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .header("content-type", "application/json")
        .send(corps(d).to_string())
        .map_err(|e| ErreurIa::Reseau(e.to_string()))?;
    let statut = rep.status().as_u16();
    let texte = rep
        .body_mut()
        .read_to_string()
        .map_err(|e| ErreurIa::Reseau(e.to_string()))?;
    lire_reponse(statut, &texte)
}

// ---------- Claude Code (abonnement Claude, sans clé API) ----------

/// Moyen d'appeler Claude : la clé API si elle existe, sinon Claude Code installé sur le PC.
#[derive(Clone, Debug)]
pub enum Moteur {
    Cle(String),
    ClaudeCode(PathBuf),
}

/// Moteur disponible (clé API d'abord : choix explicite de l'utilisateur).
pub fn moteur(dossier: &Path) -> Option<Moteur> {
    cle(dossier)
        .map(Moteur::Cle)
        .or_else(|| claude_code().map(Moteur::ClaudeCode))
}

/// Appel bloquant avec le moteur choisi.
pub fn executer(m: &Moteur, d: &Demande) -> Result<String, ErreurIa> {
    let texte = match m {
        Moteur::Cle(c) => demander(c, d)?,
        Moteur::ClaudeCode(exe) => demander_claude_code(exe, d)?,
    };
    Ok(nettoyer(&texte))
}

/// Retire tout texte entre parenthèses (et les parenthèses), puis les espaces en trop et les
/// lignes devenues vides ; le reste du texte (tarifs, variables…) ne change pas.
pub fn nettoyer(texte: &str) -> String {
    let mut lignes: Vec<String> = Vec::new();
    for ligne in texte.lines() {
        let mut propre = String::with_capacity(ligne.len());
        let mut profondeur = 0usize;
        let mut retire = false;
        for c in ligne.chars() {
            match c {
                '(' => {
                    profondeur += 1;
                    retire = true;
                }
                ')' if profondeur > 0 => profondeur -= 1,
                _ if profondeur == 0 => propre.push(c),
                _ => {}
            }
        }
        if profondeur > 0 {
            // Parenthèse jamais fermée : la ligne reste telle quelle.
            propre = ligne.to_string();
        }
        let mut l = propre.split_whitespace().collect::<Vec<_>>().join(" ");
        for (a, b) in [(" ,", ","), (" .", "."), (" …", "…")] {
            l = l.replace(a, b);
        }
        if retire && l.is_empty() {
            continue;
        }
        if l.is_empty() && lignes.last().is_none_or(|p| p.is_empty()) {
            continue;
        }
        lignes.push(l);
    }
    while lignes.last().is_some_and(|l| l.is_empty()) {
        lignes.pop();
    }
    lignes.join("\n")
}

/// `claude.exe` (Claude Code) : dans le PATH, sinon à son emplacement d'installation habituel.
pub fn claude_code() -> Option<PathBuf> {
    let dans_path = std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join("claude.exe"))
            .find(|f| f.is_file())
    });
    dans_path.or_else(|| {
        dirs::home_dir()
            .map(|h| h.join(".local").join("bin").join("claude.exe"))
            .filter(|f| f.is_file())
    })
}

/// `claude -p` sans outils, sans MCP, sans session gardée, dans un dossier vide (aucun
/// CLAUDE.md ni réglage de projet), sans fenêtre console ; la demande passe par l'entrée
/// standard (jamais par la ligne de commande).
fn demander_claude_code(exe: &Path, d: &Demande) -> Result<String, ErreurIa> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    if d.texte.chars().count() > MAX_TEXTE {
        return Err(ErreurIa::TropLong);
    }
    let vide = std::env::temp_dir().join("SearchClients-claude");
    std::fs::create_dir_all(&vide).map_err(|e| ErreurIa::Reseau(e.to_string()))?;
    let mut cmd = Command::new(exe);
    cmd.args([
        "-p",
        "--output-format",
        "json",
        "--tools",
        "",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--system-prompt",
        SYSTEME,
    ])
    .current_dir(&vide)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut enfant = cmd
        .spawn()
        .map_err(|e| ErreurIa::Reseau(format!("Claude Code ne démarre pas ({e})")))?;
    if let Some(mut entree) = enfant.stdin.take() {
        entree
            .write_all(contenu(d).as_bytes())
            .map_err(|e| ErreurIa::Reseau(e.to_string()))?;
    }
    // Délai maximal : Claude Code arrêté au-delà.
    let debut = std::time::Instant::now();
    loop {
        match enfant.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if debut.elapsed() > Duration::from_secs(240) => {
                let _ = enfant.kill();
                return Err(ErreurIa::Reseau("Claude Code ne répond pas (4 min)".into()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(ErreurIa::Reseau(e.to_string())),
        }
    }
    let sortie = enfant
        .wait_with_output()
        .map_err(|e| ErreurIa::Reseau(e.to_string()))?;
    lire_claude_code(
        &String::from_utf8_lossy(&sortie.stdout),
        &String::from_utf8_lossy(&sortie.stderr),
    )
}

/// Résultat JSON de `claude -p --output-format json`.
fn lire_claude_code(stdout: &str, stderr: &str) -> Result<String, ErreurIa> {
    let v: Value = stdout
        .lines()
        .rev()
        .find_map(|l| {
            serde_json::from_str::<Value>(l.trim())
                .ok()
                .filter(|v| v.is_object())
        })
        .unwrap_or(Value::Null);
    let texte = v["result"].as_str().unwrap_or("").trim().to_string();
    if v.is_null() {
        let detail = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("aucune réponse");
        return Err(ErreurIa::Reponse(format!("Claude Code : {detail}")));
    }
    if v["is_error"] == true || v["subtype"] != "success" {
        let bas = texte.to_lowercase();
        if bas.contains("log in") || bas.contains("login") || bas.contains("not logged") {
            return Err(ErreurIa::Reponse(
                "Claude Code n'est pas connecté : ouvre un terminal, tape « claude » puis « /login »"
                    .into(),
            ));
        }
        if bas.contains("limit") {
            return Err(ErreurIa::Limite);
        }
        return Err(ErreurIa::Reponse(format!("Claude Code : {texte}")));
    }
    if texte.is_empty() {
        return Err(ErreurIa::Reponse("réponse vide".into()));
    }
    Ok(texte)
}

// ---------- Clé API (DPAPI) ----------

/// Clé enregistrée, sinon la variable d'environnement `ANTHROPIC_API_KEY`.
pub fn cle(dossier: &Path) -> Option<String> {
    cle_enregistree(dossier).or_else(|| {
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
    })
}

pub fn cle_enregistree(dossier: &Path) -> Option<String> {
    let texte = std::fs::read_to_string(dossier.join(FICHIER_CLE)).ok()?;
    let v: Value = serde_json::from_str(&texte).ok()?;
    let octets = de_hex(v["cle"].as_str()?)?;
    let clair = dpapi::dechiffrer(&octets)?;
    String::from_utf8(clair).ok().filter(|k| !k.is_empty())
}

pub fn enregistrer_cle(dossier: &Path, cle: &str) -> Result<(), ErreurIa> {
    let chiffre = dpapi::chiffrer(cle.trim().as_bytes())
        .ok_or_else(|| ErreurIa::Stockage("chiffrement Windows impossible".into()))?;
    let contenu = json!({ "cle": hex(&chiffre), "modele": MODELE }).to_string();
    std::fs::write(dossier.join(FICHIER_CLE), contenu)
        .map_err(|e| ErreurIa::Stockage(e.to_string()))
}

pub fn effacer_cle(dossier: &Path) {
    let _ = std::fs::remove_file(dossier.join(FICHIER_CLE));
}

/// « sk-…abcd » : pour montrer quelle clé est enregistrée sans l'afficher.
pub fn apercu(cle: &str) -> String {
    let fin: String = cle
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{fin}")
}

fn hex(o: &[u8]) -> String {
    o.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn appliquer(entree: &[u8], chiffrer: bool) -> Option<Vec<u8>> {
        let mut entree = entree.to_vec();
        let blob = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(entree.len()).ok()?,
            pbData: entree.as_mut_ptr(),
        };
        let mut sortie = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY : `blob` pointe sur `entree`, vivant pendant l'appel ; `sortie` est allouée par
        // Windows et libérée par LocalFree après copie.
        let ok = unsafe {
            if chiffrer {
                CryptProtectData(
                    &blob,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut sortie,
                )
            } else {
                CryptUnprotectData(
                    &blob,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut sortie,
                )
            }
        };
        if ok == 0 || sortie.pbData.is_null() {
            return None;
        }
        // SAFETY : Windows garantit `cbData` octets valides à `pbData`.
        let v =
            unsafe { std::slice::from_raw_parts(sortie.pbData, sortie.cbData as usize) }.to_vec();
        // SAFETY : mémoire allouée par CryptProtectData / CryptUnprotectData.
        unsafe { LocalFree(sortie.pbData.cast()) };
        Some(v)
    }

    pub fn chiffrer(o: &[u8]) -> Option<Vec<u8>> {
        appliquer(o, true)
    }

    pub fn dechiffrer(o: &[u8]) -> Option<Vec<u8>> {
        appliquer(o, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Appel réel (abonnement de l'utilisateur) : `cargo test -p search-app -- --ignored claude_code_reel`.
    #[test]
    #[ignore]
    fn claude_code_reel() {
        let Some(exe) = claude_code() else {
            panic!("Claude Code introuvable");
        };
        let mut d = demande(Action::Corriger, Cible::Modele);
        d.texte = "Bonjour {prenom}, j'ai vu ton anonce, je suis monteur vidéo et je serai ravis de t'aidé.".into();
        let t = std::time::Instant::now();
        match demander_claude_code(&exe, &d) {
            Ok(r) => {
                println!("[{} s] {r}", t.elapsed().as_secs());
                assert!(r.contains("{prenom}"));
            }
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn enleve_le_texte_entre_parentheses() {
        let t = "Bonjour {prenom},\n\nJe filme des mariages (depuis 5 ans) à Bordeaux.\n(tarifs à préciser)\n{tarif}\nMes tarifs : 800 € (hors déplacement).\n\nÀ bientôt !";
        assert_eq!(
            nettoyer(t),
            "Bonjour {prenom},\n\nJe filme des mariages à Bordeaux.\n{tarif}\nMes tarifs : 800 €.\n\nÀ bientôt !"
        );
        assert_eq!(nettoyer("Un (deux (trois)) quatre"), "Un quatre");
        assert_eq!(nettoyer("Sourire :)"), "Sourire :)");
        assert_eq!(nettoyer("Ouvert (sans fin"), "Ouvert (sans fin");
    }

    #[test]
    fn generer_demande_les_tarifs() {
        let m = contenu(&demande(Action::Generer, Cible::Modele));
        assert!(m.contains("{tarif}") && m.contains("<reference>") && m.contains("devis"));
        let g = contenu(&demande(
            Action::Generer,
            Cible::Message {
                annonce: "Je cherche un vidéaste".into(),
                tarifs: vec!["budget 800 €".into()],
            },
        ));
        assert!(g.contains("budget 800 €") && g.contains("Parle des tarifs"));
    }

    #[test]
    #[ignore]
    fn generer_modele_reel() {
        let Some(exe) = claude_code() else {
            panic!("Claude Code introuvable");
        };
        let mut d = demande(Action::Generer, Cible::Modele);
        d.texte = String::new();
        match executer(&Moteur::ClaudeCode(exe), &d) {
            Ok(r) => {
                println!("----\n{r}\n----");
                assert!(r.contains("{tarif}"), "pas de tarif : {r}");
            }
            Err(e) => panic!("{e}"),
        }
    }

    /// Appel réel : `cargo test -p search-app -- --ignored generer_reel --nocapture`.
    #[test]
    #[ignore]
    fn generer_reel() {
        let Some(exe) = claude_code() else {
            panic!("Claude Code introuvable");
        };
        let mut d = demande(
            Action::Generer,
            Cible::Message {
                annonce: "Bonjour, je cherche un vidéaste pour mon mariage à Bordeaux en juin, budget 1500 €, qui peut m'envoyer ses tarifs ?".into(),
                tarifs: vec!["budget 1 500 €".into()],
            },
        );
        d.texte = String::new();
        d.profil.metier = "vidéaste monteur".into();
        match executer(&Moteur::ClaudeCode(exe), &d) {
            Ok(r) => {
                println!("----\n{r}\n----");
                assert!(!r.contains('('), "parenthèse restée : {r}");
            }
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn lit_les_reponses_de_claude_code() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"  Bonjour {prenom}  "}"#;
        assert_eq!(
            lire_claude_code(ok, "").ok().as_deref(),
            Some("Bonjour {prenom}")
        );
        let non_connecte = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#;
        assert!(
            matches!(lire_claude_code(non_connecte, ""), Err(ErreurIa::Reponse(m)) if m.contains("/login"))
        );
        assert!(lire_claude_code("", "error: boom").is_err());
        assert!(
            lire_claude_code(r#"{"subtype":"success","is_error":false,"result":""}"#, "").is_err()
        );
    }

    fn demande(action: Action, cible: Cible) -> Demande {
        Demande {
            action,
            cible,
            type_video: "Mariage".into(),
            texte: "Bonjour {prenom}, je suis {nom}.".into(),
            profil: Profil {
                nom: "Dragks".into(),
                ..Profil::default()
            },
        }
    }

    #[test]
    fn corps_de_requete() {
        let c = corps(&demande(Action::Corriger, Cible::Modele));
        assert_eq!(c["model"], MODELE);
        assert_eq!(c["output_config"]["effort"], "low");
        assert!(c.get("temperature").is_none() && c.get("thinking").is_none());
        let u = c["messages"][0]["content"].as_str().unwrap_or("");
        assert!(u.contains("<texte>\nBonjour {prenom}") && u.contains("Corrige"));
        let g = corps(&demande(
            Action::Generer,
            Cible::Message {
                annonce: "Je cherche un vidéaste".into(),
                tarifs: vec!["800 €".into()],
            },
        ));
        assert!(g["messages"][0]["content"]
            .as_str()
            .unwrap_or("")
            .contains("<annonce>\nJe cherche un vidéaste"));
    }

    #[test]
    fn lecture_des_reponses() {
        let ok = r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":" Bonjour !\n"}],"stop_reason":"end_turn"}"#;
        assert_eq!(lire_reponse(200, ok).ok().as_deref(), Some("Bonjour !"));
        assert!(matches!(
            lire_reponse(200, r#"{"content":[],"stop_reason":"refusal"}"#),
            Err(ErreurIa::Refus)
        ));
        assert!(matches!(lire_reponse(401, "{}"), Err(ErreurIa::CleRefusee)));
        assert!(matches!(
            lire_reponse(
                400,
                r#"{"error":{"message":"Your credit balance is too low"}}"#
            ),
            Err(ErreurIa::Credit)
        ));
        assert!(matches!(lire_reponse(529, "{}"), Err(ErreurIa::Surcharge)));
    }

    #[test]
    fn cle_chiffree_aller_retour() {
        let dir = tempfile::tempdir().map_err(|e| e.to_string());
        let Ok(dir) = dir else { return };
        assert!(enregistrer_cle(dir.path(), "sk-ant-test-1234").is_ok());
        assert_eq!(
            cle_enregistree(dir.path()).as_deref(),
            Some("sk-ant-test-1234")
        );
        let brut = std::fs::read_to_string(dir.path().join(FICHIER_CLE)).unwrap_or_default();
        assert!(!brut.contains("sk-ant"), "la clé ne doit pas être en clair");
        assert_eq!(apercu("sk-ant-test-1234"), "…1234");
        effacer_cle(dir.path());
        assert!(cle_enregistree(dir.path()).is_none());
    }
}
