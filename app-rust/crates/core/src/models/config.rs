//! Configuration utilisateur (`config_v1.json`).
//!
//! La configuration est conservée sous forme d'objet JSON ordonné, comme en
//! Python (`CONF` est un `dict` mis à jour par `CONF.update`). Ce choix garde
//! intactes les clés inconnues (`fond`…) et les valeurs atypiques d'une
//! ancienne version ; les accesseurs typés appliquent les mêmes replis que le
//! code Python.

use serde_json::{json, Map, Value};

use crate::error::{CoreError, Result};

/// Réseaux connus (`Search_Clients_V1.py:17`).
pub const TAGS: [&str; 14] = [
    "Facebook",
    "Instagram",
    "X",
    "TikTok",
    "Reddit",
    "LinkedIn",
    "Indeed",
    "HelloWork",
    "France Travail",
    "Welcome to the Jungle",
    "Carte",
    "Google",
    "RSS",
    "Web",
];

const REGIONS: [(&str, &[&str]); 6] = [
    (
        "Gironde",
        &[
            "Bordeaux",
            "Arcachon",
            "Mérignac",
            "Pessac",
            "Libourne",
            "Saint-Émilion",
            "Lacanau",
            "Andernos",
        ],
    ),
    ("Landes", &["Mont-de-Marsan", "Dax", "Mimizan"]),
    ("Dordogne", &["Périgueux", "Bergerac", "Sarlat"]),
    ("Lot-et-Garonne", &["Agen", "Marmande"]),
    ("Charente-Maritime", &["La Rochelle", "Royan"]),
    ("Perso", &[]),
];

/// Types de vidéo par défaut, dans l'ordre Python (`Search_Clients_V1.py:28`).
pub const TYPES: [&str; 20] = [
    "Mariage",
    "Entreprise",
    "Événement",
    "Clip",
    "Immobilier",
    "Gaming",
    "YouTube",
    "Vlog",
    "Storytelling",
    "Documentaire",
    "Court-métrage",
    "Série",
    "Film",
    "Publicité",
    "Interview",
    "Podcast",
    "Motion design",
    "Réseaux sociaux",
    "Sport",
    "Drone",
];

