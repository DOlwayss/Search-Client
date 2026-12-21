# Plan de migration — Search Clients → 100 % Rust (GPUI)

Références : `docs/AUDIT.md`, `docs/SPEC_FONCTIONNELLE.md` (matrice P01–P75), `docs/DECISIONS.md` (ADR-001 GPUI, ADR-002 D1–D6).
Règle : après chaque module → mise à jour de la matrice + `cargo fmt --all --check` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace`.

## Phase 0 — Audit ✅
- [x] 4 audits parallèles (fonctionnel, technique, UI/UX, Windows & données)
- [x] `docs/AUDIT.md`

## Phase 1 — Spec & plan ✅
- [x] `docs/SPEC_FONCTIONNELLE.md` + matrice de parité + architecture cible
- [x] `tasks/todo.md`, `tasks/lessons.md`
- [x] Validation utilisateur : recommandations D1–D6 + stack « Full Rust GPUI » (2026-12-16)
- [x] D7 : pas de Python ni Node, tests écrits à la main

## Phase 2 — Scaffold + spike GPUI (go / no-go)
- [x] Workspace `app-rust/` : crates `core`, `server`, `app` ; `rust-toolchain.toml` (1.100.1) ; profils release
- [x] `gpui-kit` 1.0 (gpui 0.3 + gpui-component 1.0) figé, compile sous MSVC (Rust 1.100.1)
- [x] **Spike** (jetable, `app/examples/spike.rs`) : fenêtre 1240×800 thème sombre ; Table virtualisée 300 lignes ; Input/TextArea avec accents (« Événement », « À contacter ») ; Popover qui s'ouvre vers le haut ; Dialog ; Select ; DatePicker ; `open_url` ; presse-papiers ; icône tray-icon + menu ; bip rodio ; DPI 150 %
- [x] **Go/no-go : GO** (2026-12-16) — 12 points validés sous Windows ; masquage de fenêtre via Win32 `ShowWindow(SW_HIDE)` ; DatePicker à passer en français ; tests UI via la feature `driver` (ADR-005)
- [x] Icône `.ico` (dérivée de `on128.png`), `Packager.toml` (NSIS currentUser + WiX), version 5.1.0
- [~] `core::paths` ✅, `core::error` ✅, logs `tracing` + rotation (14 j) à brancher dans `app` (après le spike)
- [x] Script `check.ps1` (fmt, clippy, tests) — `-Paquets "search-core,search-server"` ou tout le workspace

## Phase 3 — Cœur et serveur (ordre par dépendances)
- [x] **3.0 Corpus de test** : cas écrits à la main pour chaque règle d'AUDIT §5 (prix, dates, accents, majuscules, URL, exclusions), dans `crates/core/tests/` — réalisé sous forme de tests unitaires dans chaque module du cœur (102 tests), pas dans un dossier `tests/` séparé
- [x] **3.1 engine/lexique + text** : `normaliser`, `_a_mot`, MOTS_* (P12) — `DEFAUT` déplacé en 3.3
- [x] **3.2 engine/url** : `nettoyer_url`, `parse_qsl`/`urlencode` fidèles, nom du réseau (P20)
- [x] **3.3 models/config + config_store** : défauts, `completer`, règles forcées, `extra`, écriture atomique + `.bak`, lecture tolérante (P34–P36)
- [x] **3.4 engine/rules** : signature, `cfgv`, regex types/exclusions/mots-clés/lieux (B6), `actif()` (B5) (P11, P14–P17, P24)
- [x] **3.5 engine/score** : `evaluer` + `cfg_collecte` sans état global (P13)
- [x] **3.6 engine/tarifs** : extraction, contexte, conversion, arrondi bancaire, formatage (P18)
- [x] **3.7 engine/resume** (P19)
- [x] **3.8 engine/links** : `generer_liens` + `tableau` (P21)
- [x] **3.9 messages.rs** : port de `messageType()` (P58, P59)
- [x] **3.10 db** : ouverture WAL, migrations idempotentes, requêtes (P22)
- [x] **3.11 services/ingest** : `analyser`, `ajouter`, journal, EXT, événements (P08–P10, P32)
- [x] **3.12 server** : axum, port 8777..8789, guard Host/Origin/CORS/PNA, 4 routes + OPTIONS + `afficher`, limite 1 Mo, détection instance Python ; tests rejouant `background.js` (P01, P05, P07, P68)
- [x] **3.13 services/prospects** : liste, visibilité, champs calculés (B7), cache, à saisir, déjà contacté, rappel_du, fiche (P23, P25–P28, P30)
- [x] **3.14 services/suivi** + vider avec backup + statut en lot (P29, P44, P74)
- [x] **3.15 services/bilan** (P31)
- [x] **3.16 services/backup** : save/list/restore (transaction)/import/export, suivi inclus (P37–P43)
- [x] **3.17 services/export_csv** (P72)
- [x] **3.18 services/migration** : détection de l'ancien dossier, backup préalable, import, rapport (P70)

## Phase 4 — Interface GPUI
- [x] 4.1 `theme.rs` (palette, polices) + `fond.rs` animé (P64)
- [x] 4.2 `main.rs` : single-instance, tray, lifecycle 180 s, pont d'événements (P02–P04)
- [x] 4.3 En-tête + pastille extension + son/devise/fond (P62, P63, P65)
- [x] 4.4 Onglet TABLEAU : KPI, filtres, tableau, badges, états de ligne, interactions, rafraîchissement 60 s (P45, P46, P66, P67)
- [x] 4.5 Barre de menus du bas (P50–P54)
- [x] 4.6 Fiche + ⚡ Répondre + navigation clavier (P55–P57)
- [x] 4.7 Mon profil (P60)
- [x] 4.8 Sauvegarde (P61) + export CSV
- [x] 4.9 LIENS_RECHERCHE (+ « ouvrir tout un réseau »), ACTIVITE, BILAN (P47–P49, P74)
- [x] 4.10 Ajout manuel d'un lien (P73)
- [x] 4.11 Écran de premier lancement / migration + bannières d'erreur (port, instance Python)

## Phase 5 — Packaging & vérification Windows
- [x] **5.0 aucune console** : vérifier qu'aucune fenêtre CMD n'apparaît (installation, lancement, démarrage auto, ouverture de liens, désinstallation) — ADR-003 — exe en sous-système fenêtre (2), aucun processus enfant ; ouverture de liens via ShellExecute
- [x] `cargo packager --release` → installateur NSIS `.exe` + `.msi` — `Search_5.1.0_x64-setup.exe` (9,7 Mo) et `Search_5.1.0_x64_fr-FR.msi` (12,7 Mo)
- [x] NSIS : installé (HKCU), lancé, désinstallé en silencieux sans droits administrateur. MSI : généré, non installé (installation par machine, demande les droits admin)
- [x] Chemin d'installation et profil avec espaces et accents — installé dans `%LOCALAPPDATA%\Test Été Search Clients`
- [x] Démarrage mesuré : fenêtre en 0,7 s (release installée), 93 Mo — DPI 150/200 % : à vérifier par l'utilisateur
- [ ] Test réel de l'extension 3.1 (X + Facebook) contre l'app installée — **à faire par l'utilisateur** (signaux simulés OK)
- [x] Migration réelle depuis une copie de ce dossier, avec vérification du backup préalable — test `migration` sur copie de ce dossier

## Phase 6 — Validation finale de parité
- [x] Parcourir P01–P75 : chaque ligne « ✅ migré + testé » — 74 lignes ✅ migrées ; lignes 🟨 = à vérifier à la main (voir Review) ; P75 abandonnée (ADR-002)
- [x] Section Review ci-dessous + écarts restants
- [x] Résumé final (ce qui est migré, comment tester, limites connues)

## Review (2026-12-16)

**Résultat** : application 100 % Rust + GPUI, sans Python ni WebView ni console. `cargo fmt --check` ✅, `cargo clippy --workspace --all-targets -D warnings` ✅, `cargo test --workspace` ✅ (109 tests : cœur 102, serveur 3, app 4).

**Vérifié en vrai (copies des données réelles, jamais les originaux)** : écran principal, fiche, Mon profil, Sauvegarde (fichier créé), menus, ajout manuel, LIENS_RECHERCHE, ACTIVITE, BILAN, assistant de premier lancement (« Commencer à zéro »), statut changé via la liste, annonce reçue en direct via le serveur (titre « (1) Search Clients », flash, badge « à saisir »), pastille « Extension ON », fermeture → cachée si extension ON / quitte si OFF, 2e lancement → réaffiche la fenêtre existante. Installateur NSIS : installation silencieuse sans admin dans un chemin avec espaces et accents, lancement en 0,7 s (93 Mo), désinstallation propre (dossier, clé HKCU, raccourci), données utilisateur conservées.

**Corrigé pendant la vérification** : chargements concurrents qui pouvaient laisser « Chargement… » affiché (une seule lecture à la fois, relance à la fin) ; recherche de l'ancien dossier qui pouvait durer très longtemps sur les lecteurs (limitée à 10 s, puis choix manuel) ; horodatage des journaux en heure locale.

**Écarts / à vérifier par l'utilisateur (non automatisables ici)** :
- Extension 3.1 réelle dans Chrome (X, Facebook, Instagram) contre l'app installée.
- Icône de la zone de notification (menu, double-clic), son du bip, saisie AZERTY (touches mortes, AltGr+E), ouverture des liens dans le navigateur, ⚡ Répondre, flèches ← → dans la fiche, Ctrl+clic (lot), dialogues Importer / Télécharger / CSV, affichage DPI 150 % et 200 %.
- MSI : généré mais non testé (installation par machine → droits admin) ; le NSIS est l'installateur recommandé.
- B15 (« entre 100 et 150 invités » lu comme « 15–100 € ») conservé à l'identique de Python : décision utilisateur en attente.
- P75 (collecte Reddit / Bing / RSS) abandonnée (ADR-002, validé).
- Le code Python n'est pas supprimé (règle CLAUDE.md : attendre la validation de parité par l'utilisateur).

---

# Lot « Carte des commerces » + nouveaux sites (2026-12-17) — VALIDÉ, FAIT

- [x] Révision (2026-12-17) : fond dessiné par Search (terrains, eau, bâtiments, routes), marqueurs regroupés en bulles, clic réparé, favoris → annonces réseau « Carte » — vérifié en captures sur une copie des données.

Décisions utilisateur : OpenStreetMap ; lecture du site du commerce pour les contacts ; « Cibler » par la localisation Windows ; LinkedIn, Indeed, HelloWork, France Travail, Welcome to the Jungle traités comme Facebook/X (lecture en défilant + liens de recherche), adaptés à chaque site.

## A. Mon profil — zone de prospection
- [x] Champs « Ville », « Code postal », « Rayon (km) » (saisie, 1 à 50 km — pas de curseur) dans Mon profil, enregistrés dans `moi`.
- [x] Géocodage ville + code postal → coordonnées (Nominatim d'OpenStreetMap, 1 requête/s max ; position gardée pendant la session, pas de cache disque).

## B. Nouvel onglet « Carte » dans la barre latérale
- [x] Carte OpenStreetMap (tuiles mises en cache dans `%LOCALAPPDATA%\SearchClients\tuiles`), déplacement à la souris, zoom molette / boutons, mention « © OpenStreetMap ».
- [x] Cercle de la zone + repère « moi ».
- [x] Commerces de la zone (Overpass) : bars, restaurants, cafés, garages, boutiques, coiffeurs, hôtels, salles de sport, agences, artisans… en points colorés par catégorie ; filtre par catégorie + recherche par nom ; liste à côté (nombre trouvé).
- [x] Bouton « Cibler » : position par le service de localisation Windows ; si refusé ou indisponible → message clair et repli sur la ville du profil.
- [x] États : chargement, aucune zone définie (renvoie vers Mon profil), hors ligne, erreur du service, aucun commerce.

## C. Fiche commerce (panneau à droite)
- [x] Clic sur un commerce → panneau latéral : nom, catégorie, adresse, téléphone, email, site, horaires, réseaux (Instagram, Facebook, LinkedIn, TikTok, YouTube) issus d'OpenStreetMap.
- [x] Si un site web est connu : lecture de sa page d'accueil (+ page « contact » si liée) à l'ouverture de la fiche, pour compléter email et réseaux ; résultat en cache ; délai max 10 s, taille max 2 Mo, http(s) uniquement.
- [x] Boutons : « Copier » pour téléphone et email (au lieu de liens `tel:` / `mailto:` : la règle de sécurité n'ouvre que des liens http(s)), « Ouvrir » le site / les réseaux, « Copier les coordonnées », « Voir sur OpenStreetMap ».

## D. Extension 3.2 — 5 nouveaux sites
- [x] `manifest.json` : permissions et scripts pour linkedin.com, indeed.com (fr.indeed.com), hellowork.com, francetravail.fr, welcometothejungle.com.
- [x] `content.js` : repérage adapté à chaque site (cartes d'offres / publications repérées par la forme de leurs liens, ex. `/jobs/view/…`, `viewjob?jk=…`, `/emplois/….html`, `/offres/recherche/detail/…`, `/companies/…/jobs/…`, publications LinkedIn), texte de l'offre + entreprise + lieu + date, envoi à Search comme pour Facebook/X.
- [x] Search : reconnaissance de ces 5 sources (nom du réseau, couleur, filtre « Réseaux »).
- [x] Onglet « Liens de recherche » : ajout des 5 sites (recherche « vidéaste / monteur vidéo » + type + ville).

## E. Vérifications
- [x] Tests : lecture des réponses Nominatim / Overpass, projection et rayon, extraction email / réseaux / page contact, libellés français, reconnaissance des 5 sources, liens de recherche (core 112 tests) ; essai réel OpenStreetMap (`carte_reelle`, ignoré par défaut) : 2 526 commerces dans 1 km à Bordeaux, tuile, contacts lus sur 3 sites sur 4 ; motifs de liens des 5 sites vérifiés sur des exemples.
- [x] Essais pilotés de l'onglet Carte (copie de données, zone Bordeaux 1 km) : carte, cercle, points, catégories, liste, fiche avec contacts du site, zoom ; Mon profil (zone) ; fmt / clippy / tests ; installateur.
- [ ] À vérifier par l'utilisateur : extension sur les 5 sites réels (connecté), « Cibler » (autorisation Windows), carte en vrai.

## Points à connaître
- **Rayon** : les serveurs gratuits d'OpenStreetMap refusent les très grandes zones (trop de commerces d'un coup). Proposé : 1 à 50 km ; au-delà, la recherche serait lente ou refusée.
- **Internet** : la Carte se connecte à OpenStreetMap (tuiles, géocodage, commerces) et, à l'ouverture d'une fiche, au site du commerce. Rien d'autre ne part.
- **Données OpenStreetMap** : publiques, mais incomplètes selon les commerces ; la lecture du site comble une partie des emails / réseaux.
- **Sélecteurs des 5 sites** : ces sites changent souvent leur page ; je ne peux pas les tester connecté à ta place — repérage par la forme des liens (le plus stable), à valider par toi.

# Corrections du 2026-12-17 — offres sans clic, Carte fluide, marqueurs par catégorie

## A. Extension 3.3 — offres lues sans clic
- [x] Cause : une carte de liste (titre, lieu, contrat) ne contient ni « demande » ni mot-clé de Mots_Clés → jugée non pertinente ; seule l'offre ouverte (description complète) passait.
- [x] `content.js` : sur Indeed, HelloWork, France Travail et Welcome to the Jungle (`fiche: true`), la page de chaque offre de la liste est lue en arrière-plan (même site, cookies), une à la fois, 500 ms d'écart, délai 8 s, résultat gardé (400 au plus) ; texte = carte + fiche (JSON-LD JobPosting : titre, entreprise, lieu, description, date ; sinon bloc `detail`). Échec (anti-robot…) → la carte seule, comme avant. LinkedIn inchangé.
- [x] Date de publication et entreprise reprises de la fiche quand la carte ne les donne pas. Version 3.3.
- [ ] À vérifier par l'utilisateur sur les 4 sites (recharger l'extension dans chrome://extensions).

## B. Carte fluide
- [x] Cause : à chaque image du glisser, des milliers de formes (bâtiments, routes) étaient retracées, et la liste de 300 commerces reconstruite et retriée.
- [x] Fond : chaque tuile affichée (256 px) est peinte une seule fois en image (tiny-skia, hors de l'interface, à l'échelle DPI) ; en attendant, la tuile parente agrandie ou les 4 filles servent de remplaçantes ; 160 images gardées au plus.
- [x] Liste virtuelle (`uniform_list`) et tri des commerces mis en cache (recalculé seulement si liste, filtres ou centre changent).
- [x] Cercle de zone, bulles et position en ronds GPU (plus de tracés).

## C. Marqueurs par catégorie
- [x] Épingle plus grande (20 à 28 px) de la couleur de la catégorie, contour sombre (blanc si choisi / favori), pictogramme Lucide : couverts (restaurants), tasse (bars et cafés), lit (hébergement), voiture (garages), ciseaux (beauté), haltère (sport), cœur (santé), sac (boutiques), marteau (artisans), mallette (entreprises), ticket (loisirs), boutique (autres).

## D. Vérifications
- [x] fmt / clippy -D warnings / tests (app 18, core 116, server 4) ; nouveaux tests : image de tuile (couleurs, sous-tuile agrandie, échelle 1,5), clic sur un marqueur, une icône par catégorie.
- [x] Essai piloté (copie de la config, Chambéry 50 km, 3 999 commerces) : fond, zoom, glisser (tuiles complètes 200 ms après), marqueurs à pictogramme.

## E. Favoris de la Carte « absents » des Annonces (2026-12-17)
- [x] État réel vérifié (copie de la base) : le favori est bien enregistré (« Carte (manuel) »). Essai piloté : au retour sur Annonces, la nouvelle ligne en tête (plus haute, badge « à saisir ») était mesurée après coup et la liste se décalait → favori coupé, quasi invisible.
- [x] `maj_liste` : si la liste était en haut, elle y reste (`scroll_to(0)`) après la mise à jour — vaut aussi pour les nouvelles annonces de l'extension. Vérifié en essai piloté.

## F. Fiche commerce de la Carte retravaillée
- [x] En-tête : pastille de la catégorie (couleur + pictogramme), nom, activité · distance, mention « Favori · dans tes Annonces ».
- [x] Actions en haut : favori en pleine largeur, « Copier les coordonnées » et « OpenStreetMap ↗ » côte à côte ; message de confirmation juste dessous.
- [x] Coordonnées dans un bloc : une ligne par info (icône, libellé, valeur, boutons Copier / Ouvrir) ; message clair quand OpenStreetMap n'en a aucune.
- [x] Horaires OSM traduits en tableau français (`carte::horaires_lisibles`, testé) : « Tu-Sa 09:30-12:30,15:30-19:00 » → « Mar–Sam · 09:30–12:30, 15:30–19:00 » ; bouton copier (texte d'origine).

## G. Rouvrir les offres depuis les Annonces (extension 3.4, 2026-12-17)
- [x] État réel (copie de la base) : X → liens `x.com/…/status/…` corrects ; France Travail : 2 annonces enregistrées avec l'adresse de la **recherche** (offre ouverte dans le panneau de droite, adresse sans numéro) → impossible d'y revenir, et des offres différentes fusionnées sous la même adresse ; 1 annonce avec le texte du formulaire de recherche (sélecteur `.description` pris dans l'ordre de la page).
- [x] `content.js` : adresse de l'offre ouverte = page, sinon lien d'offre dans le panneau, sinon numéro d'offre écrit dedans (France Travail) ; sans adresse propre, le panneau n'est plus envoyé (la carte de la liste, lue sans clic, couvre l'offre). Sélecteurs de description essayés par priorité ; page d'offre : description officielle (JSON-LD). Publications LinkedIn sans lien : adresse tirée de `data-urn`.
- [x] Annonces : bouton ↗ « Ouvrir l'annonce » sur chaque ligne (le clic sur la ligne ouvrait déjà, sans que rien ne l'indique).
- [ ] Anciennes annonces France Travail n° 9 et 16 (« Lyon Entreprises », adresse de recherche, doublons de la n° 10) et n° 8 (texte du formulaire) : à supprimer avec ✕ par l'utilisateur.
- [ ] Facebook : quand une publication n'expose aucun lien daté, l'adresse reste celle du fil (`#search-…`) — limite connue.

