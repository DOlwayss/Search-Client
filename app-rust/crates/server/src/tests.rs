//! Tests de bout en bout : vraies requêtes HTTP, comme celles de `background.js`.

use super::*;
use search_core::models::config::Config;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Reponse {
    statut: u16,
    entetes: String,
    corps: String,
}

impl Reponse {
    fn entete(&self, nom: &str) -> Option<&str> {
        self.entetes.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(nom).then(|| v.trim())
        })
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.corps).unwrap_or(Value::Null)
    }
}

async fn envoyer(port: u16, brut: String) -> Reponse {
    let mut rep = Vec::new();
    if let Ok(mut s) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
        if s.write_all(brut.as_bytes()).await.is_ok() {
            let _ = s.read_to_end(&mut rep).await;
        }
    }
    let texte = String::from_utf8_lossy(&rep).into_owned();
    let (tete, corps) = texte.split_once("\r\n\r\n").unwrap_or((texte.as_str(), ""));
    let statut = tete
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    Reponse {
        statut,
        entetes: tete.to_string(),
        corps: corps.to_string(),
    }
}

/// Requête au format de l'extension : corps JSON sans Content-Type.
async fn req(
    port: u16,
    methode: &str,
    chemin: &str,
    hote: &str,
    origine: Option<&str>,
    corps: &str,
) -> Reponse {
    let o = origine
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    envoyer(
        port,
        format!(
            "{methode} {chemin} HTTP/1.1\r\nHost: {hote}\r\n{o}Content-Length: {}\r\nConnection: close\r\n\r\n{corps}",
            corps.len()
        ),
    )
    .await
}

const EXT: Option<&str> = Some("chrome-extension://abcdefghijklmnop");

