//! Assistant IA : clé API Anthropic (pour les boutons Corriger / Améliorer / Générer) et
//! connexion de Claude Desktop ou Claude Code à Search par MCP.

use std::path::PathBuf;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;

use super::commun::{self, bouton, etiquette, Genre};
use super::Racine;
use crate::theme::{self, c};
use search_core::services::jeton;

use crate::{claude_desktop, ia, systeme};

pub struct IaVue {
    dossier: PathBuf,
    port: u16,
    champ: Entity<InputState>,
    message: Option<SharedString>,
    racine: WeakEntity<Racine>,
}

impl IaVue {
    pub fn new(
        dossier: PathBuf,
        port: u16,
        racine: WeakEntity<Racine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let champ =
            cx.new(|cx| InputState::new(window, cx).placeholder("sk-ant-… (colle ta clé ici)"));
        Self {
            dossier,
            port,
            champ,
            message: None,
            racine,
        }
    }

    fn adresse_mcp(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    fn enregistrer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cle = self.champ.read(cx).value().trim().to_string();
        if !cle.starts_with("sk-ant-") {
            self.message = Some(
                "✗ Ce n'est pas une clé API Anthropic (elle commence par « sk-ant- »).".into(),
            );
            cx.notify();
            return;
        }
        self.message = Some(match ia::enregistrer_cle(&self.dossier, &cle) {
            Ok(()) => format!(
                "✓ Clé enregistrée ({}), chiffrée par Windows.",
                ia::apercu(&cle)
            )
            .into(),
            Err(e) => format!("✗ {e}").into(),
        });
        self.champ.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    fn jeton(&self) -> Result<String, String> {
        jeton::charger_ou_creer(&self.dossier).map_err(|e| e.to_string())
    }

    /// Même format que les autres serveurs HTTP : `npx mcp-remote <adresse> --header Bearer`.
    /// Sans Node.js, `Search.exe --mcp` fait le même travail.
    fn installer_desktop(&mut self, cx: &mut Context<Self>) {
        let npx = claude_desktop::npx_present();
        let entree = if npx {
            self.jeton()
                .map(|j| claude_desktop::entree_npx(&self.adresse_mcp(), &j))
        } else {
            std::env::current_exe()
                .map(|exe| claude_desktop::entree_exe(&exe))
                .map_err(|e| e.to_string())
        };
        self.message = Some(match entree.and_then(claude_desktop::installer) {
            Ok(f) => format!(
                "✓ Search ajouté à Claude Desktop ({}){}. Quitte puis rouvre Claude Desktop : « search-clients » apparaît dans ses outils. Search doit être ouvert (ou caché près de l'horloge).",
                f.display(),
                if npx { ", via npx mcp-remote avec ton jeton" } else { " (Node.js absent : Search sert lui-même de pont)" }
            )
            .into(),
            Err(e) => format!("✗ Claude Desktop non configuré : {e}").into(),
        });
        cx.notify();
    }
}

impl Render for IaVue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enregistree = ia::cle_enregistree(&self.dossier);
        let etat_cle = match (&enregistree, ia::cle(&self.dossier)) {
            (Some(k), _) => format!(
                "Clé enregistrée : {} (chiffrée par Windows).",
                ia::apercu(k)
            ),
            (None, Some(_)) => "Clé lue dans la variable d'environnement ANTHROPIC_API_KEY.".into(),
            (None, None) => match ia::claude_code() {
                Some(_) => "Pas de clé : les boutons IA passent par Claude Code (installé sur ce PC), avec ton abonnement Claude. Une clé API n'est utile que sans Claude Code.".into(),
                None => "Ni clé ni Claude Code : installe Claude Code (connecté à ton compte) ou ajoute une clé API.".into(),
            },
        };
        let commande = format!(
            "claude mcp add --transport http {} {} --header \"Authorization: Bearer {}\"",
            claude_desktop::NOM,
            self.adresse_mcp(),
            self.jeton().unwrap_or_default()
        );
        let rangee = || div().flex().flex_wrap().gap(px(8.)).mt(px(10.));
        div()
            .child(commun::titre("Assistant IA"))
            .child(commun::ext(
                "Dans Mon profil et la fiche client, les boutons « Corriger », « Améliorer » et « Générer » \
                 envoient le texte, ton profil (et l'annonce, dans la fiche) à Claude, d'Anthropic, par \
                 Internet, seulement quand tu appuies dessus. Ils passent par Claude Code s'il est installé \
                 (ton abonnement Claude, rien à configurer), ou par une clé API (facturée à l'usage par \
                 Anthropic, compte Console) si tu en enregistres une ci-dessous.",
            ))
            .child(etiquette("Clé API Anthropic"))
            .child(Input::new(&self.champ))
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(13.5))
                    .text_color(c(theme::MU))
                    .child(format!("{etat_cle} Modèle : Claude Opus 5.5.")),
            )
            .child(
                rangee()
                    .child(bouton("cle-ok", "Enregistrer la clé", Genre::Vert).on_click(cx.listener(|t, _, w, cx| t.enregistrer(w, cx))))
                    .child(bouton("cle-console", "Créer une clé (console.anthropic.com)", Genre::Sobre).on_click(cx.listener(|_, _, _, cx| {
                        systeme::ouvrir_url("https://console.anthropic.com/settings/keys", cx);
                    })))
                    .children(enregistree.is_some().then(|| {
                        bouton("cle-x", "Effacer la clé", Genre::Danger).on_click(cx.listener(|t, _, _, cx| {
                            ia::effacer_cle(&t.dossier);
                            t.message = Some("Clé effacée.".into());
                            cx.notify();
                        }))
                    })),
            )
            .child(div().mt(px(22.)).child(commun::titre("Connecter Claude à Search (MCP)")))
            .child(commun::ext(
                "Claude Desktop ou Claude Code peuvent alors lire ton profil, tes types de vidéo et tes \
                 annonces, et réécrire tes modèles de message et tes projets par type quand tu le leur \
                 demandes (« améliore mon modèle Mariage »). Une copie de sécurité de tes réglages est faite \
                 avant chaque modification. La connexion reste sur ton PC (127.0.0.1) et demande un jeton \
                 secret (créé par Search, ajouté tout seul à la configuration) ; les pages web et les \
                 extensions n'y ont pas accès.",
            ))
            .child(
                rangee()
                    .child(bouton("mcp-desktop", "Ajouter Search à Claude Desktop", Genre::Principal).on_click(cx.listener(|t, _, _, cx| t.installer_desktop(cx))))
                    .child(bouton("mcp-code", "Copier la commande Claude Code", Genre::Sobre).on_click(cx.listener(move |t, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(commande.clone()));
                        t.message = Some("✓ Commande copiée : colle-la dans un terminal.".into());
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .mt(px(8.))
                    .text_size(px(13.5))
                    .text_color(c(theme::MU))
                    .child(format!("Adresse MCP : {} — Search doit être ouvert (ou caché près de l'horloge).", self.adresse_mcp())),
            )
            .children(self.message.clone().map(|m| {
                div()
                    .mt(px(14.))
                    .p(px(12.))
                    .rounded(theme::R_CARTE)
                    .bg(theme::verre())
                    .text_size(px(14.))
                    .child(m)
            }))
            .child(
                rangee().mt(px(18.)).child(bouton("ia-fermer", "Fermer", Genre::Sobre).on_click(cx.listener(|t, _, w, cx| {
                    let _ = t.racine.update(cx, |r, cx| r.fermer_fenetre(w, cx));
                }))),
            )
    }
}
