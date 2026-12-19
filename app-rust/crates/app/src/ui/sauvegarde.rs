//! Fenêtre 💾 Sauvegarde : sauvegarder, enregistrer une copie sous…, choisir et ouvrir le dossier, importer,
//! restaurer une des 40 dernières ; outils (export CSV, installation de l'extension Chrome).

use std::sync::Arc;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::services::etat::Etat;
use search_core::services::export_csv;
use search_core::services::sauvegarde::{self, Fichier, Restauration};

use super::commun::{self, bouton, Genre};
use super::Racine;
use crate::theme::{self, a, c};

pub struct SauvegardeVue {
    etat: Arc<Etat>,
    racine: WeakEntity<Racine>,
    annonces: bool,
    liste: Vec<Fichier>,
    message: SharedString,
}

fn ko(t: u64) -> String {
    format!("{} Ko", ((t as f64 / 1024.0).round() as u64).max(1))
}

impl SauvegardeVue {
    pub fn new(
        etat: Arc<Etat>,
        message: Option<String>,
        racine: WeakEntity<Racine>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        let liste = etat.sauvegardes();
        Self {
            etat,
            racine,
            annonces: true,
            liste,
            message: message.unwrap_or_default().into(),
        }
    }

    fn dire(&mut self, t: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.message = t.into();
        cx.notify();
    }

    fn sauvegarder(&mut self, cx: &mut Context<Self>) {
        match self.etat.sauvegarder(sauvegarde::PREFIXE, self.annonces) {
            Ok(r) => {
                self.liste = self.etat.sauvegardes();
                self.dire(
                    format!(
                        "✓ Sauvegarde enregistrée : {} ({} annonce(s)) — {}",
                        r.nom, r.annonces, r.chemin
                    ),
                    cx,
                );
            }
            Err(e) => self.dire(format!("✗ {e}"), cx),
        }
    }

