//! Accès réseau de la Carte (ADR-012) : tuiles et données OpenStreetMap, site d'un commerce,
//! position Windows. Appels bloquants, toujours lancés hors du fil de l'interface.
//!
//! Règles d'usage d'OpenStreetMap respectées : agent identifié, tuiles mises en cache sur le
//! disque (30 jours), géocodage au plus une fois par seconde, aucune récupération en masse.

use std::io::Read as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use search_core::carte::{self, Commerce, Contacts};

const AGENT: &str = concat!(
    "SearchClients/",
    env!("CARGO_PKG_VERSION"),
    " (application de bureau Windows)"
);
const TILEJSON: &str = "https://tiles.openfreemap.org/planet";
const OVERPASS: [&str; 2] = [
    "https://overpass-api.de/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
];
/// Taille maximale lue sur le site d'un commerce.
const MAX_PAGE: u64 = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ErreurCarte {
    #[error("pas de connexion à Internet ou service injoignable ({0})")]
    Reseau(String),
    #[error("les serveurs publics d'OpenStreetMap sont saturés : réessaie dans quelques minutes")]
    Surcharge,
    #[error("réponse inattendue du service ({0})")]
    Reponse(String),
    #[error("ville introuvable : vérifie la ville et le code postal dans Mon profil")]
    VilleInconnue,
    #[error("{0}")]
    Position(String),
}

fn agent(delai: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(delai)))
        .user_agent(AGENT)
        .build()
        .into()
}

fn lire_corps(
    rep: &mut ureq::http::Response<ureq::Body>,
    max: u64,
) -> Result<Vec<u8>, ErreurCarte> {
    let mut octets = Vec::new();
    rep.body_mut()
        .as_reader()
        .take(max)
        .read_to_end(&mut octets)
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    Ok(octets)
}

fn statut(code: u16) -> Result<(), ErreurCarte> {
    match code {
        200 => Ok(()),
        429 | 502 | 503 | 504 => Err(ErreurCarte::Surcharge),
        c => Err(ErreurCarte::Reponse(format!("HTTP {c}"))),
    }
}

// ---------- Tuiles vectorielles (OpenFreeMap, données OpenStreetMap) ----------

fn dossier_tuiles() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("SearchClients").join("fond"))
}

/// Modèle d'adresse des tuiles (`…/{z}/{x}/{y}.pbf`), lu une fois dans le TileJSON d'OpenFreeMap.
static MODELE: Mutex<Option<String>> = Mutex::new(None);

fn modele_tuiles() -> Result<String, ErreurCarte> {
    if let Some(m) = MODELE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return Ok(m);
    }
    let mut rep = agent(20)
        .get(TILEJSON)
        .call()
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    statut(rep.status().as_u16())?;
    let texte = String::from_utf8_lossy(&lire_corps(&mut rep, 4 * 1024 * 1024)?).to_string();
    let m = serde_json::from_str::<serde_json::Value>(&texte)
        .ok()
        .and_then(|v| v["tiles"][0].as_str().map(str::to_string))
        .filter(|m| m.starts_with("https://") && m.contains("{z}"))
        .ok_or_else(|| ErreurCarte::Reponse("description des tuiles illisible".into()))?;
    *MODELE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(m.clone());
    Ok(m)
}

/// Tuile vectorielle (cache disque de 30 jours, sinon téléchargée).
pub fn tuile_vecteur(z: u8, x: u32, y: u32) -> Result<Vec<u8>, ErreurCarte> {
    let chemin = dossier_tuiles().map(|d| {
        d.join(z.to_string())
            .join(x.to_string())
            .join(format!("{y}.pbf"))
    });
    if let Some(p) = &chemin {
        let recente = std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < Duration::from_secs(30 * 24 * 3600));
        if recente {
            if let Ok(o) = std::fs::read(p) {
                return Ok(o);
            }
        }
    }
    let url = modele_tuiles()?
        .replace("{z}", &z.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string());
    let mut rep = agent(30)
        .get(url)
        .call()
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    let code = rep.status().as_u16();
    // 204 / 404 : tuile vide (mer, hors couverture).
    if code == 204 || code == 404 {
        return Ok(Vec::new());
    }
    statut(code)?;
    let octets = lire_corps(&mut rep, 16 * 1024 * 1024)?;
    if let Some(p) = chemin {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&p, &octets) {
            tracing::debug!("tuile non mise en cache : {e}");
        }
    }
    Ok(octets)
}

