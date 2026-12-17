//! Serveur MCP (Model Context Protocol, transport HTTP « streamable », réponses JSON) sur la
//! route `/mcp` du serveur local : Claude Desktop / Claude Code peuvent lire le profil, les types
//! de vidéo et les annonces, et écrire les modèles de message et les projets par type.
//!
//! Sécurité : même garde que le reste (127.0.0.1, Host local) et en plus **aucun en-tête Origin**
//! (ni page web ni extension). Chaque écriture fait d'abord une copie de sécurité des réglages.

use std::sync::Arc;

use search_core::messages;
use search_core::services::etat::Etat;
use serde_json::{json, Map, Value};

/// Versions du protocole acceptées (la plus récente en premier).
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Préfixe des copies de sécurité faites avant une écriture.
pub const PREFIXE_SAUVEGARDE: &str = "avant_mcp";
const MAX_MODELE: usize = 8000;
const MAX_PROJETS: usize = 4000;
const MAX_CHAMP: usize = 4000;

const CONSIGNES: &str = "Search Clients aide un vidéaste / monteur indépendant à trouver des clients : \
l'extension du navigateur repère des annonces (« je cherche un vidéaste… ») sur Facebook, Instagram et X, et des offres sur LinkedIn, Indeed, HelloWork, France Travail et Welcome to the Jungle. \
Chaque type de vidéo (Mariage, YouTube, Clip…) a un modèle de message de réponse et une liste de projets \
à montrer. Les modèles sont en français et utilisent des variables entre accolades, remplacées pour chaque \
annonce : {prenom} {projet} {projet_tu} {lieu} {nom} {metier} {competences} {projets} {liens} {tarif}. \
Garde ces variables telles quelles. Les projets s'écrivent une ligne par projet : « Titre | lien ».";

/// Traite un message JSON-RPC ; `None` pour une notification (réponse 202 sans corps).
pub fn traiter(etat: &Arc<Etat>, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let methode = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = id?; // notification : rien à répondre
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let resultat = match methode {
        "initialize" => Ok(initialiser(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": outils() })),
        "tools/call" => Ok(appeler(etat, &params)),
        _ => Err((-32601, format!("méthode inconnue : {methode}"))),
    };
    Some(match resultat {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

/// Réponse d'erreur JSON-RPC pour un corps illisible.
pub fn erreur_lecture() -> Value {
    json!({ "jsonrpc": "2.0", "id": Value::Null, "error": { "code": -32700, "message": "JSON-RPC illisible" } })
}

fn initialiser(params: &Value) -> Value {
    let demandee = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("");
    let version = VERSIONS
        .iter()
        .find(|v| **v == demandee)
        .copied()
        .unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "search-clients", "title": "Search Clients", "version": crate::VERSION },
        "instructions": CONSIGNES,
    })
}

fn schema(proprietes: Value, requis: &[&str]) -> Value {
    json!({ "type": "object", "properties": proprietes, "required": requis, "additionalProperties": false })
}

fn outils() -> Value {
    json!([
        {
            "name": "lire_profil",
            "title": "Lire le profil",
            "description": "Profil du vidéaste (nom, métier, compétences, projets et liens par défaut) et, pour chaque type de vidéo, le modèle de message utilisé et les projets propres au type.",
            "inputSchema": schema(json!({}), &[]),
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "modifier_modele",
            "title": "Modifier un modèle de message",
            "description": "Remplace le modèle de message d'un type de vidéo (texte en français, variables entre accolades conservées). Une copie de sécurité des réglages est faite avant. Un modèle vide rétablit le modèle par défaut du type.",
            "inputSchema": schema(json!({
                "type": { "type": "string", "description": "Type de vidéo exact, tel que lire_profil le donne" },
                "modele": { "type": "string", "description": "Nouveau modèle de message" }
            }), &["type", "modele"]),
            "annotations": { "destructiveHint": false, "idempotentHint": true }
        },
        {
            "name": "modifier_projets",
            "title": "Modifier les projets d'un type",
            "description": "Remplace les projets montrés pour un type de vidéo : une ligne par projet, « Titre | lien ». Vide = les projets par défaut du profil. Copie de sécurité avant.",
            "inputSchema": schema(json!({
                "type": { "type": "string" },
                "projets": { "type": "string" }
            }), &["type", "projets"]),
            "annotations": { "destructiveHint": false, "idempotentHint": true }
        },
        {
            "name": "modifier_profil",
            "title": "Modifier le profil",
            "description": "Modifie un ou plusieurs champs du profil ; les champs absents ne changent pas. Copie de sécurité avant.",
            "inputSchema": schema(json!({
                "nom": { "type": "string" },
                "metier": { "type": "string" },
                "competences": { "type": "string" },
                "projets": { "type": "string", "description": "Projets par défaut, une ligne « Titre | lien »" },
                "liens": { "type": "string", "description": "Une ligne « Nom | lien »" }
            }), &[]),
            "annotations": { "destructiveHint": false, "idempotentHint": true }
        },
        {
            "name": "lister_annonces",
            "title": "Lister les annonces",
            "description": "Annonces repérées, les plus récentes d'abord : id, réseau, auteur, type, lieu, tarif, statut, résumé.",
            "inputSchema": schema(json!({
                "statut": { "type": "string", "description": "Filtre facultatif : À contacter, Contacté, Relancé, Gagné, Perdu" },
                "limite": { "type": "integer", "minimum": 1, "maximum": 100, "description": "20 par défaut" }
            }), &[]),
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "lire_annonce",
            "title": "Lire une annonce",
            "description": "Texte complet d'une annonce et le message de réponse que Search propose avec le modèle de son type.",
            "inputSchema": schema(json!({ "id": { "type": "integer" } }), &["id"]),
            "annotations": { "readOnlyHint": true }
        }
    ])
}

fn texte(v: &Value, cle: &str) -> Option<String> {
    v.get(cle).and_then(Value::as_str).map(str::to_string)
}

fn objet(v: Option<&Value>) -> Map<String, Value> {
    match v {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    }
}

/// Résultat d'outil : texte JSON lisible, ou erreur signalée au modèle.
fn resultat(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }],
            "structuredContent": v,
        }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

