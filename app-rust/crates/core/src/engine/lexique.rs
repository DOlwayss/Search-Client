//! Listes de mots du moteur de score.
//!
//! Source : `veille_clients.py:39` (STATUTS) et `veille_clients.py:84-105` (MOTS_*).
//! Toutes les entrées sont déjà normalisées (minuscules, sans accents).

/// Statuts de suivi, dans l'ordre d'affichage (`veille_clients.py:39`).
pub const STATUTS: [&str; 6] = [
    "À contacter",
    "Contacté",
    "Relancé",
    "Gagné",
    "Perdu",
    "Ignoré",
];

/// Formulations de demande (`veille_clients.py:84`).
pub const MOTS_DEMANDE: &[&str] = &[
    "cherch",
    "recommand",
    "conseil",
    "devis",
    "tarif",
    "budget",
    "connait",
    "connaissez",
    "quelqu un",
    "des idees",
    "besoin",
    "je recherche",
    "nous recherchons",
    "on recherche",
    "recherchons",
    "recherche un",
    "recherche une",
    "recherche des",
    "recherche quelqu",
];

/// Métiers de la vidéo (ajout 2026-12-17, demande utilisateur). Sur les sites d'emploi, un mot
/// vidéo seul ne suffit pas : « monteur » (industriel, plaquiste), « vidéo » (alarme, vidéo-
/// surveillance), « audiovisuel » (installation, support) désignent souvent un autre métier.
/// Une offre doit nommer un de ces métiers (forme normalisée, espaces réduits, début de mot).
pub const METIERS_VIDEO: &[&str] = &[
    "videaste",
    "monteur video",
    "monteuse video",
    "euse video",
    "euse) video",
    "monteur audiovisuel",
    "monteuse audiovisuel",
    "montage video",
    "chef monteur",
    "chef monteuse",
    "cadreur",
    "cadreuse",
    "cameraman",
    "operateur de prise de vue",
    "operatrice de prise de vue",
    "journaliste reporter d images",
    "realisateur",
    "realisatrice",
    "motion design",
    "post production",
    "postproduction",
    "etalonn",
    "truquiste",
    "youtube",
    "createur de contenu video",
    "createur de contenus video",
    "creatrice de contenu video",
    "creatrice de contenus video",
];

/// Offres de sûreté ou d'installation qui parlent de vidéo sans en faire : toujours écartées.
pub const HORS_METIER_VIDEO: &[&str] = &[
    "videosurveillance",
    "video surveillance",
    "videoprotection",
    "video protection",
    "alarme",
    "controle d acces",
    "surete",
    "intrusion",
    "courant faible",
    "courants faibles",
];

/// Sites d'emploi dont les offres passent par [`METIERS_VIDEO`] (source « … (scan) »).
const SITES_EMPLOI: &[&str] = &[
    "Indeed",
    "HelloWork",
    "France Travail",
    "Welcome to the Jungle",
];

/// Vrai si l'annonce peut être gardée côté domaine : toujours, sauf une offre trouvée par
/// l'extension sur un site d'emploi qui ne nomme aucun métier de la vidéo, ou qui relève de la
/// sûreté (vidéosurveillance, alarme…). `n` : texte normalisé.
pub fn domaine_video(source: &str, n: &str) -> bool {
    let emploi_scan = source.ends_with("(scan)")
        && SITES_EMPLOI
            .iter()
            .any(|s| source.starts_with(&format!("{s} ")));
    if !emploi_scan {
        return true;
    }
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::engine::text::a_mot(&n, METIERS_VIDEO)
        && !crate::engine::text::a_mot(&n, HORS_METIER_VIDEO)
}

/// Exclusion (ajout 2026-12-19, demande utilisateur) : un monteur ou un vidéaste qui cherche
/// lui-même des clients (« Ya pas des clients qui ont besoin de montage ?? »).
pub const PRESTATAIRE: &str = "prestataire qui cherche des clients";

/// Exclusion (ajout 2026-12-19, demande utilisateur) : la personne cherche un autre métier que
/// la vidéo (« un gestionnaire pour ma chaîne YouTube »).
pub const AUTRE_METIER: &str = "autre métier que la vidéo (gestion de chaîne, réseaux…)";

