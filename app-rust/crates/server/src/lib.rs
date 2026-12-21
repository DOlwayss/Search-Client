//! Serveur local de l'extension navigateur (Search 3.1).
//!
//! Port du serveur HTTP de `Search_Clients_V1.py` réduit aux routes que
//! l'extension utilise (`background.js`) ; l'interface appelle le cœur
//! directement. Sécurité reprise à l'identique : écoute sur 127.0.0.1
//! uniquement, en-tête Host local obligatoire, Origin vide, extension Chrome
//! ou locale, CORS limité aux extensions. Ajouts : corps limité à 1 Mo,
//! route interne `afficher` (instance unique).

use std::net::{Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use search_core::services::etat::{Etat, Evenement};
use search_core::services::jeton;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Ports essayés, dans l'ordre (ceux que l'extension 3.1 interroge).
pub const PORTS: RangeInclusive<u16> = 8777..=8789;
/// Version annoncée par `/api/version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Taille maximale d'un corps de requête.
pub const LIMITE_CORPS: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("aucun port libre entre {} et {}", PORTS.start(), PORTS.end())]
    AucunPort,
    #[error("erreur réseau : {0}")]
    Io(#[from] std::io::Error),
}

/// Autre programme trouvé sur un port de la plage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occupant {
    pub port: u16,
    /// Version annoncée par `/api/version`, si c'est un serveur Search.
    pub version: Option<String>,
}

/// Résultat du démarrage.
pub enum Demarrage {
    /// Le serveur écoute sur `port`. `avant` liste les ports occupés plus bas :
    /// l'extension s'adresse au premier qui répond (B14), on prévient l'utilisateur.
    Lance {
        port: u16,
        avant: Vec<Occupant>,
        serveur: Serveur,
    },
    /// Search de la même version tourne déjà sur ce port.
    DejaLance { port: u16 },
}

/// Serveur en cours ; s'arrête quand on appelle [`Serveur::arreter`] ou à sa destruction.
pub struct Serveur {
    arret: Option<tokio::sync::oneshot::Sender<()>>,
    tache: tokio::task::JoinHandle<()>,
}

impl Serveur {
    pub async fn arreter(mut self) {
        if let Some(a) = self.arret.take() {
            let _ = a.send(());
        }
        let _ = (&mut self.tache).await;
    }
}

impl Drop for Serveur {
    fn drop(&mut self) {
        if let Some(a) = self.arret.take() {
            let _ = a.send(());
        }
    }
}

