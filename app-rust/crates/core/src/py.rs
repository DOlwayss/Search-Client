//! Lecture des données JSON reçues avec la sémantique Python d'origine
//! (`str(x)`, `int(x)`, `x or défaut`), pour garder le même comportement
//! sur des champs absents, `null` ou d'un type inattendu.

use serde_json::{Map, Value};

/// Vérité au sens Python (`bool(x)`).
pub fn vrai(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `str(x)` d'une valeur JSON.
fn repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        autre => autre.to_string(),
    }
}

/// `str(d.get(cle, defaut))`.
pub fn texte(d: &Map<String, Value>, cle: &str, defaut: &str) -> String {
    d.get(cle).map_or_else(|| defaut.to_string(), repr)
}

/// `str(d.get(cle) or "")`.
pub fn texte_ou_vide(d: &Map<String, Value>, cle: &str) -> String {
    let v = d.get(cle);
    if vrai(v) {
        v.map(repr).unwrap_or_default()
    } else {
        String::new()
    }
}

/// `int(x)` ; `None` là où Python lèverait une exception.
pub fn entier(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| {
            // Troncature vers zéro, comme `int(1.9)`.
            #[allow(clippy::cast_possible_truncation)]
            n.as_f64()
                .filter(|x| x.is_finite() && x.abs() < 9.0e18)
                .map(|x| x.trunc() as i64)
        }),
        Value::String(s) => {
            let s = s.trim().replace('_', "");
            s.parse().ok()
        }
        _ => None,
    }
}

/// `int(d.get(cle) or defaut)` ; valeur illisible → `defaut`.
pub fn entier_ou(d: &Map<String, Value>, cle: &str, defaut: i64) -> i64 {
    let v = d.get(cle);
    if vrai(v) {
        entier(v).unwrap_or(defaut)
    } else {
        defaut
    }
}

/// Les `n` premiers caractères (`s[:n]`).
pub fn debut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn m(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    #[test]
    fn semantique_python() {
        let d = m(
            json!({"a": null, "b": 12, "c": "", "d": "x", "e": " 7 ", "f": 3.9, "g": "abc", "h": true}),
        );
        assert_eq!(texte(&d, "a", ""), "None");
        assert_eq!(texte(&d, "z", "déf"), "déf");
        assert_eq!(texte(&d, "b", ""), "12");
        assert_eq!(texte_ou_vide(&d, "a"), "");
        assert_eq!(texte_ou_vide(&d, "d"), "x");
        assert_eq!(entier_ou(&d, "c", 10), 10);
        assert_eq!(entier_ou(&d, "e", 10), 7);
        assert_eq!(entier_ou(&d, "f", 10), 3);
        assert_eq!(entier_ou(&d, "g", 10), 10);
        assert_eq!(entier(d.get("h")), Some(1));
        assert_eq!(entier(d.get("a")), None);
        assert_eq!(debut("éèà", 2), "éè");
    }
}
