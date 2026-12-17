//! Carte des commerces (ajout, ADR-012) : géométrie de la carte (tuiles OpenStreetMap, projection
//! Web Mercator), lecture des réponses OpenStreetMap (Nominatim, Overpass) et recherche des contacts
//! (email, réseaux sociaux) dans la page d'un site. Aucun accès réseau ici : l'application fait les
//! requêtes et passe les réponses à ces fonctions.

use std::f64::consts::PI;

use serde_json::Value;

/// Taille d'une tuile OpenStreetMap, en pixels.
pub const TUILE: f64 = 256.0;
/// Rayon de recherche autorisé (km) : les serveurs gratuits refusent les très grandes zones.
pub const RAYON_MIN_KM: f64 = 1.0;
pub const RAYON_MAX_KM: f64 = 50.0;
/// Nombre maximal de commerces demandés en une fois.
pub const MAX_COMMERCES: usize = 4000;

// ---------- Géométrie ----------

/// Position en pixels « monde » (Web Mercator) au niveau de zoom `z`.
pub fn vers_pixels(lat: f64, lon: f64, z: u8) -> (f64, f64) {
    let n = TUILE * f64::from(1u32 << z);
    let lat = lat.clamp(-85.051_128, 85.051_128).to_radians();
    let x = (lon + 180.0) / 360.0 * n;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * n;
    (x, y)
}

/// Inverse de [`vers_pixels`].
pub fn depuis_pixels(x: f64, y: f64, z: u8) -> (f64, f64) {
    let n = TUILE * f64::from(1u32 << z);
    let lon = x / n * 360.0 - 180.0;
    let lat = (PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees();
    (lat, lon)
}

/// Mètres représentés par un pixel à cette latitude et ce zoom.
pub fn metres_par_pixel(lat: f64, z: u8) -> f64 {
    156_543.033_92 * lat.to_radians().cos() / f64::from(1u32 << z)
}

/// Distance en mètres entre deux points (formule de haversine).
pub fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, lo1) = (a.0.to_radians(), a.1.to_radians());
    let (la2, lo2) = (b.0.to_radians(), b.1.to_radians());
    let h = ((la2 - la1) / 2.0).sin().powi(2)
        + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().asin()
}

/// Zoom qui montre tout le cercle de `rayon_km` dans une vue de `taille_px` (la plus petite
/// dimension), entre 5 et 17.
pub fn zoom_pour_rayon(lat: f64, rayon_km: f64, taille_px: f64) -> u8 {
    let mut z = 17u8;
    while z > 5 && rayon_km * 1000.0 * 2.2 / metres_par_pixel(lat, z) > taille_px {
        z -= 1;
    }
    z
}

/// Rayon saisi (texte, virgule acceptée) borné à la plage autorisée ; 5 km par défaut.
pub fn rayon_km(texte: &str) -> f64 {
    texte
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|r| r.is_finite())
        .unwrap_or(5.0)
        .clamp(RAYON_MIN_KM, RAYON_MAX_KM)
}

/// Rayon enregistré dans `moi.rayon_km` (nombre ou texte), borné ; 5 km sinon.
pub fn rayon_enregistre(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|r| r.is_finite())
            .map_or(5.0, |r| r.clamp(RAYON_MIN_KM, RAYON_MAX_KM)),
        Some(Value::String(s)) => rayon_km(s),
        _ => 5.0,
    }
}

/// Rayon affiché à la française (`12,5`).
pub fn rayon_texte(r: f64) -> String {
    format!("{r}").replace('.', ",")
}

// ---------- Nominatim (ville + code postal → position) ----------

/// Adresse de recherche Nominatim pour une ville et un code postal (France).
pub fn url_geocodage(ville: &str, code_postal: &str) -> String {
    let mut q = String::from(
        "https://nominatim.openstreetmap.org/search?format=json&limit=1&countrycodes=fr",
    );
    if !ville.trim().is_empty() {
        q.push_str("&city=");
        q.push_str(&crate::engine::links::quote_plus(ville.trim()));
    }
    if !code_postal.trim().is_empty() {
        q.push_str("&postalcode=");
        q.push_str(&crate::engine::links::quote_plus(code_postal.trim()));
    }
    q
}

/// Première position d'une réponse Nominatim : (lat, lon, nom affiché).
pub fn lire_geocodage(json: &str) -> Option<(f64, f64, String)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let p = v.as_array()?.first()?;
    let nombre = |k: &str| p[k].as_str().and_then(|s| s.parse::<f64>().ok());
    Some((
        nombre("lat")?,
        nombre("lon")?,
        p["display_name"].as_str().unwrap_or("").to_string(),
    ))
}

// ---------- Overpass (commerces autour d'un point) ----------

