//! Barre du bas : menus Réseaux, Mots_Clés, Types_Vidéo, Régions, Exclusions (ouverts vers
//! le haut), 💾 Sauvegarde et ajout manuel d'un lien. Chaque changement enregistre la
//! configuration puis recharge (`save()`).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{json, Map, Value};

use super::commun;
use super::{Onglet, Racine};
use crate::theme::{self, a, c};

/// Champs d'ajout des menus (`[data-add]`).
pub struct Entrees {
    pub mot: Entity<InputState>,
    pub type_: Entity<InputState>,
    pub ville: Entity<InputState>,
    pub excl: Entity<InputState>,
}

#[derive(Clone, Copy)]
enum Ajout {
    Mot,
    Type,
    Ville,
    Excl,
}

impl Entrees {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Racine>,
        abonnements: &mut Vec<Subscription>,
    ) -> Self {
        let mut champ = |texte: &'static str, quoi: Ajout, cx: &mut Context<Racine>| {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(texte));
            abonnements.push(cx.subscribe_in(
                &e,
                window,
                move |this, state, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        let v = state.read(cx).value().trim().to_string();
                        if !v.is_empty() {
                            state.update(cx, |s, cx| s.set_value("", window, cx));
                            this.ajouter(quoi, &v, window, cx);
                        }
                    }
                },
            ));
            e
        };
        Self {
            mot: champ("Ajouter un mot clé…", Ajout::Mot, cx),
            type_: champ(
                "Type  ou  Type : mot1, mot2  (ajoute des mots)",
                Ajout::Type,
                cx,
            ),
            ville: champ("Ajouter une ville…", Ajout::Ville, cx),
            excl: champ("Ajouter un mot à exclure…", Ajout::Excl, cx),
        }
    }
}

fn un(cle: &str, v: Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(cle.to_string(), v);
    m
}

/// `tog(l, v)` : ajoute ou retire `v`.
fn basculer(mut l: Vec<String>, v: &str) -> Vec<String> {
    if let Some(i) = l.iter().position(|x| x == v) {
        l.remove(i);
    } else {
        l.push(v.to_string());
    }
    l
}

impl Racine {
    fn liste(&self, cle: &str) -> Vec<String> {
        self.config.textes(cle)
    }

    fn reseaux_actifs(&self) -> Vec<String> {
        match self.config.valeur("reseaux_actifs") {
            Some(Value::Array(_)) => self.liste("reseaux_actifs"),
            _ => self.liste("reseaux"),
        }
    }

