//! Fiche client ✉ : détails, suivi (statut, rappel, note), texte complet, message proposé,
//! ⚡ Répondre, choix du type de message, annonce précédente / suivante au clavier (← →).

use std::time::Duration;

use gpui_kit::component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use search_core::messages::{self, Annonce};
use search_core::services::prospects::Fiche;
use search_core::services::suivi::{DemandeSuivi, Suivi};
use serde_json::{Map, Value};

use super::commun::{self, badge, bouton, jm, mini, np, Genre};
use super::ia_boutons::{self, EtatIa};
use super::{Racine, StatutSelect, STATUTS};
use crate::ia;
use crate::systeme;
use crate::theme::{self, a, c};

pub struct FicheVue {
    f: Fiche,
    liste: Vec<i64>,
    pos: usize,
    racine: WeakEntity<Racine>,
    focus: FocusHandle,
    statut: Entity<StatutSelect>,
    rappel: Entity<DatePickerState>,
    note: Entity<TextareaState>,
    message: Entity<TextareaState>,
    /// Type de vidéo dont le modèle donne le message (choisi dans « Type de message »).
    type_msg: String,
    types_msg: Entity<SelectState<Vec<SharedString>>>,
    note_enregistree: String,
    copie: bool,
    retour: SharedString,
    /// Profil (contexte de l'assistant IA) et état des boutons IA.
    moi: Map<String, Value>,
    ia: EtatIa,
    _abonnements: Vec<Subscription>,
    _minuteur: Task<()>,
}

fn date_civile(s: &str) -> Option<jiff::civil::Date> {
    s.get(..10)?.parse().ok()
}