/// Requête Overpass : tous les commerces nommés dans le cercle.
pub fn requete_commerces(lat: f64, lon: f64, rayon_m: f64) -> String {
    let a = format!("(around:{:.0},{lat:.6},{lon:.6})", rayon_m.max(100.0));
    format!(
        "[out:json][timeout:90];(\
         nwr[\"amenity\"~\"^(bar|pub|biergarten|restaurant|fast_food|cafe|ice_cream|nightclub|car_repair|car_wash|dentist|doctors|clinic|pharmacy|veterinary|events_venue|theatre|cinema|arts_centre|driving_school|bank|kindergarten|school|college|university)$\"][\"name\"]{a};\
         nwr[\"shop\"][\"name\"]{a};\
         nwr[\"craft\"][\"name\"]{a};\
         nwr[\"office\"][\"name\"]{a};\
         nwr[\"tourism\"~\"^(hotel|guest_house|motel|hostel|chalet|camp_site)$\"][\"name\"]{a};\
         nwr[\"leisure\"~\"^(fitness_centre|sports_centre|dance|bowling_alley|escape_game)$\"][\"name\"]{a};\
         );out center tags {MAX_COMMERCES};"
    )
}

/// Un commerce trouvé.
#[derive(Debug, Clone, PartialEq)]
pub struct Commerce {
    /// `node/123`, `way/456`… (unique).
    pub id: String,
    pub nom: String,
    pub categorie: Categorie,
    /// Détail OpenStreetMap lisible (« restaurant », « coiffeur »…).
    pub genre: String,
    pub lat: f64,
    pub lon: f64,
    pub adresse: String,
    pub telephone: String,
    pub email: String,
    pub site: String,
    pub horaires: String,
    pub reseaux: Vec<Reseau>,
}

/// Lien vers un réseau social.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reseau {
    pub nom: &'static str,
    pub url: String,
}

/// Catégories affichées (couleur et filtre).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Categorie {
    Bar,
    Restaurant,
    Hebergement,
    Garage,
    Beaute,
    Sport,
    Sante,
    Boutique,
    Artisan,
    Entreprise,
    Loisirs,
    Autre,
}

impl Categorie {
    pub const TOUTES: [Categorie; 12] = [
        Categorie::Bar,
        Categorie::Restaurant,
        Categorie::Hebergement,
        Categorie::Garage,
        Categorie::Beaute,
        Categorie::Sport,
        Categorie::Sante,
        Categorie::Boutique,
        Categorie::Artisan,
        Categorie::Entreprise,
        Categorie::Loisirs,
        Categorie::Autre,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            Categorie::Bar => "Bars et cafés",
            Categorie::Restaurant => "Restaurants",
            Categorie::Hebergement => "Hôtels et hébergements",
            Categorie::Garage => "Garages et auto",
            Categorie::Beaute => "Coiffure et beauté",
            Categorie::Sport => "Sport",
            Categorie::Sante => "Santé",
            Categorie::Boutique => "Boutiques",
            Categorie::Artisan => "Artisans",
            Categorie::Entreprise => "Entreprises et bureaux",
            Categorie::Loisirs => "Loisirs et événements",
            Categorie::Autre => "Autres",
        }
    }

    /// Couleur du point sur la carte (0xRRGGBB).
    pub fn couleur(self) -> u32 {
        match self {
            Categorie::Bar => 0xffb23f,
            Categorie::Restaurant => 0xff5a36,
            Categorie::Hebergement => 0xb48cff,
            Categorie::Garage => 0x7fa7ff,
            Categorie::Beaute => 0xff7eb6,
            Categorie::Sport => 0x4fd1a5,
            Categorie::Sante => 0x6fd3ff,
            Categorie::Boutique => 0xf4e7da,
            Categorie::Artisan => 0xd4a373,
            Categorie::Entreprise => 0x9aa5b1,
            Categorie::Loisirs => 0xffe066,
            Categorie::Autre => 0x8a7f74,
        }
    }
}

fn tag<'a>(t: &'a Value, k: &str) -> &'a str {
    t[k].as_str().unwrap_or("").trim()
}