const TYPES_MOTS: [(&str, &[&str]); 20] = [
    (
        "Mariage",
        &[
            "mariage",
            "se marie",
            "marions",
            "wedding",
            "noces",
            "fiance",
            "ceremonie",
        ],
    ),
    (
        "Entreprise",
        &[
            "entreprise",
            "corporate",
            "societe",
            "institutionnel",
            "publicitaire",
            "marque",
        ],
    ),
    (
        "Événement",
        &[
            "evenement",
            "seminaire",
            "soiree",
            "anniversaire",
            "bapteme",
            "concert",
            "festival",
        ],
    ),
    (
        "Clip",
        &["clip", "rap", "rappeur", "chanteur", "musicien", "single"],
    ),
    ("Immobilier", &["immobilier", "visite virtuelle", "airbnb"]),
    (
        "Gaming",
        &[
            "gaming",
            "gamer",
            "gameplay",
            "jeu video",
            "jeux video",
            "streamer",
            "twitch",
            "esport",
            "e sport",
            "speedrun",
            "frag movie",
            "lets play",
            "let's play",
            "montage kill",
            "valorant",
            "fortnite",
            "warzone",
            "call of duty",
            "black ops",
            "minecraft",
            "league of legends",
            "counter strike",
            "cs2",
            "csgo",
            "apex legends",
            "overwatch",
            "rocket league",
            "roblox",
            "gta",
            "gta rp",
            "fivem",
            "among us",
            "genshin",
            "elden ring",
            "zelda",
            "pokemon",
            "fifa",
            "ea fc",
            "dota",
            "rainbow six",
            "pubg",
            "destiny 2",
            "diablo",
            "world of warcraft",
            "hearthstone",
            "valheim",
            "palworld",
            "helldivers",
            "baldur's gate",
            "cyberpunk",
            "red dead",
            "skyrim",
            "brawl stars",
            "clash royale",
            "clash of clans",
            "elite dangerous",
            "project zomboid",
            "unturned",
            "terraria",
            "stardew valley",
            "hollow knight",
            "street fighter",
            "tekken",
            "dead by daylight",
            "tarkov",
            "battlefield",
            "marvel rivals",
            "lethal company",
            "phasmophobia",
            "sea of thieves",
            "fall guys",
            "star citizen",
            "no man's sky",
            "assassin's creed",
            "god of war",
            "the last of us",
            "resident evil",
            "dark souls",
            "monster hunter",
            "honkai",
            "wuthering waves",
            "brawlhalla",
            "smash bros",
            "mario kart",
            "animal crossing",
            "the sims",
            "les sims",
        ],
    ),
    ("YouTube", &["youtube", "youtubeur", "youtubeuse"]),
    ("Vlog", &["vlog", "vlogueur", "vlogueuse", "vlogger"]),
    (
        "Storytelling",
        &["storytelling", "raconter une histoire", "narration"],
    ),
    ("Documentaire", &["documentaire", "reportage"]),
    ("Court-métrage", &["court metrage", "short film"]),
    (
        "Série",
        &[
            "serie web",
            "web serie",
            "serie tv",
            "mini serie",
            "serie youtube",
        ],
    ),
    ("Film", &["film", "long metrage", "cinema"]),
    (
        "Publicité",
        &["publicite", "pub video", "spot publicitaire", "spot pub"],
    ),
    ("Interview", &["interview", "temoignage", "portrait video"]),
    ("Podcast", &["podcast", "emission video", "talk show"]),
    (
        "Motion design",
        &[
            "motion design",
            "animation 2d",
            "animation 3d",
            "after effects",
        ],
    ),
    (
        "Réseaux sociaux",
        &[
            "reels",
            "contenu tiktok",
            "video tiktok",
            "reseaux sociaux",
            "community manager",
        ],
    ),
    (
        "Sport",
        &[
            "sport",
            "sportif",
            "sportive",
            "tournoi",
            "rugby",
            "football",
            "foot",
            "handball",
            "basket",
            "surf",
            "competition",
        ],
    ),
    ("Drone", &["drone", "fpv", "prise de vue aerienne"]),
];

const MOTS: [&str; 7] = [
    "cherche",
    "cherchons",
    "recherche",
    "recherchons",
    "recommandation",
    "devis",
    "besoin",
];
const MOTS_EXCLUS: [&str; 6] = [
    "pas de rémunération",
    "sans rémunération",
    "non rémunéré",
    "free",
    "gratuit",
    "gratuitement",
];

/// Repli Python pour le taux ($ pour 1 €, `Search_Clients_V1.py:311`).
pub const TAUX_DEFAUT: f64 = 1.08;

/// Ajout 2026-12-17 : vrai du premier lancement jusqu'à la création du profil
/// (Mon profil s'ouvre alors au démarrage et ne peut pas être fermé).
pub const PROFIL_A_CREER: &str = "profil_a_creer";

/// Ajout 2026-12-19 : version de Search dont le didacticiel a été vu (terminé ou passé). Après
/// une mise à jour, seules les étapes ajoutées depuis cette version sont montrées ; absente, tout
/// le didacticiel (« Revoir le didacticiel » dans Sauvegarde › Outils). Remplace `didacticiel_vu`
/// (5.1.3), ignorée : le didacticiel refait est montré une fois à tous.
pub const DIDACTICIEL_VERSION: &str = "didacticiel_version";

fn liste(mots: &[&str]) -> Value {
    Value::Array(
        mots.iter()
            .map(|m| Value::String((*m).to_string()))
            .collect(),
    )
}

fn objet_de_listes(paires: &[(&str, &[&str])]) -> Value {
    Value::Object(
        paires
            .iter()
            .map(|(k, v)| ((*k).to_string(), liste(v)))
            .collect(),
    )
}

fn moi_defaut() -> Value {
    json!({"nom": "", "metier": "vidéaste monteur", "competences": "", "projets": "", "liens": "",
           "modele": "", "modeles": {}, "portfolios": {}})
}

