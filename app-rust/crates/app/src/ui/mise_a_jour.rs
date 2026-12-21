//! Fenêtre « Mises à jour » (ajout) : version installée, recherche de la dernière version sur
//! GitHub, téléchargement avec progression, puis installation et redémarrage de Search.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use cargo_packager_updater::Update;
use gpui_kit::*;

use super::commun::{self, bouton, Genre};
use super::Racine;
use crate::maj;
use crate::theme::{self, a, c};

enum Etape {
    Repos,
    Verification,
    AJour,
    Disponible(Arc<Update>),
    Telechargement(Arc<Update>),
    Installation,
    Erreur(String),
}

pub struct MiseAJourVue {
    racine: WeakEntity<Racine>,
    etape: Etape,
    /// Octets reçus et taille totale (0 = inconnue) pendant le téléchargement.
    recu: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    _tache: Option<Task<()>>,
    /// Ouverte d'elle-même parce qu'une nouvelle version vient d'être trouvée.
    invitation: bool,
}

impl MiseAJourVue {
    /// La recherche démarre dès l'ouverture de la fenêtre.
    pub fn new(racine: WeakEntity<Racine>, cx: &mut Context<Self>) -> Self {
        let mut v = Self {
            racine,
            etape: Etape::Repos,
            recu: Arc::new(AtomicU64::new(0)),
            total: Arc::new(AtomicU64::new(0)),
            _tache: None,
            invitation: false,
        };
        v.verifier(cx);
        v
    }

    /// Ouverte au démarrage (ajout 2026-12-21, demande utilisateur) : une nouvelle version est
    /// déjà trouvée, l'utilisateur choisit « maintenant » ou « plus tard ».
    pub fn proposer(racine: WeakEntity<Racine>, u: Arc<Update>, _: &mut Context<Self>) -> Self {
        Self {
            racine,
            etape: Etape::Disponible(u),
            recu: Arc::new(AtomicU64::new(0)),
            total: Arc::new(AtomicU64::new(0)),
            _tache: None,
            invitation: true,
        }
    }

    fn verifier(&mut self, cx: &mut Context<Self>) {
        self.etape = Etape::Verification;
        cx.notify();
        self._tache = Some(cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async { maj::verifier() })
                .await;
            let _ = this.update(cx, |t, cx| {
                // La pastille bleue de la barre de gauche suit ce que la recherche trouve.
                if let Ok(trouvee) = &r {
                    let dispo = trouvee.clone().map(Arc::new);
                    let _ = t.racine.update(cx, |r, cx| {
                        r.maj_dispo = dispo;
                        cx.notify();
                    });
                }
                t.etape = match r {
                    Ok(Some(u)) => Etape::Disponible(Arc::new(u)),
                    Ok(None) => Etape::AJour,
                    Err(e) => {
                        tracing::warn!("mise à jour : {e}");
                        Etape::Erreur(e)
                    }
                };
                cx.notify();
            });
        }));
    }

    fn installer(&mut self, u: Arc<Update>, cx: &mut Context<Self>) {
        self.recu.store(0, Ordering::Relaxed);
        self.total.store(0, Ordering::Relaxed);
        self.etape = Etape::Telechargement(u.clone());
        cx.notify();
        let (recu, total) = (self.recu.clone(), self.total.clone());
        self._tache = Some(cx.spawn(async move |this, cx| {
            let travail = {
                let u = u.clone();
                cx.background_executor().spawn(async move {
                    maj::telecharger(&u, |r, t| {
                        recu.store(r, Ordering::Relaxed);
                        total.store(t.unwrap_or(0), Ordering::Relaxed);
                    })
                })
            };
            // Progression redessinée tant que le téléchargement dure.
            let mut travail = std::pin::pin!(travail);
            let octets = loop {
                let tic = cx.background_executor().timer(Duration::from_millis(120));
                match premier_des_deux(&mut travail, tic).await {
                    Some(r) => break r,
                    None => {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }
                }
            };
            match octets {
                Ok(octets) => {
                    let _ = this.update(cx, |t, cx| {
                        t.etape = Etape::Installation;
                        cx.notify();
                    });
                    // Laisse l'écran « Installation… » s'afficher, puis lance l'installateur :
                    // l'application se ferme et l'installateur la relance à la fin.
                    cx.background_executor()
                        .timer(Duration::from_millis(400))
                        .await;
                    let r = cx
                        .background_executor()
                        .spawn(async move { maj::installer(&u, octets) })
                        .await;
                    if let Err(e) = r {
                        let _ = this.update(cx, |t, cx| {
                            t.etape = Etape::Erreur(e);
                            cx.notify();
                        });
                    }
                }
                Err(e) => {
                    let _ = this.update(cx, |t, cx| {
                        t.etape = Etape::Erreur(e);
                        cx.notify();
                    });
                }
            }
        }));
    }

    fn fermer(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self
            .racine
            .update(cx, |r, cx| r.fermer_sans_question(w, cx));
    }
}