/// Libellé français des activités OpenStreetMap les plus courantes (sinon le nom d'origine).
pub fn libelle(valeur: &str) -> String {
    let fr = match valeur {
        "bar" => "bar",
        "pub" => "pub",
        "biergarten" => "brasserie en plein air",
        "cafe" => "café",
        "ice_cream" => "glacier",
        "nightclub" => "boîte de nuit",
        "restaurant" => "restaurant",
        "fast_food" => "restauration rapide",
        "car_repair" => "garage",
        "car_wash" => "lavage auto",
        "driving_school" => "auto-école",
        "dentist" => "dentiste",
        "doctors" => "médecin",
        "clinic" => "clinique",
        "pharmacy" => "pharmacie",
        "veterinary" => "vétérinaire",
        "events_venue" => "salle d'événements",
        "theatre" => "théâtre",
        "cinema" => "cinéma",
        "arts_centre" => "centre culturel",
        "bank" => "banque",
        "kindergarten" => "crèche",
        "school" => "école",
        "college" => "lycée",
        "university" => "université",
        "hotel" => "hôtel",
        "guest_house" => "chambre d'hôtes",
        "motel" => "motel",
        "hostel" => "auberge de jeunesse",
        "chalet" => "gîte",
        "camp_site" => "camping",
        "fitness_centre" => "salle de sport",
        "sports_centre" => "centre sportif",
        "dance" => "école de danse",
        "bowling_alley" => "bowling",
        "escape_game" => "escape game",
        "clothes" => "vêtements",
        "shoes" => "chaussures",
        "optician" => "opticien",
        "hairdresser" => "coiffeur",
        "beauty" => "institut de beauté",
        "cosmetics" => "cosmétiques",
        "massage" => "massage",
        "tattoo" => "tatouage",
        "nails" => "onglerie",
        "bakery" => "boulangerie",
        "pastry" => "pâtisserie",
        "butcher" => "boucherie",
        "cheese" => "fromagerie",
        "wine" => "caviste",
        "alcohol" => "cave",
        "deli" => "épicerie fine",
        "convenience" => "supérette",
        "supermarket" => "supermarché",
        "greengrocer" => "primeur",
        "florist" => "fleuriste",
        "jewelry" => "bijouterie",
        "gift" => "cadeaux",
        "books" => "librairie",
        "furniture" => "meubles",
        "interior_decoration" => "décoration",
        "houseware" => "arts de la table",
        "hardware" | "doityourself" => "bricolage",
        "electronics" => "électronique",
        "mobile_phone" => "téléphonie",
        "computer" => "informatique",
        "photo" => "photo",
        "bicycle" => "vélos",
        "sports" => "articles de sport",
        "outdoor" => "plein air",
        "toys" => "jouets",
        "pet" => "animalerie",
        "tobacco" => "tabac",
        "newsagent" => "presse",
        "travel_agency" => "agence de voyages",
        "estate_agent" => "agence immobilière",
        "dry_cleaning" | "laundry" => "pressing",
        "car" => "concession auto",
        "car_parts" => "pièces auto",
        "tyres" => "pneus",
        "motorcycle" => "motos",
        "chemist" => "droguerie",
        "medical_supply" => "matériel médical",
        "hearing_aids" => "audioprothésiste",
        "second_hand" => "dépôt-vente",
        "charity" => "boutique solidaire",
        "bag" => "maroquinerie",
        "boutique" => "boutique",
        "fashion_accessories" => "accessoires de mode",
        "music" => "disquaire",
        "musical_instrument" => "instruments de musique",
        "art" => "galerie d'art",
        "frame" => "encadrement",
        "copyshop" => "reprographie",
        "carpenter" => "menuisier",
        "electrician" => "électricien",
        "plumber" => "plombier",
        "painter" => "peintre",
        "photographer" => "photographe",
        "builder" => "maçon",
        "roofer" => "couvreur",
        "gardener" => "paysagiste",
        "caterer" => "traiteur",
        "winery" => "domaine viticole",
        "brewery" => "brasserie artisanale",
        "company" => "entreprise",
        "lawyer" => "avocat",
        "accountant" => "expert-comptable",
        "insurance" => "assurance",
        "architect" => "architecte",
        "it" => "informatique",
        "consulting" => "conseil",
        "advertising_agency" => "agence de communication",
        "notary" => "notaire",
        "employment_agency" => "agence d'intérim",
        "association" => "association",
        "coworking" => "coworking",
        _ => return valeur.replace('_', " "),
    };
    fr.to_string()
}

/// Catégorie et libellé d'après les étiquettes OpenStreetMap.
fn classer(t: &Value) -> (Categorie, String) {
    let amenity = tag(t, "amenity");
    let shop = tag(t, "shop");
    let lisible = libelle;
    let c = match amenity {
        "bar" | "pub" | "biergarten" | "cafe" | "ice_cream" | "nightclub" => Some(Categorie::Bar),
        "restaurant" | "fast_food" => Some(Categorie::Restaurant),
        "car_repair" | "car_wash" | "driving_school" => Some(Categorie::Garage),
        "dentist" | "doctors" | "clinic" | "pharmacy" | "veterinary" => Some(Categorie::Sante),
        "events_venue" | "theatre" | "cinema" | "arts_centre" => Some(Categorie::Loisirs),
        "" => None,
        _ => Some(Categorie::Autre),
    };
    if let Some(c) = c {
        return (c, lisible(amenity));
    }
    if !tag(t, "tourism").is_empty() {
        return (Categorie::Hebergement, lisible(tag(t, "tourism")));
    }
    if !tag(t, "leisure").is_empty() {
        let l = tag(t, "leisure");
        let c = if matches!(l, "fitness_centre" | "sports_centre") {
            Categorie::Sport
        } else {
            Categorie::Loisirs
        };
        return (c, lisible(l));
    }
    if !shop.is_empty() {
        let c = match shop {
            "car" | "car_repair" | "car_parts" | "tyres" | "motorcycle" => Categorie::Garage,
            "hairdresser" | "beauty" | "cosmetics" | "massage" | "tattoo" | "nails" => {
                Categorie::Beaute
            }
            "sports" | "bicycle" | "outdoor" => Categorie::Sport,
            "optician" | "hearing_aids" | "medical_supply" | "chemist" => Categorie::Sante,
            _ => Categorie::Boutique,
        };
        return (c, lisible(shop));
    }
    if !tag(t, "craft").is_empty() {
        return (Categorie::Artisan, lisible(tag(t, "craft")));
    }
    if !tag(t, "office").is_empty() {
        return (Categorie::Entreprise, lisible(tag(t, "office")));
    }
    (Categorie::Autre, String::new())
}

