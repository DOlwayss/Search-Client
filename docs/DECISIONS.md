# Décisions d'architecture

## ADR-001 — Application 100 % Rust avec GPUI (au lieu de Tauri + React) — 2026-12-16

**Décision utilisateur** : « Full RUST GPUI ». Elle **remplace la stack imposée par CLAUDE.md** (Tauri 2 + React/TS).

**Conséquences**
- Il n'y a plus de WebView, de HTML, de JS ni de Node. L'interface native est rendue par le GPU (DirectX 11 sous Windows) avec `gpui-kit` 1.0 (GPUI 0.3 de Zed + `gpui-component` de longbridge : Table, Input, Select, Dialog, Popover, Tabs, DatePicker…).
- La génération des messages, aujourd'hui en JS, est portée en Rust et testée avec `cargo test`.
- Le **serveur HTTP local est conservé** (axum + Tokio, dans un thread dédié) pour que l'extension Chrome 3.1 fonctionne sans modification.
- **Packaging** : `cargo-packager` produit l'installateur NSIS et le MSI (WiX). Le Tauri Bundler n'est plus disponible.
- **Intégration Windows** :
  - zone de notification : `tray-icon` ;
  - instance unique : mutex nommé Win32 ;
  - liens : `cx.open_url` (navigateur par défaut) ;
  - presse-papiers : `cx.write_to_clipboard` ;
  - dialogues de fichiers : `cx.prompt_for_paths` / `prompt_for_new_path` ;
  - son : `rodio` (sinusoïde 880 Hz).
- Les « capabilities Tauri » sont sans objet. La sécurité repose sur la validation des entrées, l'écoute sur 127.0.0.1 seulement et l'absence de toute exécution de shell.

**Risques et mesures**
| Risque | Mesure |
|---|---|
| GPUI encore en 0.x, API mouvante | Dépendance unique `gpui-kit = "1"` (1.0.0, publiée sur crates.io), qui fixe une version compatible de GPUI (0.3.0). `Cargo.lock` versionné. L'UI est isolée dans la crate `app` et toute la logique dans `core`, testable sans GPUI. |
| Fonctionnement sous Windows (rendu, DPI, saisie de texte, accents) | **Spike en phase 2** : fenêtre, tableau virtualisé de 300 lignes, champ texte accentué, popover, icône de zone de notification, DPI 150 %. Arrêt et nouveau plan si le spike échoue. |
| Fond animé (flou des halos) | GPUI n'a pas de filtre de flou : on utilise des ombres très floues et des animations (`with_animation`). Le rendu sera proche, pas identique. |
| Accessibilité | gpui-kit 1.0 intègre AccessKit (rôles, noms, états) : à vérifier avec le Narrateur de Windows en phase 5. |
| Taille du binaire (≈ 20–40 Mo, contre ≈ 10 Mo avec Tauri) | Acceptée. `lto` + `strip` en release. |
| Toolchain : GPUI 0.3 exige un Rust récent (`trim_prefix`) | `rust-toolchain.toml` figé sur **1.100.1** (installée à côté de la stable 1.96 de la machine). |
| Compilation de GPUI longue | Workspace avec `core` séparé : les tests métier compilent sans GPUI. |

## ADR-002 — Décisions D1–D6 (recommandations acceptées) — 2026-12-16
- **D1** : les sauvegardes incluent `note`, `rappel` et `contacte_le`. La lecture de l'ancien format reste possible.
- **D1-bis** : on reprend 4 fonctions de l'ancienne interface Tkinter : export CSV (`;`, UTF-8 avec BOM), ajout manuel d'un lien (score 10), changement de statut en lot, « ouvrir toutes les recherches d'un réseau » avec confirmation. La collecte Reddit/Bing/RSS est **abandonnée** : ce code n'est plus utilisé et demande des identifiants.
- **D2** : icône dans la zone de notification (*ajout*). La fenêtre fermée se réduit dans la zone si l'extension est ON depuis moins de 180 s ; l'application quitte après 180 s sans signal. Les liens s'ouvrent dans le **navigateur par défaut**.
- **D3** : option A, on corrige B5 (filtre réseau effectif sur le tableau), B6 (lieu en mot entier, régions actives) et B7 (réglage à 0 respecté, score 0 respecté). On corrige aussi B2, B3, B4 et B9 (sécurité des données). On **conserve** B8 (les types par défaut reviennent), qui n'a pas été tranché.
- **D4** : données et sauvegardes dans `%APPDATA%\SearchClients\`.
- **D5** : « Search Clients », `Search.exe`, identifiant `fr.searchclients.app`, version 5.1.0.
- **D6** : extension 3.1 inchangée.
- **D7** : **pas de Python, même pour les tests** (« Full RUST GPUI »). La parité est établie par lecture ligne à ligne du code Python et par des tests Rust écrits à la main : chaque règle documentée dans AUDIT §5 reçoit des cas de test, dont des cas limites. Pas de générateur Node non plus.

## ADR-003 — Aucune fenêtre console (2026-12-16, exigence utilisateur)
« Le CMD qui se lance ne doit pas être visible ». L'ancienne app passait par `Lancer_Search.bat` et une console Python. La nouvelle : `#![windows_subsystem = "windows"]` inconditionnel (debug compris), aucun `.bat`, journaux en fichier, sous-processus éventuels lancés avec `CREATE_NO_WINDOW`. Vérification ajoutée en phase 5 : aucune console à l'installation, au lancement, au démarrage automatique ni à la désinstallation.