// ---------- Géocodage ----------

static DERNIER_GEOCODAGE: Mutex<Option<Instant>> = Mutex::new(None);

/// Position d'une ville (et code postal) : (lat, lon, nom affiché).
pub fn geocoder(ville: &str, code_postal: &str) -> Result<(f64, f64, String), ErreurCarte> {
    // Une requête par seconde au plus (règle de Nominatim).
    {
        let mut d = DERNIER_GEOCODAGE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(t) = *d {
            let ecoule = t.elapsed();
            if ecoule < Duration::from_secs(1) {
                std::thread::sleep(Duration::from_secs(1) - ecoule);
            }
        }
        *d = Some(Instant::now());
    }
    let mut rep = agent(20)
        .get(carte::url_geocodage(ville, code_postal))
        .header("accept-language", "fr")
        .call()
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    statut(rep.status().as_u16())?;
    let texte = String::from_utf8_lossy(&lire_corps(&mut rep, 1024 * 1024)?).to_string();
    carte::lire_geocodage(&texte).ok_or(ErreurCarte::VilleInconnue)
}

// ---------- Commerces ----------

/// Résultat d'une recherche de commerces.
pub struct Resultat {
    pub commerces: Vec<Commerce>,
    /// Âge de la liste si elle vient du cache disque (None = toute fraîche).
    pub age: Option<Duration>,
}

fn fichier_cache(lat: f64, lon: f64, rayon_km: f64) -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| {
        d.join("SearchClients")
            .join("commerces")
            .join(format!("{lat:.3}_{lon:.3}_{rayon_km:.1}.json"))
    })
}

fn lire_cache(p: &PathBuf) -> Option<(Vec<Commerce>, Duration)> {
    let age = std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())?;
    let texte = std::fs::read_to_string(p).ok()?;
    carte::lire_commerces(&texte).map(|c| (c, age))
}

/// Une tentative sur un serveur : le JSON brut de la réponse.
fn interroger(serveur: &str, corps: &str) -> Result<String, ErreurCarte> {
    let mut rep = agent(150)
        .post(serveur)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(corps)
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    statut(rep.status().as_u16())?;
    let texte = String::from_utf8_lossy(&lire_corps(&mut rep, 64 * 1024 * 1024)?).to_string();
    // Certains serveurs répondent « 200 » avec une page d'erreur HTML.
    if !texte.trim_start().starts_with('{') {
        return Err(ErreurCarte::Surcharge);
    }
    Ok(texte)
}