/// `DEFAUT` (`Search_Clients_V1.py:18`), clés dans l'ordre Python.
pub fn defaut() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("regions".into(), objet_de_listes(&REGIONS));
    m.insert("regions_actives".into(), liste(&["Gironde", "Perso"]));
    m.insert("types".into(), liste(&TYPES));
    m.insert("types_mots".into(), objet_de_listes(&TYPES_MOTS));
    m.insert(
        "types_actifs".into(),
        liste(&["Mariage", "Entreprise", "Événement"]),
    );
    m.insert("types_mots_v".into(), json!(2));
    m.insert("mots".into(), liste(&MOTS));
    m.insert("mots_v".into(), json!(2));
    m.insert("mot_actif".into(), json!(""));
    m.insert("reseaux".into(), liste(&TAGS));
    m.insert("reseaux_actifs".into(), liste(&TAGS));
    m.insert("exclusions_actives".into(), json!(true));
    m.insert("son".into(), json!(true));
    m.insert("devise".into(), json!("€"));
    m.insert("taux".into(), json!(TAUX_DEFAUT));
    m.insert("moi".into(), moi_defaut());
    m.insert("relance_jours".into(), json!(3));
    m.insert("saisir_minutes".into(), json!(60));
    m.insert("saisir_reponses".into(), json!(3));
    m.insert("mots_exclus".into(), liste(&MOTS_EXCLUS));
    m
}

/// Version de schéma lue comme en Python (`c.get(k, 0)`), une valeur non
/// numérique comptant pour 0 (Python lèverait une exception à la comparaison).
fn version(c: &Map<String, Value>, cle: &str) -> f64 {
    c.get(cle).and_then(Value::as_f64).unwrap_or(0.0)
}

fn contient(liste: &[Value], s: &str) -> bool {
    liste.iter().any(|v| v.as_str() == Some(s))
}

/// Applique `f` au tableau stocké sous `cle`, remplacé par `[]` s'il est absent
/// ou n'est pas un tableau (équivalent tolérant de `c.setdefault(cle, [])`).
/// La position de la clé dans l'objet est conservée.
fn avec_tableau<R>(
    c: &mut Map<String, Value>,
    cle: &str,
    f: impl FnOnce(&mut Vec<Value>) -> R,
) -> R {
    let case = c.entry(cle.to_string()).or_insert(Value::Null);
    let mut tableau = match std::mem::take(case) {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let r = f(&mut tableau);
    *case = Value::Array(tableau);
    r
}

fn ajouter_manquants(dest: &mut Vec<Value>, source: &[Value]) {
    for m in source {
        if !dest.contains(m) {
            dest.push(m.clone());
        }
    }
}

/// Port de `completer` (`Search_Clients_V1.py:86`) : complète une configuration
/// (ancienne version, sauvegarde…) avec les valeurs par défaut.
pub fn completer(mut c: Map<String, Value>) -> Map<String, Value> {
    let def = defaut();
    let v_mots = version(&c, "types_mots_v");
    let v_cles = version(&c, "mots_v");
    for (k, v) in &def {
        c.entry(k.clone()).or_insert_with(|| v.clone());
    }
    for t in TAGS {
        let nouveau = avec_tableau(&mut c, "reseaux", |r| {
            let absent = !contient(r, t);
            if absent {
                r.push(json!(t));
            }
            absent
        });
        if nouveau {
            avec_tableau(&mut c, "reseaux_actifs", |r| r.push(json!(t)));
        }
    }
    avec_tableau(&mut c, "types", |types| {
        for t in TYPES {
            if !contient(types, t) {
                types.push(json!(t));
            }
        }
    });
    if let (Some(Value::Object(moi)), Value::Object(moi_def)) = (c.get_mut("moi"), moi_defaut()) {
        for (k, v) in moi_def {
            moi.entry(k).or_insert(v);
        }
    }
    if v_cles < 2.0 {
        let defaut_mots = def
            .get("mots")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        avec_tableau(&mut c, "mots", |m| ajouter_manquants(m, &defaut_mots));
        c.insert("mots_v".into(), json!(2));
    }
    // {**DEFAUT["types_mots"], **c["types_mots"]} : clés par défaut d'abord, valeurs utilisateur prioritaires.
    let mut types_mots = match def.get("types_mots") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    if let Some(Value::Object(user)) = c.get("types_mots") {
        for (k, v) in user {
            types_mots.insert(k.clone(), v.clone());
        }
    }
    if v_mots < 2.0 {
        for (t, mots) in TYPES_MOTS {
            let defaut_type: Vec<Value> = mots.iter().map(|m| json!(m)).collect();
            avec_tableau(&mut types_mots, t, |deja| {
                ajouter_manquants(deja, &defaut_type)
            });
        }
        c.insert("types_mots_v".into(), json!(2));
    }
    avec_tableau(&mut types_mots, "Gaming", |g| {
        g.retain(|x| !matches!(x.as_str(), Some("youtube" | "youtubeur")))
    });
    avec_tableau(&mut types_mots, "Film", |f| {
        f.retain(|x| x.as_str() != Some("tournage"))
    });
    avec_tableau(&mut types_mots, "Clip", |clip| {
        if !contient(clip, "rap") {
            clip.push(json!("rap"));
        }
    });
    c.insert("types_mots".into(), Value::Object(types_mots));
    c
}

/// Type JSON attendu pour chaque clé connue, utilisé pour valider les mises à jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forme {
    Booleen,
    Texte,
    Nombre,
    ListeTextes,
    ObjetDeListes,
    Objet,
}