## H. Carte : bouton « Site web »
- [x] La ligne « Site web » des coordonnées devient un bouton sous « Mettre en favori » (globe, « Site web », adresse courte, ↗).
- [x] Test du jeton MCP rendu fiable (échouait 1 fois sur 16 quand le jeton finissait par « 0 »).

## I. Offres d'emploi hors vidéo écartées (extension 3.5, 2026-12-17)
- [x] Cause : « monteur » et « montage » font partie des mots vidéo (`MOTS_VIDEO`, règle Python) ; sur les sites d'emploi ils désignent souvent un autre métier (monteur industriel, plaquiste, tuyauterie, câbleur).
- [x] **Écart volontaire à la règle Python (demande utilisateur)** : une offre trouvée par l'extension sur France Travail, Indeed, HelloWork ou Welcome to the Jungle doit contenir un mot propre à la vidéo (`MOTS_VIDEO_SURS` : vidéo, audiovisuel, cadreur, tournage, post-production, YouTube, motion design, étalonnage, Premiere Pro…). Réseaux sociaux et ajouts manuels : inchangés.
- [x] Appliqué à l'analyse en direct (raison au journal : « offre d'emploi hors vidéo ») et à l'affichage : les offres déjà enregistrées hors domaine sont masquées (pas supprimées).
- [x] Extension 3.5 : l'adresse de l'offre est envoyée avec l'analyse. Tests : `domaine_video_des_sites_d_emploi`, `offres_d_emploi_hors_video_ecartees`.
- [x] Suite (extension 3.6) : base vérifiée — offres n° 12 à 15 (monteur industriel, câbleur…) sans aucun mot vidéo → masquées ; n° 18-19 (monteur vidéo & motion design) gardées. Les étiquettes vertes vues venaient de l'ancienne version (relancée à 16:46) et restent sur la page jusqu'à F5.
- [x] Défense en profondeur : `ingest::ajouter` refuse aussi une offre d'emploi « (scan) » hors vidéo (`exclu` = « offre d'emploi hors vidéo »), même avec une extension antérieure à 3.5 ; l'extension affiche alors l'étiquette rouge « exclu ». Test `offre_hors_video_refusee_a_l_enregistrement`.