## ADR-004 — Aucun son au lancement (2026-12-16, exigence utilisateur)
« Enlève le son quand il se lance ». Comme dans l'app Python (`interface.html:207`), le bip (880 Hz, 0,18 s, volume 0,08) ne joue que : à l'arrivée de nouvelles annonces **après** le premier chargement de la liste, si `son` n'est pas `false` ; et quand on réactive la cloche. Jamais au démarrage, à l'ouverture de la fenêtre ni à la restauration depuis la zone de notification.

## ADR-005 — Spike GPUI : GO (2026-12-16)
Les 12 points du spike (`crates/app/examples/spike.rs`, supprimé le 2026-12-18 une fois la migration terminée ; il reste dans l historique git) fonctionnaient sous Windows 11 avec gpui-kit 1.0 : fenêtre 1240×800 sombre, onglets, table virtualisée 300 lignes avec un Select qui **reste ouvert** pendant les mises à jour toutes les 2 s, Input/Textarea avec accents et `€`, Popover vers le haut, modale fermée par Échap, DatePicker, presse-papiers, icône de notification (tray-icon 0.28 + muda), bip rodio, pont Tokio → UI (async-channel), halo animé.

Contournements retenus :
- **Masquer la fenêtre** (D2) : GPUI n'offre pas `hide` sous Windows → `on_window_should_close` renvoie `false` puis `ShowWindow(SW_HIDE)` sur le HWND (raw-window-handle + windows-sys).
- **DatePicker** en anglais par défaut → appeler `gpui_kit::component::set_locale("fr")` au démarrage (à vérifier).
- Tests d'interface : la feature `driver` de gpui-kit (debug seulement) pilote la vraie fenêtre sans toucher la souris de l'utilisateur.

Restent à vérifier à la main par l'utilisateur (phase 6) : icône et menu de la zone de notification, son du bip, clavier AZERTY réel (touches mortes, AltGr+E), ouverture du navigateur, molette, affichage à 150 % / 200 %.

