# AUDIT — Search Clients v5.0 (extension Chrome 3.1)

> Phase 0 — audit de l'existant, en lecture seule. Synthèse de 4 audits parallèles (fonctionnel, technique, UI/UX, intégration Windows & données), 2026-12-16.
> Aucune ligne de code applicatif n'a été écrite.

---

## 1. À quoi sert l'application

**Search Clients** est un outil de prospection pour un vidéaste/monteur indépendant. Il repère sur les réseaux sociaux (Facebook, Instagram, X) les publications de personnes qui **cherchent un vidéaste** (mariage, entreprise, gaming, clip…), les classe, et aide à **y répondre vite** puis à **suivre le contact** jusqu'au gain ou à la perte du client.

Flux de bout en bout :

```
 Chrome (session FB/IG/X de l'utilisateur)
   └─ Extension "Search - Envoyer" 3.1 (content.js : scan des posts, pastille ON/OFF)
        └─ background.js (service worker) ── HTTP ──►  127.0.0.1:8777..8789
                                                        Serveur Python (Search_Clients_V1.py)
                                                          ├─ moteur d'analyse (veille_clients.py)
                                                          ├─ veille.db (SQLite)  + config_v1.json
                                                          └─ GET /  → interface.html
 Fenêtre "app" Chrome/Edge (--app=URL)  ◄── HTTP + SSE ───┘
```

1. L'utilisateur active l'extension et fait défiler son fil d'actualité.
2. Pour chaque post visible, l'extension envoie le texte à `/api/analyser`. Le serveur répond avec un score, un type de vidéo, le tarif détecté et un verdict (pertinent / exclu).
3. L'extension entoure en vert les posts pertinents et les envoie à `/api/ajouter`. Ils sont enregistrés dans `veille.db`, dédoublonnés par URL nettoyée.
4. L'interface affiche les annonces en temps réel, accompagnées d'un bip et d'un compteur dans le titre. Elle propose ensuite :
   - le **suivi** (statuts, rappels, notes) ;
   - un **message type** personnalisé par type de vidéo ;
   - le bouton **« ⚡ Répondre »**, qui copie le message, ouvre le profil de l'auteur et passe l'annonce en « Contacté » avec un rappel ;
   - un **bilan** (entonnoir de conversion) ;
   - les **sauvegardes et restaurations**.

---

## 2. Inventaire des fichiers

| Fichier | Rôle réel |
|---|---|
| `Search_Clients_V1.py` (739 l.) | **Point d'entrée**. Serveur HTTP, API, configuration, suivi, bilan, sauvegardes, cycle de vie, ouverture de la fenêtre. `VERSION = "5.0"`. |
| `veille_clients.py` (738 l.) | **Noyau métier** importé sous le nom `core` : normalisation, score, tarifs, résumé, URL, SQLite. Contient **aussi une ancienne application Tkinter autonome** (lancée par `python veille_clients.py`). Ce n'est **pas** une copie de V1. |
| `interface.html` (347 l.) | Interface web en une seule page (HTML/CSS/JS en ligne, sans CDN). Les modèles de message sont générés **en JS**. |
| `Extension_Navigateur/` | Extension Chrome MV3 v3.1 : `manifest.json`, `background.js`, `content.js` et les icônes on/off. |
| `config_v1.json` | Configuration utilisateur (≈7 Ko, UTF-8, CRLF, indent=2). |
| `veille.db` | Base SQLite (45 Ko, 44 annonces, `user_version=1`). |
| `Sauvegardes/*.json` | Sauvegardes JSON (une présente : `avant_restauration_…`). |
| `Lancer_Search.bat` | Lance `py -3 Search_Clients_V1.py`, sinon `python`. |
| `Creer_Exe.bat` | PyInstaller `--onefile --noconsole --name Search --add-data interface.html`. |
| `LISEZ_MOI.txt` | Notice utilisateur V5.0 / extension 3.1. |
| `.idea/`, `__pycache__/` | Fichiers d'IDE et cache (Python 3.14). Sans intérêt fonctionnel. |