fn forme(cle: &str) -> Option<Forme> {
    Some(match cle {
        "exclusions_actives" | "son" | "fond" => Forme::Booleen,
        "mot_actif" | "devise" => Forme::Texte,
        "taux" | "relance_jours" | "saisir_minutes" | "saisir_reponses" | "types_mots_v"
        | "mots_v" => Forme::Nombre,
        "regions_actives" | "types" | "types_actifs" | "mots" | "reseaux" | "reseaux_actifs"
        | "mots_exclus" | "liens_retires" => Forme::ListeTextes,
        "regions" | "types_mots" => Forme::ObjetDeListes,
        "moi" => Forme::Objet,
        _ => return None,
    })
}

fn liste_de_textes(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
}

fn conforme(f: Forme, v: &Value) -> bool {
    match f {
        Forme::Booleen => v.is_boolean(),
        Forme::Texte => v.is_string(),
        Forme::Nombre => v.is_number(),
        Forme::ListeTextes => liste_de_textes(v),
        Forme::ObjetDeListes => v
            .as_object()
            .is_some_and(|o| o.values().all(liste_de_textes)),
        Forme::Objet => v.is_object(),
    }
}

fn nom_forme(f: Forme) -> &'static str {
    match f {
        Forme::Booleen => "un booléen",
        Forme::Texte => "un texte",
        Forme::Nombre => "un nombre",
        Forme::ListeTextes => "une liste de textes",
        Forme::ObjetDeListes => "un objet de listes de textes",
        Forme::Objet => "un objet",
    }
}

/// Configuration en mémoire.
#[derive(Debug, Clone, PartialEq)]
pub struct Config(Map<String, Value>);

impl Default for Config {
    fn default() -> Self {
        Self(defaut())
    }
}

impl Config {
    /// Configuration complétée à partir d'un objet JSON quelconque.
    pub fn depuis_objet(objet: Map<String, Value>) -> Self {
        Self(completer(objet))
    }

    pub fn as_map(&self) -> &Map<String, Value> {
        &self.0
    }

    pub fn into_map(self) -> Map<String, Value> {
        self.0
    }

    /// Équivalent validé de `CONF.update(patch)` : fusion superficielle.
    /// Les clés connues doivent avoir le bon type JSON ; les clés inconnues
    /// sont acceptées telles quelles (parité Python).
    pub fn appliquer(&mut self, patch: Map<String, Value>) -> Result<()> {
        for (cle, valeur) in &patch {
            if let Some(f) = forme(cle) {
                if !conforme(f, valeur) {
                    return Err(CoreError::ValeurInvalide {
                        cle: cle.clone(),
                        attendu: nom_forme(f),
                    });
                }
            }
        }
        for (cle, valeur) in patch {
            self.0.insert(cle, valeur);
        }
        Ok(())
    }