/// Formulations d'un prestataire qui cherche du travail (forme normalisée, début de mot).
const CHERCHE_CLIENTS: &[&str] = &[
    "des clients",
    "de clients",
    "nouveaux clients",
    "nouveau client",
    "qui a besoin d un monteur",
    "qui a besoin d une monteuse",
    "qui a besoin d un videaste",
    "qui a besoin de montage",
    "qui ont besoin de montage",
    "qui ont besoin d un monteur",
    "qui aurait besoin d un monteur",
    "qui aurait besoin de montage",
    "qui veut un monteur",
    "je suis monteur",
    "je suis monteuse",
    "je suis disponible",
    "je suis dispo",
    "je prends des commandes",
    "commandes ouvertes",
    "looking for clients",
    "looking for work",
    "hire me",
    "open for commissions",
];

/// Métiers voisins qui ne font pas de vidéo (gestion d'une chaîne ou de réseaux sociaux).
const AUTRES_METIERS: &[&str] = &[
    "gestionnaire",
    "community manager",
    "social media manager",
    "moderateur",
    "moderatrice",
    "gerer ma chaine",
    "gerer mes chaines",
    "gerer mes reseaux",
    "gestion de ma chaine",
    "gestion de mes reseaux",
    "manager pour ma chaine",
];

/// Mots qui disent qu'il faut bien faire de la vidéo : avec eux, un métier voisin ne suffit pas
/// à écarter la demande (« un gestionnaire et un monteur pour ma chaîne »).
const FAIRE_VIDEO: &[&str] = &[
    "monteur",
    "monteuse",
    "montage",
    "videaste",
    "cameraman",
    "cadreur",
    "cadreuse",
    "tournage",
    "tourner",
    "filmer",
    "realisat",
    "captation",
    "motion design",
    "post production",
    "etalonn",
];

/// Publication à écarter alors qu'elle parle de vidéo et contient une demande : prestataire qui
/// cherche des clients, ou demande d'un autre métier. `n` : texte normalisé.
pub fn hors_demande(n: &str) -> Option<&'static str> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let a = |mots: &[&str]| crate::engine::text::a_mot(&n, mots);
    if a(CHERCHE_CLIENTS) {
        Some(PRESTATAIRE)
    } else if a(AUTRES_METIERS) && !a(FAIRE_VIDEO) {
        Some(AUTRE_METIER)
    } else {
        None
    }
}

/// Vocabulaire vidéo obligatoire (`veille_clients.py:87`).
pub const MOTS_VIDEO: &[&str] = &[
    "videaste",
    "video",
    "film",
    "cameraman",
    "reportage",
    "drone",
    "captation",
    "monteur",
    "montage",
    "clip",
    "youtube",
    "documentaire",
    "court metrage",
    "long metrage",
    "vlog",
    "storytelling",
    "tournage",
    "realisateur",
    "motion design",
    "podcast",
    "teaser",
];

/// Événements (`veille_clients.py:90`).
pub const MOTS_EVENT: &[&str] = &[
    "mariage",
    "se marie",
    "marions",
    "wedding",
    "fiance",
    "noces",
    "bapteme",
    "anniversaire",
    "seminaire",
    "evenement",
    "soiree",
];

/// Formulations d'un client qui cherche (bonus, `veille_clients.py:93`).
pub const MOTS_CLIENT: &[&str] = &[
    "nous cherchons",
    "je cherche",
    "on cherche",
    "cherchons",
    "recherchons",
    "je recherche",
    "mon mariage",
    "notre mariage",
    "on se marie",
    "nous nous marions",
    "je me marie",
    "qui connait",
    "quelqu un connait",
    "recommandations",
    "vous connaissez",
    "connaissez vous",
    "une personne pour",
    "quelqu un pour",
    "besoin d un",
    "besoin d une",
    "j aimerais",
    "nous aimerions",
    "je souhaite",
    "nous souhaitons",
    "je voudrais",
    "nous voudrions",
];