/// Commerces nommés dans le cercle. Liste en cache depuis moins de 7 jours d'abord (sauf `forcer`) ; sinon
/// Overpass, avec nouvelles tentatives espacées quand les serveurs publics sont saturés ;
/// en dernier recours, la dernière liste enregistrée, même ancienne.
pub fn commerces(lat: f64, lon: f64, rayon_km: f64, forcer: bool) -> Result<Resultat, ErreurCarte> {
    let cache = fichier_cache(lat, lon, rayon_km);
    let ancien = cache.as_ref().and_then(lire_cache);
    if let Some((c, age)) = &ancien {
        if !forcer && *age < Duration::from_secs(7 * 24 * 3600) {
            return Ok(Resultat {
                commerces: c.clone(),
                age: Some(*age),
            });
        }
    }
    let requete = carte::requete_commerces(lat, lon, rayon_km * 1000.0);
    let corps = format!("data={}", search_core::engine::links::quote_plus(&requete));
    let mut derniere = ErreurCarte::Surcharge;
    for attente in [0u64, 5, 15, 30] {
        std::thread::sleep(Duration::from_secs(attente));
        for serveur in OVERPASS {
            match interroger(serveur, &corps) {
                Ok(texte) => {
                    let liste = carte::lire_commerces(&texte).ok_or_else(|| {
                        ErreurCarte::Reponse("liste des commerces illisible".into())
                    })?;
                    if let Some(p) = &cache {
                        if let Some(d) = p.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        if let Err(e) = std::fs::write(p, &texte) {
                            tracing::debug!("commerces non mis en cache : {e}");
                        }
                    }
                    return Ok(Resultat {
                        commerces: liste,
                        age: None,
                    });
                }
                Err(e) => {
                    tracing::info!(serveur, "Overpass : {e}");
                    derniere = e;
                }
            }
        }
        // Erreur autre que la saturation (réseau coupé…) : inutile d'insister.
        if !matches!(derniere, ErreurCarte::Surcharge) {
            break;
        }
    }
    match ancien {
        Some((commerces, age)) => Ok(Resultat {
            commerces,
            age: Some(age),
        }),
        None => Err(derniere),
    }
}

// ---------- Site du commerce ----------

/// Résolveur DNS qui refuse les adresses de ce PC et du réseau local (voir
/// `carte::adresse_publique`). Il est consulté à chaque connexion, redirections comprises, et
/// c'est l'adresse qu'il valide qui est utilisée : pas de bascule possible entre contrôle et
/// connexion (DNS rebinding).
#[derive(Debug, Default)]
struct ResolveurPublic(ureq::unversioned::resolver::DefaultResolver);

impl ureq::unversioned::resolver::Resolver for ResolveurPublic {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let adresses = self.0.resolve(uri, config, timeout)?;
        if adresses.iter().all(|a| carte::adresse_publique(a.ip())) {
            Ok(adresses)
        } else {
            tracing::warn!(hote = ?uri.host(), "site de commerce refusé : adresse locale ou réservée");
            Err(ureq::Error::HostNotFound)
        }
    }
}

/// Page d'un site de commerce (adresse venue d'OpenStreetMap) : http(s) et Internet public seulement.
fn page(url: &str) -> Result<String, ErreurCarte> {
    if !matches!(
        url::Url::parse(url)
            .map(|u| u.scheme().to_string())
            .as_deref(),
        Ok("http" | "https")
    ) {
        return Err(ErreurCarte::Reponse("adresse de site invalide".into()));
    }
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent(AGENT)
        // Pas de proxy : le résolveur doit contrôler l'adresse du site lui-même, pas celle du proxy.
        .proxy(None)
        .build();
    let agent = ureq::Agent::with_parts(
        config,
        ureq::unversioned::transport::DefaultConnector::default(),
        ResolveurPublic::default(),
    );
    let mut rep = agent
        .get(url)
        .header("accept", "text/html")
        .call()
        .map_err(|e| ErreurCarte::Reseau(e.to_string()))?;
    statut(rep.status().as_u16())?;
    Ok(String::from_utf8_lossy(&lire_corps(&mut rep, MAX_PAGE)?).to_string())
}

/// Contacts trouvés sur la page d'accueil du site et sur sa page « contact ».
pub fn contacts_du_site(site: &str) -> Result<Contacts, ErreurCarte> {
    let url = if site.starts_with("http://") || site.starts_with("https://") {
        site.to_string()
    } else {
        format!("https://{site}")
    };
    let accueil = page(&url)?;
    let mut c = carte::contacts_de_page(&accueil);
    if let Some(contact) = carte::page_contact(&accueil, &url) {
        if let Ok(html) = page(&contact) {
            let plus = carte::contacts_de_page(&html);
            for e in plus.emails {
                if !c.emails.contains(&e) {
                    c.emails.push(e);
                }
            }
            for t in plus.telephones {
                if !c.telephones.contains(&t) {
                    c.telephones.push(t);
                }
            }
            for r in plus.reseaux {
                if !c.reseaux.iter().any(|x| x.nom == r.nom) {
                    c.reseaux.push(r);
                }
            }
        }
    }
    Ok(c)
}