    fn regions_map(&self) -> Map<String, Value> {
        match self.config.valeur("regions") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        }
    }

    fn perso(&self) -> Vec<String> {
        self.config
            .regions()
            .into_iter()
            .find(|(n, _)| n == "Perso")
            .map(|(_, v)| v)
            .unwrap_or_default()
    }

    fn ajouter(&mut self, quoi: Ajout, v: &str, window: &mut Window, cx: &mut Context<Self>) {
        let patch = match quoi {
            Ajout::Mot => {
                let mut l = self.liste("mots");
                if l.iter().any(|x| x == v) {
                    return;
                }
                l.push(v.to_string());
                un("mots", json!(l))
            }
            Ajout::Type => {
                let (nom, mots) = match v.split_once(':') {
                    Some((n, m)) => (n.trim().to_string(), Some(m)),
                    None => (v.trim().to_string(), None),
                };
                if nom.is_empty() {
                    return;
                }
                let mut p = Map::new();
                let mut types = self.liste("types");
                if !types.contains(&nom) {
                    types.push(nom.clone());
                    let mut actifs = self.liste("types_actifs");
                    actifs.push(nom.clone());
                    p.insert("types".into(), json!(types));
                    p.insert("types_actifs".into(), json!(actifs));
                }
                if let Some(m) = mots {
                    let mut tm = match self.config.valeur("types_mots") {
                        Some(Value::Object(o)) => o.clone(),
                        _ => Map::new(),
                    };
                    let mut l = self.config.mots_du_type(&nom);
                    for x in m.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                        if !l.iter().any(|y| y == x) {
                            l.push(x.to_string());
                        }
                    }
                    tm.insert(nom.clone(), json!(l));
                    p.insert("types_mots".into(), Value::Object(tm));
                }
                if p.is_empty() {
                    return;
                }
                p
            }
            Ajout::Ville => {
                let mut perso = self.perso();
                if perso.iter().any(|x| x == v) {
                    return;
                }
                perso.push(v.to_string());
                let mut r = self.regions_map();
                r.insert("Perso".into(), json!(perso));
                un("regions", Value::Object(r))
            }
            Ajout::Excl => {
                let mut l = self.liste("mots_exclus");
                if l.iter().any(|x| x == v) {
                    return;
                }
                l.push(v.to_string());
                un("mots_exclus", json!(l))
            }
        };
        self.modifier_config(patch, window, cx);
    }

    /// Menus des réglages de recherche (barre d'outils du tableau).
    pub(super) fn render_menus(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let vue = cx.entity();
        div()
            .relative()
            .child(self.repere("menus"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(menu("d4", "Réseaux", theme::C1, Anchor::TopLeft, vue.clone(), |r, cx| {
                let actifs = r.reseaux_actifs();
                r.liste("reseaux")
                    .into_iter()
                    .enumerate()
                    .map(|(i, nom)| {
                        let on = actifs.contains(&nom);
                        let v = cx.clone();
                        ligne()
                            .child(
                                Checkbox::new(("rs", i))
                                    .label(nom.clone())
                                    .checked(on)
                                    .on_click(move |_, window, app| {
                                        let nom = nom.clone();
                                        v.update(app, |r, cx| {
                                            let l = basculer(r.reseaux_actifs(), &nom);
                                            r.modifier_config(un("reseaux_actifs", json!(l)), window, cx);
                                        });
                                    }),
                            )
                            .into_any_element()
                    })
                    .collect()
            }))
            .child(menu("d1", "Mots-clés", theme::JAUNE, Anchor::TopLeft, vue.clone(), |r, v| {
                let actif = r.config.texte("mot_actif");
                let mut l: Vec<AnyElement> = r
                    .liste("mots")
                    .into_iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let (v1, v2, m1, m2) = (v.clone(), v.clone(), m.clone(), m.clone());
                        ligne()
                            .child(
                                div()
                                    .id(("mot", i))
                                    .flex_1()
                                    .cursor_pointer()
                                    .child(format!("{} {m}", if actif == m { "●" } else { "○" }))
                                    .on_click(move |_, window, app| {
                                        let m = m1.clone();
                                        v1.update(app, |r, cx| {
                                            let nouveau = if r.config.texte("mot_actif") == m { String::new() } else { m };
                                            r.modifier_config(un("mot_actif", json!(nouveau)), window, cx);
                                        });
                                    }),
                            )
                            .child(croix(("delmot", i), move |window, app| {
                                let m = m2.clone();
                                v2.update(app, |r, cx| {
                                    let l: Vec<String> = r.liste("mots").into_iter().filter(|x| *x != m).collect();
                                    let mut p = un("mots", json!(l));
                                    if r.config.texte("mot_actif") == m {
                                        p.insert("mot_actif".into(), json!(""));
                                    }
                                    r.modifier_config(p, window, cx);
                                });
                            }))
                            .into_any_element()
                    })
                    .collect();
                l.push(ligne().child(Input::new(&r.entrees.mot).small()).into_any_element());
                l.push(
                    div()
                        .px(px(7.))
                        .py(px(5.))
                        .max_w(px(300.))
                        .child(commun::ext("Mots prioritaires : une annonce n’est gardée que si elle contient au moins un de ces mots (début de mot : « cherch » couvre cherche, cherchons…). Cliquer un mot l’ajoute aussi aux liens de recherche."))
                        .into_any_element(),
                );
                l
            }))
            .child(menu("d2", "Types de vidéo", theme::C2, Anchor::TopLeft, vue.clone(), |r, v| {
                let actifs = r.liste("types_actifs");
                let mut l: Vec<AnyElement> = r
                    .liste("types")
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let on = actifs.contains(&t);
                        let mots = r.config.mots_du_type(&t).join(", ");
                        let (v1, v2, t1, t2) = (v.clone(), v.clone(), t.clone(), t.clone());
                        ligne()
                            .child(Checkbox::new(("tt", i)).checked(on).on_click(move |_, window, app| {
                                let t = t1.clone();
                                v1.update(app, |r, cx| {
                                    let l = basculer(r.liste("types_actifs"), &t);
                                    r.modifier_config(un("types_actifs", json!(l)), window, cx);
                                });
                            }))
                            .child(
                                div()
                                    .id(("type", i))
                                    .flex_1()
                                    .child(t.clone())
                                    .when(!mots.is_empty(), |d| {
                                        d.tooltip(move |w, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(mots.clone()).build(w, cx)
                                        })
                                    }),
                            )
                            .child(croix(("deltype", i), move |window, app| {
                                let t = t2.clone();
                                v2.update(app, |r, cx| {
                                    let types: Vec<String> = r.liste("types").into_iter().filter(|x| *x != t).collect();
                                    let actifs: Vec<String> =
                                        r.liste("types_actifs").into_iter().filter(|x| *x != t).collect();
                                    let mut p = un("types", json!(types));
                                    p.insert("types_actifs".into(), json!(actifs));
                                    r.modifier_config(p, window, cx);
                                });
                            }))
                            .into_any_element()
                    })
                    .collect();
                l.push(ligne().child(Input::new(&r.entrees.type_).small()).into_any_element());
                l
            }))
            .child(menu("d3", "Régions", theme::ROSE, Anchor::TopRight, vue.clone(), |r, v| {
                let actives = r.liste("regions_actives");
                let mut l: Vec<AnyElement> = r
                    .regions_map()
                    .keys()
                    .cloned()
                    .enumerate()
                    .map(|(i, nom)| {
                        let on = actives.contains(&nom);
                        let v = v.clone();
                        ligne()
                            .child(Checkbox::new(("rg", i)).label(nom.clone()).checked(on).on_click(
                                move |_, window, app| {
                                    let nom = nom.clone();
                                    v.update(app, |r, cx| {
                                        let l = basculer(r.liste("regions_actives"), &nom);
                                        r.modifier_config(un("regions_actives", json!(l)), window, cx);
                                    });
                                },
                            ))
                            .into_any_element()
                    })
                    .collect();
                for (i, ville) in r.perso().into_iter().enumerate() {
                    let v = v.clone();
                    let nom = ville.clone();
                    l.push(
                        ligne()
                            .child(div().flex_1().child(format!("↳ {ville}")))
                            .child(croix(("delville", i), move |window, app| {
                                let nom = nom.clone();
                                v.update(app, |r, cx| {
                                    let perso: Vec<String> = r.perso().into_iter().filter(|x| *x != nom).collect();
                                    let mut m = r.regions_map();
                                    m.insert("Perso".into(), json!(perso));
                                    r.modifier_config(un("regions", Value::Object(m)), window, cx);
                                });
                            }))
                            .into_any_element(),
                    );
                }
                l.push(ligne().child(Input::new(&r.entrees.ville).small()).into_any_element());
                l
            }))
            .child(menu("d5", "Exclusions", theme::C4, Anchor::TopRight, vue.clone(), |r, v| {
                let on = r.config.booleen("exclusions_actives");
                let v0 = v.clone();
                let mut l: Vec<AnyElement> = vec![ligne()
                    .child(
                        Checkbox::new("exa")
                            .label("Retirer les annonces qui contiennent :")
                            .checked(on)
                            .on_click(move |coche, window, app| {
                                let coche = *coche;
                                v0.update(app, |r, cx| {
                                    r.modifier_config(un("exclusions_actives", json!(coche)), window, cx)
                                });
                            }),
                    )
                    .into_any_element()];
                for (i, m) in r.liste("mots_exclus").into_iter().enumerate() {
                    let v = v.clone();
                    let mot = m.clone();
                    l.push(
                        ligne()
                            .child(div().flex_1().child(m))
                            .child(croix(("delexcl", i), move |window, app| {
                                let mot = mot.clone();
                                v.update(app, |r, cx| {
                                    let l: Vec<String> =
                                        r.liste("mots_exclus").into_iter().filter(|x| *x != mot).collect();
                                    r.modifier_config(un("mots_exclus", json!(l)), window, cx);
                                });
                            }))
                            .into_any_element(),
                    );
                }
                l.push(ligne().child(Input::new(&r.entrees.excl).small()).into_any_element());
                l
            }))
            .child({
                // Annonces : « Vider la liste » (déjà dans Mon profil). Liens de recherche : retire
                // tous les liens affichés, comme « Vider la liste de recherche ».
                let v = vue.clone();
                let liens = (self.onglet == Onglet::Liens)
                    .then(|| self.liens_affiches().map(|l| l.url.clone()).collect::<Vec<String>>());
                let aide = if liens.is_some() {
                    "Retirer les liens de recherche affichés (« Rétablir les liens retirés » les remet)"
                } else {
                    "Supprimer toutes les annonces (une copie de sécurité est faite avant)"
                };
                Button::new("tout-suppr")
                    .label("Tout supprimer")
                    .ghost()
                    .small()
                    .rounded_full()
                    .border_1()
                    .border_color(a(theme::C4, 0.55))
                    .bg(a(theme::C4, 0.10))
                    .text_color(c(theme::C4))
                    .text_size(px(13.5))
                    .tooltip(aide)
                    .on_click(move |_, window, app| {
                        v.update(app, |r, cx| {
                            if let Some(urls) = liens.clone() {
                                r.confirmer(
                                    "Supprimer tous les liens de recherche ?",
                                    format!(
                                        "Retirer les {} liens de recherche ? « Rétablir les liens retirés » les remet.",
                                        urls.len()
                                    ),
                                    window,
                                    cx,
                                    move |r, w, cx| r.retirer_liens(urls.clone(), w, cx),
                                );
                                return;
                            }
                            r.confirmer(
                                "Supprimer toutes les annonces ?",
                                "Toutes les annonces, leur suivi (statut, note, rappel) et les noms enregistrés seront supprimés. Elles ne reviendront pas par l'extension. Une copie de sécurité est enregistrée juste avant : tu pourras tout restaurer depuis Sauvegarde.".into(),
                                window,
                                cx,
                                |r, w, cx| r.vider(w, cx),
                            );
                        });
                    })
            })
    }
}

