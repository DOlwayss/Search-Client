# Search Clients 5.1 — installer, tester, construire

## Installer
1. Lance `app-rust\target\installateurs\Search_5.1.0_x64-setup.exe` (aucun droit administrateur demandé ; installé dans `%LOCALAPPDATA%\Search Clients`).
2. Ouvre **Search Clients** depuis le menu Démarrer.
3. Au premier lancement, l'assistant cherche les données de l'ancienne version (10 s au plus) et les reprend après une copie de sécurité ; sinon il propose de choisir le dossier, d'importer une sauvegarde `.json` ou de commencer à zéro. L'ancien dossier n'est jamais modifié.

## Extension Chrome (3.2)

La 3.2 ajoute LinkedIn, Indeed, HelloWork, France Travail et Welcome to the Jungle. Si la 3.1 est déjà installée : page des extensions du navigateur → « Search - Envoyer » → bouton Recharger (↻), puis accepter les nouveaux sites.

Dans Search : clique sur la pastille « Extension » en haut (ou Sauvegarde › Outils › « Installer l'extension Chrome… »). La fenêtre ouvre `chrome://extensions`, copie le chemin du dossier et affiche en direct quand l'extension est branchée. Dans Chrome : Mode développeur → « Charger l'extension non empaquetée » → Ctrl+V → « Sélectionner un dossier » → épingler l'icône (puzzle 🧩) et la passer sur ON.

## Où sont les fichiers
- Données : `%APPDATA%\SearchClients` (`veille.db`, `config_v1.json`, `Sauvegardes\`).
- Journaux : `%LOCALAPPDATA%\SearchClients\logs` (14 jours).
- Désinstaller : Paramètres Windows → Applications → Search Clients (les données sont conservées).

## Construire (développeurs)
Depuis `app-rust\` : `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, puis `cargo packager --release -c Packager.toml` (NSIS + MSI dans `target\installateurs`).

## Assistant IA et Claude (MCP)

- **Boutons IA** (Mon profil › modèle de message, fiche › message proposé) : ils passent par **Claude Code** s'il est installé et connecté (ton abonnement Claude, rien à configurer). Sinon, ouvre **Assistant IA** (barre de gauche), colle une clé API Anthropic (créée sur console.anthropic.com › API Keys ; usage facturé par Anthropic), « Enregistrer la clé ». La clé est chiffrée par Windows dans `%APPDATA%\SearchClients\ia.json`. C'est le seul cas où Search se connecte à Internet, et seulement quand tu appuies sur un bouton.
- **Claude Desktop** : Assistant IA › « Ajouter Search à Claude Desktop », puis quitter et rouvrir Claude Desktop. Entrée ajoutée (même format que les autres serveurs MCP HTTP) : `"search-clients": { "command": "npx", "args": ["-y", "mcp-remote", "http://127.0.0.1:8777/mcp", "--header", "Authorization: Bearer <jeton>"] }`. Sans Node.js : `Search.exe --mcp`.
- **Claude Code** : Assistant IA › « Copier la commande Claude Code » (elle contient l'adresse et le jeton).
- **Jeton** : `%APPDATA%\SearchClients\mcp_jeton.txt`, créé au premier lancement ; sans lui, `/mcp` répond 401. Le supprimer en crée un nouveau (il faut alors recliquer sur le bouton).
- Chaque modification faite par Claude est précédée d'une copie `Sauvegardes\avant_mcp_*.json`.

## Carte des commerces (onglet « Carte »)

- Renseigne **Ville**, **Code postal** et **Rayon (km)** dans Mon profil (section « Ma zone de prospection »), ou appuie sur **Cibler** dans la Carte (localisation Windows : Paramètres › Confidentialité et sécurité › Localisation, « Autoriser les applications de bureau »).
- La Carte se connecte à OpenStreetMap (recherche de la ville, liste des commerces), à OpenFreeMap (fond de carte) et, à l'ouverture d'une fiche, au site du commerce. Rien d'autre ne part.
- Les commerces proches sont regroupés en bulles avec leur nombre : clique une bulle pour zoomer, puis un marqueur pour ouvrir sa fiche.
- **Mettre en favori** (dans la fiche) ajoute le commerce à la liste des **Annonces**, réseau « Carte » ; « Retirer des favoris » l'enlève.
- Aux heures chargées, les serveurs publics d'OpenStreetMap peuvent mettre jusqu'à 2 minutes ; chaque recherche est gardée 7 jours sur le PC.

## Mises à jour (bouton « Mises à jour » de la barre latérale)
- **Dans l'application :** le bouton cherche la dernière version publiée sur GitHub
  (`https://github.com/DOlwayss/Search-Client/releases/latest/download/latest.json`). S'il y en a
  une plus récente, il affiche ses nouveautés. « Installer et redémarrer » télécharge
  l'installateur, **vérifie sa signature**, puis lance l'installation en mode passif (barre de
  progression seule). Search se ferme puis se rouvre. Les données (`%APPDATA%\SearchClients`)
  ne sont pas touchées.
- **Signature :** chaque installateur est signé avec la clé privée
  `%USERPROFILE%\.search-clients\cle-mise-a-jour.key`, qui reste **hors du dépôt**.
  L'application refuse toute mise à jour dont la signature ne correspond pas à sa clé publique
  (`crates/app/src/maj.rs`). **À sauvegarder :** si cette clé est perdue, les installations
  existantes ne pourront plus recevoir de mise à jour. Il faudra alors réinstaller à la main une
  version qui contient une nouvelle clé.
- **Publier une version :**
  1. Augmente la version dans `app-rust/Cargo.toml` (`[workspace.package] version`) et dans
     `app-rust/Packager.toml`.
  2. Commite et pousse.
  3. Depuis `app-rust`, lance `.\publier.ps1 -Notes "Ce qui change"`.
  Le script lance les tests, construit les installateurs signés, écrit `latest.json`, puis
  crée la Release GitHub `vX.Y.Z` avec le `.exe`, le `.msi` et `latest.json`. Ajoute
  `-Brouillon` pour relire la Release sur GitHub avant de la publier.
