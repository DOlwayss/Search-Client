//! Ajout manuel d'un lien (fonction de l'ancienne fenêtre Tkinter, P73) : l'annonce entre
//! dans la liste avec le score 10 et la source « Manuel » (ou « Réseau (manuel) »).

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use serde_json::{json, Map};

use super::commun::{self, bouton, etiquette, Genre};
use super::Racine;

pub struct AjoutVue {
    url: Entity<InputState>,
    titre: Entity<InputState>,
    racine: WeakEntity<Racine>,
    message: SharedString,
    _abonnements: Vec<Subscription>,
}

impl AjoutVue {
    pub fn new(racine: WeakEntity<Racine>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://www.facebook.com/groups/…/posts/…")
        });
        let titre = cx.new(|cx| InputState::new(window, cx).placeholder("Facultatif"));
        url.update(cx, |s, cx| s.focus(window, cx));
        let entree = |this: &mut Self,
                      _: &Entity<InputState>,
                      e: &InputEvent,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
            if let InputEvent::PressEnter { .. } = e {
                this.ajouter(window, cx);
            }
        };
        let abonnements = vec![
            cx.subscribe_in(&url, window, entree),
            cx.subscribe_in(&titre, window, entree),
        ];
        Self {
            url,
            titre,
            racine,
            message: SharedString::default(),
            _abonnements: abonnements,
        }
    }

    fn ajouter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url.read(cx).value().trim().to_string();
        if url.is_empty() {
            return;
        }
        let titre = self.titre.read(cx).value().trim().to_string();
        let mut d = Map::new();
        d.insert("url".into(), json!(url));
        d.insert(
            "titre".into(),
            json!(if titre.is_empty() { url.clone() } else { titre }),
        );
        d.insert("score".into(), json!(10));
        d.insert("mode".into(), json!("manuel"));
        let r = self.racine.update(cx, |r, cx| {
            let res = r.etat.ajouter(&d);
            if matches!(res, Ok(ref a) if a.ok && a.exclu.is_none()) {
                r.info = Some("✓ Lien ajouté à la liste.".into());
                r.fermer_sans_question(window, cx);
                r.charger(window, cx);
            }
            res
        });
        match r {
            Ok(Ok(a)) if !a.ok => {
                self.message = "✗ Lien invalide : il doit commencer par http:// ou https://".into()
            }
            Ok(Ok(a)) if a.exclu.is_some() => {
                self.message = format!(
                    "Annonce écartée par les exclusions (« {} »).",
                    a.exclu.unwrap_or_default()
                )
                .into()
            }
            Ok(Err(e)) => self.message = format!("✗ {e}").into(),
            _ => {}
        }
        cx.notify();
    }
}

impl Render for AjoutVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(commun::titre("Ajouter un lien"))
            .child(etiquette("Colle le lien de la publication :"))
            .child(Input::new(&self.url))
            .child(etiquette("Courte description (facultatif) :"))
            .child(Input::new(&self.titre))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(12.))
                    .child(
                        bouton("aj", "Ajouter", Genre::Vert)
                            .on_click(cx.listener(|t, _, w, cx| t.ajouter(w, cx))),
                    )
                    .child(bouton("an", "Annuler", Genre::Sobre).on_click(cx.listener(
                        |t, _, w, cx| {
                            let _ = t.racine.update(cx, |r, cx| r.fermer_sans_question(w, cx));
                        },
                    ))),
            )
            .child(
                div()
                    .mt(px(8.))
                    .min_h(px(16.))
                    .child(commun::ext(self.message.clone())),
            )
    }
}