fn appeler(etat: &Arc<Etat>, params: &Value) -> Value {
    let nom = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    resultat(match nom {
        "lire_profil" => Ok(lire_profil(etat)),
        "modifier_modele" => modifier_par_type(etat, &args, "modele", "modeles", MAX_MODELE),
        "modifier_projets" => modifier_par_type(etat, &args, "projets", "portfolios", MAX_PROJETS),
        "modifier_profil" => modifier_profil(etat, &args),
        "lister_annonces" => lister(etat, &args),
        "lire_annonce" => lire_annonce(etat, &args),
        _ => Err(format!("outil inconnu : {nom}")),
    })
}

fn lire_profil(etat: &Etat) -> Value {
    let config = etat.config();
    let moi = config.moi();
    let ports = objet(moi.get("portfolios"));
    let types: Vec<Value> = config
        .textes("types")
        .iter()
        .map(|t| {
            json!({
                "type": t,
                "modele": messages::modele_de(&moi, t),
                "modele_personnalise": moi.get("modeles").and_then(|m| m.get(t)).is_some(),
                "projets": ports.get(t).and_then(Value::as_str).unwrap_or(""),
            })
        })
        .collect();
    let champ = |k: &str| moi.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    json!({
        "nom": champ("nom"),
        "metier": champ("metier"),
        "competences": champ("competences"),
        "projets_par_defaut": champ("projets"),
        "liens": champ("liens"),
        "types": types,
        "variables": ["{prenom}", "{projet}", "{projet_tu}", "{lieu}", "{nom}", "{metier}", "{competences}", "{projets}", "{liens}", "{tarif}"],
    })
}

/// Copie de sécurité des réglages, puis remplacement de `moi`.
fn ecrire_moi(etat: &Etat, moi: Map<String, Value>) -> Result<String, String> {
    let info = etat
        .sauvegarder(PREFIXE_SAUVEGARDE, false)
        .map_err(|e| format!("copie de sécurité impossible, rien n'a été modifié : {e}"))?;
    let mut patch = Map::new();
    patch.insert("moi".into(), Value::Object(moi));
    etat.modifier_config(patch)
        .map_err(|e| format!("enregistrement impossible : {e}"))?;
    Ok(info.nom)
}

