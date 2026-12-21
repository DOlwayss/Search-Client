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
    // Ajout 2026-12-21 (publications de monteurs ignorées par l'utilisateur) : un monteur qui
    // montre son travail ou se propose.
    "nouveau montage",
    "nouveau petit montage",
    "petit montage pour",
    "premier montage pour",
    "j ai monte le",
    "j ai monte la",
    "j ai monte les",
    "j ai monte un",
    "j ai monte une",
    "merci pour l opportunite",
    "pour la confiance",
    "pour leur confiance",
    "pour ta confiance",
    "pour votre confiance",
    "commissions ouvertes",
    "commission ouverte",
    "disponible en dm",
    "disponible en mp",
    "dispo en dm",
    "dispo en mp",
    "portfolio en reponse",
    "portfolio en commentaire",
    "mon portfolio",
    "recherche emploi",
    "en recherche active",
    "recherche de mission",
    "si quelqu un recherche un monteur",
    "si quelqu un cherche un monteur",
    "si vous recherchez un monteur",
    "si vous cherchez un monteur",
    "si tu recherche un monteur",
    "si tu cherche un monteur",
    "si tu cherches un monteur",
    "vous avez besoin d un monteur",
    "passez dm",
    "passez en dm",
];

/// Métier de la vidéo dans le nom affiché d'un compte (« Beemo | Monteur vidéo ») ou dans son
/// identifiant (« @SwannMonteur ») : c'est un prestataire qui publie.
const METIER_DANS_LE_NOM: &[&str] = &[
    "monteur",
    "monteuse",
    "montage",
    "videaste",
    "motion design",
    "video editor",
    "editor",
    "cadreur",
    "cadreuse",
    "filmmaker",
];

/// Liste de mots-clés ajoutée par un prestataire pour être trouvé (« tags : recherche monteur,
/// cherche monteur… », « (cherche monteur , recherche monteur , montage vidéo) ») : jusqu'à la
/// fin de la ligne après « tags : » / « mots clés : », ou une parenthèse à virgules ; retenue
/// seulement si elle contient « (re)cherche ».
static TAGS: std::sync::LazyLock<Option<fancy_regex::Regex>> = std::sync::LazyLock::new(|| {
    fancy_regex::Regex::new(
        r"(?:\b(?:tags?|mots? clef?s?|keywords?)\s*:[^\n]*)|(?:\([^()\n]*,[^()\n]*\))",
    )
    .ok()
});

/// Texte sans les listes de mots-clés, ou `None` s'il n'en a pas.
fn sans_tags(n: &str) -> Option<String> {
    let rx = TAGS.as_ref()?;
    let mut reste = String::with_capacity(n.len());
    let mut fin = 0;
    let mut trouve = false;
    for m in rx.find_iter(n).flatten() {
        let bloc = m.as_str();
        // Les listes des monteurs contiennent toujours « (re)cherche monteur » : une offre
        // d'emploi qui énumère « Mots clés : montage, vidéo » ou « (Premiere, After) » n'en est pas une.
        let liste_de_tags = bloc.contains("cherch");
        if liste_de_tags {
            reste.push_str(&n[fin..m.start()]);
            fin = m.end();
            trouve = true;
        }
    }
    reste.push_str(&n[fin..]);
    trouve.then_some(reste)
}