    pub fn valeur(&self, cle: &str) -> Option<&Value> {
        self.0.get(cle)
    }

    /// Liste de textes (les éléments non textuels sont ignorés).
    pub fn textes(&self, cle: &str) -> Vec<String> {
        textes_de(self.0.get(cle))
    }

    pub fn texte(&self, cle: &str) -> String {
        self.0
            .get(cle)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    pub fn booleen(&self, cle: &str) -> bool {
        self.0.get(cle).is_some_and(verite)
    }

    /// Régions `[(nom, villes)]`, dans l'ordre du fichier.
    pub fn regions(&self) -> Vec<(String, Vec<String>)> {
        objet_de_textes(self.0.get("regions"))
    }

    /// Mots associés à un type (`types_mots.get(t, [])`).
    pub fn mots_du_type(&self, type_: &str) -> Vec<String> {
        textes_de(self.0.get("types_mots").and_then(|m| m.get(type_)))
    }

    /// Port de `devtaux` (`Search_Clients_V1.py:306`) : (devise, $ pour 1 €).
    pub fn devtaux(&self) -> (&'static str, f64) {
        let devise = match self.0.get("devise").and_then(Value::as_str) {
            Some("$") => "$",
            _ => "€",
        };
        let taux = match self.0.get("taux") {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
            _ => None,
        }
        .filter(|t| t.is_finite() && *t > 0.0)
        .unwrap_or(TAUX_DEFAUT);
        (devise, taux)
    }

    /// Entier de réglage. B7 corrigé (D3) : 0 est une valeur valable ; seules
    /// les valeurs absentes, non numériques ou négatives prennent le défaut.
    pub fn entier(&self, cle: &str, defaut: i64) -> i64 {
        match self.0.get(cle) {
            Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
            Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
            _ => None,
        }
        .filter(|v| *v >= 0)
        .unwrap_or(defaut)
    }

    /// Sous-objet `moi`.
    pub fn moi(&self) -> Map<String, Value> {
        match self.0.get("moi") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        }
    }

    /// Vrai tant que le profil du premier lancement reste à créer (clé [`PROFIL_A_CREER`]).
    pub fn profil_a_creer(&self) -> bool {
        self.booleen(PROFIL_A_CREER)
    }

    /// Vrai si Mon profil n'a pas encore de nom (rien de saisi ni de repris).
    pub fn profil_vide(&self) -> bool {
        self.moi()
            .get("nom")
            .and_then(Value::as_str)
            .is_none_or(|n| n.trim().is_empty())
    }
}