/// Adresse lisible (`12 rue X, 33000 Bordeaux`).
fn adresse(t: &Value) -> String {
    let rue = [tag(t, "addr:housenumber"), tag(t, "addr:street")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let ville = [tag(t, "addr:postcode"), tag(t, "addr:city")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    [rue, ville]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Première valeur non vide parmi plusieurs étiquettes.
fn premier(t: &Value, cles: &[&str]) -> String {
    cles.iter()
        .map(|k| tag(t, k))
        .find(|v| !v.is_empty())
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .unwrap_or_default()
}

/// Réseaux sociaux déclarés dans OpenStreetMap (adresse complète ou simple identifiant).
fn reseaux_osm(t: &Value) -> Vec<Reseau> {
    const R: [(&str, &str, &str); 6] = [
        ("Instagram", "instagram", "https://www.instagram.com/"),
        ("Facebook", "facebook", "https://www.facebook.com/"),
        ("LinkedIn", "linkedin", "https://www.linkedin.com/company/"),
        ("TikTok", "tiktok", "https://www.tiktok.com/@"),
        ("YouTube", "youtube", "https://www.youtube.com/@"),
        ("X", "twitter", "https://x.com/"),
    ];
    let mut out = Vec::new();
    for (nom, cle, base) in R {
        let v = premier(t, &[&format!("contact:{cle}"), cle]);
        if v.is_empty() {
            continue;
        }
        let url = if v.starts_with("http://") || v.starts_with("https://") {
            v
        } else {
            format!("{base}{}", v.trim_start_matches('@'))
        };
        out.push(Reseau { nom, url });
    }
    out
}

/// Commerces d'une réponse Overpass (sans nom ou sans position : ignorés), triés par nom.
pub fn lire_commerces(json: &str) -> Option<Vec<Commerce>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let mut out: Vec<Commerce> = v["elements"]
        .as_array()?
        .iter()
        .filter_map(|e| {
            let t = &e["tags"];
            let nom = tag(t, "name").to_string();
            let lat = e["lat"].as_f64().or_else(|| e["center"]["lat"].as_f64())?;
            let lon = e["lon"].as_f64().or_else(|| e["center"]["lon"].as_f64())?;
            if nom.is_empty() {
                return None;
            }
            let (categorie, genre) = classer(t);
            let site = premier(t, &["website", "contact:website", "url"]);
            Some(Commerce {
                id: format!("{}/{}", e["type"].as_str().unwrap_or("node"), e["id"]),
                nom,
                categorie,
                genre,
                lat,
                lon,
                adresse: adresse(t),
                telephone: premier(t, &["phone", "contact:phone", "contact:mobile", "mobile"]),
                email: premier(t, &["email", "contact:email"]),
                site,
                horaires: tag(t, "opening_hours").to_string(),
                reseaux: reseaux_osm(t),
            })
        })
        .collect();
    let mut vus = std::collections::HashSet::new();
    out.retain(|c| vus.insert(c.id.clone()));
    out.sort_by_key(|c| c.nom.to_lowercase());
    Some(out)
}

// ---------- Favoris (annonces « Carte ») ----------

/// Début des adresses des commerces dans OpenStreetMap (adresse de l'annonce d'un favori).
pub const OSM: &str = "https://www.openstreetmap.org/";

/// Horaires OpenStreetMap (`opening_hours`) en français, une ligne (jours, heures) par règle :
/// « Tu-Sa 09:30-12:30,15:30-19:00; Su off » → [(« Mar–Sam », « 09:30–12:30, 15:30–19:00 »),
/// (« Dim », « fermé »)]. Les mots inconnus sont gardés tels quels.
pub fn horaires_lisibles(brut: &str) -> Vec<(String, String)> {
    fn traduire(s: &str) -> String {
        let mut out = String::new();
        let mut mot = String::new();
        let vider = |mot: &mut String, out: &mut String| {
            if !mot.is_empty() {
                out.push_str(match mot.as_str() {
                    "Mo" => "Lun",
                    "Tu" => "Mar",
                    "We" => "Mer",
                    "Th" => "Jeu",
                    "Fr" => "Ven",
                    "Sa" => "Sam",
                    "Su" => "Dim",
                    "PH" => "Jours fériés",
                    "SH" => "Vacances scolaires",
                    "off" | "closed" => "fermé",
                    "open" => "ouvert",
                    m => m,
                });
                mot.clear();
            }
        };
        for ch in s.chars() {
            if ch.is_alphabetic() {
                mot.push(ch);
                continue;
            }
            vider(&mut mot, &mut out);
            match ch {
                '-' => out.push('–'),
                ',' => out.push_str(", "),
                c => out.push(c),
            }
        }
        vider(&mut mot, &mut out);
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    brut.split(';')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|r| {
            if r == "24/7" {
                return ("Tous les jours".to_string(), "24 h/24".to_string());
            }
            let mots: Vec<&str> = r.split_whitespace().collect();
            let n = mots
                .iter()
                .take_while(|m| {
                    !m.chars().any(|c| c.is_ascii_digit())
                        && !matches!(**m, "off" | "closed" | "open")
                })
                .count();
            let jours = traduire(&mots[..n].join(" "));
            let heures = traduire(&mots[n..].join(" "));
            (
                if jours.is_empty() {
                    "Tous les jours".to_string()
                } else {
                    jours
                },
                if heures.is_empty() {
                    "ouvert".to_string()
                } else {
                    heures
                },
            )
        })
        .collect()
}

/// Adresse OpenStreetMap d'un commerce (`node/123`…).
pub fn url_osm(c: &Commerce) -> String {
    format!("{OSM}{}", c.id)
}

/// Annonce créée quand un commerce est mis en favori : nom, activité, adresse et contacts.
pub fn annonce_favori(c: &Commerce) -> serde_json::Map<String, Value> {
    let mut lignes = vec![[c.genre.as_str(), c.adresse.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")];
    for (k, v) in [
        ("Téléphone", &c.telephone),
        ("Email", &c.email),
        ("Site", &c.site),
        ("Horaires", &c.horaires),
    ] {
        if !v.is_empty() {
            lignes.push(format!("{k} : {v}"));
        }
    }
    for r in &c.reseaux {
        lignes.push(format!("{} : {}", r.nom, r.url));
    }
    let profil = if c.site.starts_with("http") {
        c.site.clone()
    } else {
        c.reseaux.first().map(|r| r.url.clone()).unwrap_or_default()
    };
    let mut d = serde_json::Map::new();
    d.insert("url".into(), Value::from(url_osm(c)));
    d.insert("titre".into(), Value::from(c.nom.clone()));
    d.insert("texte".into(), Value::from(lignes.join("\n")));
    d.insert("auteur".into(), Value::from(c.nom.clone()));
    d.insert("profil".into(), Value::from(profil));
    d.insert("score".into(), Value::from(10));
    d.insert("mode".into(), Value::from("carte"));
    d
}

// ---------- Contacts trouvés sur le site d'un commerce ----------

/// Emails et réseaux trouvés dans une page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contacts {
    pub emails: Vec<String>,
    pub reseaux: Vec<Reseau>,
    pub telephones: Vec<String>,
}

/// Valeurs des attributs `href` d'une page HTML (sans moteur HTML : suffisant pour les liens).
fn liens(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bas = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(p) = bas[i..].find("href=") {
        let debut = i + p + 5;
        let Some(q) = html[debut..].chars().next() else {
            break;
        };
        let (fin_car, depart) = if q == '"' || q == '\'' {
            (q, debut + 1)
        } else {
            (' ', debut)
        };
        let reste = &html[depart..];
        let fin = reste
            .find(|c: char| c == fin_car || c == '>' || (fin_car == ' ' && c.is_whitespace()))
            .unwrap_or(reste.len());
        out.push(reste[..fin].trim().replace("&amp;", "&"));
        i = depart + fin;
    }
    out
}

fn email_valable(e: &str) -> bool {
    let bas = e.to_lowercase();
    let Some((local, domaine)) = bas.split_once('@') else {
        return false;
    };
    // Adresses d'exemple des modèles de site (« monemail.com », « votre@… »).
    const EXEMPLES: [&str; 12] = [
        "monemail",
        "votremail",
        "votreemail",
        "votre",
        "your",
        "email",
        "mail",
        "nom",
        "prenom",
        "exemple",
        "example",
        "test",
    ];
    !local.is_empty()
        && !EXEMPLES
            .iter()
            .any(|x| local == *x || local.starts_with(&format!("{x}.")))
        && domaine.contains('.')
        && !domaine.starts_with('.')
        && ![
            ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".js", ".css",
        ]
        .iter()
        .any(|x| bas.ends_with(x))
        && ![
            "example.", "sentry", "wixpress", "domain.", "email.", "votre", "your",
        ]
        .iter()
        .any(|x| domaine.starts_with(x) || local.starts_with(x))
}

/// Adresses email écrites dans un texte.
fn emails_du_texte(texte: &str) -> Vec<String> {
    let mut out = Vec::new();
    let car: Vec<char> = texte.chars().collect();
    let est_local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let est_domaine = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    for (i, &c) in car.iter().enumerate() {
        if c != '@' {
            continue;
        }
        let mut a = i;
        while a > 0 && est_local(car[a - 1]) {
            a -= 1;
        }
        let mut b = i + 1;
        while b < car.len() && est_domaine(car[b]) {
            b += 1;
        }
        let e: String = car[a..b].iter().collect();
        let e = e.trim_matches('.').to_lowercase();
        if email_valable(&e) && !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// Réseau social reconnu dans un lien (pages de partage et publications isolées exclues).
fn reseau_du_lien(lien: &str) -> Option<Reseau> {
    let l = lien.trim();
    if !(l.starts_with("http://") || l.starts_with("https://") || l.starts_with("//")) {
        return None;
    }
    let bas = l.to_lowercase();
    let exclu = [
        "sharer",
        "share?",
        "/share",
        "intent/",
        "/p/",
        "/reel/",
        "/watch?",
        "/embed",
        "/plugins/",
        "/dialog/",
        "/hashtag/",
        "/tr?",
    ];
    if exclu.iter().any(|x| bas.contains(x)) {
        return None;
    }
    let nom = if bas.contains("instagram.com/") {
        "Instagram"
    } else if bas.contains("facebook.com/") || bas.contains("fb.com/") {
        "Facebook"
    } else if bas.contains("linkedin.com/company/") || bas.contains("linkedin.com/in/") {
        "LinkedIn"
    } else if bas.contains("tiktok.com/@") {
        "TikTok"
    } else if bas.contains("youtube.com/") {
        "YouTube"
    } else if bas.contains("twitter.com/") || bas.contains("x.com/") {
        "X"
    } else {
        return None;
    };
    // Un lien vers la racine du réseau (sans compte) ne sert à rien.
    let chemin = bas.split_once(".com/").map(|(_, c)| c).unwrap_or("");
    if chemin.trim_matches('/').is_empty() {
        return None;
    }
    let url = if l.starts_with("//") {
        format!("https:{l}")
    } else {
        l.to_string()
    };
    Some(Reseau { nom, url })
}

/// Emails, téléphones et réseaux sociaux d'une page HTML.
pub fn contacts_de_page(html: &str) -> Contacts {
    let mut c = Contacts::default();
    for l in liens(html) {
        let bas = l.to_lowercase();
        if let Some(m) = bas.strip_prefix("mailto:") {
            let e = m.split('?').next().unwrap_or("").trim().to_string();
            if email_valable(&e) && !c.emails.contains(&e) {
                c.emails.push(e);
            }
        } else if let Some(t) = bas.strip_prefix("tel:") {
            let t = t.replace("%20", " ").trim().to_string();
            if !t.is_empty() && !c.telephones.contains(&t) {
                c.telephones.push(t);
            }
        } else if let Some(r) = reseau_du_lien(&l) {
            if !c.reseaux.iter().any(|x| x.nom == r.nom) {
                c.reseaux.push(r);
            }
        }
    }
    for e in emails_du_texte(html) {
        if !c.emails.contains(&e) {
            c.emails.push(e);
        }
    }
    c.emails.truncate(5);
    c.telephones.truncate(3);
    c
}

/// Lien vers la page « contact » du même site, s'il y en a un.
pub fn page_contact(html: &str, base: &str) -> Option<String> {
    let base = url::Url::parse(base).ok()?;
    let hote = sans_www(base.host_str()?);
    liens(html).into_iter().find_map(|l| {
        let l = l.trim();
        if !l.to_lowercase().contains("contact") || l.starts_with('#') {
            return None;
        }
        // Lien résolu comme le ferait un navigateur, puis hôte comparé exactement : même site
        // (www. ignoré) ou sous-domaine de celui-ci, jamais « contient le nom ».
        let u = base.join(l).ok()?;
        let h = sans_www(u.host_str()?);
        let meme_site = h == hote || h.ends_with(&format!(".{hote}"));
        (matches!(u.scheme(), "http" | "https") && meme_site).then(|| u.to_string())
    })
}

fn sans_www(hote: &str) -> String {
    let h = hote.to_lowercase();
    h.strip_prefix("www.")
        .map_or_else(|| h.clone(), str::to_string)
}

/// Adresse joignable sur Internet : ni ce PC, ni le réseau local, ni une plage réservée.
/// Les sites des commerces viennent d'OpenStreetMap (données modifiables par tous) : Search ne
/// doit pas pouvoir être amené à interroger son propre serveur local ou la box de l'utilisateur.
pub fn adresse_publique(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 (CGNAT)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] & 0xfe) == 18)) // 198.18.0.0/15 (tests)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return adresse_publique(IpAddr::V4(v4));
            }
            // Liste blanche : unicast global 2000::/3 seulement, moins les formes qui transportent
            // une adresse IPv4 (6to4 2002::/16, Teredo 2001::/32) et la documentation.
            let s = v6.segments();
            (s[0] & 0xe000) == 0x2000
                && s[0] != 0x2002
                && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0x0db8))
        }
    }
}