/// Demande `/api/version` au programme qui écoute sur `port` (délai 2 s, comme Python).
pub async fn version_sur(port: u16) -> Option<String> {
    let echange = async {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
        let req = format!(
            "GET /api/version HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.ok()?;
        let mut rep = Vec::new();
        s.take(64 * 1024).read_to_end(&mut rep).await.ok()?;
        let texte = String::from_utf8_lossy(&rep);
        let (tete, corps) = texte.split_once("\r\n\r\n")?;
        if !tete.starts_with("HTTP/1.")
            || !tete.split_whitespace().nth(1).is_some_and(|c| c == "200")
        {
            return None;
        }
        let v: Value = serde_json::from_str(corps.trim()).ok()?;
        v.get("v").and_then(Value::as_str).map(str::to_string)
    };
    tokio::time::timeout(Duration::from_secs(2), echange)
        .await
        .ok()
        .flatten()
}

/// Port de `lancer` : premier port libre de la plage. Si un port est pris par
/// Search de la même version, on ne relance pas : c'est l'instance existante.
pub async fn demarrer(etat: Arc<Etat>) -> Result<Demarrage, ServerError> {
    demarrer_sur(etat, PORTS).await
}

pub async fn demarrer_sur(
    etat: Arc<Etat>,
    ports: RangeInclusive<u16>,
) -> Result<Demarrage, ServerError> {
    let mut avant = Vec::new();
    for port in ports {
        match TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await {
            Ok(ecoute) => {
                if !avant.is_empty() {
                    tracing::warn!(?avant, port, "ports occupés avant le nôtre : l'extension peut parler à un autre programme");
                }
                let (tx, rx) = tokio::sync::oneshot::channel::<()>();
                let app = routeur(etat, port);
                let tache = tokio::spawn(async move {
                    let arret = async {
                        let _ = rx.await;
                    };
                    if let Err(erreur) =
                        axum::serve(ecoute, app).with_graceful_shutdown(arret).await
                    {
                        tracing::error!(%erreur, "serveur de l'extension arrêté");
                    }
                });
                tracing::info!(port, "serveur de l'extension lancé");
                return Ok(Demarrage::Lance {
                    port,
                    avant,
                    serveur: Serveur {
                        arret: Some(tx),
                        tache,
                    },
                });
            }
            Err(_) => {
                let version = version_sur(port).await;
                if version.as_deref() == Some(VERSION) {
                    return Ok(Demarrage::DejaLance { port });
                }
                avant.push(Occupant { port, version });
            }
        }
    }
    Err(ServerError::AucunPort)
}

/// Demande à l'instance déjà lancée d'afficher sa fenêtre ; vrai si elle a répondu.
pub async fn demander_affichage(port: u16) -> bool {
    let echange = async {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
        let req = format!(
            "POST /api/afficher HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        );
        s.write_all(req.as_bytes()).await.ok()?;
        let mut rep = [0_u8; 12];
        s.read_exact(&mut rep).await.ok()?;
        Some(rep.starts_with(b"HTTP/1.1 200") || rep.starts_with(b"HTTP/1.0 200"))
    };
    tokio::time::timeout(Duration::from_secs(2), echange)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

#[derive(Clone)]
struct Ctx {
    etat: Arc<Etat>,
    port: u16,
    /// Jeton exigé sur `/mcp` (vide : état en mémoire des tests, pas de contrôle).
    jeton: Arc<str>,
}

fn routeur(etat: Arc<Etat>, port: u16) -> Router {
    let jeton: Arc<str> = if etat.dossier().as_os_str().is_empty() {
        Arc::from("")
    } else {
        match jeton::charger_ou_creer(etat.dossier()) {
            Ok(j) => Arc::from(j),
            Err(erreur) => {
                // Échec fermé : aucun jeton ne pourra correspondre.
                tracing::error!(%erreur, "jeton MCP indisponible : /mcp refusera tout");
                Arc::from("!")
            }
        }
    };
    let ctx = Ctx { etat, port, jeton };
    Router::new()
        .route("/api/version", get(version))
        .route("/api/analyser", post(analyser))
        .route("/api/ajouter", post(ajouter))
        .route("/api/extping", post(extping))
        .route("/api/afficher", post(afficher))
        .route("/mcp", post(mcp_post).get(mcp_get))
        .fallback(introuvable)
        .layer(middleware::from_fn_with_state(ctx.clone(), garde))
        .with_state(ctx)
}

fn entete(h: &HeaderMap, nom: header::HeaderName) -> &str {
    h.get(nom).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// Port de `autorise` : Host local, et Origin vide, extension Chrome ou cette page locale.
fn autorise(h: &HeaderMap, port: u16) -> bool {
    let hote = entete(h, header::HOST).split(':').next().unwrap_or("");
    if !matches!(hote, "127.0.0.1" | "localhost") {
        return false;
    }
    let o = entete(h, header::ORIGIN);
    o.is_empty()
        || o.starts_with("chrome-extension://")
        || o == format!("http://127.0.0.1:{port}")
        || o == format!("http://localhost:{port}")
}

/// Port de `cors` : seules les extensions Chrome reçoivent les en-têtes CORS.
fn ajouter_cors(origine: &str, h: &mut HeaderMap) {
    if origine.starts_with("chrome-extension://") {
        if let Ok(v) = HeaderValue::from_str(origine) {
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
            h.insert(header::VARY, HeaderValue::from_static("Origin"));
            h.insert(
                "access-control-allow-private-network",
                HeaderValue::from_static("true"),
            );
        }
    }
}

async fn garde(State(ctx): State<Ctx>, req: Request, next: Next) -> Response {
    if !autorise(req.headers(), ctx.port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let origine = entete(req.headers(), header::ORIGIN).to_string();
    let mut rep = if req.method() == Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        let h = r.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type"),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("600"),
        );
        r
    } else {
        next.run(req).await
    };
    ajouter_cors(&origine, rep.headers_mut());
    rep
}

async fn introuvable() -> StatusCode {
    StatusCode::NOT_FOUND
}

fn json<T: Serialize>(v: &T) -> Response {
    match serde_json::to_vec(v) {
        Ok(corps) => (
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            corps,
        )
            .into_response(),
        Err(erreur) => {
            tracing::error!(%erreur, "réponse JSON impossible");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `json.loads(corps or "{}")`, sans tenir compte du Content-Type (l'extension n'en envoie pas).
fn objet(corps: &Bytes) -> Option<Map<String, Value>> {
    if corps.iter().all(u8::is_ascii_whitespace) {
        return Some(Map::new());
    }
    match serde_json::from_slice::<Value>(corps) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

async fn lire(body: Body) -> Result<Map<String, Value>, Response> {
    let corps = to_bytes(body, LIMITE_CORPS)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE.into_response())?;
    objet(&corps).ok_or_else(|| StatusCode::BAD_REQUEST.into_response())
}

/// Exécute une opération du cœur (qui peut toucher la base) hors du fil réseau.
async fn bloquant<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Response> {
    tokio::task::spawn_blocking(f).await.map_err(|erreur| {
        tracing::error!(%erreur, "tâche interrompue");
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}

async fn version() -> Response {
    json(&serde_json::json!({ "v": VERSION }))
}

async fn analyser(State(ctx): State<Ctx>, body: Body) -> Response {
    let d = match lire(body).await {
        Ok(d) => d,
        Err(r) => return r,
    };
    match bloquant(move || ctx.etat.analyser(&d)).await {
        Ok(a) => json(&a),
        Err(r) => r,
    }
}

async fn ajouter(State(ctx): State<Ctx>, body: Body) -> Response {
    let d = match lire(body).await {
        Ok(d) => d,
        Err(r) => return r,
    };
    match bloquant(move || ctx.etat.ajouter(&d)).await {
        Ok(Ok(a)) => json(&a),
        Ok(Err(erreur)) => {
            tracing::error!(%erreur, "enregistrement d'une annonce impossible");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(r) => r,
    }
}

async fn extping(State(ctx): State<Ctx>, body: Body) -> Response {
    let d = match lire(body).await {
        Ok(d) => d,
        Err(r) => return r,
    };
    match bloquant(move || ctx.etat.extping(&d)).await {
        Ok(p) => json(&p),
        Err(r) => r,
    }
}

/// MCP : un message JSON-RPC par requête ; refusé dès qu'un navigateur l'envoie (Origin).
async fn mcp_post(State(ctx): State<Ctx>, headers: HeaderMap, body: Body) -> Response {
    if !entete(&headers, header::ORIGIN).is_empty() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !ctx.jeton.is_empty()
        && !jeton::autorise(entete(&headers, header::AUTHORIZATION), &ctx.jeton)
    {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
        )
            .into_response();
    }
    ctx.etat.noter_mcp();
    let corps = match to_bytes(body, LIMITE_CORPS).await {
        Ok(c) => c,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    let msg = match serde_json::from_slice::<Value>(&corps) {
        Ok(v @ Value::Object(_)) => v,
        _ => return json(&mcp::erreur_lecture()),
    };
    match bloquant(move || mcp::traiter(&ctx.etat, &msg)).await {
        Ok(Some(r)) => json(&r),
        Ok(None) => StatusCode::ACCEPTED.into_response(),
        Err(r) => r,
    }
}

/// Pas de flux serveur → client (aucune notification à pousser).
async fn mcp_get() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

async fn afficher(State(ctx): State<Ctx>) -> Response {
    ctx.etat.signaler(Evenement::Afficher);
    json(&serde_json::json!({ "ok": true }))
}

pub mod mcp;

#[cfg(test)]
mod tests;