    fn telecharger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dossier = dirs::download_dir()
            .or_else(dirs::document_dir)
            .unwrap_or_default();
        let nom = sauvegarde::nom_export(chrono::Local::now().naive_local());
        let rx = cx.prompt_for_new_path(&dossier, Some(&nom));
        let annonces = self.annonces;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chemin))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match this.etat.exporter(&chemin, annonces) {
                Ok(_) => this.dire(format!("✓ Copie enregistrée : {}", chemin.display()), cx),
                Err(e) => this.dire(format!("✗ {e}"), cx),
            });
        })
        .detach();
    }

    fn exporter_csv(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dossier = dirs::document_dir().unwrap_or_default();
        let rx = cx.prompt_for_new_path(&dossier, Some(export_csv::NOM_PROPOSE));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chemin))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match this.etat.exporter_csv(&chemin) {
                Ok(n) => this.dire(
                    format!("✓ {n} annonce(s) exportée(s) : {}", chemin.display()),
                    cx,
                ),
                Err(e) => this.dire(format!("✗ {e}"), cx),
            });
        })
        .detach();
    }

    /// « Changer… » : l'utilisateur choisit le dossier où sont écrites les sauvegardes.
    fn changer_dossier(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choisir ce dossier".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chemins))) = rx.await else {
                return;
            };
            let Some(d) = chemins.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                match this.etat.choisir_dossier_sauvegardes(Some(&d)) {
                    Ok(()) => {
                        this.liste = this.etat.sauvegardes();
                        this.dire(
                            format!(
                                "✓ Les sauvegardes seront enregistrées dans : {}",
                                d.display()
                            ),
                            cx,
                        );
                    }
                    Err(e) => this.dire(format!("✗ Dossier inutilisable : {e}"), cx),
                }
            });
        })
        .detach();
    }

    fn dossier_d_origine(&mut self, cx: &mut Context<Self>) {
        match self.etat.choisir_dossier_sauvegardes(None) {
            Ok(()) => {
                self.liste = self.etat.sauvegardes();
                let d = self.etat.dossier_sauvegardes();
                self.dire(
                    format!("✓ Retour au dossier d'origine : {}", d.display()),
                    cx,
                );
            }
            Err(e) => self.dire(format!("✗ {e}"), cx),
        }
    }

    /// Bloc « Emplacement » : dossier actuel, et alerte si le dossier choisi a disparu.
    fn render_emplacement(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let actuel = self.etat.dossier_sauvegardes();
        let choisi = self.etat.dossier_choisi();
        let introuvable = choisi.as_ref().filter(|d| !d.is_dir()).cloned();
        div()
            .mt(px(12.))
            .p(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(a(theme::BLANC, 0.08))
            .bg(theme::verre())
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(c(theme::MU))
                    .child("Emplacement des sauvegardes"),
            )
            .child(
                div()
                    .mt(px(3.))
                    .text_size(px(14.))
                    .child(actuel.display().to_string()),
            )
            .when_some(introuvable, |d, x| {
                d.child(
                    div().mt(px(4.)).text_size(px(13.)).text_color(c(theme::C4)).child(format!(
                        "Dossier choisi introuvable ({}) : les sauvegardes vont dans le dossier d'origine.",
                        x.display()
                    )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mt(px(8.))
                    .child(
                        bouton("sv_choix", "Changer l'emplacement…", Genre::Sobre)
                            .on_click(cx.listener(|t, _, w, cx| t.changer_dossier(w, cx))),
                    )
                    .when(choisi.is_some(), |d| {
                        d.child(
                            bouton("sv_orig", "Dossier d'origine", Genre::Sobre)
                                .on_click(cx.listener(|t, _, _, cx| t.dossier_d_origine(cx))),
                        )
                    })
                    .child(
                        bouton("sv_open", "Ouvrir le dossier", Genre::Sobre)
                            .on_click(cx.listener(|t, _, _, cx| t.ouvrir_dossier(cx))),
                    ),
            )
    }

    fn ouvrir_dossier(&mut self, cx: &mut Context<Self>) {
        let d = self.etat.dossier_sauvegardes();
        match std::fs::create_dir_all(&d) {
            Ok(()) => {
                cx.open_with_system(&d);
                self.dire(format!("Dossier ouvert : {}", d.display()), cx);
            }
            Err(_) => self.dire(format!("Dossier des sauvegardes : {}", d.display()), cx),
        }
    }

    /// Restauration confirmée : tout est rechargé et la fenêtre se ferme (`location.reload()`).
    fn apres_restauration(
        r: search_core::Result<Restauration>,
        vue: WeakEntity<Self>,
        racine: &mut Racine,
        window: &mut Window,
        cx: &mut Context<Racine>,
    ) {
        match r {
            Ok(Restauration {
                ok: true,
                annonces_ajoutees,
                ..
            }) => {
                racine.info = Some(
                    format!(
                        "✓ Sauvegarde restaurée{}.",
                        annonces_ajoutees
                            .map_or(String::new(), |n| format!(" · {n} annonce(s) ajoutée(s)"))
                    )
                    .into(),
                );
                racine.fermer_sans_question(window, cx);
                racine.tout_recharger(window, cx);
            }
            Ok(Restauration { erreur, .. }) => {
                let m = format!("✗ {}", erreur.unwrap_or_default());
                let _ = vue.update(cx, |v, cx| v.dire(m, cx));
            }
            Err(e) => {
                let m = format!("✗ {e}");
                let _ = vue.update(cx, |v, cx| v.dire(m, cx));
            }
        }
    }

    fn importer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importer".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chemins))) = rx.await else {
                return;
            };
            let Some(chemin) = chemins.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let lisible = std::fs::read(&chemin)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .is_some();
                if !lisible {
                    this.dire("✗ Fichier illisible (ce n’est pas une sauvegarde Search).", cx);
                    return;
                }
                let vue = cx.entity().downgrade();
                let etat = this.etat.clone();
                let _ = this.racine.update(cx, |r, cx| {
                    r.confirmer(
                        "Importer",
                        "Importer cette sauvegarde ? Tes réglages actuels seront remplacés (une copie de sécurité est faite avant).".into(),
                        window,
                        cx,
                        move |r, window, cx| {
                            let res = etat.importer_fichier(&chemin);
                            Self::apres_restauration(res, vue.clone(), r, window, cx);
                        },
                    );
                });
            });
        })
        .detach();
    }

    fn restaurer(&mut self, nom: String, window: &mut Window, cx: &mut Context<Self>) {
        let vue = cx.entity().downgrade();
        let etat = self.etat.clone();
        let texte = format!(
            "Restaurer « {nom} » ? Tes réglages actuels seront remplacés (une copie de sécurité est faite avant)."
        );
        let _ = self.racine.update(cx, |r, cx| {
            r.confirmer("Restaurer", texte, window, cx, move |r, window, cx| {
                let res = etat.restaurer(&nom);
                Self::apres_restauration(res, vue.clone(), r, window, cx);
            });
        });
    }
}