/// Fusionne les contacts d'OpenStreetMap et ceux trouvés sur le site (sans doublon).
pub fn completer(c: &mut Commerce, trouves: &Contacts) {
    if c.email.is_empty() {
        if let Some(e) = trouves.emails.first() {
            c.email = e.clone();
        }
    }
    if c.telephone.is_empty() {
        if let Some(t) = trouves.telephones.first() {
            c.telephone = t.clone();
        }
    }
    for r in &trouves.reseaux {
        if !c.reseaux.iter().any(|x| x.nom == r.nom) {
            c.reseaux.push(r.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_aller_retour() {
        let (x, y) = vers_pixels(44.8378, -0.5792, 13);
        let (lat, lon) = depuis_pixels(x, y, 13);
        assert!((lat - 44.8378).abs() < 1e-6 && (lon + 0.5792).abs() < 1e-6);
        // Tuile de Bordeaux au zoom 13.
        assert_eq!(((x / TUILE) as u32, (y / TUILE) as u32), (4082, 2952));
    }

    #[test]
    fn distances_et_rayon() {
        let bordeaux = (44.8378, -0.5792);
        let merignac = (44.8386, -0.6436);
        let d = distance_m(bordeaux, merignac);
        assert!((4900.0..5300.0).contains(&d), "{d}");
        assert_eq!(rayon_km("12,5"), 12.5);
        assert_eq!(rayon_km("0"), RAYON_MIN_KM);
        assert_eq!(rayon_km("9999"), RAYON_MAX_KM);
        assert_eq!(rayon_km("abc"), 5.0);
        assert!(zoom_pour_rayon(44.8, 50.0, 700.0) < zoom_pour_rayon(44.8, 2.0, 700.0));
        assert_eq!(rayon_enregistre(Some(&serde_json::json!(1))), 1.0);
        assert_eq!(rayon_enregistre(Some(&serde_json::json!("12,5"))), 12.5);
        assert_eq!(
            rayon_enregistre(Some(&serde_json::json!(500))),
            RAYON_MAX_KM
        );
        assert_eq!(rayon_enregistre(None), 5.0);
        assert_eq!(rayon_texte(12.5), "12,5");
        assert_eq!(rayon_texte(1.0), "1");
    }

    #[test]
    fn geocodage() {
        let u = url_geocodage("Saint-Émilion", "33330");
        assert!(u.contains("city=Saint-%C3%89milion") && u.contains("postalcode=33330"));
        let r = lire_geocodage(
            r#"[{"lat":"44.8941","lon":"-0.1557","display_name":"Saint-Émilion, Gironde"}]"#,
        );
        assert_eq!(
            r,
            Some((44.8941, -0.1557, "Saint-Émilion, Gironde".to_string()))
        );
        assert_eq!(lire_geocodage("[]"), None);
    }

    #[test]
    fn commerces_overpass() {
        let json = r#"{"elements":[
          {"type":"node","id":1,"lat":44.84,"lon":-0.57,"tags":{"name":"Le Zinc","amenity":"bar","phone":"+33 5 56 00 00 00","contact:instagram":"lezinc_bdx","addr:housenumber":"3","addr:street":"Rue Sainte-Catherine","addr:postcode":"33000","addr:city":"Bordeaux"}},
          {"type":"way","id":2,"center":{"lat":44.85,"lon":-0.58},"tags":{"name":"Garage Martin","shop":"car_repair","website":"https://garage-martin.fr"}},
          {"type":"node","id":3,"lat":44.86,"lon":-0.59,"tags":{"amenity":"bar"}},
          {"type":"node","id":4,"lat":44.87,"lon":-0.60,"tags":{"name":"atelier bois","craft":"carpenter","email":"a@b.fr;c@d.fr"}}
        ]}"#;
        let c = lire_commerces(json).unwrap_or_default();
        assert_eq!(c.len(), 3, "le bar sans nom est ignoré");
        assert_eq!(c[0].nom, "atelier bois");
        assert_eq!(c[0].email, "a@b.fr");
        assert_eq!(c[0].categorie, Categorie::Artisan);
        assert_eq!(c[0].genre, "menuisier");
        assert_eq!(libelle("ice_cream"), "glacier");
        assert_eq!(libelle("bubble_tea"), "bubble tea");
        let garage = &c[1];
        assert_eq!(
            (garage.categorie, garage.id.as_str()),
            (Categorie::Garage, "way/2")
        );
        let bar = &c[2];
        assert_eq!(bar.adresse, "3 Rue Sainte-Catherine, 33000 Bordeaux");
        assert_eq!(bar.reseaux[0].url, "https://www.instagram.com/lezinc_bdx");
        assert!(requete_commerces(44.8, -0.5, 5000.0).contains("around:5000,44.800000,-0.500000"));
    }

    #[test]
    fn contacts_dans_une_page() {
        let html = r#"<a href="mailto:contact@garage-martin.fr?subject=x">Écrire</a>
            <a href='https://www.instagram.com/garagemartin/'>insta</a>
            <a href="https://www.facebook.com/sharer/sharer.php?u=x">partager</a>
            <a href="https://www.facebook.com/GarageMartin33">fb</a>
            <a href="https://www.instagram.com/">racine</a>
            <a href="tel:+33556000000">appeler</a>
            <img src="logo@2x.png"> Écrivez à devis@garage-martin.fr ou info@example.com ou monemail@gmail.com
            <a href="/nous-contacter">Contact</a>"#;
        let c = contacts_de_page(html);
        assert_eq!(
            c.emails,
            vec!["contact@garage-martin.fr", "devis@garage-martin.fr"]
        );
        assert_eq!(c.telephones, vec!["+33556000000"]);
        let noms: Vec<_> = c.reseaux.iter().map(|r| r.nom).collect();
        assert_eq!(noms, vec!["Instagram", "Facebook"]);
        assert_eq!(c.reseaux[1].url, "https://www.facebook.com/GarageMartin33");
        assert_eq!(
            page_contact(html, "https://garage-martin.fr/accueil"),
            Some("https://garage-martin.fr/nous-contacter".into())
        );
        let mut com = lire_commerces(r#"{"elements":[{"type":"node","id":9,"lat":1,"lon":1,"tags":{"name":"G","contact:instagram":"https://instagram.com/g"}}]}"#)
            .unwrap_or_default()
            .remove(0);
        completer(&mut com, &c);
        assert_eq!(com.email, "contact@garage-martin.fr");
        assert_eq!(
            com.reseaux.len(),
            2,
            "Instagram déjà connu, Facebook ajouté"
        );
    }

    #[test]
    fn horaires_en_francais() {
        let l = |j: &str, h: &str| (j.to_string(), h.to_string());
        assert_eq!(
            horaires_lisibles("Tu-Sa 09:30-12:30,15:30-19:00; Su off"),
            vec![l("Mar–Sam", "09:30–12:30, 15:30–19:00"), l("Dim", "fermé")]
        );
        assert_eq!(
            horaires_lisibles("24/7"),
            vec![l("Tous les jours", "24 h/24")]
        );
        assert_eq!(
            horaires_lisibles("08:00-18:00; PH closed"),
            vec![
                l("Tous les jours", "08:00–18:00"),
                l("Jours fériés", "fermé")
            ]
        );
        assert_eq!(
            horaires_lisibles("Mo,We,Fr 10:00-12:00"),
            vec![l("Lun, Mer, Ven", "10:00–12:00")]
        );
        assert!(horaires_lisibles(" ; ").is_empty());
    }

    #[test]
    fn page_contact_et_adresses_limitees_au_site_public() {
        let base = "https://garage-martin.fr/";
        let un = |href: &str| page_contact(&format!(r#"<a href="{href}">x</a>"#), base);
        // Même site, www. ou sous-domaine : accepté.
        assert_eq!(
            un("https://www.garage-martin.fr/contact"),
            Some("https://www.garage-martin.fr/contact".into())
        );
        assert_eq!(
            un("contact.html"),
            Some("https://garage-martin.fr/contact.html".into())
        );
        // Nom du site seulement « contenu » dans un autre hôte : refusé.
        assert_eq!(un("http://garage-martin.fr.attaque.net/contact"), None);
        assert_eq!(un("http://127.0.0.1:8765/contact?garage-martin.fr"), None);
        assert_eq!(un("http://garage-martin.fr@127.0.0.1/contact"), None);
        assert_eq!(un("javascript:contact()"), None);
        assert_eq!(un("#contact"), None);

        let ip = |s: &str| s.parse::<std::net::IpAddr>().map(adresse_publique);
        for local in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "::127.0.0.1",
            "2002:7f00:1::1",
            "2001:0:4136:e378::1",
            "fec0::1",
        ] {
            assert_eq!(ip(local), Ok(false), "{local}");
        }
        for public in ["151.101.1.69", "2a00:1450:4007:80e::200e"] {
            assert_eq!(ip(public), Ok(true), "{public}");
        }
    }
}