impl FicheVue {
    pub fn new(
        f: Fiche,
        liste: Vec<i64>,
        moi: Map<String, Value>,
        types: Vec<String>,
        racine: WeakEntity<Racine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // `if (!ficheListe.includes(f.id)) ficheListe = [f.id]`
        let liste = if liste.contains(&f.id) {
            liste
        } else {
            vec![f.id]
        };
        let pos = liste.iter().position(|i| *i == f.id).unwrap_or(0);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let ix = STATUTS
            .iter()
            .position(|s| *s == f.statut)
            .map(IndexPath::new);
        let statut = cx.new(|cx| SelectState::new(STATUTS.to_vec(), ix, window, cx));
        let rappel = cx.new(|cx| {
            let mut s = DatePickerState::new(window, cx).date_format("%d/%m/%Y");
            if let Some(d) = date_civile(&f.rappel) {
                s.set_date(d, window, cx);
            }
            s
        });
        let note = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(2)
                .placeholder("Ex. : appeler jeudi, veut un devis pour 2 jours…")
                .default_value(f.note.clone())
        });
        let texte = message_pour(&f, &f.type_, &moi);
        // « Type de message » : les types de Mon profil, plus celui de l'annonce s'il n'y est pas.
        let mut choix: Vec<SharedString> = types.into_iter().map(Into::into).collect();
        if !f.type_.is_empty() && f.type_ != "—" && !choix.iter().any(|t| *t == f.type_) {
            choix.insert(0, f.type_.clone().into());
        }
        let ix = choix.iter().position(|t| *t == f.type_).map(IndexPath::new);
        let types_msg = cx.new(|cx| SelectState::new(choix, ix, window, cx));
        let message = cx.new(|cx| TextareaState::new(window, cx).rows(15).default_value(texte));

        let abonnements = vec![
            cx.subscribe_in(
                &types_msg,
                window,
                |this, _, e: &SelectEvent<Vec<SharedString>>, window, cx| {
                    if let SelectEvent::Confirm(Some(t)) = e {
                        this.type_msg = t.to_string();
                        let texte = message_pour(&this.f, &this.type_msg, &this.moi);
                        this.message
                            .update(cx, |s, cx| s.set_value(texte, window, cx));
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &statut,
                window,
                |this, _, e: &SelectEvent<Vec<&'static str>>, window, cx| {
                    if let SelectEvent::Confirm(Some(v)) = e {
                        let v = (*v).to_string();
                        if v != this.f.statut {
                            this.maj(
                                DemandeSuivi {
                                    statut: Some(v),
                                    ..Default::default()
                                },
                                window,
                                cx,
                            );
                        }
                    }
                },
            ),
            cx.subscribe_in(
                &rappel,
                window,
                |this, state, e: &DatePickerEvent, window, cx| {
                    let DatePickerEvent::Change(_) = e;
                    let v = state
                        .read(cx)
                        .date()
                        .start()
                        .map(|d| d.to_string())
                        .unwrap_or_default();
                    if v != this.f.rappel {
                        this.maj(
                            DemandeSuivi {
                                rappel: Some(v),
                                ..Default::default()
                            },
                            window,
                            cx,
                        );
                    }
                },
            ),
            cx.subscribe_in(&note, window, |this, _, e: &InputEvent, window, cx| {
                if let InputEvent::Blur = e {
                    this.enregistrer_note(window, cx);
                }
            }),
        ];
        let note_enregistree = f.note.clone();
        let type_msg = f.type_.clone();
        Self {
            f,
            liste,
            pos,
            racine,
            focus,
            statut,
            rappel,
            note,
            message,
            type_msg,
            types_msg,
            note_enregistree,
            copie: false,
            retour: SharedString::default(),
            moi: moi.clone(),
            ia: EtatIa::default(),
            _abonnements: abonnements,
            _minuteur: Task::ready(()),
        }
    }

    /// `maj(d)` : enregistre le suivi et met la fiche à jour.
    fn maj(
        &mut self,
        d: DemandeSuivi,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Suivi> {
        let id = self.f.id;
        let r = self
            .racine
            .update(cx, |r, cx| r.suivi(id, d, window, cx))
            .ok()
            .flatten()?;
        self.f.statut = r.statut.clone();
        self.f.rappel = r.rappel.clone();
        self.f.contacte_le = r.contacte_le.clone();
        self.f.note = r.note.clone();
        let ix = STATUTS
            .iter()
            .position(|s| *s == r.statut)
            .map(IndexPath::new);
        self.statut
            .update(cx, |s, cx| s.set_selected_index(ix, window, cx));
        let date = date_civile(&r.rappel);
        self.rappel.update(cx, |s, cx| match date {
            Some(d) => s.set_date(d, window, cx),
            None => s.set_date(
                gpui_kit::component::calendar::Date::Single(None),
                window,
                cx,
            ),
        });
        cx.notify();
        Some(r)
    }

    /// Note modifiée et pas encore enregistrée (fermeture depuis l'écran principal).
    pub fn note_modifiee(&self, cx: &App) -> Option<(i64, String)> {
        let v = self.note.read(cx).value().to_string();
        (v != self.note_enregistree).then_some((self.f.id, v))
    }

    /// Note enregistrée à la sortie du champ et à la fermeture (`onchange`).
    pub fn enregistrer_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let v = self.note.read(cx).value().to_string();
        if v != self.note_enregistree {
            self.note_enregistree = v.clone();
            self.maj(
                DemandeSuivi {
                    note: Some(v),
                    ..Default::default()
                },
                window,
                cx,
            );
        }
    }

    fn rappel_dans(&mut self, jours: i64, window: &mut Window, cx: &mut Context<Self>) {
        let v = if jours > 0 {
            (chrono::Local::now().date_naive() + chrono::Duration::days(jours))
                .format("%Y-%m-%d")
                .to_string()
        } else {
            String::new()
        };
        self.maj(
            DemandeSuivi {
                rappel: Some(v),
                ..Default::default()
            },
            window,
            cx,
        );
    }

    fn aller(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let cible = self.pos as isize + delta;
        let Some(id) = usize::try_from(cible)
            .ok()
            .and_then(|i| self.liste.get(i))
            .copied()
        else {
            return;
        };
        self.enregistrer_note(window, cx);
        let liste = self.liste.clone();
        let _ = self
            .racine
            .update(cx, |r, cx| r.ouvrir_fiche(id, liste, window, cx));
    }

    fn copier(&mut self, cx: &mut Context<Self>) {
        let texte = self.message.read(cx).value().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(texte));
        self.copie = true;
        // « ✓ Copié » revient à son libellé après 2 s (ajout signalé).
        self._minuteur = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                this.copie = false;
                cx.notify();
            });
        });
        cx.notify();
    }

    /// ⚡ Répondre : ouvre le profil (ou l'annonce), copie le message, passe en Contacté
    /// (Relancé si l'annonce était déjà contactée).
    fn repondre(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cible = if self.f.profil.is_empty() {
            &self.f.url
        } else {
            &self.f.profil
        };
        systeme::ouvrir_url(cible, cx);
        let texte = self.message.read(cx).value().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(texte));
        let statut = if self.f.statut == "Contacté" || self.f.statut == "Relancé" {
            "Relancé"
        } else {
            "Contacté"
        };
        let r = self.maj(
            DemandeSuivi {
                statut: Some(statut.into()),
                ..Default::default()
            },
            window,
            cx,
        );
        if let Some(r) = r {
            self.retour = format!(
                "✓ Message copié · {} ouvert · {}{}",
                if self.f.profil.is_empty() {
                    "annonce"
                } else {
                    "profil"
                },
                r.statut,
                if r.rappel.is_empty() {
                    String::new()
                } else {
                    format!(" · relance le {}", jm(&r.rappel))
                },
            )
            .into();
        }
        cx.notify();
    }

    fn touche(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Flèches seulement quand le focus n'est pas dans un champ.
        if !self.focus.is_focused(window) {
            return;
        }
        match e.keystroke.key.as_str() {
            "left" => self.aller(-1, window, cx),
            "right" => self.aller(1, window, cx),
            _ => {}
        }
    }
}

