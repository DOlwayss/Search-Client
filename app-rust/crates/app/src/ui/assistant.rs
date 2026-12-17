//! Premier lancement (M8) : recherche des données de l'ancienne version Python, reprise
//! automatique avec copie de sécurité, ou choix manuel (dossier, départ à zéro, import).

use std::path::{Path, PathBuf};

use gpui_kit::*;
use search_core::services::migration::{self, Rapport};

use super::commun::{self, bouton, Genre};
use crate::coquille::Coquille;
use crate::theme::{self, a, c};

/// Durée maximale de la recherche automatique de l'ancien dossier (tous les lieux en parallèle ;
/// mesuré le 2026-12-17 : 0,1 s partout sauf un disque externe en veille).
const LIMITE_RECHERCHE: std::time::Duration = std::time::Duration::from_secs(2);

enum Etape {
    Recherche,
    Reprise(PathBuf),
    Choix(Option<SharedString>),
    Termine(Rapport),
}

pub struct Assistant {
    donnees: PathBuf,
    coquille: WeakEntity<Coquille>,
    etape: Etape,
    _tache: Task<()>,
}

fn dossier_exe() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Compte rendu affiché après la reprise.
pub fn compte_rendu(r: &Rapport) -> String {
    let mut s = format!(
        "Données reprises depuis {} : {} annonce(s), {} sauvegarde(s), {} réglage(s). Copie de sécurité de l'ancien dossier : {}.",
        r.source, r.annonces, r.sauvegardes, r.cles, r.copie
    );
    if r.integrite != "ok" {
        s.push_str(&format!(
            " Attention, la vérification de l'ancienne base a signalé : {}.",
            r.integrite
        ));
    }
    s
}

impl Assistant {
    pub fn new(
        donnees: PathBuf,
        coquille: WeakEntity<Coquille>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            donnees,
            coquille,
            etape: Etape::Recherche,
            _tache: Task::ready(()),
        };
        this.chercher(window, cx);
        this
    }

    fn chercher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.etape = Etape::Recherche;
        let donnees = self.donnees.clone();
        self._tache = cx.spawn_in(window, async move |this, cx| {
            let trouve = cx
                .background_executor()
                .spawn(async move {
                    let lieux = migration::lieux_par_defaut(dossier_exe().as_deref());
                    migration::chercher(&lieux, &donnees, LIMITE_RECHERCHE)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match trouve {
                Some(d) => this.reprendre(d, window, cx),
                None => {
                    this.etape = Etape::Choix(None);
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    fn reprendre(&mut self, ancien: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        tracing::info!(dossier = %ancien.display(), "reprise des anciennes données");
        self.etape = Etape::Reprise(ancien.clone());
        let donnees = self.donnees.clone();
        self._tache = cx.spawn_in(window, async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    migration::migrer(&ancien, &donnees, chrono::Local::now().naive_local())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.etape = match r {
                    Ok(r) => Etape::Termine(r),
                    Err(e) => {
                        tracing::error!("migration : {e}");
                        Etape::Choix(Some(
                            format!(
                                "La reprise a échoué : {e}. L'ancien dossier n'a pas été modifié."
                            )
                            .into(),
                        ))
                    }
                };
                cx.notify();
            });
        });
        cx.notify();
    }

    fn choisir_dossier(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choisir".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(l))) = rx.await else {
                return;
            };
            let Some(d) = l.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if migration::est_ancien_dossier(&d) {
                    this.reprendre(d, window, cx);
                } else {
                    this.etape = Etape::Choix(Some(
                        "Ce dossier ne contient pas les données de Search (veille.db ou config_v1.json à côté de Search_Clients_V1.py ou Search.exe).".into(),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn importer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importer".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(l))) = rx.await else {
                return;
            };
            let Some(f) = l.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let _ = this
                    .coquille
                    .update(cx, |c, cx| c.demarrer(None, Some(f), window, cx));
            });
        })
        .detach();
    }

    fn continuer(&mut self, message: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self
            .coquille
            .update(cx, |c, cx| c.demarrer(message, None, window, cx));
    }
}

impl Render for Assistant {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corps: AnyElement = match &self.etape {
            Etape::Recherche => commun::ext("Recherche des données de l'ancienne version de Search sur ce PC…").into_any_element(),
            Etape::Reprise(d) => commun::ext(format!(
                "Reprise des données de {} (copie de sécurité d'abord, l'ancien dossier n'est pas modifié)…",
                d.display()
            ))
            .into_any_element(),
            Etape::Termine(r) => {
                let texte = compte_rendu(r);
                div()
                    .child(div().text_size(px(14.)).child(texte.clone()))
                    .child(
                        div().flex().mt(px(16.)).child(
                            bouton("ok", "Ouvrir Search", Genre::Vert)
                                .on_click(cx.listener(move |t, _, w, cx| t.continuer(Some(texte.clone()), w, cx))),
                        ),
                    )
                    .into_any_element()
            }
            Etape::Choix(erreur) => div()
                .child(div().text_size(px(14.)).child(
                    "Aucune donnée de l'ancienne version de Search n'a été trouvée automatiquement. Que veux-tu faire ?",
                ))
                .children(erreur.clone().map(|e| div().mt(px(10.)).text_color(c(theme::C4)).child(e)))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .mt(px(16.))
                        .child(
                            bouton("dossier", "Choisir le dossier de l'ancienne version…", Genre::Vert)
                                .on_click(cx.listener(|t, _, w, cx| t.choisir_dossier(w, cx))),
                        )
                        .child(
                            bouton("zero", "Commencer à zéro", Genre::Sobre)
                                .on_click(cx.listener(|t, _, w, cx| t.continuer(None, w, cx))),
                        )
                        .child(
                            bouton("import", "Importer une sauvegarde .json…", Genre::Sobre)
                                .on_click(cx.listener(|t, _, w, cx| t.importer(w, cx))),
                        )
                        .child(
                            bouton("re", "Chercher à nouveau", Genre::Sobre)
                                .on_click(cx.listener(|t, _, w, cx| t.chercher(w, cx))),
                        ),
                )
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(c(theme::BG))
            .text_color(c(theme::TX))
            .font_family(theme::POLICE)
            .child(
                div()
                    .w(px(680.))
                    .max_w(relative(0.92))
                    .px(px(26.))
                    .py(px(24.))
                    .rounded(theme::R_PANNEAU)
                    .border_1()
                    .border_color(theme::trait_())
                    .bg(a(theme::FUMEE, 0.97))
                    .child(commun::titre("Bienvenue dans Search Clients 5.1"))
                    .child(corps),
            )
    }
}