async fn lancer(ports: RangeInclusive<u16>) -> (u16, Serveur, Arc<AtomicUsize>) {
    let affichages = Arc::new(AtomicUsize::new(0));
    let a2 = Arc::clone(&affichages);
    let etat = match Etat::en_memoire(Config::default(), move |e| {
        if e == Evenement::Afficher {
            a2.fetch_add(1, Ordering::SeqCst);
        }
    }) {
        Ok(e) => Arc::new(e),
        Err(e) => panic!("état : {e}"),
    };
    match demarrer_sur(etat, ports).await {
        Ok(Demarrage::Lance { port, serveur, .. }) => (port, serveur, affichages),
        _ => panic!("serveur non lancé"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn routes_de_l_extension() {
    let (port, serveur, _) = lancer(18777..=18789).await;
    let hote = format!("127.0.0.1:{port}");

    let r = req(port, "GET", "/api/version", &hote, None, "").await;
    assert_eq!(r.statut, 200);
    assert_eq!(r.json()["v"], VERSION);
    assert!(r
        .entete("content-type")
        .is_some_and(|c| c.starts_with("application/json")));

    let corps = r#"{"url":"https://www.facebook.com/groups/1/posts/2?fbclid=x","titre":"","texte":"Je cherche un monteur vidéo","mode":"scan"}"#;
    let r = req(port, "POST", "/api/ajouter", &hote, EXT, corps).await;
    assert_eq!(r.statut, 200, "{}", r.corps);
    assert_eq!(r.json(), serde_json::json!({"ok": true, "nouveau": true}));
    assert_eq!(r.entete("access-control-allow-origin"), EXT);
    assert_eq!(
        r.entete("access-control-allow-private-network"),
        Some("true")
    );
    let r = req(port, "POST", "/api/ajouter", &hote, EXT, corps).await;
    assert_eq!(r.json()["nouveau"], false);

    let r = req(
        port,
        "POST",
        "/api/analyser",
        &hote,
        EXT,
        r#"{"texte":"Je cherche un vidéaste pour mon mariage à Bordeaux","publie":""}"#,
    )
    .await;
    let a = r.json();
    assert_eq!(
        (
            a["pertinent"].as_bool(),
            a["type"].as_str(),
            a["lieu"].as_str()
        ),
        (Some(true), Some("Mariage"), Some("Bordeaux"))
    );
    assert!(a["cfgv"].is_u64());

    let r = req(
        port,
        "POST",
        "/api/extping",
        &hote,
        EXT,
        r#"{"actif":true,"vus":3,"page":"facebook","v":"3.1"}"#,
    )
    .await;
    assert_eq!(r.json()["ok"], true);

    serveur.arreter().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn garde_host_origin_et_corps() {
    let (port, serveur, affichages) = lancer(18790..=18799).await;
    let hote = format!("127.0.0.1:{port}");

    assert_eq!(
        req(port, "GET", "/api/version", "evil.example", None, "")
            .await
            .statut,
        403,
        "Host étranger"
    );
    assert_eq!(
        req(
            port,
            "GET",
            "/api/version",
            &hote,
            Some("https://evil.example"),
            ""
        )
        .await
        .statut,
        403,
        "site web"
    );
    assert_eq!(
        req(
            port,
            "GET",
            "/api/version",
            &format!("localhost:{port}"),
            Some(&format!("http://localhost:{port}")),
            ""
        )
        .await
        .statut,
        200
    );

    let r = req(port, "OPTIONS", "/api/ajouter", &hote, EXT, "").await;
    assert_eq!(r.statut, 204);
    assert_eq!(
        r.entete("access-control-allow-methods"),
        Some("GET, POST, OPTIONS")
    );
    assert_eq!(r.entete("access-control-allow-origin"), EXT);
    let r = req(port, "GET", "/api/version", &hote, None, "").await;
    assert_eq!(
        r.entete("access-control-allow-origin"),
        None,
        "pas de CORS hors extension"
    );

    assert_eq!(
        req(port, "POST", "/api/ajouter", &hote, EXT, "pas du json")
            .await
            .statut,
        400
    );
    assert_eq!(
        req(port, "POST", "/api/ajouter", &hote, EXT, "[1,2]")
            .await
            .statut,
        400
    );
    assert_eq!(
        req(port, "POST", "/api/ajouter", &hote, EXT, "")
            .await
            .json(),
        serde_json::json!({"ok": false}),
        "corps vide = {{}}"
    );
    let gros = format!(r#"{{"texte":"{}"}}"#, "a".repeat(LIMITE_CORPS + 10));
    assert_eq!(
        req(port, "POST", "/api/analyser", &hote, EXT, &gros)
            .await
            .statut,
        413
    );
    assert_eq!(
        req(port, "GET", "/api/cfg", &hote, None, "").await.statut,
        404,
        "routes de l'ancienne interface absentes"
    );

    assert!(demander_affichage(port).await);
    assert_eq!(affichages.load(Ordering::SeqCst), 1);
    serveur.arreter().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn instance_unique_et_ports_occupes() {
    // un programme quelconque occupe le premier port : on passe au suivant et on le signale
    let occupe = match TcpListener::bind((Ipv4Addr::LOCALHOST, 18800)).await {
        Ok(l) => l,
        Err(e) => panic!("port de test pris : {e}"),
    };
    let etat = match Etat::en_memoire(Config::default(), |_| {}) {
        Ok(e) => Arc::new(e),
        Err(e) => panic!("{e}"),
    };
    let (port, serveur) = match demarrer_sur(Arc::clone(&etat), 18800..=18805).await {
        Ok(Demarrage::Lance {
            port,
            avant,
            serveur,
        }) => {
            assert_eq!(
                avant,
                vec![Occupant {
                    port: 18800,
                    version: None
                }]
            );
            (port, serveur)
        }
        _ => panic!("serveur non lancé"),
    };
    assert_eq!(port, 18801);
    assert_eq!(version_sur(port).await.as_deref(), Some(VERSION));

    // deuxième lancement : Search de même version déjà là
    match demarrer_sur(etat, 18800..=18805).await {
        Ok(Demarrage::DejaLance { port: p }) => assert_eq!(p, 18801),
        _ => panic!("la seconde instance aurait dû trouver la première"),
    }
    drop(occupe);
    serveur.arreter().await;
}

use serde_json::json as j;

async fn mcp_avec(port: u16, jeton: &str, origine: Option<&str>, corps: Value) -> Reponse {
    let o = origine
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    let a = if jeton.is_empty() {
        String::new()
    } else {
        format!("Authorization: Bearer {jeton}\r\n")
    };
    let c = corps.to_string();
    envoyer(
        port,
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n{o}{a}Content-Length: {}\r\nConnection: close\r\n\r\n{c}",
            c.len()
        ),
    )
    .await
}

#[tokio::test]
async fn mcp_outils_lecture_ecriture_et_securite() {
    let dir = match tempfile::Builder::new()
        .prefix("Search Clients é")
        .tempdir()
    {
        Ok(d) => d,
        Err(e) => panic!("dossier : {e}"),
    };
    let etat = match Etat::ouvrir(dir.path(), |_| {}) {
        Ok(e) => Arc::new(e),
        Err(e) => panic!("état : {e}"),
    };
    let (port, serveur) = match demarrer_sur(etat.clone(), 18810..=18819).await {
        Ok(Demarrage::Lance { port, serveur, .. }) => (port, serveur),
        _ => panic!("serveur non démarré"),
    };
    let jeton = match search_core::services::jeton::charger_ou_creer(dir.path()) {
        Ok(j) => j,
        Err(e) => panic!("jeton : {e}"),
    };
    let mcp = |port: u16, origine: Option<&'static str>, corps: Value| {
        let jeton = jeton.clone();
        async move { mcp_avec(port, &jeton, origine, corps).await }
    };

    // Sans jeton, ou avec un mauvais jeton : 401.
    let r = mcp_avec(
        port,
        "",
        None,
        j!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
    )
    .await;
    assert_eq!(r.statut, 401);
    let r = mcp_avec(
        port,
        "0000",
        None,
        j!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
    )
    .await;
    assert_eq!(r.statut, 401);

    let r = mcp(port, None, j!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).await;
    assert_eq!(r.statut, 200);
    assert_eq!(r.json()["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r.json()["result"]["serverInfo"]["name"], "search-clients");

    let r = mcp(
        port,
        None,
        j!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    )
    .await;
    assert_eq!(r.statut, 202);

    let r = mcp(
        port,
        None,
        j!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    )
    .await;
    let noms: Vec<String> = r.json()["result"]["tools"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| t["name"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        noms.contains(&"modifier_modele".to_string()) && noms.contains(&"lire_profil".to_string())
    );

    let appel = |id: i64, nom: &str, args: Value| j!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":nom,"arguments":args}});
    let types = etat.config().textes("types");
    let t = types.first().cloned().unwrap_or_default();
    let r = mcp(
        port,
        None,
        appel(
            3,
            "modifier_modele",
            j!({"type": t, "modele": "Bonjour {prenom}, test MCP."}),
        ),
    )
    .await;
    assert_eq!(r.json()["result"]["isError"], Value::Null, "{}", r.corps);
    assert!(etat
        .sauvegardes()
        .iter()
        .any(|f| f.nom.starts_with(mcp::PREFIXE_SAUVEGARDE)));
    let r = mcp(port, None, appel(4, "lire_profil", j!({}))).await;
    let modele = r.json()["result"]["structuredContent"]["types"][0]["modele"].clone();
    assert_eq!(modele, "Bonjour {prenom}, test MCP.");

    let r = mcp(
        port,
        None,
        appel(5, "modifier_modele", j!({"type": "Inconnu", "modele": "x"})),
    )
    .await;
    assert_eq!(r.json()["result"]["isError"], true);

    // Pages web et extensions : refusé.
    let r = mcp(
        port,
        EXT,
        j!({"jsonrpc":"2.0","id":6,"method":"tools/list"}),
    )
    .await;
    assert_eq!(r.statut, 403);
    let r = mcp(
        port,
        Some("https://exemple.com"),
        j!({"jsonrpc":"2.0","id":7,"method":"tools/list"}),
    )
    .await;
    assert_eq!(r.statut, 403);

    serveur.arreter().await;
}