/// Ligne « clé : valeur » de la fiche ; `_accent` gardé pour l'ordre des rubriques.
fn ligne(cle: &'static str, _accent: u32, valeur: impl IntoElement) -> Div {
    div()
        .flex()
        .gap(px(12.))
        .py(px(8.))
        .border_b_1()
        .border_color(a(theme::BLANC, 0.05))
        .child(
            div()
                .w(px(84.))
                .flex_none()
                .text_color(c(theme::MU))
                .text_size(px(13.5))
                .child(cle),
        )
        .child(div().flex_1().min_w_0().child(valeur))
}

impl Render for FicheVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let f = &self.f;
        let auteur = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .child(if f.auteur.is_empty() {
                np("non détecté").into_any_element()
            } else {
                div().child(f.auteur.clone()).into_any_element()
            })
            .when(!f.profil.is_empty(), |d| {
                let profil = f.profil.clone();
                d.child(" · ").child(
                    div()
                        .id("profil")
                        .text_color(c(theme::VERT))
                        .cursor_pointer()
                        .child("profil ↗")
                        .on_click(move |_, _, cx| {
                            systeme::ouvrir_url(&profil, cx);
                        }),
                )
            });
        let tarifs = if f.tarifs.is_empty() {
            np("pas précisé").into_any_element()
        } else {
            div()
                .children(f.tarifs.iter().map(|t| div().child(t.clone())))
                .into_any_element()
        };
        let suivi = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(div().w(px(150.)).child(Select::new(&self.statut).small()))
            .when(!f.deja.is_empty(), |d| {
                d.child(badge(f.deja.clone(), theme::ORANGE, 0.14))
            })
            .when(!f.contacte_le.is_empty(), |d| {
                d.child(commun::ext(format!(
                    "dernier contact {}",
                    f.contacte_le.get(..10).unwrap_or(&f.contacte_le)
                )))
            });
        let rappel = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(
                div().w(px(150.)).child(
                    DatePicker::new(&self.rappel)
                        .placeholder("jj/mm/aaaa")
                        .small(),
                ),
            )
            .child(
                mini("j3", "+3 j", true)
                    .on_click(cx.listener(|t, _, w, cx| t.rappel_dans(3, w, cx))),
            )
            .child(
                mini("j7", "+7 j", true)
                    .on_click(cx.listener(|t, _, w, cx| t.rappel_dans(7, w, cx))),
            )
            .child(
                mini("j0", "aucun", true)
                    .on_click(cx.listener(|t, _, w, cx| t.rappel_dans(0, w, cx))),
            );

        let gauche = div()
            .flex_1()
            .min_w_0()
            .child(commun::titre("Fiche client"))
            .child(ligne("Auteur", theme::C4, auteur))
            .child(ligne("Réseau", theme::C1, f.reseau.clone()))
            .child(ligne("Type", theme::C2, f.type_.clone()))
            .child(ligne("Lieu", theme::C3, f.lieu.clone()))
            .child(ligne(
                "Demande",
                theme::CYAN,
                if f.resume.is_empty() {
                    "—".to_string()
                } else {
                    f.resume.clone()
                },
            ))
            .child(ligne("Tarifs", theme::JAUNE, tarifs))
            .child(ligne(
                "Réponses",
                theme::VIO,
                f.reponses.map_or("—".to_string(), |n| n.to_string()),
            ))
            .child(ligne("Suivi", theme::GRIS, suivi))
            .child(ligne("Rappel", theme::GRIS, rappel))
            .child(ligne("Note", theme::GRIS, Textarea::new(&self.note)))
            .child(
                div()
                    .mt(px(10.))
                    .text_color(c(theme::MU))
                    .text_size(px(13.))
                    .child("Annonce"),
            )
            .child(
                div()
                    .id("texte")
                    .mt(px(6.))
                    .max_h(px(190.))
                    .overflow_y_scroll()
                    .p(px(10.))
                    .rounded(theme::R_CARTE)
                    .border_1()
                    .border_color(theme::trait_())
                    .bg(a(theme::NOIR, 0.22))
                    .text_size(px(14.))
                    .child(f.texte.clone()),
            );

        let droite =
            div()
                .flex_1()
                .min_w_0()
                .child(commun::titre("Message proposé"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .mt(px(8.))
                        .mb(px(10.))
                        .child(commun::ext("Type de message :"))
                        .child(
                            div().w(px(200.)).child(
                                Select::new(&self.types_msg)
                                    .small()
                                    .placeholder("Modèle général"),
                            ),
                        ),
                )
                .child(Textarea::new(&self.message))
                .child(ia_boutons::barre(
                    "fiche",
                    &self.ia,
                    self.message.clone(),
                    |v: &mut Self| &mut v.ia,
                    Self::demander_ia,
                    Self::ouvrir_reglages_ia,
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .mt(px(12.))
                        .child(
                            bouton(
                                "rep",
                                "⚡ Répondre : copier + ouvrir + Contacté",
                                Genre::Principal,
                            )
                            .on_click(cx.listener(|t, _, w, cx| t.repondre(w, cx))),
                        )
                        .child(
                            bouton(
                                "cp",
                                if self.copie {
                                    "✓ Copié"
                                } else {
                                    "Copier le message"
                                },
                                Genre::Sobre,
                            )
                            .on_click(cx.listener(|t, _, _, cx| t.copier(cx))),
                        )
                        .child(bouton("ouv", "Ouvrir l'annonce ↗", Genre::Sobre).on_click(
                            cx.listener(|t, _, _, cx| {
                                systeme::ouvrir_url(&t.f.url, cx);
                            }),
                        ))
                        .child(
                            bouton("mp", "Mon profil", Genre::Sobre).on_click(cx.listener(
                                |t, _, w, cx| {
                                    t.enregistrer_note(w, cx);
                                    let retour = (t.f.id, t.liste.clone());
                                    let _ = t
                                        .racine
                                        .update(cx, |r, cx| r.ouvrir_profil(Some(retour), w, cx));
                                },
                            )),
                        )
                        .child(bouton("fer", "Fermer", Genre::Sobre).on_click(cx.listener(
                            |t, _, w, cx| {
                                t.enregistrer_note(w, cx);
                                let _ = t.racine.update(cx, |r, cx| r.fermer_sans_question(w, cx));
                            },
                        ))),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .min_h(px(16.))
                        .child(commun::ext(self.retour.clone())),
                );

        div()
            .id("fiche")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|t, e: &KeyDownEvent, w, cx| t.touche(e, w, cx)))
            .flex()
            .gap(px(22.))
            .child(gauche)
            .child(droite)
    }
}

