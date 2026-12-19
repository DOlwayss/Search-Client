//! Boutons IA sous une zone de texte : « Corriger l'orthographe », « Améliorer », « Générer »,
//! puis « Annuler » pour revenir au texte d'avant. L'appel à Claude tourne hors du fil de
//! l'interface ; le texte n'est remplacé qu'en cas de succès.

use gpui_kit::component::input::TextareaState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::commun::{bouton, Genre};
use crate::ia::{self, Action};
use crate::theme::{self, c};

#[derive(Default)]
pub struct EtatIa {
    pub en_cours: Option<Action>,
    pub message: Option<SharedString>,
    pub sans_cle: bool,
    /// Texte d'avant le dernier remplacement (« Annuler »).
    pub avant: Option<String>,
}

fn libelle(a: Action) -> &'static str {
    match a {
        Action::Corriger => "Corriger l'orthographe",
        Action::Ameliorer => "Améliorer",
        Action::Generer => "Générer avec l'IA",
    }
}

/// Lance la demande ; `etat` désigne l'`EtatIa` de la vue, `champ` la zone à remplacer.
pub fn lancer<V: 'static>(
    vue: &mut V,
    etat: fn(&mut V) -> &mut EtatIa,
    champ: Entity<TextareaState>,
    moteur: Option<ia::Moteur>,
    demande: ia::Demande,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let e = etat(vue);
    if e.en_cours.is_some() {
        return;
    }
    let Some(moteur) = moteur else {
        e.sans_cle = true;
        e.message = Some(format!("✗ {}", ia::ErreurIa::SansCle).into());
        cx.notify();
        return;
    };
    e.sans_cle = false;
    e.en_cours = Some(demande.action);
    e.message = Some(
        format!(
            "{} en cours… (Claude réfléchit, quelques secondes)",
            libelle(demande.action)
        )
        .into(),
    );
    cx.notify();
    let action = demande.action;
    cx.spawn_in(window, async move |this, cx| {
        let r = cx
            .background_executor()
            .spawn(async move { ia::executer(&moteur, &demande) })
            .await;
        let _ = this.update_in(cx, |v, window, cx| {
            let avant = champ.read(cx).value().to_string();
            let e = etat(v);
            e.en_cours = None;
            match r {
                Ok(texte) => {
                    e.avant = Some(avant);
                    e.message = Some(
                        format!(
                            "✓ {} : fait. « Annuler » remet le texte d'avant.",
                            libelle(action)
                        )
                        .into(),
                    );
                    champ.update(cx, |s, cx| s.set_value(texte, window, cx));
                }
                Err(err) => {
                    tracing::warn!("assistant IA : {err}");
                    e.sans_cle = matches!(err, ia::ErreurIa::SansCle | ia::ErreurIa::CleRefusee);
                    e.message = Some(format!("✗ {err}").into());
                }
            }
            cx.notify();
        });
    })
    .detach();
}

/// Rangée de boutons. `demander(vue, action, window, cx)` construit et lance la demande ;
/// `reglages` ouvre Assistant IA.
pub fn barre<V: 'static>(
    prefixe: &'static str,
    etat: &EtatIa,
    champ: Entity<TextareaState>,
    etat_mut: fn(&mut V) -> &mut EtatIa,
    demander: fn(&mut V, Action, &mut Window, &mut Context<V>),
    reglages: fn(&mut V, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> Div {
    let occupe = etat.en_cours.is_some();
    let b = |id: &'static str, a: Action, icone: &'static str, cx: &mut Context<V>| {
        let actif = etat.en_cours == Some(a);
        bouton(id, if actif { "…" } else { libelle(a) }, Genre::Sobre)
            .flex()
            .items_center()
            .gap(px(7.))
            .child(theme::icone(icone, 16., c(theme::ACCENT)))
            .when(!occupe, |d| {
                d.on_click(cx.listener(move |v, _, w, cx| demander(v, a, w, cx)))
            })
    };
    let ids: [&'static str; 3] = match prefixe {
        "profil" => ["ia-p-cor", "ia-p-ame", "ia-p-gen"],
        _ => ["ia-f-cor", "ia-f-ame", "ia-f-gen"],
    };
    div()
        .mt(px(8.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(b(ids[0], Action::Corriger, "icons/s-spell-check.svg", cx))
                .child(b(ids[1], Action::Ameliorer, "icons/s-sparkles.svg", cx))
                .child(b(ids[2], Action::Generer, "icons/s-wand-sparkles.svg", cx))
                .when(etat.avant.is_some() && !occupe, |d| {
                    d.child(
                        bouton(
                            if prefixe == "profil" {
                                "ia-p-annul"
                            } else {
                                "ia-f-annul"
                            },
                            "Annuler",
                            Genre::Sobre,
                        )
                        .on_click(cx.listener(move |v, _, w, cx| {
                            let e = etat_mut(v);
                            if let Some(t) = e.avant.take() {
                                e.message = Some("Texte d'avant remis.".into());
                                champ.update(cx, |s, cx| s.set_value(t, w, cx));
                            }
                            cx.notify();
                        })),
                    )
                })
                .when(etat.sans_cle, |d| {
                    d.child(
                        bouton(
                            if prefixe == "profil" {
                                "ia-p-reg"
                            } else {
                                "ia-f-reg"
                            },
                            "Ouvrir Assistant IA",
                            Genre::Principal,
                        )
                        .on_click(cx.listener(move |v, _, w, cx| reglages(v, w, cx))),
                    )
                }),
        )
        .children(
            etat.message
                .clone()
                .map(|m| div().text_size(px(13.5)).text_color(c(theme::MU)).child(m)),
        )
}