/// Vérité au sens Python (`bool(x)`).
fn verite(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn textes_de(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn objet_de_textes(v: Option<&Value>) -> Vec<(String, Vec<String>)> {
    v.and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .map(|(k, v)| (k.clone(), textes_de(Some(v))))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    #[test]
    fn defaut_conforme_au_python() {
        let d = Config::default();
        assert_eq!(d.as_map().len(), 20);
        assert_eq!(d.textes("types").len(), 20);
        assert_eq!(d.mots_du_type("Gaming").len(), 87); // compté dans Search_Clients_V1.py:37-46
        assert_eq!(d.regions().len(), 6);
        assert_eq!(d.regions()[0].1.len(), 8);
        assert_eq!(d.devtaux(), ("€", 1.08));
        assert_eq!(
            d.moi().get("metier").and_then(Value::as_str),
            Some("vidéaste monteur")
        );
    }

    #[test]
    fn completer_config_vide_donne_le_defaut_plus_regles_forcees() {
        let c = Config::depuis_objet(Map::new());
        assert_eq!(c.textes("reseaux"), TAGS.map(String::from).to_vec());
        assert!(c.mots_du_type("Clip").contains(&"rap".to_string()));
        assert_eq!(c.as_map().get("mots_v"), Some(&json!(2)));
    }

    #[test]
    fn completer_garde_les_cles_inconnues_et_les_valeurs_utilisateur() {
        let c = Config::depuis_objet(obj(
            json!({"fond": false, "son": false, "mots": ["cherche monteur"], "mots_v": 2}),
        ));
        assert_eq!(c.valeur("fond"), Some(&json!(false)));
        assert!(!c.booleen("son"));
        assert_eq!(c.textes("mots"), vec!["cherche monteur"]);
    }

    #[test]
    fn completer_ajoute_reseaux_manquants_et_les_active() {
        let c = Config::depuis_objet(obj(json!({"reseaux": ["Facebook"], "reseaux_actifs": []})));
        assert_eq!(c.textes("reseaux").len(), 14);
        assert_eq!(
            c.textes("reseaux_actifs").len(),
            13,
            "Facebook était déjà présent, donc non réactivé"
        );
    }

    #[test]
    fn completer_mots_v1_fusionne_les_mots_par_defaut() {
        let c = Config::depuis_objet(obj(json!({"mots": ["urgent", "devis"]})));
        assert_eq!(
            c.textes("mots"),
            vec![
                "urgent",
                "devis",
                "cherche",
                "cherchons",
                "recherche",
                "recherchons",
                "recommandation",
                "besoin"
            ]
        );
    }

    #[test]
    fn completer_types_mots_v1_fusionne_et_regles_forcees() {
        let c = Config::depuis_objet(obj(json!({
            "types_mots": {"Gaming": ["youtube", "minecraft", "perso"], "Film": ["tournage", "film"], "Clip": ["clip"], "Perso": ["x"]}
        })));
        let gaming = c.mots_du_type("Gaming");
        assert_eq!(&gaming[..2], ["minecraft", "perso"]);
        assert!(!gaming.iter().any(|m| m == "youtube"));
        assert_eq!(
            c.mots_du_type("Film"),
            vec!["film", "long metrage", "cinema"]
        );
        assert_eq!(
            c.mots_du_type("Clip"),
            vec!["clip", "rap", "rappeur", "chanteur", "musicien", "single"]
        );
        assert_eq!(c.mots_du_type("Perso"), vec!["x"]);
        // ordre : types par défaut d'abord, puis types utilisateur
        let cles: Vec<&String> = c
            .as_map()
            .get("types_mots")
            .and_then(Value::as_object)
            .map(|o| o.keys().collect())
            .unwrap_or_default();
        assert_eq!(cles.first().map(|s| s.as_str()), Some("Mariage"));
        assert_eq!(cles.last().map(|s| s.as_str()), Some("Perso"));
    }

    #[test]
    fn completer_types_mots_v2_ne_fusionne_pas_mais_force_rap() {
        let c = Config::depuis_objet(obj(
            json!({"types_mots_v": 2, "types_mots": {"Clip": ["clip"], "Gaming": ["gta"]}}),
        ));
        assert_eq!(c.mots_du_type("Clip"), vec!["clip", "rap"]);
        assert_eq!(c.mots_du_type("Gaming"), vec!["gta"]);
    }

    #[test]
    fn devtaux_replis() {
        let mut c = Config::default();
        assert!(c.appliquer(obj(json!({"devise": "£", "taux": 0}))).is_ok());
        assert_eq!(c.devtaux(), ("€", 1.08));
        assert!(c
            .appliquer(obj(json!({"devise": "$", "taux": 1.2})))
            .is_ok());
        assert_eq!(c.devtaux(), ("$", 1.2));
    }

    #[test]
    fn appliquer_valide_les_types() {
        let mut c = Config::default();
        assert!(c.appliquer(obj(json!({"son": "oui"}))).is_err());
        assert!(c.appliquer(obj(json!({"mots": [1, 2]}))).is_err());
        assert!(c
            .appliquer(obj(json!({"inconnue": {"x": 1}, "son": false})))
            .is_ok());
        assert_eq!(c.valeur("inconnue"), Some(&json!({"x": 1})));
    }

    #[test]
    fn entier_zero_respecte() {
        let mut c = Config::default();
        assert!(c.appliquer(obj(json!({"saisir_reponses": 0}))).is_ok());
        assert_eq!(c.entier("saisir_reponses", 3), 0);
        assert_eq!(c.entier("absent", 60), 60);
    }
}