// ---------- Position Windows ----------

/// Position actuelle par le service de localisation de Windows.
#[cfg(windows)]
pub fn position() -> Result<(f64, f64), ErreurCarte> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    let refus = |e: windows::core::Error| {
        ErreurCarte::Position(format!(
            "localisation Windows indisponible ({})",
            e.message()
        ))
    };
    // SAFETY : initialise WinRT sur ce fil (sans effet s'il l'est déjà).
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
    let acces = Geolocator::RequestAccessAsync()
        .and_then(|a| a.join())
        .map_err(refus)?;
    if acces != GeolocationAccessStatus::Allowed {
        return Err(ErreurCarte::Position(
            "la localisation est désactivée : Paramètres Windows › Confidentialité et sécurité › Localisation (active-la pour les applications de bureau)".into(),
        ));
    }
    let g = Geolocator::new().map_err(refus)?;
    let pos = g
        .GetGeopositionAsync()
        .and_then(|p| p.join())
        .map_err(refus)?;
    let p = pos
        .Coordinate()
        .and_then(|c| c.Point())
        .and_then(|p| p.Position())
        .map_err(refus)?;
    Ok((p.Latitude, p.Longitude))
}

#[cfg(not(windows))]
pub fn position() -> Result<(f64, f64), ErreurCarte> {
    Err(ErreurCarte::Position(
        "localisation disponible sous Windows seulement".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_local_refuse_avant_connexion() {
        // Serveur local de Search, box, localhost : refusés par le résolveur, sans connexion.
        for url in [
            "http://127.0.0.1:8765/",
            "http://localhost/",
            "http://192.168.1.1/",
            "file:///C:/Windows/win.ini",
        ] {
            let e = page(url).map(|_| ()).map_err(|e| e.to_string());
            assert!(
                matches!(&e, Err(m) if m.contains("host not found") || m.contains("adresse de site invalide")),
                "{url} : {e:?}"
            );
        }
    }

    /// Appels réels à OpenStreetMap (ville publique de test) : `cargo test -- --ignored carte_reelle --nocapture`.
    #[test]
    #[ignore = "réseau"]
    fn carte_reelle() -> Result<(), ErreurCarte> {
        let (lat, lon, nom) = geocoder("Bordeaux", "33000")?;
        println!("géocodage : {lat}, {lon} ({nom})");
        let liste = commerces(lat, lon, 1.0, true)?.commerces;
        println!("{} commerces dans 1 km", liste.len());
        let mut nb = std::collections::BTreeMap::new();
        for c in &liste {
            *nb.entry(c.categorie.nom()).or_insert(0) += 1;
        }
        println!("{nb:?}");
        let avec_site = liste.iter().filter(|c| !c.site.is_empty()).count();
        let avec_tel = liste.iter().filter(|c| !c.telephone.is_empty()).count();
        println!("avec site : {avec_site}, avec téléphone : {avec_tel}");
        let (x, y) = carte::vers_pixels(lat, lon, 14);
        let t = tuile_vecteur(14, (x / carte::TUILE) as u32, (y / carte::TUILE) as u32)?;
        let v = search_core::fond_carte::lire_tuile(&t).unwrap_or_default();
        println!(
            "tuile : {} octets, {} formes utiles",
            t.len(),
            v.formes.len()
        );
        assert!(v.formes.len() > 100);
        for c in liste.iter().filter(|c| !c.site.is_empty()).take(4) {
            match contacts_du_site(&c.site) {
                Ok(k) => println!(
                    "{} ({}) -> emails {:?}, réseaux {:?}",
                    c.nom,
                    c.site,
                    k.emails,
                    k.reseaux.iter().map(|r| r.nom).collect::<Vec<_>>()
                ),
                Err(e) => println!("{} ({}) -> {e}", c.nom, c.site),
            }
        }
        assert!(liste.len() > 50);
        Ok(())
    }
}
