//! Score de pertinence d'une demande de client.

use super::lexique::{MOTS_CLIENT, MOTS_OFFRE, MOTS_VIDEO};
use super::rules::Regles;
use super::text::{a_mot, contient_debut_de_mot, normaliser};

/// Port de `evaluer` (`veille_clients.py:113`), avec les listes enrichies par
/// `cfg_collecte` (portées par `regles`). 0 = hors sujet (pas de vidéo, ou
/// aucune demande exprimée).
///
/// Le bonus de fraîcheur Python n'est jamais appliqué depuis V1 (`date_pub`
/// vaut toujours `None` dans `analyser`, `Search_Clients_V1.py:226`) : il n'est
/// pas porté. B6 : le bonus de lieu exige un mot entier.
pub fn evaluer(titre: &str, texte: &str, regles: &Regles) -> i64 {
    let t = normaliser(&format!("{titre} {texte}"));
    if !a_mot(&t, MOTS_VIDEO) {
        return 0;
    }
    let demande = a_mot(&t, &regles.mots_demande);
    let client = a_mot(&t, MOTS_CLIENT);
    if !(demande || client) {
        return 0;
    }
    let mut score = 2 + if demande { 3 } else { 0 } + if client { 2 } else { 0 };
    if a_mot(&t, &regles.mots_event) {
        score += 2;
    }
    if regles.a_un_lieu(&t) {
        score += 2;
    }
    let offres = MOTS_OFFRE
        .iter()
        .filter(|m| contient_debut_de_mot(&t, m))
        .count();
    score -= 6 * i64::try_from(offres.min(3)).unwrap_or(3);
    score.max(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::config::Config;

    fn regles() -> Regles {
        Regles::depuis(&Config::default())
    }

    #[test]
    fn sans_video_ou_sans_demande() {
        assert_eq!(
            evaluer("", "Je cherche un plombier à Bordeaux", &regles()),
            0
        );
        assert_eq!(evaluer("", "Superbe vidéo de notre voyage", &regles()), 0);
    }

    #[test]
    fn demande_client_evenement_lieu() {
        // 2 + 3 (cherch) + 2 (je cherche) + 2 (mariage) + 2 (Bordeaux) = 11
        assert_eq!(
            evaluer(
                "",
                "Je cherche un vidéaste pour mon mariage à Bordeaux",
                &regles()
            ),
            11
        );
        // sans lieu : 9
        assert_eq!(
            evaluer("", "Je cherche un vidéaste pour mon mariage", &regles()),
            9
        );
    }

    #[test]
    fn penalite_offre_plafonnee() {
        // 2 + 3 (devis) + 0 + 2 (mariage) - 6 (je propose) - 6 (devis gratuit) - 6 (contactez moi) → 0
        let t =
            "Vidéaste : je propose mes services, devis gratuit, contactez-moi pour votre mariage";
        assert_eq!(evaluer("", t, &regles()), 0);
    }

    #[test]
    fn titre_compte() {
        assert_eq!(
            evaluer("Recherche vidéaste", "pour un clip", &regles()),
            evaluer("", "Recherche vidéaste pour un clip", &regles())
        );
    }
}