fn modifier_par_type(
    etat: &Etat,
    args: &Value,
    champ: &str,
    objet_cle: &str,
    max: usize,
) -> Result<Value, String> {
    let t = texte(args, "type").ok_or("« type » manquant")?;
    let valeur = texte(args, champ).ok_or_else(|| format!("« {champ} » manquant"))?;
    if valeur.chars().count() > max {
        return Err(format!("« {champ} » trop long ({max} caractères au plus)"));
    }
    let config = etat.config();
    if !config.textes("types").contains(&t) {
        return Err(format!(
            "type inconnu : « {t} » (types : {})",
            config.textes("types").join(", ")
        ));
    }
    let mut moi = config.moi();
    let mut parties = objet(moi.get(objet_cle));
    let garder = if champ == "modele" {
        messages::doit_enregistrer_modele(&moi, &t, &valeur)
    } else {
        !valeur.trim().is_empty()
    };
    if garder {
        parties.insert(t.clone(), json!(valeur));
    } else {
        parties.remove(&t);
    }
    moi.insert(objet_cle.into(), Value::Object(parties));
    let sauvegarde = ecrire_moi(etat, moi)?;
    Ok(json!({ "ok": true, "type": t, "copie_de_securite": sauvegarde }))
}

fn modifier_profil(etat: &Etat, args: &Value) -> Result<Value, String> {
    let mut moi = etat.config().moi();
    let mut changes = Vec::new();
    for k in ["nom", "metier", "competences", "projets", "liens"] {
        if let Some(v) = texte(args, k) {
            if v.chars().count() > MAX_CHAMP {
                return Err(format!(
                    "« {k} » trop long ({MAX_CHAMP} caractères au plus)"
                ));
            }
            moi.insert(k.into(), json!(v));
            changes.push(k);
        }
    }
    if changes.is_empty() {
        return Err("aucun champ à modifier".into());
    }
    let sauvegarde = ecrire_moi(etat, moi)?;
    Ok(json!({ "ok": true, "modifies": changes, "copie_de_securite": sauvegarde }))
}

fn lister(etat: &Etat, args: &Value) -> Result<Value, String> {
    let limite = args
        .get("limite")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 100) as usize;
    let statut = texte(args, "statut").filter(|s| !s.is_empty());
    let lignes = etat
        .prospects(false)
        .map_err(|e| format!("lecture des annonces impossible : {e}"))?;
    let v: Vec<Value> = lignes
        .iter()
        .filter(|p| statut.as_ref().is_none_or(|s| p.statut == *s))
        .take(limite)
        .map(|p| {
            json!({
                "id": p.id, "date": p.date, "reseau": p.reseau, "auteur": p.auteur,
                "type": p.type_, "lieu": p.lieu, "tarif": p.tarif, "statut": p.statut,
                "reponses": p.reponses, "resume": p.resume,
            })
        })
        .collect();
    Ok(json!({ "annonces": v }))
}

fn lire_annonce(etat: &Etat, args: &Value) -> Result<Value, String> {
    let id = args
        .get("id")
        .and_then(Value::as_i64)
        .ok_or("« id » manquant")?;
    let f = etat
        .fiche(id)
        .map_err(|e| format!("lecture impossible : {e}"))?
        .ok_or_else(|| format!("aucune annonce n° {id}"))?;
    let moi = etat.config().moi();
    let message = messages::message(
        &messages::Annonce {
            type_: &f.type_,
            auteur: &f.auteur,
            lieu: &f.lieu,
            tarifs: &f.tarifs,
        },
        &moi,
    );
    Ok(json!({
        "id": f.id, "date": f.date, "reseau": f.reseau, "auteur": f.auteur, "type": f.type_,
        "lieu": f.lieu, "tarifs": f.tarifs, "statut": f.statut, "note": f.note,
        "texte": f.texte, "url": f.url, "message_propose": message,
    }))
}
