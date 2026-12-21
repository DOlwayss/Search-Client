# SPEC FONCTIONNELLE — Search Clients (100 % Rust · GPUI)

> Phase 1. Elle s'appuie sur `docs/AUDIT.md`. Les références `§x.y` renvoient aux sections de l'audit.
> Statut : **validée le 2026-12-16** (D1–D7 tranchées, stack « Full Rust GPUI », voir `docs/DECISIONS.md`).

---

## 1. Objectif

Remplacer l'application Python, lancée par `.bat` et affichée dans une fenêtre Chrome `--app`, par une **application Windows native installable, 100 % Rust** : interface GPUI (rendu GPU DirectX), cœur et serveur local en Rust (Tokio, axum, rusqlite).

Elle doit offrir **100 % des fonctionnalités** de la v5.0, sans changer le fonctionnement de l'**extension Chrome 3.1**. Les données existantes (`veille.db`, `config_v1.json`, `Sauvegardes/`) doivent être reprises automatiquement, après une copie de sécurité.

## 2. Identité de l'application (proposition, voir D5)

| Élément | Valeur proposée |
|---|---|
| Nom produit | **Search Clients** |
| Exécutable | `Search.exe` (même nom que l'exe PyInstaller actuel) |
| Identifiant | `fr.searchclients.app` (à confirmer) |
| Version | **5.1.0** (successeur de la 5.0, versionnage sémantique). `/api/version` renvoie `{"v":"5.1.0","app":"Search_Clients"}` |
| Titre de fenêtre | `Search_Clients` (et `(n) Search_Clients` quand il y a des nouveautés) |

## 3. Exigences non fonctionnelles

- **Démarrage** : fenêtre affichée en moins de 1 s. Installateur d'environ 15–25 Mo (GPUI est plus lourd que Tauri, ADR-001).
- **Installation sans droits administrateur** : NSIS `currentUser`, dans `%LOCALAPPDATA%\Programs\Search Clients`. Un MSI est aussi produit.
- **Aucun runtime externe** : ni WebView2, ni Python, ni Node. Configuration requise : Windows 10 1809+ x64, carte graphique compatible DirectX 11 (repli logiciel WARP).
- **Données** :
  - `%APPDATA%\SearchClients\` contient `config_v1.json`, `veille.db` et `Sauvegardes\` (voir D4) ;
  - les journaux vont dans `%LOCALAPPDATA%\SearchClients\logs\` (rotation quotidienne, 14 fichiers conservés) ;
  - rien n'est jamais écrit dans le dossier d'installation.
- **Chemins** : `PathBuf` partout. Tests avec espaces et accents (`C:\Users\Élodie\…`, dossier d'installation « Search Clients é »).
- **Robustesse** :
  - écritures atomiques (fichier temporaire puis renommage) et `.bak` pour la config ;
  - une config illisible est mise de côté en `.corrupt-<date>`, jamais écrasée sans prévenir ;
  - SQLite en WAL avec `busy_timeout` ;
  - aucun `unwrap()`/`expect()` hors tests ;
  - erreurs typées avec `thiserror` ;
  - journalisation avec `tracing`.
- **Interface** :
  - aucun appel bloquant : tout le travail lourd est async ou passe par `spawn_blocking` ;
  - chaque vue gère les états chargement / erreur / vide / succès ;
  - indication visible quand le serveur local est indisponible ;
  - DPI élevé correctement géré.
- **Sécurité** :
  - seules les URL `http(s)` peuvent être ouvertes (validées avant `open_url`) ; dialogues natifs ; révélation du dossier de sauvegardes uniquement ;
  - aucun shell ;
  - toutes les entrées sont validées, qu'elles viennent de l'interface ou du serveur HTTP ;
  - corps HTTP limité à 1 Mo.

## 4. Architecture fonctionnelle

```
Search.exe (un seul processus)
 ├─ Interface GPUI (thread principal) ── appels au cœur + canal d'événements ──┐
 ├─ Serveur HTTP local axum 127.0.0.1:8777..8789 (pour l'extension) ───┤
 └─ Cœur Rust : moteur d'analyse, SQLite (rusqlite), config, sauvegardes ┘
```

- L'**interface** n'utilise **pas** HTTP. Elle appelle directement les services du cœur, sur l'exécuteur d'arrière-plan de GPUI, et reçoit par un canal `async-channel` des événements (`DataChanged {n,j}`, `ExtStatus`) qui remplacent le SSE et le polling de 2 s. Le serveur axum tourne sur un runtime Tokio dans un thread dédié.
- Le **serveur HTTP** ne sert que l'extension. Il expose exactement le contrat de §4 de l'audit :
  - `GET /api/version`, `POST /api/analyser`, `POST /api/ajouter`, `POST /api/extping`, `OPTIONS` ;
  - les mêmes contrôles Host/Origin, CORS et PNA ;
  - une lecture du corps JSON qui ne tient pas compte du Content-Type.
- **Compatibilité** : les autres routes `/api/*` de l'interface Python ne sont pas exposées. Seule exception : `GET /api/version`, gardée pour la détection d'instance.

## 5. Spécification par module

### M1 — Cycle de vie et instance unique
1. **Instance unique** (mutex nommé Win32 `Local\SearchClients` ; le 2ᵉ lancement envoie `POST /api/afficher` (sans Origin, Host local) à l'instance existante, puis quitte — *route interne ajoutée*) : un 2ᵉ lancement met la fenêtre existante au premier plan.
2. **Port d'écoute** : premier port libre entre 8777 et 8789, sans `SO_REUSEADDR`.
   - Si une **instance Python** répond sur l'un de ces ports (`{"v":"5.0"}` sans champ `app`), une bannière demande de la fermer : sinon l'extension enverrait les annonces dans l'ancienne base.
   - Si aucun port n'est libre : écran d'erreur explicite.
3. **Fermeture de la fenêtre (D2, révisée le 2026-12-21 à la demande de l'utilisateur)** : la croix cache **toujours** Search dans la **zone de notification** ; seul « Quitter » du menu de l'icône l'arrête (l'arrêt après 180 s sans signal est retiré pour une fenêtre ouverte par l'utilisateur).
   - Lancé par le pont MCP (Claude, souvent au démarrage de Windows) : `--arriere-plan`, ni fenêtre ni icône ; arrêt après 180 s sans requête MCP ni extension. Ouvert ensuite par l'utilisateur : instance ordinaire. Search ne s'inscrit dans aucun démarrage automatique de Windows.
   - Le menu de l'icône propose « Ouvrir Search » et « Quitter ».
   - *Ajout* : l'icône dans la zone de notification remplace le processus invisible actuel.
4. **Ouverture des liens externes** (annonce, profil, liens de recherche) dans le **navigateur par défaut** du système (`cx.open_url`, URL http(s) seulement). C'est là que l'utilisateur est connecté à FB/IG/X.

### M2 — Configuration
1. Le modèle `Config` reprend toutes les clés de §6.2, plus `extra: Map<String, Value>` pour conserver les clés inconnues.
2. **Valeurs par défaut** : reprises **à l'identique** de `DEFAUT` (régions, villes, 20 types, `types_mots` complets, mots, exclusions, `moi`).
3. **`completer()` porté fidèlement** :
   - ajoute les clés, les réseaux et les types manquants ;
   - fusionne `mots_v` et `types_mots_v` ;
   - applique les règles forcées Gaming / Film / Clip.
   - Bug B8 (types par défaut supprimés qui réapparaissent) : **conservé** (parité).
4. **Mise à jour** : par patch partiel validé (`update_config(patch)`), plutôt que l'envoi de la config entière. Chaque modification recalcule la signature, `cfgv` et les règles compilées, puis émet `DataChanged`.
5. **Écriture** : UTF-8 sans BOM, indentation 2, `ensure_ascii=False`, écriture atomique, `.bak`.
6. **Lecture** : tolère le BOM et les fins de ligne CRLF.

### M3 — Moteur d'analyse (parité bit à bit)
Fonctions pures, avec tests écrits à la main à partir du code Python (D7 : pas de Python) :
- `normaliser` (§5.1) ;
- `evaluer` (§5.2) ;
- `analyser` (§5.3) ;
- `regles` et type (§5.4) ;
- `extraire_tarifs` (§5.5, y compris le contexte, la conversion et l'**arrondi bancaire**) ;
- `resumer` (§5.6) ;
- `nettoyer_url` (§5.7) ;
- `generer_liens` (§5.12).

Les regex avec lookarounds passent par `fancy-regex`, compilé une fois par signature de config.

Le comportement reproduit **exactement** Python, sauf les corrections validées (D3 option A) : B5 (filtre réseau appliqué au tableau), B6 (lieu en mot entier, sur les régions actives), B7 (0 respecté). Chaque correction a son test dédié et est signalée dans la matrice.

Plus aucune mutation d'état global : les listes dérivées vivent dans une structure `Rules` immuable, partagée en `Arc`.

### M4 — Base de données
1. **Même fichier, même schéma**. Les migrations idempotentes de §6.1 sont rejouées à l'identique, puis `user_version = 2`, qui marque seulement le passage à la version Rust, sans changer de schéma.
2. **Connexion** : une seule, protégée par un `Mutex`, utilisée via `spawn_blocking`. Mode WAL, `busy_timeout = 5000`.
3. **Formats** :
   - dates en heure locale naïve `YYYY-MM-DD HH:MM` (chrono `Local`) ;
   - rappel au format `YYYY-MM-DD` ;
   - à la lecture, `NULL` et `''` sont traités de la même façon.

### M5 — Ingestion (extension)
- **`/api/analyser`**, **`/api/ajouter`** et **`/api/extping`** : mêmes règles que §5.3 et §5.8.
- `ajouter` respecte les cas suivants :
  - contrôle d'exclusion aussi en mode manuel ;
  - auteur, profil et `date_pub` remplis seulement s'ils sont vides ;
  - `reponses` mis à jour.
- **Journal ACTIVITE** : 80 dernières entrées en mémoire (comme en Python).
- **Statistiques de l'extension (`EXT`)** :
  - champs : analysées, pertinentes, exclues, envoyées, ping, page, vus, actif, v ;
  - envoyées à l'interface par l'événement `ExtStatus`.

### M6 — Liste des annonces, suivi, fiche
1. **`list_prospects({ignorees})`** :
   - même requête et même tri que §5.9, avec `LIMIT 300` avant le filtrage ;
   - même filtre de visibilité ;
   - mêmes champs calculés (type, tarifs, lieu, résumé, publie, rappel_du, deja, saisir) ;
   - cache par id, vidé quand la config change.
2. **`get_fiche(id)`** : un id invalide renvoie une erreur typée, plus de 500.
3. **`update_suivi({id, statut?, rappel?, note?})`** : règles de §5.10 (Contacté ou Relancé fixent `contacte_le` et le rappel à J+`relance_jours` ; les autres statuts effacent le rappel ; note limitée à 2000 caractères). La commande `/api/statut` disparaît : c'était un alias de celle-ci.
4. **Bilan** : `get_bilan()`, voir §5.11.
5. **Liens de recherche** : `get_liens()`, voir §5.12.
6. **`vider_annonces()`** : crée **automatiquement une sauvegarde avant de vider**. *Correctif B4, à signaler.*

### M7 — Sauvegardes
1. **Création** : `save_backup({annonces})` produit `Search_YYYY-MM-DD_HHhMMmSS.json`, au même format (§5.13), avec `version` = 5.1.0.
   - **(D1 validée)** Ajout de `note`, `rappel` et `contacte_le` aux annonces (correctif B1). Le format reste compatible avec l'ancien.
2. **Liste** : `list_backups()` renvoie les 40 sauvegardes les plus récentes.
3. **Restauration** : `restore_backup({nom})`, ou `import_backup({chemin})` via une boîte de dialogue de fichier.
   - Vérifications : `app == "Search_Clients"` et la config est un objet.
   - Ensuite :
     1. application de `completer` ;
     2. création de `avant_restauration_*.json` ;
     3. remplacement de la config et insertion des annonces en `INSERT OR IGNORE` (avec le suivi s'il est présent), **dans une seule transaction**.
   - Le remplacement de la config n'est validé qu'une fois la transaction réussie (correctif B3).
   - Accepte les fichiers créés par Python 5.0.
4. **Export** : `export_backup({annonces})` ouvre une boîte « Enregistrer sous » et propose `Search_sauvegarde_YYYY-MM-DD_HHhMM.json`.
5. **Dossier** : `open_backup_dir()` l'ouvre dans l'Explorateur.
6. **Noms de fichiers** : même validation qu'en Python, étendue aux caractères Unicode, mais toujours sans `..`, `/`, `\` ni `:`.

### M8 — Migration des données Python (premier lancement)
1. **Déclenchement** : si `%APPDATA%\SearchClients\` est vide, la migration démarre.
2. **Recherche de l'ancien dossier** : un dossier contenant `veille.db` ou `config_v1.json`, ainsi que `Search_Clients_V1.py` ou `Search.exe`. Lieux examinés, dans l'ordre :
   - dossier de l'exe ;
   - Bureau, Documents, Téléchargements ;
   - racine des lecteurs, profondeur 3.

   Si rien n'est trouvé, un **assistant** propose de choisir le dossier, de « Commencer à zéro » ou d'« Importer une sauvegarde .json ».
3. **Sauvegarde préalable** : `PRAGMA integrity_check`, puis copie de `veille.db`, `config_v1.json` et `Sauvegardes\*` vers `Sauvegardes\avant_migration_<date>\`. Les fichiers d'origine ne sont **jamais** déplacés ni supprimés.
4. **Reprise** : copie de la base, application des migrations M4, lecture tolérante de la config puis `completer`.
5. **Rapport** affiché à l'utilisateur : nombre d'annonces, de sauvegardes et de clés reprises.

### M9 — Interface GPUI (+ gpui-component), reproduction fidèle de §7
- **Structure** :
  - 4 onglets ;
  - en-tête avec la pastille de l'extension (5 états), le son, la devise, le fond et Mon profil ;
  - 5 indicateurs ;
  - 9 filtres avec compteurs ;
  - tableau à 9 colonnes avec tous les badges et états de ligne ;
  - 5 menus de configuration en bas et le bouton Sauvegarde.
- **Fenêtres secondaires** : Fiche (navigation ◀ ▶ et touches ← →, ⚡ Répondre, copier, ouvrir), Mon profil (avec les modèles et le portfolio par type), Sauvegarde.
- **Modèles de message** : moteur `messageType()` porté **en Rust, dans `core/messages.rs`**, à l'identique (familles, variables, priorités, nettoyage), avec des tests `cargo test`.
- **Temps réel** :
  - événements du canal interne à la place du SSE ;
  - nouveau rendu toutes les 60 s pour les « il y a… » ;
  - détection des nouvelles annonces : bip 880 Hz, 0,18 s, volume 0,08 (`rodio`), compteur `(n)` dans le titre, flash de 5 s ;
  - une liste de choix de statut ouverte ne se referme pas lors d'un rafraîchissement : l'état des menus est porté par des entités GPUI persistantes, et le modèle de données est mis à jour sans recréer les vues.
- **Préférences** `son`, `fond` et `devise` : enregistrées dans la config, comme aujourd'hui.
- **Apparence** : thème sombre actuel conservé (palette, Segoe UI Variable et Cascadia Mono, fond animé approché avec des ombres floues et `with_animation`), réglage « animations » de Windows respecté, focus visible, navigation au clavier. Accessibilité via AccessKit (gpui-kit).
- **Confirmations** : les `confirm()` deviennent des `Dialog` gpui-component. Mêmes textes, même comportement.
- **Ajouts à signaler (petits, liés à l'UX)** :
  - bandeau « serveur local indisponible » ;
  - « ✓ Copié » revient à son libellé après 2 s ;
  - avertissement si Mon profil est fermé avec des modifications non enregistrées ;
  - la note est enregistrée aussi à la fermeture de la fiche.

  Ils sont listés pour validation et peuvent être retirés.

### M10 — Extension Chrome
- **v3.1 conservée telle quelle.** Elle continue de fonctionner sans aucune modification.
- (D6 validée) Aucune modification de l'extension.
- L'installateur copie le dossier `Extension_Navigateur` dans le dossier de l'application, et l'interface propose « Ouvrir le dossier de l'extension » pour le chargement en mode développeur.

### M11 — Fonctions de l'ancienne application Tkinter (D1-bis validée : 4 reprises, collecte abandonnée)
Elles sont hors du flux V1, mais restent accessibles en lançant `veille_clients.py`. Il faut décider de leur sort :
- export CSV ;
- ajout manuel d'un lien ;
- changement de statut en lot ;
- « ouvrir toutes les recherches d'un réseau » ;
- collecte Reddit / Bing / RSS.

## 6. Matrice de parité

Statuts : ⬜ à faire · 🟨 en cours · ✅ migré · ❓ décision attendue.

| # | Fonctionnalité | Source Python | Équivalent Rust (crate/module) | Statut | Testé |
|---|---|---|---|---|---|
| P01 | Serveur local 127.0.0.1, ports 8777–8789 | V1 `lancer` | `server/src/lib.rs` (axum, `demarrer`) | ✅ | ✅ |
| P02 | Instance unique (rouvre la fenêtre) | V1 `lancer` /api/version | `server` `DejaLance` + `demander_affichage` + `app/coquille.rs` (mutex `Local\SearchClients`) | ✅ | ✅ 2e lancement : fenêtre cachée réaffichée, 2e processus fermé en 135 ms |
| P03 | Ouverture de la fenêtre 1240×800 | V1 `ouvrir` | `app/coquille.rs` (1240×800, min 900×560) | ✅ | ✅ capture |
| P04 | Reste actif fenêtre fermée (**révisé 2026-12-21** : toujours caché dans la zone de notification ; arrêt après 180 s seulement en arrière-plan) | V1 `veille` | `app/coquille.rs`, `core` `Activite::inactive` (+ MCP) | ✅ | ✅ pilote : croix → cachée, processus vivant, 2ᵉ lancement → réaffichée ; `--arriere-plan` → invisible puis arrêt |
| P05 | Contrôle Host/Origin, CORS, PNA, OPTIONS 204 | V1 `H.autorise` | `server/src/lib.rs` `garde` (+ limite 1 Mo) | ✅ | ✅ |
| P06 | Journal d'erreurs | V1 `search_log.txt` | `app/journaux.rs` (`tracing-appender`, 14 jours, `%LOCALAPPDATA%\SearchClients\logs`) | ✅ | ✅ fichier lu |
| P07 | `GET /api/version` | V1 | `server/src/lib.rs` | ✅ | ✅ |
| P08 | `POST /api/analyser` (score, type, tarif, cfgv, journal) | V1 `analyser` | `core/services/ingest.rs` `analyser` + route | ✅ | ✅ 2 tests |
| P09 | `POST /api/ajouter` (dédoublonnage, exclusion, mise à jour partielle) | V1 `ajouter`, core `inserer` | `core/services/ingest.rs` `ajouter` + route | ✅ | ✅ 3 tests |
| P10 | `POST /api/extping` et statistiques `EXT` | V1 | `core/services/ingest.rs` `extping`, `Activite` + route | ✅ | ✅ 1 test |
| P11 | `cfgv` qui change quand la config change | V1 `_sig_conf` | `core/engine/rules.rs` (FNV-1a de la signature) | ✅ | ✅ |
| P12 | `normaliser` | core | `core/engine/text.rs` | ✅ | ✅ 6 tests |
| P13 | Score `evaluer` (listes MOTS_*, seuil 3) | core `evaluer`, V1 `cfg_collecte` | `core/engine/score.rs` + `Regles` | ✅ (lieu en mot entier, B6) | ✅ 4 tests |
| P14 | Détection du type (`_type_n`) | V1 `regles` | `core/engine/rules.rs` | ✅ | ✅ 2 tests |
| P15 | Exclusions (mot entier + s/x) | V1 `regles` | `core/engine/rules.rs` | ✅ | ✅ 2 tests |
| P16 | Mots-clés prioritaires (préfixe) | V1 `regles` | `core/engine/rules.rs` | ✅ | ✅ |
| P17 | Détection du lieu | V1 `regles` | `core/engine/rules.rs` | ✅ B6 corrigé (mot entier, régions actives) | ✅ 2 tests |
| P18 | Extraction des tarifs, contexte et conversion €/$ | core `extraire_tarifs` | `core/engine/tarifs.rs` (fancy-regex, arrondi bancaire) | ✅ (B15 conservé) | ✅ 12 tests |
| P19 | Résumé en 140 caractères | core `resumer` | `core/engine/resume.rs` | ✅ | ✅ 6 tests |
| P20 | Nettoyage d'URL et nom du réseau | V1 `nettoyer_url`, `NOMS` | `core/engine/url.rs` | ✅ | ✅ 7 tests |
| P21 | Liens de recherche (9 modèles × types × villes) | core `generer_liens`, V1 `tableau` | `core/engine/links.rs` (`generer_liens`, `tableau`) | ✅ | ✅ 3 tests |
| P22 | Schéma SQLite et migrations idempotentes | core `ouvrir_base` | `core/services/db.rs` | ✅ | ✅ 6 tests (dont vraie base sur copie) |
| P23 | Liste des annonces (tri, limite 300, visibilité, champs calculés, cache) | V1 `prospects` | `core/services/prospects.rs` + `Etat::prospects` (B5, B6, B7) | ✅ | ✅ |
| P24 | Filtre réseau `actif()` | V1 `actif` | `core/engine/rules.rs` | ✅ B5 corrigé | ✅ |
| P25 | Vue Ignorées | V1 `?ignorees=1` | `Etat::prospects(true)` | ✅ | ✅ |
| P26 | Badge « À saisir » | V1 `_a_saisir` | `core/services/prospects.rs` `a_saisir` (B7 corrigé : 0 respecté) | ✅ | ✅ |
| P27 | Badge « Déjà contacté le » | V1 `_deja` | `core/services/db.rs` `Contactes::deja` | ✅ | ✅ |
| P28 | Rappel échu (`rappel_du`) | V1 | `core/services/prospects.rs` | ✅ | ✅ |
| P29 | Suivi : statut, `contacte_le`, rappel J+n, note ≤ 2000 | V1 `suivi` | `core/services/suivi.rs` `Etat::suivi` (B7 : 0 jour respecté) | ✅ | ✅ 2 tests |
| P30 | Fiche complète | V1 `fiche` | `Etat::fiche` | ✅ | ✅ |
| P31 | Bilan (entonnoir, par type, par réseau) | V1 `bilan` | `core/services/prospects.rs` `bilan` + `Etat::bilan` | ✅ | ✅ |
| P32 | Journal ACTIVITE (80 entrées) | V1 `JOURNAL` | `core/services/ingest.rs` `Activite::journal` | ✅ | ✅ |
| P33 | État de l'extension pour la pastille | V1 `/api/etat` | `Etat::activite` + `Evenement::Extension` + `app/ui/entete.rs` | ✅ | ✅ |
| P34 | Config : valeurs par défaut, `completer`, règles forcées | V1 `DEFAUT`, `completer` | `core/models/config.rs` | ✅ | ✅ 7 tests + vraie config |
| P35 | Config : clés inconnues conservées (`fond`…) | V1 `CONF.update` | `Config::appliquer` (objet JSON ordonné + validation des clés connues) | ✅ | ✅ |
| P36 | Enregistrement de la config | V1 `sauver` | `core/services/config_store.rs` (atomique, `.bak`, CRLF, B2 corrigé) | ✅ | ✅ 6 tests |
| P37 | Sauvegarde dans le dossier | V1 `/api/sauvegarder` | `core/services/sauvegarde.rs` `Etat::sauvegarder` (écriture atomique, suivi inclus D1) | ✅ | ✅ |
| P38 | Liste des 40 sauvegardes | V1 `/api/sauvegardes` | `Etat::sauvegardes` | ✅ | ✅ |
| P39 | Restauration avec sauvegarde `avant_restauration` | V1 `appliquer_sauvegarde` | `Etat::restaurer` / `appliquer_sauvegarde` (transaction, config remplacée en dernier — B3) | ✅ | ✅ |
| P40 | Import d'un fichier | V1 `/api/importer` | `Etat::importer_fichier` + `app/ui/sauvegarde.rs` (dialogue Windows) | ✅ | ✅ cœur ; dialogue à vérifier à la main |
| P41 | Export (téléchargement) | V1 `/api/export` | `Etat::exporter`, `nom_export` + `app/ui/sauvegarde.rs` (dialogue Windows) | ✅ | ✅ cœur ; dialogue à vérifier à la main |
| P42 | Ouvrir le dossier des sauvegardes | V1 `/api/ouvrir_dossier` | `Etat::dossier_sauvegardes` + `cx.open_with_system` | ✅ | ✅ cœur ; bouton affiché |
| P43 | Suivi inclus dans les sauvegardes | — (absent : B1) | `core/services/sauvegarde.rs` (`note`, `rappel`, `contacte_le` écrits et restaurés) | ✅ D1 | ✅ |
| P44 | Vider la liste des annonces | V1 `/api/vider` | `Etat::vider` (sauvegarde `avant_vider` d'abord — B9) | ✅ | ✅ |
| P45 | Onglet TABLEAU : indicateurs, filtres, colonnes, badges, états de ligne | interface.html | `app/ui/tableau.rs` + `entete.rs` | ✅ | ✅ capture (données réelles copiées) |
| P46 | Clic sur une ligne qui ouvre l'annonce ; ✕ Ignorer ; liste de choix du statut | interface.html | `app/ui/tableau.rs` | ✅ | ✅ statut via liste (Gagné) ; clic-ligne non cliqué (ouvrirait le navigateur) |
| P47 | Onglet LIENS_RECHERCHE | interface.html | `app/ui/tableau.rs` (mode LIENS) + `render_ouvrir_reseau` | ✅ | ✅ capture |
| P48 | Onglet ACTIVITE | interface.html | `app/ui/onglets.rs` `render_activite` | ✅ | ✅ capture |
| P49 | Onglet BILAN | interface.html | `app/ui/onglets.rs` `render_bilan` | ✅ | ✅ capture |
| P50 | Menu Réseaux | interface.html | `app/ui/menus.rs` | ✅ | ✅ capture |
| P51 | Menu Mots_Clés (ajout, suppression, `mot_actif` ●) | interface.html | `app/ui/menus.rs` | ✅ | 🟨 menu affiché ; ajout testé côté cœur |
| P52 | Menu Types_Vidéo (cases, infobulle des mots, « Type : mots ») | interface.html | `app/ui/menus.rs` | ✅ | 🟨 menu affiché ; « Type : mots » testé côté cœur |
| P53 | Menu Régions (villes Perso) | interface.html | `app/ui/menus.rs` | ✅ | ✅ capture (Gironde cochée, champ ville) |
| P54 | Menu Exclusions (interrupteur, liste) | interface.html | `app/ui/menus.rs` | ✅ | 🟨 menu affiché ; exclusions testées côté cœur |
| P55 | Fiche : rappel (+3 j, +7 j, aucun), note, texte complet | interface.html | `app/ui/fiche.rs` (DatePicker français) | ✅ | ✅ capture |
| P56 | Fiche : navigation ◀ ▶ et touches ← → | interface.html | `app/ui/fiche.rs` | ✅ | 🟨 boutons affichés ; touches ← → à vérifier à la main |
| P57 | ⚡ Répondre : ouvrir, copier, passer en Contacté ou Relancé | interface.html | `app/ui/fiche.rs` + `cx.open_url` + `cx.write_to_clipboard` | ✅ | 🟨 à vérifier à la main (ouvre le navigateur) |
| P58 | Moteur de modèles de message (familles, variables, priorités) | interface.html `messageType` | `core/messages.rs` | ✅ | ✅ 6 tests |
| P59 | Modèle global `moi.modele` (caché) | interface.html | `core/messages.rs` (priorité conservée) | ✅ | ✅ |
| P60 | Mon profil : identité, modèle et portfolio par type, réglages, vider | interface.html | `app/ui/profil.rs` | ✅ | ✅ capture ; 0 respecté (B7) testé |
| P61 | Fenêtre Sauvegarde | interface.html | `app/ui/sauvegarde.rs` | ✅ | ✅ sauvegarde créée par clic (copie de test) |
| P62 | Son (bip 880 Hz), compteur dans le titre, flash des nouvelles annonces | interface.html | `app/ui/mod.rs` `recevoir_annonces` + `rodio` — jamais au lancement (ADR-004) | ✅ | 🟨 titre « (1) Search Clients » + flash vus ; son à écouter à la main |
| P63 | Devise € ⇄ $ | interface.html + V1 `devtaux` | `app/ui/entete.rs` + config | ✅ | ✅ capture ; conversion testée (`tarif_montant_et_conversion`) |
| P64 | Fond animé ou fixe, `prefers-reduced-motion` | interface.html | `app/ui/fond.rs` (100 ms ; arrêt si animations Windows coupées) | ✅ | ✅ capture |
| P65 | Pastille d'état de l'extension (5 états, délai de 20 s) | interface.html | `app/ui/entete.rs` `pastille` | ✅ | ✅ capture « aucun signal » et « Extension ON » (signal simulé) |
| P66 | « Il y a X min » rafraîchi toutes les 60 s ; pas de réécriture quand rien ne change | interface.html | minuterie 60 s + `cx.notify` | ✅ | ✅ test `ago_comme_le_js` |
| P67 | États vides (textes d'origine) | interface.html | textes d'origine | ✅ | ✅ capture (liste vide) |
| P68 | Extension 3.1 compatible sans modification | Extension_Navigateur | contrat HTTP P07–P11, tests rejouant les requêtes de `background.js` | ✅ | ✅ rejoué en test + signaux simulés (`/api/extping`, `/api/ajouter`) ; à valider avec Chrome par l'utilisateur |
| P69 | Ouverture des liens dans le navigateur connecté | Chrome `--app` | `cx.open_url` (navigateur par défaut, http(s) seulement) | ✅ | 🟨 à vérifier à la main |
| P70 | Données dans `%APPDATA%` et migration depuis l'ancien dossier, avec sauvegarde préalable | — | `core/paths.rs` + `core/services/migration.rs` (ancien dossier jamais modifié, copie `avant_migration_*`, `integrity_check`, `VACUUM INTO`) + `app/ui/assistant.rs` (recherche limitée à 10 s) | ✅ | ✅ 3 tests (dont ce dossier réel sur copie) ; assistant « Commencer à zéro » cliqué |
| P71 | Installateur NSIS et MSI, sans droits administrateur | `Creer_Exe.bat` | `Packager.toml` (NSIS currentUser + WiX) | ✅ | ✅ NSIS installé/lancé/désinstallé sans admin, chemin accentué ; MSI généré non installé (par machine) |
| P72 | Tkinter : export CSV | core `lancer_gui` | `core/services/export_csv.rs` (`;`, BOM, `\r\n`, guillemets minimaux) + bouton « Exporter les annonces en CSV… » | ✅ | ✅ 2 tests |
| P73 | Tkinter : ajout manuel d'un lien | core `lancer_gui` | `app/ui/ajout.rs` → `Etat::ajouter` (manuel, score 10) | ✅ | ✅ lien Instagram ajouté par clic |
| P74 | Tkinter : changement de statut en lot ; « ouvrir tout un réseau » | core `lancer_gui` | `Etat::statut_lot` (règles de `suivi`, une transaction) + sélection multiple `app/ui/tableau.rs` (Ctrl+clic, barre de lot) + pastilles « Ouvrir toutes les recherches de » | ✅ | ✅ cœur + pastilles en capture ; Ctrl+clic à vérifier à la main |
| P75 | Tkinter : collecte Reddit, Bing et RSS | core `collecter`… | — abandonné (ADR-002) | ❌ hors périmètre | ⬜ |
| P76 | **Ajout (ADR-006)** : installation guidée de l'extension Chrome + état en direct | — (LISEZ_MOI : étapes manuelles) | `app/ui/extension.rs` + `systeme::lancer_chrome` / `dossier_extension` | ✅ | ✅ 2 tests unitaires + capture (Brave détecté) |
| P77 | **Ajout (ADR-007)** : refonte visuelle « verre fumé » (barre latérale, accueil, courbe 24 h, rappels du jour) | — | `theme.rs`, `ui/entete.rs`, `ui/tableau.rs`, `ui/fond.rs`, `ressources.rs` | ✅ | ✅ captures de tous les écrans (copie de données) |
| P78 | **Ajout (ADR-008)** : « Tout effacer et recommencer à zéro » avec copie de sécurité préalable ; cadre de fenêtre intégré ; barre latérale dépliable | — | `Etat::reinitialiser`, `ui/cadre.rs`, `ui/entete.rs` | ✅ | ✅ test `remise_a_zero_avec_sauvegarde` + essai réel sur copie (45 annonces effacées, sauvegarde créée) |
| P79 | **Ajout (ADR-010)** : serveur MCP `/mcp` + pont stdio `--mcp` + configuration Claude Desktop | — | `server/src/mcp.rs`, `app/src/mcp_pont.rs`, `app/src/claude_desktop.rs` | ✅ | ✅ test bout en bout `mcp_outils_lecture_ecriture_et_securite`, essai réel du pont sur copie, test de fusion de config |
| P80 | **Ajout (ADR-010)** : boutons IA Corriger / Améliorer / Générer (Mon profil, fiche) ; clé DPAPI | — | `app/src/ia.rs`, `ui/ia_boutons.rs`, `ui/ia_vue.rs` | ✅ | 🟨 tests unitaires (requête, réponses, erreurs, clé chiffrée) ; appel réel non fait (clé API de l'utilisateur requise) |
| P81 | **Ajout (ADR-010)** : photo de profil ; fenêtres redimensionnables avec croix ; brouillon de Mon profil gardé ; bouton de la barre latérale | — | `core/services/photo.rs`, `ui/mod.rs`, `ui/profil.rs`, `ui/entete.rs` | ✅ | ✅ test `importe_controle_et_nettoie` + captures |
| P82 | **Ajout (5.1.5)** : nouvelle version proposée au démarrage (puis toutes les 6 h) : « Mettre à jour maintenant » / « Plus tard » ; pastille bleue sur « Mises à jour » | — | `ui/mod.rs` (`maj_trouvee`), `ui/mise_a_jour.rs`, `ui/entete.rs` | ✅ | ✅ pilote sur manifeste local 5.1.6 : fenêtre après le didacticiel, « Plus tard » → pastille |
| P83 | **Ajout (5.1.5)** : publication de plus de 80 jours écartée (« publiée il y a plus de 80 jours ») ; l'extension lit aussi « il y a N mois / ans » | — | `core/services/ingest.rs` (`trop_ancienne`), `content.js` | ✅ | ✅ test `publication_de_plus_de_80_jours_ecartee` |
| P84 | **Ajout (5.1.5)** : prestataires écartés aussi par listes de mots-clés (« tags : recherche monteur… »), nom de compte de monteur (« Beemo \| Monteur vidéo »), formulations de démonstration (« Nouveau montage pour… ») | — | `core/engine/lexique.rs` (`hors_demande`) | ✅ | ✅ test sur 15 publications réelles ; balayage de la base : 41 écartées, toutes déjà ignorées par l'utilisateur, aucune « À contacter » ni offre d'emploi |
| P85 | **Correction (extension 3.9)** : plus de voile blanc — une publication exclue a un contour rouge pointillé au lieu d'être estompée | — | `content.js` (`marquerExclu`) | ✅ | 🟨 à valider sur les vrais sites par l'utilisateur |
| P86 | **Fluidité (5.1.5)** : fond animé dessiné par la coquille, écran principal en cache (n'est plus recalculé 10 fois par seconde) ; rien n'est redessiné fenêtre cachée ou réduite ; état de l'extension lu sans copier le journal | — | `coquille.rs`, `ui/mod.rs`, `core/services/etat.rs` | ✅ | ✅ pilote (captures identiques) + mesure processeur |

## 7. Architecture cible (workspace Cargo, 100 % Rust)

Projet créé dans **`app-rust/`**, à côté du code Python, qui reste intact.

```
app-rust/
├─ Cargo.toml                 # [workspace] + profils release (lto, strip, codegen-units=1)
├─ rust-toolchain.toml        # stable figé
├─ Packager.toml              # cargo-packager : NSIS (currentUser) + WiX MSI, icône, version 5.1.0
├─ assets/                    # search.ico, icônes tray on/off, polices si besoin
├─ resources/Extension_Navigateur/   # copie de l'extension 3.1 (installée avec l'app)
├─ (pas de tools/ : aucun Python ni Node, D7)
└─ crates/
   ├─ core/                   # lib PURE, sans GPUI ni Tokio : testable vite (cargo test -p search-core)
   │  ├─ src/lib.rs  error.rs (CoreError, thiserror)  paths.rs (%APPDATA%\SearchClients, %LOCALAPPDATA%\SearchClients\logs)
   │  ├─ models/    config.rs  prospect.rs  backup.rs  bilan.rs  ext.rs  journal.rs
   │  ├─ engine/    lexique.rs (MOTS_*, DEFAUT)  text.rs  url.rs  rules.rs  score.rs  tarifs.rs  resume.rs  links.rs
   │  ├─ db/        mod.rs (ouverture WAL, migrations)  prospects.rs (requêtes)
   │  ├─ messages.rs           # port Rust de messageType() (familles, variables, nettoyage)
   │  ├─ services/  config_store.rs  ingest.rs  prospects.rs  suivi.rs  bilan.rs  backup.rs  export_csv.rs  migration.rs
   │  ├─ state.rs              # Core { config: RwLock<Config>, rules: ArcSwap<Rules>, db: Mutex<Connection>, ext, journal, compteurs, events: Sender<Event> }
   │  └─ tests/                # golden + unitaires
   ├─ server/                 # lib : serveur HTTP local pour l'extension (axum + Tokio, thread dédié)
   │  └─ src/lib.rs  guard.rs (Host/Origin/CORS/PNA)  routes.rs (version, analyser, ajouter, extping, afficher)  port.rs (8777..8789, détection instance Python)
   └─ app/                    # bin « Search » : GPUI + gpui-component
      └─ src/
         ├─ main.rs            # bootstrap : logs, single-instance, migration, Core, serveur, fenêtre, tray
         ├─ single_instance.rs  tray.rs (tray-icon)  lifecycle.rs (règle 180 s)  sound.rs (rodio)
         ├─ theme.rs            # palette, polices, espacements (thème sombre actuel)
         └─ ui/
            ├─ root.rs           # vue racine : onglets, en-tête, barre du bas, dialogues
            ├─ header.rs  ext_status.rs  kpis.rs  filtres.rs  fond.rs  nouveautes.rs
            ├─ tableau.rs  liens.rs  activite.rs  bilan.rs
            ├─ menus.rs          # Réseaux, Mots_Clés, Types_Vidéo, Régions, Exclusions (Popover)
            ├─ fiche.rs  profil.rs  sauvegarde.rs  ajout_manuel.rs  migration.rs  confirm.rs
```

**Flux** : l'UI lit et écrit via `Core` (exécuteur d'arrière-plan GPUI pour SQLite) ; le serveur axum appelle le même `Core` (`Arc`) ; le `Core` publie des `Event` (`DataChanged`, `ExtStatus`, `Journal`, `Afficher`) sur un `async-channel`, consommé par une tâche GPUI au premier plan qui met à jour les modèles et appelle `cx.notify()`.

**Crates** :
- cœur : `serde`/`serde_json`, `thiserror`, `tracing`, `rusqlite` (bundled), `chrono`, `fancy-regex`, `regex`, `unicode-normalization`, `unicode-general-category`, `percent-encoding` (+ réimplémentation fidèle de `parse_qsl`/`urlencode`), `dirs`, `arc-swap`, `fnv`, `async-channel` ; dev : `tempfile`, `pretty_assertions` ;
- serveur : `tokio`, `axum`, `tower-http` (limite de corps) ;
- app : `gpui`, `gpui-component` (versions figées après le spike), `tray-icon`, `rodio`, `windows` (mutex nommé, `SetForegroundWindow`), `tracing-subscriber`, `tracing-appender` ;
- packaging : `cargo-packager` (outil, pas une dépendance).

## 8. Stratégie de test

1. **Tests de parité (écrits à la main, D7 : ni Python ni Node)** :
   - pour chaque fonction portée (`normaliser`, `evaluer`, `analyser`, `regles`, `extraire_tarifs`, `resumer`, `nettoyer_url`, `generer_liens`, `completer`, `prospects`, `messageType`), des cas attendus déduits de la lecture ligne à ligne du code Python, avec le numéro de ligne source en commentaire ;
   - corpus : environ 150 cas construits (prix, fourchettes, « balles », dates, majuscules, accents, emojis, #tags, URL avec paramètres de suivi) et quelques textes inspirés de `veille.db`, anonymisés ;
   - les cas les plus risqués sont testés explicitement : `parse_qsl`/`urlencode`, arrondi bancaire, lookarounds, `[sx]?` ;
   - `cargo test -p search-core`.
2. **Tests unitaires Rust** : suivi, restauration en transaction, migrations de base, `completer`, écriture atomique, migration de l'ancien dossier, et un test par correction B5/B6/B7.
3. **Tests d'intégration HTTP** (`server`) : rejouer les requêtes exactes de `background.js` (sans Content-Type, Origin `chrome-extension://…`, OPTIONS, Host interdit, Origin interdit, corps > 1 Mo).
4. **UI** : `gpui::TestAppContext` pour les comportements clés (filtres, compteurs, navigation fiche ← →, menu statut non refermé au rafraîchissement).
5. **Manuel** :
   - extension 3.1 réelle sur X et Facebook ;
   - installation et désinstallation NSIS et MSI, compte sans droits administrateur ;
   - chemin d'installation et profil avec espaces et accents ;
   - DPI 100 / 150 / 200 %, multi-écran ;
   - migration depuis ce dossier.
6. **Qualité** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## 9. Décisions

Toutes tranchées dans `docs/DECISIONS.md`.