**Dépendances** : bibliothèque standard Python uniquement (Python 3.14 d'après le cache). Pas de `requirements.txt`. **Python n'est pas installé sur ce poste.**

**Versions incohérentes** : dossier « V2.13 », `VERSION` 5.0, titre de fenêtre « Search_Clients_V1 », extension 3.1.

---

## 3. Architecture d'exécution actuelle

### 3.1 Démarrage et instance unique (`lancer()`)
- Démarre un `ThreadingHTTPServer` sur **127.0.0.1** (jamais 0.0.0.0), sur le premier port libre entre **8777 et 8789**.
- Si un port est occupé, l'application interroge `GET /api/version` (délai 2 s) :
  - même version → elle **rouvre la fenêtre** sur l'instance existante puis s'arrête (instance unique) ;
  - version différente → elle essaie le port suivant ;
  - aucun port libre → message en console seulement.
- Risque : `allow_reuse_address` (SO_REUSEADDR) sous Windows peut permettre un double bind.

### 3.2 Fenêtre
- Après 0,8 s : `chrome.exe --app=URL --window-size=1240,800`.
- Chemins codés en dur, essayés dans l'ordre : Program Files, Program Files (x86), %LOCALAPPDATA%\Google\Chrome, puis msedge (x86, x64), puis `webbrowser.open`.
- **Conséquence importante** : la fenêtre tourne dans le profil Chrome de l'utilisateur, où il est **connecté** à FB/IG/X. Les liens `window.open` (annonce, profil, recherches) s'ouvrent donc là où il est authentifié.

### 3.3 Maintien en vie et arrêt automatique (`veille()`)
- Toutes les 5 s : `derniere = max(LAST, EXT.t, EXT.ping si extension ON)`.
- Au-delà de **180 s** sans activité : `os._exit(0)`.
- Sources d'activité : `POST /api/ping` (interface, toutes les 5 s), chaque tick SSE (1 s), `/api/analyser`, `/api/extping` (extension ON).
- **Fenêtre fermée + extension ON → le serveur reste actif, invisible** (comportement documenté dans LISEZ_MOI).
- Cas limite : si rien ne s'est jamais connecté, l'application ne s'arrête jamais.

### 3.4 Sécurité HTTP (`autorise()`)
- `Host` ∈ {127.0.0.1, localhost}. Cela bloque le DNS rebinding.
- `Origin` vide, `chrome-extension://*` (n'importe quelle extension) ou l'origine locale. Sinon **403**.
- CORS accordé seulement à `chrome-extension://*` : renvoi de l'Origin, `Vary: Origin`, `Access-Control-Allow-Private-Network: true`.
- `OPTIONS` → 204, méthodes GET/POST/OPTIONS, en-tête Content-Type, max-age 600.
- Pas d'authentification. Pas de limite sur `Content-Length`. Un JSON invalide produit une 500.
- Erreurs : traceback ajoutée à `search_log.txt`, puis réponse 500. Les logs d'accès sont coupés.

### 3.5 État en mémoire (sans verrou, multi-thread)
- `CONF` : configuration.
- `DATA{n,j}` : compteurs poussés en SSE. `n` = les données ont changé, `j` = nouvelle analyse.
- `JOURNAL` : deque de 80 éléments.
- `EXT` : statistiques de l'extension.
- `CACHE` par id de ligne et `RULES` (regex compilées), invalidés par la signature de la config.
- `ETAT` : reste de la collecte, jamais alimenté.
- **Mutation de globales du noyau** (`core.MOTS_DEMANDE`, `MOTS_EVENT`) par `cfg_collecte`, sans verrou.

---

## 4. API HTTP complète

Tout passe en JSON UTF-8. Les POST arrivent souvent **sans Content-Type** : le corps brut est lu selon `Content-Length`.

### Routes utilisées par l'extension (contrat à conserver à l'identique)
| Route | Entrée | Sortie |
|---|---|---|
| `GET /api/version` | — | `{"v":"5.0"}`. L'extension ne vérifie que `r.ok`. |
| `POST /api/analyser` | `{texte, publie}` | `{ok, cfgv, exclu, score, pertinent, type, cle, tarif, lieu}` |
| `POST /api/ajouter` | `{url, titre, texte, mode?, score?, reponses?, auteur?, profil?, publie?}` | `{ok, nouveau}`, `{ok, nouveau:false, exclu}` ou `{ok:false}` |
| `POST /api/extping` | `{actif, vus, page≤40, v≤10}` | `{ok, cfgv}` |

`cfgv` = `hash(signature de la config) & 0xFFFFFFFF`. Le hash Python change à chaque processus. Seul compte le fait qu'il **change quand la config change** : l'extension ré-analyse alors toute la page.

### Routes utilisées par l'interface
- **GET**
  - `/` ;
  - `/api/cfg` ;
  - `/api/tableau` (liens de recherche) ;
  - `/api/prospects[?ignorees=1]` ;
  - `/api/bilan` ;
  - `/api/fiche?id=` (un id non numérique produit une 500) ;
  - `/api/sauvegardes` (40 plus récentes) ;
  - `/api/export[?annonces=0]` (pièce jointe) ;
  - `/api/journal` ;
  - `/api/flux` (SSE, `data:{n,j}` sinon `: ok` chaque seconde, un thread par client) ;
  - `/api/etat`.
- **POST**
  - `/api/cfg` (`CONF.update` **sans validation**, puis sauvegarde) ;
  - `/api/sauvegarder {annonces}` ;
  - `/api/importer {contenu}` ;
  - `/api/restaurer {nom}` (nom conforme à `[A-Za-z0-9_\-.]+\.json`) ;
  - `/api/ouvrir_dossier` (`os.startfile`) ;
  - `/api/vider` (DELETE de toute la table, **sans sauvegarde**) ;
  - `/api/ping` ;
  - `/api/suivi` et `/api/statut` (alias l'un de l'autre) `{id, statut?, rappel?, note?}`.
  - Toute autre route POST répond `{ok:true}`.

---

## 5. Moteur métier (règles exactes)

### 5.1 Normalisation — `normaliser`
NFD, suppression des diacritiques (catégorie Mn), minuscules, puis `’ ' \` -` remplacés par une espace.

### 5.2 Score — `evaluer` (core)
- Score de **0** s'il n'y a aucun mot `MOTS_VIDEO` (21 mots : videaste, video, film, monteur, montage, clip, youtube, tournage…).
- Score de **0** s'il n'y a ni `MOTS_DEMANDE` ni `MOTS_CLIENT`.
- Sinon :
  - base de 2 ;
  - **+3** si demande, **+2** si client, **+2** si `MOTS_EVENT`, **+2** si un lieu est trouvé (en **sous-chaîne**) ;
  - **−6 × min(nombre de formules MOTS_OFFRE, 3)** ;
  - fraîcheur : +3 si ≤ 2 j, +2 si ≤ 7 j, +1 si ≤ 30 j (jamais appliqué dans V1, la date valant None) ;
  - plancher à 0.
- `_a_mot` : correspondance en **début de mot** (`(?<![a-z0-9])mot`), sans contrainte sur la fin.
- `cfg_collecte` complète les listes :
  - `MOTS_DEMANDE` reçoit en plus les mots-clés de l'utilisateur ;
  - `MOTS_EVENT` reçoit en plus les types actifs et leurs mots ;
  - lieux = villes des régions actives + noms des régions actives hors Perso + villes Perso.
- Seuil de validité **3**, codé en dur.

### 5.3 Analyse — `analyser` (V1)
- Texte limité à 4000 caractères. `valide` = score ≥ 3. Si le post est valide et qu'un type est reconnu, le score affiché reçoit **+2**.
- `pertinent` = non exclu **et** mot-clé présent (préfixe ; liste vide = tout passe) **et** valide.
- Raisons affichées : « exclu : X », « aucun mot clé de ta liste (Mots_Clés) », « pas une demande de client ».
- Une entrée est ajoutée au JOURNAL : heure, verdict Pertinente/Exclue/Ignorée, raison, type, score, publie, 110 caractères de texte. `DATA.j` est incrémenté.

### 5.4 Règles compilées — `regles()` (cache par signature de config)
- **Types** : `(?<![a-z0-9])(mot)[sx]?(?![a-z0-9])`, mot entier avec pluriel s/x, les plus longs d'abord. Appliqué sur **tous** les types, pas seulement les actifs.
- **Type retenu** (`_type_n`) : celui qui a le plus de mots distincts trouvés (YouTube compte 0,5 de moins), puis la plus grande longueur cumulée. Sinon « — ».
- **Exclusions** : même motif (mot entier + s/x), seulement si `exclusions_actives`. Renvoie l'expression d'origine (« free » ne bloque pas « freelance »).
- **Lieu affiché** : villes de **toutes** les régions + noms des régions hors Perso, en **sous-chaîne**. Cela produit des faux positifs, par exemple « Agen » dans « agence ».

### 5.5 Tarifs — `extraire_tarifs` (15 maximum, 130 caractères de contexte chacun)
- Fourchettes `N [dev] (-|–|—|à|et|/) N dev` (max ≥ 10).
- « entre N et N » sans devise (10 ≤ N ≤ 100000), sauf si suivi d'une unité : personnes, invités, ans, jours, min, h, km, %, mois.
- `N dev` (≥ 10), `€N`, `$N`, `US$N` (≥ 10).
- « budget [de/:/d'environ/autour de/max] N » (≥ 50, sauf s'il s'agit de personnes ou d'invités).
- Devises : €/euro(s)/eur, $/dollar(s)/usd, ainsi que « balle(s)/boule(s) », qui prennent la devise choisie.
- Chevauchements ignorés. Décimales tronquées. Milliers séparés par une espace ou une virgule (« 1,500 » = 1500). « 1k€ » n'est **pas** reconnu.
- Contexte : jusqu'à 6 mots avant le prix (coupé à la ponctuation, après le dernier « : ») et les unités après (pièce, HT, par…).
- Conversion `(≈ X)` vers l'autre devise avec `taux` ($ pour 1 €). Python utilise `round()` : **arrondi bancaire**.
- `devtaux` : devise ∉ {€, $} → €. Taux ≤ 0 ou invalide → 1.08.

### 5.6 Résumé — `resumer` (140 caractères)
- Supprime URL, #tags (paquets, lignes de tags, doublons par préfixe), @mentions et emojis.
- Découpe en phrases. Écarte celles de moins de 12 caractères, le « bruit » (j'aime, commenter, N commentaires…) et les lignes uniquement numériques.
- Note chaque phrase : demande +3, vidéo +2, événement +1, client +1, tarif +1, offre −3, −0,1 × position.
- Garde la meilleure phrase, plus une voisine si elle fait moins de 70 caractères.
- Si plus de 60 % de majuscules : passe en casse phrase et remet la majuscule aux villes.
- Coupe au dernier espace avant 140 caractères et ajoute « … ».

### 5.7 URL — `nettoyer_url` (clé de dédoublonnage)
- Supprime les paramètres `__*`, `utm_*`, fbclid, igshid, mibextid, ref.
- `parse_qsl` supprime les paramètres vides. `urlencode` remplace les espaces par `+`.
- Le fragment n'est gardé que s'il commence par `search-`.
- Le nom du réseau est déduit du domaine réduit à 2 niveaux : facebook, instagram, x, twitter, tiktok, linkedin, reddit. Sinon « Scan »/« Manuel ».
- ⚠ Toute différence de comportement en Rust **casserait le dédoublonnage** avec les données existantes.

### 5.8 Ingestion — `ajouter`
- URL http(s) obligatoire. Le contrôle d'exclusion s'applique aussi aux envois **manuels**.
- Source : `"<Réseau> (scan)"` ou `"<Réseau> (manuel)"`.
- `INSERT OR IGNORE` avec `score = d.score or 10` (un score de 0 devient 10).
- auteur (≤ 80) et profil (http, ≤ 300) ne sont remplis que s'ils étaient vides. Même chose pour `date_pub` (format exact `YYYY-MM-DD HH:MM`). `reponses` est mis à jour s'il a changé.
- Le score et les mots-clés ne sont **pas** revérifiés à l'insertion : ce filtrage se fait à l'affichage.

### 5.9 Affichage — `prospects()`
- Requête SQL : statut `!= 'Ignoré'` (ou `=` pour la vue Ignorées), triée par `COALESCE(NULLIF(date_pub,''),trouve_le) DESC, score DESC`, **LIMIT 300 avant le filtrage**.
- Une ligne est visible si : réseau `actif()` **et** non exclue **et** (source manuelle **ou** mot-clé présent).
- Champs calculés : type, tarifs, tarif, lieu, résumé, `publie`, `rappel_du` (`rappel <= aujourd'hui`, comparé en chaîne), `deja`, `saisir`.
- **Bug** : `actif()` considère toujours actives les sources « (scan) », « (manuel) », « Scan » et « Manuel ». Le menu Réseaux n'agit donc **pas** sur le tableau, seulement sur les liens de recherche.

### 5.10 Suivi — `suivi()`
- `id` entier, statut ∈ `STATUTS` = `À contacter, Contacté, Relancé, Gagné, Perdu, Ignoré`. Un statut NULL est traité comme « À contacter ».
- Le statut n'est modifié que s'il change.
  - Passage à Contacté ou Relancé : `contacte_le = maintenant`, `rappel = aujourd'hui + relance_jours`, sauf si un rappel est fourni.
  - Passage à un autre statut : rappel effacé (`contacte_le` conservé).
- Rappel validé au format `\d{4}-\d{2}-\d{2}`, sinon vidé. Note ≤ 2000 caractères.
- **À saisir** : statut « À contacter », âge (date_pub, sinon trouve_le) ≤ `saisir_minutes`, réponses inconnues ou ≤ `saisir_reponses`. **Bug** : `int(x or 60)` fait qu'un réglage à 0 devient la valeur par défaut.
- **Déjà contacté** : une autre annonce au statut Contacté/Relancé/Gagné/Perdu a le même profil (URL exacte) ou le même auteur (minuscules, sans espaces). Ne s'applique qu'à la ligne « À contacter ». Date affichée : `contacte_le`, sinon `trouve_le`.

### 5.11 Bilan — `bilan()`
- Porte sur les 3000 dernières annonces non ignorées, avec le même filtre de visibilité.
- Regroupement par type (« Autre / non classé » par défaut) et par réseau (premier mot de la source).
- « Contactées » = Contacté + Relancé + Gagné + Perdu. Taux = gagnées / contactées (null si aucune).
- Tri : gagnées, puis contactées, puis total. Les totaux globaux sont additionnés à partir des types.

### 5.12 Liens de recherche — `tableau()` / `generer_liens`
- Requête `"[mot_actif] vidéaste <type minuscule> <ville>"` pour chaque type actif et chaque ville des régions actives.
- 9 modèles d'URL :
  - FB publications ;
  - FB groupes ;
  - IG hashtag (sans accents ni espaces) ;
  - X `f=live` ;
  - TikTok ;
  - Reddit `sort=new` ;
  - LinkedIn content ;
  - Google `tbs=qdr:m` ;
  - Google `site:facebook.com/groups`.
- Filtrage par réseaux actifs, tri par réseau. Environ 1300 lignes avec la config actuelle.

### 5.13 Sauvegarde et restauration
- **Écriture** : `Sauvegardes/Search_YYYY-MM-DD_HHhMMmSS.json`, indent=1, contenu `{app:"Search_Clients", version, date "YYYY-MM-DD HH:MM:SS", config, annonces?:[{url,source,titre,extrait,date_pub,score,statut,trouve_le,reponses,auteur,profil}]}`.
- **Export navigateur** : même contenu, fichier `Search_sauvegarde_YYYY-MM-DD_HHhMM.json`.
- **Restauration et import** :
  1. vérification `app == "Search_Clients"` et `config` sous forme d'objet ;
  2. application de `completer` ;
  3. **sauvegarde automatique `avant_restauration_*.json`** ;
  4. config **remplacée** et caches invalidés ;
  5. annonces insérées en `INSERT OR IGNORE`, sans mise à jour des annonces existantes.
- **Bug** : `note`, `rappel` et `contacte_le` ne sont **pas sauvegardés**, alors que LISEZ_MOI annonce « avec leur suivi ».
- **Bug** : restauration non atomique. La config est remplacée avant les annonces, et un score invalide provoque une 500 en cours de route.
- Liste : les 40 plus récentes par date de modification. Aucun nettoyage automatique. Un nom avec accents ou espaces s'affiche mais ne peut pas être restauré.

---

## 6. Données persistantes

### 6.1 `veille.db`
```sql
CREATE TABLE prospects (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT UNIQUE, source TEXT, titre TEXT,
  extrait TEXT, date_pub TEXT, score INTEGER, statut TEXT, trouve_le TEXT, reponses INTEGER, auteur TEXT,
  profil TEXT, note TEXT, rappel TEXT, contacte_le TEXT);
-- sqlite_autoindex_prospects_1 (UNIQUE url), sqlite_sequence (seq=99)
```
- **Migrations à chaque ouverture** (une connexion par requête) :
  - `CREATE IF NOT EXISTS` ;
  - `ALTER ADD COLUMN` des 6 colonnes tardives, erreurs ignorées ;
  - si `user_version < 1` : `date_pub=''` lorsque `substr(date_pub,1,16) = substr(trouve_le,1,16)`, puis `user_version = 1`.
- Paramètres : `journal_mode = delete`, pas de WAL, pas de `busy_timeout`.
- Dates en **heure locale naïve** `YYYY-MM-DD HH:MM`. `rappel` au format `YYYY-MM-DD`, mêlant NULL et `''`.
- Contenu actuel : 44 lignes, toutes « X (scan) ». Statuts : 33 Ignoré, 9 À contacter, 1 Contacté, 1 Relancé. Les données sont personnelles (auteurs, profils).

### 6.2 `config_v1.json` — clés
`regions` {région: [villes]} · `regions_actives` · `types` (20) · `types_mots` {type: [mots]} · `types_actifs` · `types_mots_v` · `mots_v` · `mots` (mots-clés prioritaires) · `mot_actif` · `reseaux` · `reseaux_actifs` · `exclusions_actives` · `mots_exclus` · `son` · `devise` (€/$) · `taux` · `relance_jours` (3) · `saisir_minutes` (60) · `saisir_reponses` (3) · `moi` {nom, metier, competences, projets, liens, modele, modeles{type}, portfolios{type}} · **`fond`** (clé cachée, absente des valeurs par défaut).

- **Lecture** : `charger()` puis `completer()`, qui fusionne avec `DEFAUT`.
- **Règles forcées à chaque chargement** : retrait de « youtube » et « youtubeur » de Gaming, retrait de « tournage » de Film, ajout de « rap » à Clip.
- **Bug** : les types par défaut supprimés réapparaissent au chargement suivant.
- **Risque de perte** : si le JSON est illisible, l'application repart des valeurs par défaut **en silence**, et la sauvegarde suivante **écrase** le fichier. L'écriture n'est pas atomique.
- `POST /api/cfg` accepte n'importe quelle clé. Il faut **conserver les clés inconnues** à la migration.

### 6.3 Autres
- `search_log.txt` : tracebacks seulement, sans horodatage ni rotation. Absent actuellement.
- `config.json` (ancienne application Tkinter, absent) : `recherches, lieux, flux_rss, seuil_score, recherches_web, reddit_id, reddit_secret, mots_exclus`.
- **Emplacement** : tout est écrit **à côté du script ou de l'exe**. Incompatible avec Program Files : avec PyInstaller (`asInvoker`), les écritures y échouent.

---

## 7. Interface (interface.html)

Thème sombre unique, effet « verre ». Polices Segoe UI Variable pour le texte, Cascadia Mono pour les titres et les chiffres. Conteneur de 1260 px au maximum. Aucune persistance côté navigateur.

- **Onglets** : TABLEAU · LIENS_RECHERCHE · ACTIVITE · BILAN.
- **En-tête** :
  - marque avec un point pulsant ;
  - pastille d'état de l'extension (5 états, signal considéré récent sous 20 s) ;
  - 🔔 son ;
  - € / $ ;
  - ✦ fond animé ou fixe ;
  - 👤 Mon profil.
- **Indicateurs (KPI)** : Annonces, Aujourd_hui, À_saisir, Rappels, Nouvelles.
- **Filtres** (pilules avec compteur) : Toutes, À contacter, ⚡ À saisir, ⏰ Rappels, Contacté, Relancé, Gagné, Perdu, Ignorées (ce dernier filtre recharge depuis le serveur).
- **Colonnes** :
  - Heure_Pub : HH:MM, plus JJ/MM au-delà de 24 h, « il y a X », « détectée · » si l'heure est inconnue, liseré proportionnel au score / 14 ;
  - Réseau : pastille de couleur ;
  - Type ;
  - Lieu ;
  - Description : 3 lignes ;
  - Tarif : montant en gras jaune et conversion en gris ;
  - Réponses : « chaud » à partir de 10 ;
  - Suivi : liste de choix et badges ⚡ / ⏰ / 📝 / « déjà contacté le » ;
  - Lien : « Auteur ↗ », ✉ (fiche), ✕ (ignorer, sans confirmation).
- **Comportement des lignes** :
  - un clic sur la ligne ouvre l'annonce, sauf dans la colonne Suivi ;
  - nouvelle ligne : flash vert pendant 5 s ;
  - Gagné / Perdu : opacité 50 % ;
  - rappel échu : teinte rouge.
- **Barre du bas** (menus qui s'ouvrent vers le haut ; chaque changement fait `POST /api/cfg` puis un rechargement) :
  - **Réseaux** ;
  - **Mots_Clés** : ○/● marque le `mot_actif`, ✕ supprime, ajout avec Entrée ;
  - **Types_Vidéo** : cases à cocher, infobulle listant les mots, ✕, ajout au format « Type » ou « Type : mot1, mot2 » ;
  - **Régions** : villes ajoutées dans Perso uniquement ;
  - **Exclusions** : interrupteur, liste, ajout ;
  - **💾 Sauvegarde**.
- **Fiche ✉** :
  - auteur / profil, réseau, type, lieu, demande, tarifs, réponses ;
  - suivi (statut, déjà contacté, dernier contact) ;
  - rappel (date, +3 j, +7 j, aucun) ;
  - note (enregistrée au `change`) ;
  - texte complet ;
  - navigation ◀ ▶ et touches ← → dans la liste filtrée ;
  - message proposé, modifiable ;
  - **⚡ Répondre** : ouvre le profil ou l'annonce, copie le message, passe en Contacté (ou Relancé si l'annonce l'était déjà) ;
  - Copier, Ouvrir, Mon profil (retour à la fiche ensuite), Fermer, Échap.
- **Modèles de message (JS)** :
  - **Priorité** : `moi.modeles[type]` → `moi.modele` (*caché, aucun champ dans l'interface*) → modèle de la famille (mariage / createur en tutoiement / pro / creatif) → modèle général.
  - **Variables** : `{prenom} {projet} {projet_tu} {lieu} {nom} {metier} {competences} {projets} {liens} {tarif}`.
  - **Format des listes** : les lignes « Titre | lien » deviennent « - Titre : lien ».
  - **Nettoyage final** du texte.
- **Mon profil** :
  - nom, métier, compétences, projets, liens ;
  - modèle et portfolio par type (enregistrés seulement s'ils diffèrent du défaut, bouton « Modèle par défaut ») ;
  - réglages : taux (la virgule est acceptée), relance, minutes et réponses « à saisir » ;
  - **Vider la liste** (`confirm`).
- **Sauvegarde** :
  - inclure les annonces (case cochée par défaut) ;
  - Sauvegarder dans le dossier ;
  - Télécharger ;
  - Ouvrir le dossier ;
  - Importer un fichier (vérification, `confirm`, rechargement) ;
  - liste des 40 sauvegardes avec « Restaurer » (`confirm`).
- **Temps réel** :
  - SSE `/api/flux` ;
  - rechargement toutes les 2 s (TABLEAU) et état de l'extension toutes les 2 s ;
  - ping toutes les 5 s ;
  - nouveau rendu toutes les 60 s (« il y a ») ;
  - rechargement au retour sur la fenêtre (`visibilitychange`) ;
  - pas de réécriture si le HTML est identique (`setH`), ni pendant qu'une liste de statut a le focus.
- **Nouvelles annonces** :
  - détection par différence avec `seen` ;
  - compteur `(n)` dans le titre de la fenêtre ;
  - **bip WebAudio** 880 Hz, 0,18 s, volume 0,08 ;
  - `seen` est réinitialisé quand le filtre ou un réglage change ;
  - `nouveaux` est vidé au changement d'onglet.
- **Fond animé** : 3 halos, une grille, une ligne de balayage, un vignettage. Respecte `prefers-reduced-motion`.
- **Problèmes d'UX relevés** :
  - clic accidentel sur une ligne qui ouvre l'annonce ;
  - ✕ sans possibilité d'annuler ;
  - Échap ferme Mon profil sans enregistrer ;
  - « ✓ Copié » ne revient jamais à son libellé ;
  - aucun tri ni recherche ;
  - limite de 300 lignes non signalée ;
  - aucun état d'erreur si le serveur meurt ;
  - BILAN non rafraîchi automatiquement ;
  - `confirm()` natif ;
  - accessibilité faible (focus, ARIA).

---

## 8. Extension Chrome MV3 « Search - Envoyer » v3.1

- **Permissions** : contextMenus, activeTab, scripting, notifications, storage.
- **host_permissions** : `http://127.0.0.1/*` (tous ports), facebook, m.facebook, instagram, x, twitter.
- **Icône** :
  - un clic bascule ON/OFF (`storage.local.actif`) ;
  - icônes on/off ;
  - infobulle ;
  - badge par onglet indiquant le nombre d'envois ;
  - pas de popup.
- **Raccourcis** : Alt+Shift+O (ON/OFF), Alt+Shift+S (envoyer la page).
- **Menu contextuel** « Envoyer vers Search » (page, lien, sélection) :
  - envoie l'URL, le titre (≤ 140) et le texte (≤ 4000), sans `mode`, donc comme une source « manuel » ;
  - badge pendant 2,5 s : OK / = / EXC / X.
- **Notifications Chrome** :
  - à l'activation : connecté (port N) ou injoignable ;
  - nouvelle annonce : au plus 1 toutes les 15 s, silencieuse ;
  - erreurs : « Lance Lancer_Search.bat », « Recharge la page (F5) ».
- **Découverte du serveur** (`trouverServeur`) : port en cache, puis 8777 à 8789, délai de 2,5 s par essai (jusqu'à environ 32 s si le serveur est arrêté). Le premier port qui répond 200 est retenu, même s'il s'agit d'une autre version.
- **Content script** :
  - **Pastille** déplaçable :
    - clic (après 250 ms) bascule ON/OFF ;
    - glisser au-delà de 5 px la déplace, position commune à tous les sites ;
    - double-clic la replace ;
    - 5 états affichés.
  - **Scan** : MutationObserver, défilement (attente de 900 ms) et toutes les 2 s, au plus 6 posts par passe.
    - Sélecteurs `[role=article], article`, sinon `div[aria-posinset], [data-pagelet^=FeedUnit]`.
    - Commentaires imbriqués et textes de moins de 20 caractères ignorés.
    - Signature : hash des 400 premiers caractères.
  - **Extraction** :
    - texte ;
    - permalien, sinon `location#search-<sig>` ;
    - nombre de réponses (X, FB, IG, avec suffixes k/M) ;
    - auteur / profil ;
    - **date de publication** (`time[datetime]`, `data-utime`, aria-label, title, formats relatifs et absolus en français et en anglais).
  - **Marquage** :
    - pertinent : contour vert et étiquette « ✓ Search · type · tarif · publié HH:MM » ;
    - exclu : opacité 0,35 et étiquette rouge ;
    - passage à OFF : marquages et compteurs retirés.
  - Renvoi d'un post si son nombre de réponses change ou si sa date apparaît. Un changement de `cfgv` provoque une ré-analyse complète.
  - Ping toutes les 5 s, même sur OFF.
- **Conclusion** : pour que l'extension fonctionne **sans modification**, la nouvelle application doit garder un **serveur HTTP local** sur 127.0.0.1:8777-8789. Il doit exposer les 4 routes de l'extension, `OPTIONS` et les mêmes contrôles Host/Origin/CORS/PNA. L'alternative Native Messaging (registre, clé fixe, réécriture de l'extension) est écartée pour la v1.

---

## 9. Fonctions cachées et code mort

| Élément | Où | Accessible ? |
|---|---|---|
| Ancienne application **Tkinter** « Veille Clients Vidéo » (1100×650) : onglets Paramètres (recherches, lieux, **flux RSS**), Liens (double-clic, « ouvrir tous les onglets d'un réseau » avec confirmation), Prospects (filtre, **Collecter maintenant**, changement de statut en lot, **Ajouter un lien** manuel avec score 10, **Export CSV** `;` utf-8-sig) | `veille_clients.py` `lancer_gui` | Oui, via `python veille_clients.py` |
| **Collecte automatique** : Reddit (OAuth `reddit_id/secret`, JSON public, RSS de secours), Bing RSS (web), flux RSS | `collecter`, `resultats_reddit/web/rss` | Uniquement via Tkinter |
| `moi.modele` (modèle global) | interface.html | Pris en compte, mais **aucun champ** pour le saisir |
| Clé `fond` | config | Créée par l'interface |
| `ETAT` (collecte), `type_de`, imports `shutil`/`timezone` | V1 | Code mort |

---

## 10. Bugs et risques relevés (dans l'application Python actuelle)

| # | Problème | Gravité |
|---|---|---|
| B1 | La sauvegarde ne contient ni `note`, ni `rappel`, ni `contacte_le` : perte du suivi à la restauration | **Haute (données)** |
| B2 | Config illisible : repli silencieux sur les valeurs par défaut puis écrasement. Écriture non atomique | **Haute (données)** |
| B3 | Restauration non atomique (config remplacée avant les annonces, 500 possible en cours de route) | Haute |
| B4 | `/api/vider` sans sauvegarde préalable | Moyenne |
| B5 | Le menu Réseaux n'a aucun effet sur le tableau des annonces (`actif()`) | Moyenne (fonctionnel) |
| B6 | Lieu détecté en sous-chaîne (« Agen » dans « agence »), calculé sur toutes les régions | Moyenne |
| B7 | Réglages à 0 ramenés à leur valeur par défaut (`x or 60`) ; score 0 → 10 | Faible |
| B8 | Les types par défaut supprimés réapparaissent | Faible |
| B9 | État global sans verrou, connexion SQLite ouverte par requête, sans WAL ni busy_timeout : risque « database is locked » | Moyenne |
| B10 | « Répondre » sur une annonce déjà Relancée ne met à jour ni `contacte_le` ni le rappel | Faible |
| B11 | Arrêt brutal `os._exit` et processus invisible quand la fenêtre est fermée | UX |
| B12 | Pas d'état d'erreur dans l'interface si le serveur s'arrête ; erreurs `fetch` non gérées | UX |
| B13 | Données écrites à côté de l'exe (impossible dans Program Files) | **Bloquant pour l'installation** |
| B14 | L'extension peut se connecter à une autre instance (autre version) sur un port voisin | Moyenne |
| B15 | Tarif « entre X et Y » : le retour arrière de la regex contourne l'exclusion des unités (« entre 100 et 150 invités » donne le prix « 15–100 € »). Trouvé en phase 3 ; **conservé pour la parité**, à trancher | Faible |

---

## 11. Intégration Windows existante

**Aucune** : pas de registre, de zone de notification, de notification Windows, de démarrage automatique, de raccourci ni d'installateur.

- Seul appel au système : `os.startfile(Sauvegardes)`.
- Notifications existantes :
  - bip WebAudio ;
  - compteur dans le titre de la fenêtre ;
  - `chrome.notifications` de l'extension.
- Packaging : PyInstaller onefile, sans icône ni version. Typiquement signalé par SmartScreen et les antivirus (LISEZ_MOI conseille « autoriser Python »).

---

## 12. Points délicats pour la réécriture en Rust

- **Regex avec lookarounds** (`(?<!…)`, `(?!…)`) : le crate `regex` ne les gère pas. Il faut **`fancy-regex`** ou des tests de frontière écrits à la main.
- **Unicode** : NFD, catégorie Mn, `lower()`, `isupper()` (crates `unicode-normalization`, `unicode-general-category`).
- **`round()` bancaire** de Python dans la conversion de devises.
- **Formatage** `"{:,}"` avec la virgule remplacée par une espace.
- **`parse_qsl` / `urlencode`** à reproduire bit à bit, sinon le dédoublonnage casse.
- **Heures locales naïves** et tris lexicographiques des dates.
- **`CONF.update`** : fusion superficielle qui conserve les clés inconnues (`#[serde(flatten)]`).
- **Tests de parité** : un corpus (les 44 textes réels et des cas construits) à comparer entre Python et Rust. Il faut que **Python 3.14 soit installé** pour générer les valeurs de référence.