## ADR-006 — Installation guidée de l'extension Chrome (2026-12-16, demande utilisateur)
- **Demande** : « faire quelque chose pour qu'on puisse lancer l'extension Chrome et qu'elle se rajoute ».
- **Contrainte** : Chrome interdit à un programme d'ajouter une extension hors Chrome Web Store (protection anti-malware) ; `--load-extension` est ignoré par Google Chrome depuis la version 137 ; la stratégie `ExtensionInstallForcelist` exige une extension publiée (ou un serveur de mise à jour + droits admin).
- **Décision** : fenêtre « Extension du navigateur » (ajout signalé, absent de la version Python). Navigateurs Chromium détectés (Chrome, Brave, Edge — ce PC n'a que Brave et Edge) avec choix ; bouton qui ouvre la page des extensions du navigateur choisi (`chrome://`, `brave://` ou `edge://extensions` ; chemin via la clé App Paths, sans console, adresses limitées à cette page et à http(s)), copie du chemin du dossier `Extension_Navigateur` dans le presse-papiers, affichage du dossier, boutons Facebook / Instagram / X, et état en direct (attente → connectée mais OFF → prête). Ouverte automatiquement après l'assistant de premier lancement, depuis la pastille d'état de l'en-tête et depuis Sauvegarde › Outils.
- **Option future (décision utilisateur)** : publier l'extension sur le Chrome Web Store (compte développeur, 5 $ une fois) → bouton « Ajouter à Chrome » en un clic et mises à jour automatiques.

## ADR-007 — Refonte visuelle « verre fumé » (2026-12-16, demande utilisateur)
- **Demande** : « Revoie l'UI design » avec deux images de référence (tableaux de bord sombres à panneaux de verre) ; gênes citées : tableau difficile à lire, pas « app Windows », fenêtres et menus, trop chargé / néons.
- **Décision** : graphite chaud + lueur orangée diffuse, panneaux translucides (rayon 22 px), accent jaune citron `#E4EC6A`, police Segoe UI Variable (Text / Display), plus de majuscules ni de police « machine à écrire ». Barre d'icônes à gauche (Annonces, Liens de recherche, Activité, Bilan ; Extension et Sauvegarde en bas) à la place des onglets du haut ; en-tête avec extension, son, devise, fond, « Ajouter un lien », Mon profil (initiale) ; panneau d'accueil (bienvenue, 5 indicateurs, extension en direct, rappels du jour) ; tableau à 7 colonnes (réseau en point + nom complet, statut en point + mot) ; menus Réseaux / Mots-clés / Types de vidéo / Régions / Exclusions dans la barre d'outils du tableau.
- **Ajouts signalés** : courbe des annonces par heure sur 24 h et carte « Rappels du jour » (calculées à partir des annonces existantes) ; le panneau d'accueil se masque sous 700 px de hauteur.
- **Inchangé** : toutes les fonctions, textes d'état et règles (matrice de parité).
- Icônes : Lucide (licence ISC, `crates/app/assets/icons/LICENSE-LUCIDE`).

## ADR-008 — Cadre intégré, barre latérale dépliable, palette, remise à zéro (2026-12-16, demande utilisateur)
- **Barre de titre** : la barre Windows est retirée (`appears_transparent`) ; Réduire / Agrandir / Fermer et les zones de déplacement sont dessinés dans l'interface (`ui/cadre.rs`, `WindowControlArea`) : glisser, double-clic, ancrage Snap restent natifs ; Fermer garde la règle « cacher si extension ON ».
- **Barre latérale** : 64 px repliée ; au survol elle se déplie (220 ms, ease-out) au-dessus du contenu et affiche le nom de chaque entrée à côté de l'icône (remplace les info-bulles qui recouvraient les boutons) ; elle se replie quand une fenêtre s'ouvre.
- **Palette** imposée par l'utilisateur : Charcoal `#0C0906` (fond), Smoke Shade `#231A12` (panneaux, fenêtres, menus), Molten Amber `#FFB23F` (accent, chiffres, courbes), Ember Red `#FF5A36` (lueur, alertes, rappels, Relancé, fermeture).
- **Ajout signalé** : « Tout effacer et recommencer à zéro… » (Sauvegarde › Recommencer à zéro), avec confirmation ; copie de sécurité complète `avant_remise_a_zero_*.json` d'abord, puis annonces, suivi, réglages, Mon profil et journal remis à l'origine (`Etat::reinitialiser`, testé).

## ADR-009 — Nouveau logo (2026-12-16, fourni par l'utilisateur)
- Loupe : anneau crème `#F4E7DA` ouvert en bas à droite, manche ambre `#FBA21E` à bout arrondi. Redessiné en vectoriel (fond transparent) à partir de l'image fournie, puis exporté : `assets/search.ico` (16 → 256 px : exécutable, installateur, menu Démarrer, barre des tâches), `on48.png` (zone de notification), `on128.png` (logo de la barre latérale), `on16.png`.
- Les icônes de l'extension (`on*/off*`, verte = ON) ne changent pas : leur couleur indique l'état et les consignes y renvoient.

## ADR-010 — Assistant IA, MCP, photo de profil, fenêtres redimensionnables (2026-12-16, demande utilisateur)
- **Ajouts signalés** (absents de l'app Python) :
  - **Serveur MCP** `POST /mcp` sur le serveur local (JSON-RPC, transport HTTP, réponses JSON) : outils `lire_profil`, `modifier_modele`, `modifier_projets`, `modifier_profil`, `lister_annonces`, `lire_annonce`. Refusé à toute requête portant un en-tête Origin (pages web, extensions). Copie de sécurité `avant_mcp_*.json` avant chaque écriture. Pont stdio `Search.exe --mcp` pour Claude Desktop (relaie vers `/mcp`, lance Search au besoin) ; bouton « Ajouter Search à Claude Desktop » (fusion dans `claude_desktop_config.json`, `.bak` avant) et commande Claude Code copiable.
  - **Boutons IA** « Corriger l'orthographe », « Améliorer », « Générer avec l'IA » (+ « Annuler ») sous le modèle de message (Mon profil) et sous le message proposé (fiche). Appel direct à l'API Anthropic (`claude-opus-5-5`, effort `low` pour corriger, `medium` sinon, repli serveur `fallbacks: "default"`), **seul accès Internet de l'app**, uniquement à l'appui d'un bouton, HTTPS vers `api.anthropic.com` uniquement. Clé API chiffrée DPAPI dans `ia.json` (hors réglages et sauvegardes), ou `ANTHROPIC_API_KEY`. Usage facturé par Anthropic à l'utilisateur.
  - **Photo de profil** : image contrôlée (signature PNG/JPEG/WebP/GIF/BMP, 15 Mo max) copiée dans `photos/`, nom dans `moi.photo`, **enregistrée dès qu'elle est choisie ou retirée** (sans attendre « Enregistrer ») ; affichée dans l'en-tête et Mon profil ; la photo n'est pas incluse dans les sauvegardes JSON.
  - **Fenêtres** : croix de fermeture, poignée de redimensionnement (taille gardée jusqu'à la fermeture de l'app) ; Mon profil fermé (croix, clic à côté, Échap, autre fenêtre) **garde le brouillon** jusqu'à la fermeture de l'application ; « Annuler mes modifications » l'oublie. Remplace la confirmation « Fermer sans enregistrer ? ».
  - **Barre latérale** : bouton « Garder la barre ouverte » / « Replier la barre » en plus du survol.
- **Révision (2026-12-16, demande utilisateur « il faut que ça fasse pareil » que ses autres serveurs MCP)** : `/mcp` exige `Authorization: Bearer <jeton>` (jeton de 32 octets aléatoires, `mcp_jeton.txt` du dossier des données, comparé en temps constant ; 401 sinon ; échec fermé si le jeton ne peut être créé). Le bouton « Ajouter Search à Claude Desktop » écrit le même format que les autres serveurs HTTP de l'utilisateur : `npx -y mcp-remote http://127.0.0.1:<port>/mcp --header "Authorization: Bearer <jeton>"`. Si Node.js est absent, il écrit `Search.exe --mcp` (le pont lit le jeton lui-même). La commande Claude Code copiée inclut l'en-tête. Vérifié en vrai avec mcp-remote 0.18.3 sur une copie des données.
- **Révision (2026-12-19, signalement « ça ne marche pas même après avoir arrêté Claude »)** : le format `npx mcp-remote` figeait l'adresse ; si Search était fermé au démarrage de Claude, la connexion échouait pour de bon (journal : ECONNREFUSED 127.0.0.1:8777, « Fatal error »). Le bouton et la commande Claude Code écrivent désormais toujours le pont `Search.exe --mcp` (lance Search au besoin, détaché de Claude, trouve son port, lit le jeton : le jeton n'est plus dans la configuration de Claude). Au démarrage, Search remplace une ancienne entrée `search-clients` npx ou un exécutable disparu (copie `.bak`) ; il n'ajoute jamais l'entrée de lui-même.
- **Révision (2026-12-16, choix utilisateur « Via Claude Code »)** : les boutons IA passent par **Claude Code** installé sur le PC (`claude.exe` du PATH ou `~\.local\bin`), avec l'abonnement Claude de l'utilisateur, quand aucune clé API n'est enregistrée. Appel `claude -p --output-format json --tools "" --strict-mcp-config --no-session-persistence --system-prompt <consignes>`, demande sur l'entrée standard, dossier de travail vide (`%TEMP%\SearchClients-claude`, aucun CLAUDE.md), `CREATE_NO_WINDOW` (aucune console), arrêt après 4 min. La clé API reste prioritaire si l'utilisateur en enregistre une. Vérifié par un appel réel (« Corriger », 7 s, variables `{…}` gardées).
- **Révision (2026-12-16, demande utilisateur « il faut que ça enlève les (tarifs) »)** : consigne explicite (aucune note à compléter à la main) + nettoyage du résultat (`ia::nettoyer`) : retire `[…]`, les parenthèses de note (« tarif », « prix », « lien », « date », « à préciser »…, vides ou « … »), `XXX`, les variables inconnues (toutes dans un message prêt à envoyer), et les lignes d'étiquette restées vides (« Tarifs : »). Les parenthèses normales (« (préparatifs, cérémonie, soirée…) ») sont gardées.
- **Révision suivante (2026-12-16, précision utilisateur « il peut faire les tarifs comme c'était, juste il enlève le texte entre parenthèses »)** : le nettoyage précédent est remplacé. `ia::nettoyer` retire uniquement le texte entre parenthèses (et les parenthèses, imbrications comprises ; une parenthèse jamais fermée laisse la ligne intacte), puis les espaces en trop et les lignes devenues vides. Tarifs, `{variables}`, crochets : inchangés. Consigne : « N'écris aucun texte entre parenthèses ».
- **Révision (2026-12-17, « quand on clique sur Générer ça ne parle plus des tarifs »)** : « Générer » (Mon profil) suit le plan du modèle par défaut du type, donné en référence, avec `{competences}`, `{projets}`, `{liens}`, `{tarif}` chacun sur sa ligne et la proposition de devis / tarifs. « Générer » (fiche) reçoit les tarifs / budgets repérés dans l'annonce, doit montrer qu'ils sont notés et proposer un devis ou les tarifs, sans inventer de montant. Vérifié par deux appels réels.

## ADR-011 — Vider pour de bon, liste de recherche modifiable, ménage du projet (2026-12-17, demande utilisateur)
- **« Vider la liste des annonces »** : les adresses vidées sont retenues (table `ecartees`) ; renvoyées par l'extension (`mode: scan`), elles sont ignorées. Une annonce ajoutée à la main est toujours acceptée. L'activité (journal) et les compteurs de l'extension sont remis à zéro ; la courbe 24 h, calculée sur les annonces, se vide d'elle-même. « Recommencer à zéro » oublie aussi les annonces vidées. **Écart Python signalé** : l'app Python laissait revenir les annonces vidées.
- **Liste de recherche** (ajout) : ✕ « Retirer ce lien », « Vider la liste de recherche » (avec confirmation), « Rétablir les liens retirés (n) ». Mémorisé dans le réglage `liens_retires` (liste d'URL) ; une nouvelle combinaison type × lieu × réseau apparaît normalement.
- **Ménage** : l'ancienne application Python (`Search_Clients_V1.py`, `veille_clients.py`, `interface.html`, `__pycache__`, `.bat`, `LISEZ_MOI.txt`, ancien `veille.db` / `config_v1.json` / `Sauvegardes` de la racine) est retirée du projet et archivée dans `D:\DODODEV\Search\Search_V2.13\ancienne_version_python.zip` (décision utilisateur, la parité étant validée par l'usage). Dossiers de compilation inutiles `target-ui` et `target-core` (6 Go) supprimés. Réorganisation des dossiers : non faite (choix utilisateur).
- **Versions de test** (`--features driver`) : verrou d'instance et ports à part (`18900..=18909`), pour tourner à côté de la vraie application.

## ADR-012 — Carte des commerces et sites d'emploi (2026-12-17, demande utilisateur) — AJOUT

**Contexte** : l'utilisateur veut une carte « comme Google Maps » avec tous les commerces autour de lui, une fiche avec téléphone / email / réseaux, une zone définie dans Mon profil (ville, code postal, rayon) ou par « Cibler », et l'extension sur LinkedIn, Indeed, HelloWork, France Travail, Welcome to the Jungle. N'existait pas dans l'app Python.

**Décisions (choix utilisateur)** :
- **Données OpenStreetMap** (pas Google : recopier Google Maps est interdit par ses conditions ; Google Places demande une clé payante). Tuiles `tile.openstreetmap.org`, géocodage Nominatim (1 requête/s), commerces Overpass (`overpass-api.de`, secours `overpass.private.coffee`). Agent HTTP identifié, mention « © les contributeurs d'OpenStreetMap » sur la carte.
- **Robustesse** : les Overpass publics saturent souvent (constaté le 2026-12-17 : 502 « at capacity », miroirs en panne renvoyant une page HTML avec un statut 200). Nouvelles tentatives 0/5/15/30 s, page non JSON = échec, liste mise en cache 7 jours (`%LOCALAPPDATA%\SearchClients\commerces`), ancienne liste montrée si les serveurs restent indisponibles. « Relancer la recherche » ignore le cache. Tuiles en cache 30 jours (`…\tuiles`).
- **Rayon** 1 à 50 km, 4 000 commerces au plus (message quand la limite est atteinte).
- **Contacts** : ceux d'OpenStreetMap, complétés à l'ouverture de la fiche par la lecture de la page d'accueil du site du commerce et de sa page « contact » (10 s, 2 Mo max, http(s) seulement) ; adresses d'exemple des modèles de site ignorées.
- **Cibler** : service de localisation Windows (WinRT `Geolocator`, crate `windows` 0.62) ; refus → message expliquant le réglage Windows, recherche précédente gardée.
- **Sécurité** : seuls les liens http(s) s'ouvrent (site, réseaux, OpenStreetMap) ; téléphone et email ont un bouton « Copier » (pas d'ouverture `tel:` / `mailto:`, règle CLAUDE.md).
- **Extension 3.2** : par site, offres repérées par la forme de leur lien (`/jobs/view/…`, `viewjob?jk=…`, `/emplois/….html`, `/offres/recherche/detail/…`, `/companies/…/jobs/…`), carte = plus grand bloc autour du lien sans autre offre, description complète de l'offre ouverte, lien ramené à une forme unique (pas de doublon carte / détail). Publications LinkedIn comme sur Facebook. Les 4 nouvelles sources (Indeed, HelloWork, France Travail, Welcome to the Jungle) rejoignent les réseaux connus (activées automatiquement chez les utilisateurs existants) et l'onglet Liens de recherche (+5 liens, dont « LinkedIn – offres d'emploi »).

**Limites connues** : sélecteurs des 5 sites non testés connecté (à valider sur les vrais sites) ; « Cibler » non essayé ici pour ne pas déclencher la demande d'autorisation Windows ; données OpenStreetMap incomplètes selon les commerces.
- **Révision Carte (2026-12-17, demandes utilisateur « garde juste les commerces, les routes, les bâtiments, les terrains », « Carte dessinée par Search », « plus épurée », « marqueurs », « favoris dans les annonces »)** :
  - **Fond dessiné par Search** à partir des tuiles vectorielles OpenFreeMap (données OpenStreetMap, schéma OpenMapTiles, gratuites, sans clé) : seuls terrains (parcs, bois, prés, terrains de sport), eau, bâtiments et routes sont gardés ; aucun nom, icône ni arrêt. Lecteur de tuiles maison (`core/src/fond_carte.rs`, sans dépendance). Épuré : bâtiments à partir du zoom 15, petites rues à partir de 13, dessertes à partir de 15 ; au-delà du zoom 14, la tuile 14 est agrandie. Cache disque 30 jours (`%LOCALAPPDATA%\SearchClients\fond`). Attribution « © OpenFreeMap © OpenMapTiles © les contributeurs d'OpenStreetMap ».
  - **Marqueurs** en forme d'épingle, couleur de la catégorie ; les commerces proches sont **regroupés en bulles** avec leur nombre (cases de 46 px) jusqu'au zoom 17 ; clic sur une bulle = zoom ×4 dessus ; clic sur un marqueur = fiche. Le clic est reconnu par calcul (appui et relâché à moins de 5 px), ce qui corrige « on ne peut pas cliquer sur les commerces ».
  - **Favoris (ajout)** : bouton « Mettre en favori » dans la fiche ; le commerce devient une annonce du réseau **« Carte »** (adresse `https://www.openstreetmap.org/node/…`, texte = activité, adresse, téléphone, email, site, horaires, réseaux), jamais exclue par les mots-clés. « Retirer des favoris » la supprime de la liste. « Carte » est un nouveau réseau du filtre Réseaux (coché par défaut).

## ADR-011 — Cycle de vie révisé, mises à jour proposées (2026-12-21, demande utilisateur)
- **Fermer = zone de notification** : la croix cache toujours Search ; « Quitter » (menu de l'icône) l'arrête. Remplace D2 (quitter si l'extension n'est pas ON) et l'arrêt après 180 s d'une fenêtre fermée.
- **Pas de lancement visible au démarrage de Windows** : Search ne s'inscrit dans aucun démarrage automatique ; c'est Claude Desktop (démarré avec Windows) qui le lançait via le pont MCP. Le pont lance maintenant `Search.exe --arriere-plan` : ni fenêtre ni icône, arrêt après 180 s sans requête MCP ni extension ; un lancement par l'utilisateur l'affiche et en fait une instance ordinaire.
- **Mises à jour** : recherche 8 s après l'ouverture puis toutes les 6 h ; fenêtre « Mettre à jour maintenant / Plus tard » une fois par session (attend que le didacticiel ou une autre fenêtre soit fermé) ; pastille bleue sur « Mises à jour » tant que la version n'est pas installée.
- **Fluidité** : l'écran principal est une vue GPUI en cache (`AnyView::cached`) ; le fond animé est dessiné par la coquille, seule redessinée à 10 images/s, et pas du tout fenêtre cachée ou réduite.