/// Vrai si la publication commence par un nom de compte (avant l'« @identifiant », comme sur X)
/// qui annonce un métier de la vidéo. `n` : texte normalisé, espaces réduits.
fn compte_de_monteur(n: &str) -> bool {
    let Some(arobase) = n.find('@') else {
        return false;
    };
    let nom = &n[..arobase];
    if nom.chars().count() > 60 || crate::engine::text::a_mot(nom, MOTS_DEMANDE) {
        return false;
    }
    let identifiant: String = n[arobase + 1..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    crate::engine::text::a_mot(nom, METIER_DANS_LE_NOM)
        || ["monteur", "montage", "editor", "videaste"]
            .iter()
            .any(|m| identifiant.contains(m))
}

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
    let reduire = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    // Liste de mots-clés sans demande à côté : un monteur qui se fait trouver.
    let tags_seuls = sans_tags(n)
        .is_some_and(|reste| !crate::engine::text::a_mot(&reduire(&reste), MOTS_DEMANDE));
    let n = reduire(n);
    let a = |mots: &[&str]| crate::engine::text::a_mot(&n, mots);
    if a(CHERCHE_CLIENTS) || tags_seuls || compte_de_monteur(&n) {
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
        // Publications de monteurs ignorées par l'utilisateur (X, base du 21/12), texte tel que
        // l'extension le lit (nom du compte, @identifiant, date, texte, compteurs).
        for t in [
            "Beemo | Monteur vidéo\n@Beemo_monteur\nShow translation\nNouveau montage pour\n@universdesora\nun bon vlog en Chine nickel si vous avez faim\nMerci pour l'opportunité !\nMonteur video , recherche monteur vidéo\n6:38 PM · Oct 15, 2026",
            "Mateo | Monteur Vidéo\n@Mateo_cut\n·\nOct 23, 2025\nPetite timeline de la semaine (qui m'aura coûtée quelques Doliprane)\ntags : recherche monteur vidéo cherche montage besoin monteur\n13\n5",
            "zit.\n@RoiZiiit\n·\nApr 24, 2025\nPetit entraînement sur la voix de @SamEzTwitchTV\nTags : Recherche monteur vidéo , cherche monteur vidéo , montage vidéo , monteur\n6",
            "Foji\n@fojiprod\n·\nAug 23\nQuelques extraits d'un montage récemment sorti !\nAvec le retour des vacances, je suis boosté pour des nouveaux beaux projets :))\n(cherche monteur , recherche monteur , montage vidéo )\n0:08",
            "fynless\n@fynless\n·\nNov 28, 2024\nPetites miniatures pour la\n@cacaboxtv\nRien à voir mais si quelqu'un recherche un monteur vidéo génial (moi), passez dm",
            "Tom\n@Tomsanshas\n·\nMay 20\nCOMMISSIONS OUVERTES\n- 2025",
            "Le Puits Animé\n@fainisyo\n·\nAug 12, 2025\nRECHERCHE EMPLOI MONTEUR VIDÉO\nÉtant grandement dans le besoin, je suis en recherche active de mission de montage !",
            "Loïc - Monteur vidéo\n@LoicMontages\n·\nNov 1\nMontage pour la Ligue\n@EuCompLeague\n!\nMerci encore une fois pour leur confiance\nDisponible en DM",
            "Swann |Monteur vidéo\n@SwannMonteur\n·\nJun 16, 2025\nJ'ai monté le dernier épisode du Futurologue Podcast",
        ] {
            assert_eq!(hors_demande(&n(t)), Some(PRESTATAIRE), "{t}");
        }
        // De vraies demandes restent gardées, avec ou sans liste de mots-clés.
        for t in [
            "Loan Vision\n@lordlv21\n·\nSep 15, 2025\nRECHERCHE MONTEUR VIDEO\nJe recherche un monteur vidéo pour collab avec moi sur le long terme.\n(Tags : recherche , monteur , montage)",
            "LIONNELY\n@Lionnely_\n·\nJun 12, 2023\nJe cherche un monteur vidéo pour ma chaîne YouTube, j'aimerais donner la chance à quelqu'un qui commence ou aimerait grossir son portfolio!\n#recherche #monteur #video #youtube",
            "D Y\n@david_yebga\n·\nOct 27, 2025\nRecherche monteur vidéo short (tiktok/ insta /youtube short) et long format ( vidéo youtube) dm ouvert.",
            "RAKEEM | Shooter\n@rakeem_madeit\n·\nJun 11\nMONTEUR REDIF Twitch + Short\nÀ la recherche d'un monteur de vidéo Twitch (recap)\nPrix et portofolio direct qu'on gagne du temps svp",
            "slayzer19\n@slayzer11119\n·\nMay 19\nRecherche monteur vidéo TikTok\nJe cherche un monteur vidéo avec peu de compétences et rémunérer qui est disponible\nPour toute proposition me contacter ici ou en dm !",
            "Julie Martin · 3 min\nBonjour, je cherche un monteur (montage, étalonnage) pour mon court métrage",
        ] {
            assert_eq!(hors_demande(&n(t)), None, "{t}");
        }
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
            METIER_DANS_LE_NOM,
        ] {
            for mot in liste {
                assert_eq!(&normaliser(mot), mot, "« {mot} » n'est pas normalisé");
            }
        }
    }
}