impl Render for SauvegardeVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let liste: Vec<AnyElement> = if self.liste.is_empty() {
            vec![
                commun::ext("Aucune sauvegarde dans le dossier pour le moment.").into_any_element(),
            ]
        } else {
            self.liste
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let nom = f.nom.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .py(px(7.))
                        .border_b_1()
                        .border_color(theme::trait_())
                        .child(
                            div()
                                .w(px(130.))
                                .flex_none()
                                .text_color(c(theme::MU))
                                .text_size(px(13.))
                                .child(f.date.clone()),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(format!(
                            "{} · {}",
                            f.nom,
                            ko(f.taille)
                        )))
                        .child(
                            div()
                                .id(("rs", i))
                                .role(Role::Button)
                                .aria_label("Restaurer")
                                .px(px(5.))
                                .text_color(c(theme::VERT))
                                .cursor_pointer()
                                .child("Restaurer")
                                .on_click(
                                    cx.listener(move |t, _, w, cx| t.restaurer(nom.clone(), w, cx)),
                                ),
                        )
                        .into_any_element()
                })
                .collect()
        };
        let rangee = || div().flex().flex_wrap().gap(px(8.)).mt(px(12.));
        div()
            .child(commun::titre("Sauvegarde"))
            .child(div().mb(px(10.)).child(commun::ext(
                "Une sauvegarde contient tes mots clés, types de vidéo, régions, exclusions, réseaux, devise, profil et préférences, ainsi que le suivi des annonces (statut, note, rappel).",
            )))
            .child(
                Checkbox::new("sv_ann")
                    .label("Inclure les annonces (avec les noms d'auteurs enregistrés)")
                    .checked(self.annonces)
                    .on_click(cx.listener(|t, v: &bool, _, cx| {
                        t.annonces = *v;
                        cx.notify();
                    })),
            )
            .child(
                rangee()
                    .child(bouton("sv_now", "Sauvegarder", Genre::Vert).on_click(cx.listener(|t, _, _, cx| t.sauvegarder(cx))))
                    .child(bouton("sv_dl", "Enregistrer une copie sous…", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| t.telecharger(w, cx)))),
            )
            .child(self.render_emplacement(cx))
            .child(div().mt(px(8.)).min_h(px(16.)).child(commun::ext(self.message.clone())))
            .child(div().mt(px(18.)).child(commun::titre("Restaurer")))
            .child(
                rangee().mt(px(0.)).child(
                    bouton("sv_imp", "Importer un fichier…", Genre::Sobre)
                        .on_click(cx.listener(|t, _, w, cx| t.importer(w, cx))),
                ),
            )
            .child(div().id("sv_liste").mt(px(10.)).max_h(px(260.)).overflow_y_scroll().children(liste))
            .child(div().mt(px(18.)).child(commun::titre("Outils")))
            .child(
                rangee()
                    .mt(px(0.))
                    .child(bouton("csv", "Exporter les annonces en CSV…", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| t.exporter_csv(w, cx))))
                    .child(bouton("ext", "Installer l'extension du navigateur…", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                        let _ = t.racine.update(cx, |r, cx| r.ouvrir_extension(w, cx));
                    })))
                    .child(bouton("dida", "Revoir le didacticiel", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                        let _ = t.racine.update(cx, |r, cx| r.ouvrir_didacticiel(false, w, cx));
                    }))),
            )
            .child(div().mt(px(18.)).child(commun::titre("Recommencer à zéro")))
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(c(theme::MU))
                    .child("Efface toutes les annonces, le suivi, les réglages et Mon profil, comme au premier lancement. Une copie de sécurité complète est d'abord enregistrée dans le dossier des sauvegardes : tu pourras tout restaurer."),
            )
            .child(
                rangee().child(bouton("raz", "Tout effacer et recommencer…", Genre::Danger).on_click(cx.listener(|t, _, w, cx| {
                    let _ = t.racine.update(cx, |r, cx| {
                        r.confirmer(
                            "Tout effacer et recommencer à zéro ?",
                            "Toutes les annonces, le suivi, les réglages et Mon profil seront effacés. Une copie de sécurité complète est enregistrée juste avant dans le dossier des sauvegardes.".to_string(),
                            w,
                            cx,
                            |r, w, cx| r.recommencer(w, cx),
                        )
                    });
                }))),
            )
            .child(
                rangee().child(bouton("fer", "Fermer", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                    let _ = t.racine.update(cx, |r, cx| r.fermer_sans_question(w, cx));
                }))),
            )
    }
}