/// Message proposé pour l'annonce avec le modèle du type `t` (« Type de message »).
fn message_pour(f: &Fiche, t: &str, moi: &Map<String, Value>) -> String {
    messages::message(
        &Annonce {
            type_: t,
            auteur: &f.auteur,
            lieu: &f.lieu,
            tarifs: &f.tarifs,
        },
        moi,
    )
}

impl FicheVue {
    fn demander_ia(&mut self, action: ia::Action, window: &mut Window, cx: &mut Context<Self>) {
        // Compétences, projets et liens : ceux du type de message choisi.
        let champ = |k: &str| messages::champ_du_type(&self.moi, k, &self.type_msg);
        let demande = ia::Demande {
            action,
            cible: ia::Cible::Message {
                annonce: self.f.texte.clone(),
                tarifs: self.f.tarifs.clone(),
            },
            type_video: self.type_msg.clone(),
            texte: self.message.read(cx).value().to_string(),
            profil: ia::Profil {
                nom: champ("nom"),
                metier: champ("metier"),
                competences: champ("competences"),
                projets: champ("projets"),
                liens: champ("liens"),
            },
        };
        let cle = self
            .racine
            .upgrade()
            .and_then(|r| ia::moteur(r.read(cx).etat.dossier()));
        let message = self.message.clone();
        ia_boutons::lancer(
            self,
            |v: &mut Self| &mut v.ia,
            message,
            cle,
            demande,
            window,
            cx,
        );
    }

    fn ouvrir_reglages_ia(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let racine = self.racine.clone();
        window.defer(cx, move |w, cx| {
            let _ = racine.update(cx, |r, cx| {
                // Ferme d'abord la fiche (sa note est enregistrée), puis ouvre Assistant IA.
                r.fermer_fenetre(w, cx);
                r.ouvrir_ia(w, cx);
            });
        });
    }
}