/// Attend `travail` ou `tic`, le premier des deux : `Some(résultat)` si le travail est fini.
async fn premier_des_deux<T>(
    travail: &mut std::pin::Pin<&mut impl std::future::Future<Output = T>>,
    tic: impl std::future::Future<Output = ()>,
) -> Option<T> {
    let mut tic = std::pin::pin!(tic);
    std::future::poll_fn(|cx| {
        if let std::task::Poll::Ready(r) = travail.as_mut().poll(cx) {
            return std::task::Poll::Ready(Some(r));
        }
        tic.as_mut().poll(cx).map(|_| None)
    })
    .await
}

fn encadre(texte: impl Into<SharedString>, couleur: u32) -> Div {
    div()
        .mt(px(16.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(a(couleur, 0.5))
        .bg(a(couleur, 0.08))
        .text_color(c(couleur))
        .text_size(px(13.5))
        .child(texte.into())
}

fn mo(octets: u64) -> String {
    format!("{:.1} Mo", octets as f64 / 1_048_576.0)
}

impl Render for MiseAJourVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut corps = div()
            .child(commun::titre(if self.invitation {
                "Une nouvelle version est disponible"
            } else {
                "Mises à jour"
            }))
            .child(commun::ext(format!(
                "Version installée : Search Clients {}. Les nouvelles versions sont publiées sur GitHub ; chacune est signée et sa signature est vérifiée avant l'installation.",
                maj::version_actuelle()
            )));
        let mut actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .mt(px(16.));
        match &self.etape {
            Etape::Repos | Etape::Verification => {
                corps = corps.child(encadre("⏳ Recherche de la dernière version…", theme::MU));
            }
            Etape::AJour => {
                corps = corps.child(encadre(
                    format!(
                        "✓ Search Clients est à jour (version {}).",
                        maj::version_actuelle()
                    ),
                    theme::VERT,
                ));
                actions = actions.child(
                    bouton("m-verifier", "Rechercher à nouveau", Genre::Sobre)
                        .on_click(cx.listener(|t, _, _, cx| t.verifier(cx))),
                );
            }
            Etape::Disponible(u) => {
                let date = u
                    .date
                    .map(|d| format!(" du {:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year()))
                    .unwrap_or_default();
                corps = corps.child(encadre(
                    format!("Nouvelle version disponible : {}{date}.", u.version),
                    theme::ACCENT,
                ));
                if let Some(notes) = u.body.as_ref().filter(|n| !n.trim().is_empty()) {
                    corps = corps
                        .child(
                            div()
                                .mt(px(14.))
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Nouveautés"),
                        )
                        .child(
                            div()
                                .id("m-notes")
                                .mt(px(6.))
                                .max_h(px(220.))
                                .overflow_y_scroll()
                                .text_size(px(13.5))
                                .text_color(c(theme::TX))
                                .child(notes.clone()),
                        );
                }
                let u = u.clone();
                actions = actions
                    .child(
                        bouton("m-installer", "Mettre à jour maintenant", Genre::Principal)
                            .on_click(cx.listener(move |t, _, _, cx| t.installer(u.clone(), cx))),
                    )
                    .child(
                        bouton("m-plus-tard", "Plus tard", Genre::Sobre)
                            .on_click(cx.listener(|t, _, w, cx| t.fermer(w, cx))),
                    );
                corps = corps.child(commun::ext("Maintenant : Search se ferme, s'installe en quelques secondes puis se rouvre ; tes données sont conservées. Plus tard : une pastille bleue reste sur « Mises à jour » dans la barre de gauche.").mt(px(12.)));
            }
            Etape::Telechargement(u) => {
                let (r, t) = (
                    self.recu.load(Ordering::Relaxed),
                    self.total.load(Ordering::Relaxed),
                );
                let part = if t > 0 {
                    (r as f32 / t as f32).min(1.0)
                } else {
                    0.0
                };
                let detail = if t > 0 {
                    format!("{} / {}", mo(r), mo(t))
                } else {
                    mo(r)
                };
                corps = corps
                    .child(encadre(
                        format!("Téléchargement de la version {}… {detail}", u.version),
                        theme::MU,
                    ))
                    .child(
                        div()
                            .mt(px(10.))
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(a(theme::BLANC, 0.08))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(part))
                                    .rounded_full()
                                    .bg(c(theme::ACCENT)),
                            ),
                    );
            }
            Etape::Installation => {
                corps = corps.child(encadre(
                    "✓ Signature vérifiée. Installation en cours : Search va se fermer puis se rouvrir…",
                    theme::VERT,
                ));
            }
            Etape::Erreur(e) => {
                corps = corps.child(encadre(format!("✗ {e}"), theme::C4));
                actions = actions.child(
                    bouton("m-reessayer", "Réessayer", Genre::Sobre)
                        .on_click(cx.listener(|t, _, _, cx| t.verifier(cx))),
                );
            }
        }
        // « Plus tard » tient lieu de « Fermer » quand une version est proposée.
        let occupe = matches!(
            self.etape,
            Etape::Disponible(_) | Etape::Telechargement(_) | Etape::Installation
        );
        if !occupe {
            actions = actions.child(
                bouton("m-fermer", "Fermer", Genre::Sobre)
                    .on_click(cx.listener(|t, _, w, cx| t.fermer(w, cx))),
            );
        }
        corps.child(actions)
    }
}