/// Formulations d'un professionnel qui fait sa publicité (pénalité, `veille_clients.py:99`).
pub const MOTS_OFFRE: &[&str] = &[
    "je propose",
    "nous proposons",
    "mes prestations",
    "nos prestations",
    "mon portfolio",
    "je suis videaste",
    "je suis photographe",
    "notre equipe",
    "contactez moi",
    "contactez nous",
    "n hesitez pas",
    "mes services",
    "nos services",
    "disponible pour",
    "disponibles pour",
    "je realise",
    "nous realisons",
    "mes realisations",
    "nos realisations",
    "mes tarifs",
    "nos tarifs",
    "notre studio",
    "mon studio",
    "vous cherchez",
    "vous recherchez",
    "vous souhaitez",
    "vous voulez",
    "votre mariage",
    "votre evenement",
    "votre projet",
    "vos souvenirs",
    "je vous",
    "nous vous",
    "devis gratuit",
    "reservez",
    "a partir de",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::text::normaliser;

    #[test]
    fn domaine_video_des_sites_d_emploi() {
        let n = |s: &str| normaliser(s);
        let plaquiste = n("Monteur plaquiste H/F - montage de cloisons");
        let video = n("Monteur / Monteuse vidéo H/F");
        for s in [
            "France Travail (scan)",
            "Indeed (scan)",
            "HelloWork (scan)",
            "Welcome to the Jungle (scan)",
        ] {
            assert!(!domaine_video(s, &plaquiste), "{s} : plaquiste écarté");
            assert!(domaine_video(s, &video), "{s} : monteur vidéo gardé");
        }
        assert!(domaine_video("Indeed (scan)", &n("Cadreuse pour tournage")));
        // Offres réelles (base du 2026-12-17) : écartées.
        for t in [
            "Technicien.ne de sécurité alarme video controle d'accès (H/F)",
            "Technicien sûreté (alarme / vidéo / contrôle d'accès) (H/F)",
            "Monteur installateur équipement son, vidéo, éclairage (H/F)",
            "Technicien support audiovisuelle (H/F) — notre client recherche un profil support",
            "Technicien Maintenance - Monteur/Câbleur (H/F)",
        ] {
            assert!(
                !domaine_video("France Travail (scan)", &n(t)),
                "écartée : {t}"
            );
        }
        // Offres réelles : gardées.
        for t in [
            "Vidéaste - Cadreur Monteur (H/F)",
            "Monteur vidéo & motion designer - contenus éditoriaux",
            "Monteur / Monteuse audiovisuel (H/F)",
            "Cadreur(euse) / Monteur(euse) (H/F)",
            "Monteur(euse) vidéo H/F",
            "Monteur - vidéo (H/F)",
        ] {
            assert!(
                domaine_video("France Travail (scan)", &n(t)),
                "gardée : {t}"
            );
        }
        // Hors sites d'emploi, ou ajout manuel : pas de changement.
        assert!(domaine_video("X (scan)", &plaquiste));
        assert!(domaine_video("France Travail (manuel)", &plaquiste));
        assert!(domaine_video("Scan", &plaquiste));
    }

    #[test]
    fn prestataire_et_autre_metier_ecartes() {
        let n = |t: &str| normaliser(t);
        // Les deux publications signalées par l'utilisateur (X, 18/12).
        assert_eq!(
            hors_demande(&n("Ya pas des clients qui ont besoin de montage ??")),
            Some(PRESTATAIRE)
        );
        assert_eq!(
            hors_demande(&n(
                "Bonjour à tous\nJe cherche un gestionnaire pour ma chaîne YouTube et un gestionnaire pour ma chaîne TikTok\nOu quelqu'un qui fait les deux"
            )),
            Some(AUTRE_METIER)
        );
        assert_eq!(
            hors_demande(&n("Je suis monteuse, dispo pour vos vidéos YouTube")),
            Some(PRESTATAIRE)
        );
        assert_eq!(
            hors_demande(&n("Community manager cherché pour notre chaîne YouTube")),
            Some(AUTRE_METIER)
        );
        // De vraies demandes restent gardées.
        for t in [
            "Je cherche un monteur pour ma chaîne YouTube",
            "Je cherche un gestionnaire et un monteur pour ma chaîne YouTube",
            "On se marie en juin à Bordeaux, quelqu'un connaît un vidéaste ?",
            "Besoin d'un monteur pour des missions régulières",
            "Je recherche un vidéaste pour filmer mon mariage",
        ] {
            assert_eq!(hors_demande(&n(t)), None, "{t}");
        }
    }

    #[test]
    fn tailles_conformes_au_python() {
        assert_eq!(MOTS_DEMANDE.len(), 19);
        assert_eq!(MOTS_VIDEO.len(), 21);
        assert_eq!(MOTS_EVENT.len(), 11);
        assert_eq!(MOTS_CLIENT.len(), 26);
        assert_eq!(MOTS_OFFRE.len(), 36);
    }

    #[test]
    fn listes_deja_normalisees() {
        for liste in [
            MOTS_DEMANDE,
            MOTS_VIDEO,
            MOTS_EVENT,
            MOTS_CLIENT,
            MOTS_OFFRE,
            CHERCHE_CLIENTS,
            AUTRES_METIERS,
            FAIRE_VIDEO,
        ] {
            for mot in liste {
                assert_eq!(&normaliser(mot), mot, "« {mot} » n'est pas normalisé");
            }
        }
    }
}