fn ligne() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(7.))
        .py(px(5.))
        .rounded(px(8.))
        .hover(|s| s.bg(a(theme::BLANC, 0.06)))
}

fn croix(
    id: impl Into<ElementId>,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label("Supprimer")
        .px(px(5.))
        .py(px(2.))
        .rounded(px(6.))
        .text_color(c(theme::MU))
        .cursor_pointer()
        .hover(|s| s.text_color(c(theme::C4)).bg(a(theme::C4, 0.12)))
        .child("✕")
        .on_click(move |_, window, cx| action(window, cx))
}

/// Menu de la barre d'outils : pilule de verre à point coloré, contenu ouvert vers le bas.
fn menu(
    id: &'static str,
    titre: &'static str,
    couleur: u32,
    ancre: Anchor,
    vue: Entity<Racine>,
    contenu: impl Fn(&Racine, &Entity<Racine>) -> Vec<AnyElement> + 'static,
) -> impl IntoElement {
    Popover::new(id)
        .anchor(ancre)
        .trigger(
            Button::new(SharedString::from(format!("{id}-b")))
                .label(titre)
                .dropdown_caret(true)
                .ghost()
                .small()
                .rounded_full()
                .border_1()
                .border_color(a(couleur, 0.4))
                .bg(theme::verre())
                .text_size(px(13.5)),
        )
        .content(move |_, _, cx| {
            let lignes = contenu(vue.read(cx), &vue);
            div()
                .id(SharedString::from(format!("{id}-m")))
                .min_w(px(260.))
                .max_h(px(360.))
                .overflow_y_scroll()
                .p(px(4.))
                .text_size(px(14.))
                .children(lignes)
        })
}