## J. Étiquettes vertes persistantes sur les offres hors vidéo (extension 3.7, 2026-12-17)
- [x] Diagnostic : Search (17:29) contenait bien le filtre ; une seule copie de l'extension (3.6). Les cartes gardaient l'étiquette « ✓ Search » de l'ancien script : après rechargement de l'extension, l'onglet garde l'ancien script, et ses marques `data-search-sig` restent dans la page → même un nouveau script considérait ces cartes comme déjà traitées et ne les réanalysait jamais.
- [x] `content.js` : une instance par page (`data-search-instance`) ; au démarrage, effacement des étiquettes et marques laissées, pastille de l'ancienne instance masquée ; une instance remplacée s'arrête.
- [x] `background.js` : à l'installation / mise à jour, le script est injecté dans les onglets déjà ouverts (plus besoin de F5).
- [x] Analyse : une offre d'emploi hors vidéo est renvoyée « exclue » dès `/api/analyser` → étiquette rouge « exclu : offre d'emploi hors vidéo », carte grisée.
- [x] En-tête : « Extension à recharger (vX) » si l'extension connectée est plus ancienne que `VERSION_EXTENSION` (testé contre `manifest.json`). **Ajout signalé** : n'existait pas en Python.

## K. Sauvegarde et suppression (2026-12-17)
- [x] Emplacement des sauvegardes au choix (Changer… / Dossier d origine), retenu dans `dossier_sauvegardes.txt` (propre au PC, pas restauré) ; retour au dossier d origine si le dossier choisi disparaît. Test `dossier_des_sauvegardes_au_choix`. Ajout signalé (absent en Python).
- [x] Bouton « Tout supprimer » dans la barre des Annonces (réutilise « Vider la liste », copie de sécurité avant, confirmation).
- [x] Vérifié à l écran (copie des données) : bouton « Tout supprimer » et bloc « Emplacement ».
- [x] Règle des offres d emploi resserrée : un **métier** de la vidéo est exigé (`METIERS_VIDEO` : vidéaste, monteur vidéo, cadreur, réalisateur, motion design…) et les offres de sûreté (vidéosurveillance, alarme, contrôle d accès) sont écartées. Cause : « vidéo » / « audiovisuel » seuls laissaient passer technicien sûreté, installateur son-vidéo, support audiovisuel (offres n° 27 à 30). Testé sur les intitulés réels.

## L. Profil créé au premier lancement (2026-12-17) — ajout demandé
- [x] Premier lancement (dossier de données vierge) sans profil repris de l'ancienne version : Mon profil s'ouvre en mode accueil (« Bienvenue dans Search Clients », mêmes champs que Mon profil), nom obligatoire, bouton unique « Créer mon profil », pas de croix ni de fermeture (Échap, clic à côté). Ensuite : fenêtre d'installation de l'extension, comme avant.
- [x] Clé `profil_a_creer` dans la configuration : si Search est quitté avant, l'accueil revient au démarrage suivant ; une autre fenêtre ouverte entre-temps (réglages IA) ramène au profil, saisie conservée.
- [x] Modifiable ensuite dans Mon profil, sans changement.
- [x] Vérifié au pilote sur un dossier vierge : assistant → « Commencer à zéro » → accueil ; Échap sans effet ; sans nom → message ; nom saisi → enregistré, `profil_a_creer: false`, fenêtre Extension.

## M. Installateur personnalisé (2026-12-17)
- [x] Images générées par `cargo run -p search-app --example images_installateur` (tiny-skia + swash, Segoe UI) dans `crates/app/assets/installateur/` : panneau de marque NSIS (164 × 314), en-tête NSIS (150 × 57), bannière et fond MSI (493 × 58, 493 × 312).
- [x] `Packager.toml` : icône de l'installateur, images, compression LZMA, mention « © 2026 Search Clients », description à jour.
- [x] `cargo packager --release` : `target/installateurs/Search_5.1.0_x64-setup.exe` (11,8 Mo) et `Search_5.1.0_x64_fr-FR.msi` (15,8 Mo). Pages d'accueil et « dossier d'installation » vérifiées (capture de la seule fenêtre de l'installateur, fermé sans installer).
- [x] Résidu d'un ancien essai supprimé : clé `HKCU\Software\Search Clients\Search Clients` qui proposait « …\Test Été Search Clients » comme dossier par défaut.
- [ ] Rendu du .msi non regardé à l'écran ; installation complète et désinstallation à faire par l'utilisateur.

## N. Premier lancement : profil seul à l'écran, recherche rapide (2026-12-17)
- [x] Le profil du premier lancement s'affiche seul, en plein écran sur le fond de l'application (ni barre latérale, ni en-tête, ni tableau) ; l'application apparaît après « Créer mon profil ». Vérifié au pilote.
- [x] Recherche de l'ancienne version : ~30 s → 2 s. Mesure : tous les lieux en ≤ 0,13 s sauf le disque externe H: (21 s). Cause : lieux parcourus l'un après l'autre et limite vérifiée seulement entre deux dossiers. Correction : lieux en parallèle (fils séparés, ordre de priorité conservé), une seule lecture par dossier, limite 2 s. Test de priorité ajouté.
- [x] Écran de chargement après « Créer mon profil » (1,6 s) : logo, « Bienvenue, <nom> ! », barre de progression, étapes, fondu ; puis l application et la fenêtre Extension. Vérifié au pilote (captures à 0,25 s, 0,95 s, 2,5 s).
- [x] Installateur habillé blanc + ambre (pages natives) : modèle `app-rust/packaging/nsis/installer.nsi` (copie du modèle cargo-packager 0.11.8 + bloc « Search Clients ») ; textes d accueil, dossier, fin et désinstallation propres à l application ; barre de progression ambre ; « Search Clients 5.1.0 · © 2026 » en pied ; confirmation avant d annuler ; images claires (panneau crème, pastille blanche cerclée d ambre). Le thème sombre a été essayé puis retiré à la demande de l utilisateur.

## O. Mises à jour depuis l'application (2026-12-18) — ajout, demandé par l'utilisateur
- [x] `cargo-packager-updater` 0.2.3 : `crates/app/src/maj.rs` (vérification, téléchargement, signature minisign, installation NSIS passive /P /R avec relance).
- [x] Fenêtre « Mises à jour » (`ui/mise_a_jour.rs`) + bouton dans la barre latérale (icône téléchargement). États : recherche, à jour, nouvelle version avec ses nouveautés, téléchargement avec progression, installation, erreur avec « Réessayer ».
- [x] Clé de signature générée hors du dépôt (`%USERPROFILE%\.search-clients\cle-mise-a-jour.key`) ; clé publique dans `maj.rs`.
- [x] `app-rust/publier.ps1` : tests, installateurs signés, `latest.json`, Release GitHub. Documenté dans `docs/INSTALLATION.md`.

## P. Rangement du projet et écran de lancement (2026-12-18)
- [x] Supprimé `crates/app/examples/spike.rs` (spike jetable de la phase 2, chemin écrit en dur ; reste dans l'historique git).
- [x] `.gitignore` unique à la racine (celui d'`app-rust` fusionné ; ajout de `*.key` pour ne jamais versionner une clé de signature).
- [x] `README.md` à la racine : présentation, structure, commandes, publication.
- [x] Écran de lancement (1,1 s) à chaque ouverture de Search : logo, « Search Clients », barre de progression, « Ouverture de ta base… », « Chargement de tes annonces… », fondu. Même mécanisme que l'écran après la création du profil (`Transition::Profil` / `Transition::Demarrage`). Vérifié au pilote. Ajout (absent de l'ancienne version Python).
- [x] Version 5.1.1 publiée (Release GitHub v5.1.1, `publier.ps1`) ; mise à jour 5.1.0 → 5.1.1 depuis le bouton « Mises à jour » **validée par l'utilisateur** sur son PC (2026-12-18).

## Tableau des annonces en colonnes séparées (2026-12-19, demande utilisateur)
- [x] La colonne « Annonce » est séparée en Publiée · Réseau · Type de vidéo · Lieu · Description · Tarif · Réponses · Suivi · Lien (auteur + ouvrir / fiche / ignorer), d'après la maquette fournie. Aucune information retirée : mode du réseau (« scan ») sous le nom, nom complet et auteur en info-bulle.
- [x] Une couleur par colonne (trait en tête, teinte légère des cellules) : réseau bleu, type vert, lieu orange, description cyan, tarif jaune, réponses violet, suivi gris, lien rose. Titres sans majuscules (choix ADR-007 conservé).
- [x] Colonnes qui rétrécissent ensemble avec la fenêtre (en-tête et lignes alignés) ; Suivi et Réponses gardent leur largeur. Vérifié au pilote à 1240×800 et 1600×900 sur une copie des données ; fmt / clippy / tests OK.

## Interface allégée, même design (2026-12-19, demande utilisateur)
- [x] Texte un cran plus grand partout (+1 px sur toutes les tailles jusqu'à 14 px ; titres inchangés). Gris de texte plus clairs (`MU`, `DISCRET`) pour la lisibilité.
- [x] Icônes +2 px (barre latérale 20 px, actions des lignes plus claires) ; flèches des menus Réseaux / Mots-clés / … : vrai chevron (`dropdown_caret`) au lieu de « ▾ » ; badges à émoticônes (⚡ ⏰ 📝) plus grands.
- [x] Allègement : compteurs à zéro des filtres en discret ; couleurs de séparation du tableau gardées (retirées puis remises à la demande de l'utilisateur) ; description et lieu terminés par « … » au lieu d'être coupés ; la description ne rétrécit plus (elle grandit avec la fenêtre).
- [x] Boutons IA (Corriger / Améliorer / Générer) : icône à côté du texte (elle passait dessous).
- [x] Vérifié au pilote (copie des données, 1240×800) : Annonces, Liens de recherche, Bilan, Fiche client, Mon profil ; fmt / clippy / tests OK.

## Liens de recherche simplifiés (2026-12-19, demande utilisateur : « page incompréhensible »)
- [x] Une phrase d'explication en tête. Les pilules « Ouvrir toutes les recherches de : » (une par site, sur plusieurs lignes) sont remplacées par un menu « Site : tous (N) ▾ » qui filtre la liste, et un bouton « Ouvrir les N recherches » pour le site choisi (même confirmation qu'avant).
- [x] **Ajout signalé** : le filtre de la liste par site (n'existait pas dans la version Python).
- [x] « Vider la liste de recherche » retiré : doublon de « Tout supprimer » sur cet onglet, qui retire maintenant les liens affichés (tous, ou ceux du site choisi). « Rétablir les liens retirés (N) » devient un lien discret.
- [x] Vérifié au pilote (copie des données, 224 liens) : menu, choix d'un site (le menu se ferme), liste filtrée, bouton Ouvrir ; fmt / clippy / tests OK.

## Colonnes « catégories » comme la maquette (2026-12-19, demande utilisateur)
- [x] Annonces et Liens de recherche : titres de colonnes en capitales (petits, appuyés), fond de colonne teinté plus marqué, trait plein de la couleur en tête, séparateurs colorés. Les capitales remplacent ici le choix « sans majuscules » d'ADR-007, à la demande de l'utilisateur (image fournie).
- [x] Liste de recherche : mêmes couleurs que les annonces (réseau bleu, type vert, lieu orange, recherche rose) ; pastille de type verte partout ; nom du réseau en graisse normale ; la croix « retirer » est dans la colonne Recherche (plus de bande noire à droite).
- [x] Vérifié au pilote (copie des données + 3 annonces d'essai envoyées au serveur local de la version de test) ; fmt / clippy / tests OK.

## Fiche : type de message ; Mon profil : réglages par type (2026-12-19, demande utilisateur)
- [x] Fiche client : « ◀ précédente · n / N · suivante ▶ » retiré (demande) ; à la place, menu « Type de message : [type ▾] » (types de Mon profil + celui de l'annonce) qui refait le message proposé avec le modèle, les compétences, projets et liens de ce type. Le type de l'annonce n'est pas modifié. Les flèches ← → du clavier passent toujours d'une annonce à l'autre ; le texte « — passe à la suivante ▶ » après Répondre est retiré.
- [x] Mon profil : « Type de vidéo » tout en haut. Compétences, Mes projets et Mes liens sont propres à chaque type (`moi.competences_types`, `moi.portfolios`, `moi.liens_types`) : modifier un type ne touche pas les autres. Un type jamais réglé reprend les textes généraux existants (`moi.competences`, `moi.projets`, `moi.liens`, conservés tels quels). L'ancien champ « Projets pour ce type » est fusionné dans « Mes projets ».
- [x] Boutons IA retirés de Mon profil (ils restent dans la fiche ; à remettre ailleurs plus tard, `Cible::Modele` gardé). L'IA de la fiche utilise les compétences / projets / liens du type de message choisi.
- [x] `messages::champ_du_type` + test (type propre, type non réglé, type vidé) ; vérifié au pilote sur une copie (changement de type dans la fiche, indépendance des types dans Mon profil, enregistrement : seul `competences_types.Clip` écrit) ; fmt / clippy / tests OK.
- Limite : les outils MCP (Claude Desktop) « modifier le profil » changent les textes généraux, donc seulement les types pas encore réglés à part.

## Version 5.1.2 publiée (2026-12-19, demande utilisateur)
- [x] Version 5.1.2 (Cargo.toml + Packager.toml), commit 67a5969 poussé ; `publier.ps1` : tests, installateurs signés, Release GitHub v5.1.2 « Latest » avec `latest.json` (vérifié : le manifeste annonce 5.1.2).
- [ ] Mise à jour 5.1.1 → 5.1.2 depuis le bouton « Mises à jour » à valider par l'utilisateur sur son PC.

## Boutons IA remis dans Mon profil (2026-12-19, demande utilisateur)
- [x] Corriger / Améliorer / Générer avec l'IA de nouveau sous « Modèle de message » ; l'IA reçoit les compétences, projets et liens du type affiché. Vérifié au pilote ; fmt / clippy / tests OK. Pas encore publié (après 5.1.2).

### Didacticiel, logo de l'extension, Brave, MCP (2026-12-19, demande utilisateur — pas encore publié)
- [x] Didacticiel (`ui/didacticiel.rs`) : 8 cartes (bienvenue, extension, liens de recherche, annonces, répondre, Mon profil, et aussi, c'est parti), la page concernée s'affiche derrière ; ← → Entrée Échap ; « Passer le didacticiel ». Clé `didacticiel_vu`. Nouveaux : après « Créer mon profil », puis l'extension. Anciens utilisateurs : une fois au premier démarrage après la mise à jour. « Revoir le didacticiel » dans Sauvegarde › Outils. Vérifié au pilote (ancien utilisateur, relance sans didacticiel, installation neuve).
- [x] Extension 3.8 : icônes on/off = logo de Search (tuile sombre ; gris = pause). Textes « icône verte » mis à jour.
- [x] Brave : `brave://extensions/` affiché, `chrome://extensions/` passé à brave.exe (Brave ignore « brave:// » reçu en ligne de commande). Test isolé non concluant (onglets illisibles) : **à confirmer par l'utilisateur**.
- [x] MCP : journal de Claude = 32 connexions `npx mcp-remote http://127.0.0.1:8777/mcp`, ECONNREFUSED fatal quand Search était fermé au démarrage de Claude. Désormais toujours le pont `Search.exe --mcp` (lance Search détaché de Claude, sans ses tubes, hors de son job ; trouve le port ; lit le jeton). Ancienne entrée réparée seule au démarrage de Search (`.bak`). Commande Claude Code via le pont. Ports de test partagés (`systeme::ports()`). Vérifié : Search fermé → lancé, 6 outils ; Search reste ouvert après l'arrêt du pont ; déjà ouvert → 0,2 s.
- [x] **Publié en 5.1.3** (2026-12-19) : Release GitHub v5.1.3 (Latest), `latest.json` annonce 5.1.3. À valider chez l'utilisateur : mise à jour 5.1.2 → 5.1.3, didacticiel affiché une fois, bouton Brave, MCP après avoir quitté puis rouvert Claude Desktop.

### 5.1.4 — didacticiel ciblé et versionné, filtre prestataires (2026-12-19, demande utilisateur — pas encore publié)
- [x] Didacticiel refait : 13 étapes, chacune entoure l'élément dont elle parle (voile percé + cadre ambre) sur la bonne page, la carte se place à côté (repères `Racine::repere`). Corrige « parle de la Carte et montre le Bilan ».
- [x] Versionné : chaque étape a `depuis` ; clé `didacticiel_version`. Jamais vu → complet ; après une mise à jour → seulement les étapes plus récentes (« Nouveau dans Search x.y.z ») ; premier lancement → tout. Affiché à nouveau à tous en 5.1.4 (`didacticiel_vu` de 5.1.3 ignorée). Tests : comparaison de versions, étapes jamais plus récentes que l'application.
- [x] Extension / analyse : exclusion `hors_demande` (lexique) — prestataire qui cherche des clients (« Ya pas des clients qui ont besoin de montage ?? ») et autre métier sans mot de fabrication vidéo (« gestionnaire pour ma chaîne YouTube »). Analyse au défilement + enregistrement scan ; un lien ajouté à la main n'est pas concerné. Les 2 annonces déjà en base restent (✕ pour les ignorer).
- [x] Vérifié au pilote : parcours complet, mode nouveautés, relance sans didacticiel. fmt / clippy / tests OK.
- [x] **Publié en 5.1.4** (2026-12-19) : Release v5.1.4 (Latest), `latest.json` = 5.1.4. À valider chez l'utilisateur : mise à jour, didacticiel ciblé affiché une fois.

### 5.1.5 — mises à jour proposées, zone de notification, filtres, fluidité (2026-12-21, demande utilisateur — pas encore publié)
- [x] Nouvelle version : fenêtre « Mettre à jour maintenant / Plus tard » au démarrage (8 s, puis toutes les 6 h), une fois par session, après le didacticiel ; « Plus tard » → pastille bleue sur « Mises à jour ». Vérifié au pilote avec un manifeste local 5.1.6 (jamais publié).
- [x] Offres et publications de plus de 80 jours écartées (analyse + enregistrement d'un scan ; un lien ajouté à la main est gardé ; sans date lue, gardée). Extension : « il y a N mois / ans » lu. Test `publication_de_plus_de_80_jours_ecartee`.
- [x] Prestataires : listes « tags : recherche monteur… », nom de compte « … | Monteur vidéo » / « @…monteur », « Nouveau montage pour… », « Merci pour la confiance », « commissions ouvertes »… Test sur 15 publications réelles ; balayage de la copie de la base : 41 écartées, toutes déjà « Ignoré », aucune « À contacter » ni offre d'emploi.
- [x] Voile blanc : la publication exclue n'est plus estompée (opacité 35 %, parfois sur toute l'offre ouverte), contour rouge pointillé à la place. Extension 3.9 (Search signale l'ancienne 3.8 comme périmée).
- [x] Démarrage de Windows : Search n'a aucune entrée de démarrage ; c'est Claude Desktop qui le lançait par le pont MCP. Le pont lance `--arriere-plan` : ni fenêtre ni icône, arrêt après 180 s sans requête. Vérifié : invisible, serveur joignable, ouvert par l'utilisateur → affiché, une seule instance ; arrêt seul à 180 s (journal).
- [x] Croix = zone de notification, toujours ; « Quitter » de l'icône arrête. Vérifié (WM_CLOSE → cachée, processus vivant ; 2ᵉ lancement → réaffichée).
- [x] Fluidité : écran principal en cache, fond animé dessiné seul par la coquille, rien redessiné fenêtre cachée/réduite, état de l'extension lu sans copier le journal.
- [x] Didacticiel : 2 étapes « 5.1.5 » ciblées (icône Mises à jour, croix de la fenêtre). Vérifié au pilote.
- [ ] À valider par l'utilisateur : extension 3.9 rechargée (plus de voile), mise à jour 5.1.4 → 5.1.5, Claude Desktop au démarrage de Windows (Search invisible).
- [x] **Publié en 5.1.5** (2026-12-21) : commit 9a57c9c poussé, Release v5.1.5 (Latest, signée) avec `latest.json` = 5.1.5, installateurs NSIS et MSI.
