# Leçons — migration Search Clients

À relire au début de chaque session. Format : contexte → erreur → règle.

1. **Ne pas présumer qu'un fichier est un doublon d'après sa taille.** (Phase 0) `veille_clients.py` semblait être une copie de `Search_Clients_V1.py` (737 vs 738 lignes) ; c'est en fait le noyau importé + une ancienne app Tkinter. → Toujours vérifier les imports/diff avant de qualifier un fichier.
2. **La stack imposée par CLAUDE.md peut être remplacée par l'utilisateur.** (Phase 1) J'ai planifié Tauri + React comme l'exigeait CLAUDE.md ; l'utilisateur a choisi « Full Rust GPUI ». → Une décision explicite de l'utilisateur prime sur CLAUDE.md : la consigner dans `docs/DECISIONS.md` et ne plus proposer Tauri/React/TS. Quand une consigne est ambiguë (« Full RUST »), poser une question fermée avec les interprétations possibles plutôt que deviner.
3. **Un `cargo build | tail` masque l'échec.** (Phase 2) La compilation a échoué mais la commande a renvoyé 0 à cause du pipe. → Toujours vérifier la présence du binaire ou la ligne `Finished`, ou utiliser `set -o pipefail`.
4. **Vérifier la version de Rust exigée par les dépendances avant de figer la toolchain.** (Phase 2) GPUI 0.3 (edition 2024) utilise `str::trim_prefix`, stable seulement après 1.96. → Toolchain du projet figée sur 1.100.1 dans `rust-toolchain.toml`.
5. **Ne jamais capturer tout l'écran pour vérifier l'UI.** (Phase 2) Une capture plein écran a inclus le contenu personnel de l'utilisateur (navigateur). → Capturer uniquement le rectangle de la fenêtre de l'app (GetWindowRect via le PID), et supprimer la capture après usage.
6. **« Full RUST » est une contrainte globale, pas seulement une stack d'exécution.** (Phase 2) J'ai proposé Python puis Node comme outils de test ; refus net. → Aucun outil non-Rust dans la chaîne (ni runtime, ni test, ni génération). Les références de parité s'écrivent à la main à partir du code Python lu.
7. **Ne pas recopier une approximation d'audit comme valeur attendue d'un test.** (Phase 3) J'ai écrit « 91 mots Gaming » d'après « environ 90 » ; le code Python en a 87. → Les valeurs attendues se comptent dans la source Python (grep/wc), jamais dans un résumé.

## 8. Aucune fenêtre console, jamais (2026-12-16)
- **Erreur** : `windows_subsystem = "windows"` limité au build release ; en debug une fenêtre CMD s'ouvrait à côté de l'app.
- **Règle** : tout binaire ou exemple GUI porte `#![windows_subsystem = "windows"]` sans condition. Les journaux vont dans un fichier (`%LOCALAPPDATA%\SearchClients\logs`), jamais sur une console. Tout processus lancé par l'app (navigateur, etc.) l'est sans fenêtre (`CREATE_NO_WINDOW`). Aucun `.bat` dans la livraison.

## 9. Pas de son au lancement (2026-12-16)
- **Erreur** : le prototype jouait un bip automatique au démarrage pour « prouver » le son.
- **Règle** : une démonstration ne doit pas produire d'effet que l'utilisateur subit (son, fenêtre, notification). Les vérifications passent par une action explicite (bouton, pilote de test) ; en production le son suit exactement la règle Python (nouvelles annonces après le premier chargement, ou réactivation de la cloche).

## 9. Pilote GPUI : il ne voit que les composants de la bibliothèque (2026-12-16)
- **Constat** : `role()` + `aria_label()` sur un `div` ne suffit pas ; le pilote `gpui-kit` ne liste que les éléments enregistrés via `test_support()` (Button, Select, Input…).
- **Règle** : pour les éléments maison, cliquer par coordonnées relevées sur une capture du pilote (`screenshot`) ; écrire les scripts du pilote en UTF-8 **sans BOM**.

## 10. Requêtes de test depuis PowerShell 5.1 : envoyer des octets UTF-8 (2026-12-16)
- **Erreur** : `Invoke-RestMethod -Body "texte accentué"` envoie du Latin-1 → 400 du serveur, pris à tort pour un bug.
- **Règle** : `-Body ([Text.Encoding]::UTF8.GetBytes($json)) -ContentType "application/json; charset=utf-8"`.

## 11. Pas de parcours disque sans limite de temps (2026-12-16)
- **Erreur** : la recherche de l'ancien dossier sur `C:\`, `D:\`… bloquait l'assistant plus de 30 s.
- **Règle** : toute recherche sur disque a un délai maximal et une sortie manuelle.

## 12. GPUI : un seul `.hover()` par élément (2026-12-16)
- **Erreur** : ajouter `.hover()` sur une pilule qui en avait déjà un → panique « hover style already set » au lancement.
- **Règle** : les composants partagés (pilule, bouton) portent le seul `.hover()` ; les variantes changent `bg`/`text_color`, jamais le survol. Lancer l'app (pas seulement compiler) après toute retouche visuelle.

## 13. Superpositions GPUI : l'ordre des enfants fait le z-index (2026-12-16)
- Une barre qui se déplie par-dessus le contenu doit être un enfant **après** le contenu (position absolue) ; l'emplacement dans la rangée est tenu par un espace vide de même largeur. Quand une fenêtre modale s'ouvre au-dessus, replier explicitement (le survol ne se termine jamais).

## 14. GPUI : ne jamais relire une vue depuis son propre gestionnaire (2026-12-16)
- **Piège** : depuis un clic dans `ProfilVue`, appeler `racine.update(...)` qui fait `profil.read(cx)` → double emprunt (panique). Le code d'origine contournait en calculant `modifie` avant l'appel.
- **Règle** : quand une action d'une sous-vue déclenche une logique de la racine qui relit cette sous-vue (fermer, ouvrir une autre fenêtre, enregistrer puis rouvrir), passer par `window.defer(cx, …)`.

## 15. Un en-tête Origin n'est jamais légitime sur /mcp (2026-12-16)
- Les clients MCP (Claude Desktop via le pont stdio, Claude Code) n'envoient pas d'Origin ; toute requête qui en porte vient d'un navigateur ou d'une extension → 403. Tester ce refus à chaque évolution du serveur.

## 16. Suivre les conventions que l'utilisateur utilise déjà (2026-12-16)
- **Correction** : l'entrée MCP écrite (`Search.exe --mcp`, sans jeton) ne ressemblait pas à ses autres serveurs (`npx mcp-remote … --header Authorization: Bearer …`) → « il faut que ça fasse pareil ».
- **Règle** : avant d'écrire dans la configuration d'un outil tiers, regarder les entrées existantes de l'utilisateur et produire le même format (et le même niveau de sécurité), avec un repli seulement si un prérequis manque.

## 17. Un fichier choisi par l'utilisateur s'enregistre tout de suite (2026-12-16)
- **Correction** : « la photo de profil part ». La photo n'entrait dans la config qu'à « Enregistrer » ; fermer Mon profil (brouillon) puis quitter l'app la perdait, alors que le fichier était déjà copié dans `photos/`.
- **Règle** : une action à effet immédiat (choisir / retirer une photo, un fichier importé) est enregistrée aussitôt, pas mise dans un brouillon. Tester la persistance par « enregistrer → rouvrir l'état », pas seulement l'affichage.

## 18. Ne pas confondre les deux sens de l'intégration Claude (2026-12-16)
- **Correction** : l'utilisateur a branché le MCP puis s'attendait à ce que « Générer » marche ; or les boutons demandaient une clé API payante qu'il n'avait pas.
- **Règle** : quand une fonction dépend d'un prérequis (clé, compte, logiciel), utiliser d'abord ce que l'utilisateur a déjà sur son PC (ici Claude Code et son abonnement) et dire clairement dans l'interface quel moyen est utilisé. Expliquer le sens de chaque intégration (MCP : Claude → Search ; boutons : Search → Claude).

## 19. Faire exactement ce qui est demandé, pas une interprétation élargie (2026-12-16)
- **Correction** : « enlève les (tarifs) etc. » voulait dire « enlève le texte entre parenthèses ». J'avais aussi supprimé les tarifs, les crochets, les variables et les lignes « Tarifs : ».
- **Règle** : sur une demande courte et ambiguë, implémenter la lecture la plus littérale et la plus étroite, et proposer le reste en une phrase au lieu de l'implémenter.
- **Outil** : un remplacement perl sur plage multi-lignes (`.*?` jusqu'à un marqueur lointain) peut avaler du code voisin ; borner la plage par le marqueur immédiatement suivant et vérifier par compilation.

## 20. « Ça ne marche pas » : vérifier l'état réel avant de corriger (2026-12-17)
- **Constat** : « Vider la liste » fonctionnait (base réelle à 0 annonce) ; c'est l'extension qui renvoyait les annonces. Le journal (`avant_vider … annonces=0`) et une copie de la base l'ont montré en deux minutes.
- **Règle** : lire le journal et l'état réel (sur une copie) avant de toucher au code ; corriger le comportement attendu par l'utilisateur, pas le symptôme supposé.

## 21. Les versions de test ne doivent pas dépendre de la vraie application (2026-12-17)
- Une instance réelle ouverte (lancée par Claude Desktop via le pont MCP) bloquait les essais pilotés (verrou d'instance + port 8777 → « déjà lancée »). Versions `driver` : verrou et ports séparés.

## 22. Une fenêtre par-dessus doit bloquer la souris, molette comprise (2026-12-17)
- **Correction** : défiler dans Mon profil faisait aussi défiler la liste des annonces derrière. Le voile de la fenêtre recevait les clics mais pas la molette.
- **Règle GPUI** : tout calque modal porte `.occlude()` ; vérifier par un essai piloté « défiler dans la fenêtre et à côté, fermer, la liste n'a pas bougé ». Les états de survol (barre latérale) sont remis à zéro à l'ouverture d'une fenêtre.

## Essais de l'interface : jamais dans le dossier de l'utilisateur (2026-12-17)
- **Erreur** : une version d'essai (pilotée) a été compilée dans `target\debug`, que l'utilisateur et Claude Desktop lancent : elle a remplacé sa version.
- **Règle** : compiler les versions d'essai avec `CARGO_TARGET_DIR` dans le scratchpad (`cible_essai`). Un clic sur la carte se détecte par appui/relâché proches, pas par l'état du glisser (le pilote et Windows envoient des déplacements entre les deux).

## 23. « N'apparaît pas » peut vouloir dire « caché à l'écran » (2026-12-17)
- **Constat** : le favori de la Carte était bien en base et dans la liste, mais coupé en haut (la liste se décalait quand la ligne était mesurée).
- **Règle** : après avoir vérifié la base, rejouer le parcours exact de l'utilisateur en essai piloté et regarder la capture ; une liste GPUI mise à jour doit garder sa position « en haut » explicitement.

## 24. Un correctif d'extension n'agit pas tant que l'ancien script est dans la page
- Recharger une extension ne remplace pas le script des onglets ouverts, et tout ce qu'il a écrit dans le DOM (étiquettes, `data-*`) reste et peut bloquer la nouvelle version.
- Règle : toute marque DOM de l'extension doit pouvoir être reprise par une nouvelle instance ; injecter la nouvelle version dans les onglets ouverts à la mise à jour ; afficher dans l'app la version d'extension connectée et prévenir si elle est périmée.
- Avant de répondre « recharge », vérifier ce qui tourne réellement (processus, version, base) plutôt que supposer.

## 25. Un test négatif doit prouver que l'entrée est vraiment fausse (2026-12-18)
- Le test « signature corrompue refusée » a d'abord échoué. Ce n'était pas une faille : ma « corruption » ne changeait rien (expression régulière qui ne trouvait rien, fichier identique au bon).
- Règle : avant d'interpréter un test négatif, vérifier que l'entrée piégée diffère réellement de la bonne (empreinte, longueur, diff). Avant de conclure à une faille, vérifier le banc d'essai.

## 24. Un bouton partagé entre onglets agit sur ce que l'onglet montre (2026-12-18)
- **Correction** : « Tout supprimer » sur Liens de recherche vidait les annonces (« 0 annonce(s) supprimée(s) ») ; pour l'utilisateur, il ne faisait rien.
- **Règle** : une action de la barre commune (menus) se décide selon `self.onglet` ; vérifier chaque bouton de la barre sur chaque onglet où elle s'affiche.

## 26. « Alléger » ne touche pas à ce qui vient d'être demandé (2026-12-19)
- **Correction** : en allégeant l'interface, j'ai neutralisé les séparateurs colorés du tableau que l'utilisateur venait de demander (« fais des couleurs comme sur l'image ») ; il a demandé de les remettre.
- **Règle** : une demande générale (simplifier, alléger) n'annule pas une demande précise récente ; garder intact ce qui vient d'être livré à sa demande, sauf accord explicite.

## 27. Perl : jamais de `$1` dans une chaîne de remplacement passée en argument (2026-12-19)
- **Erreur (3 fois)** : `r(qr{(...)}, "$1…")` — la chaîne entre guillemets est évaluée avant la recherche, `$1` y est vide : le texte capturé disparaît (CHAMPS vidé, `let abonnements = vec![` perdu, bouton « Installer l'extension » supprimé). Deux fois le compilateur l'a vu, la troisième non (code valide).
- **Règle** : pour garder le texte trouvé, utiliser un remplacement littéral sans capture (réécrire le texte), ou `s/…/…$1…/` direct ; après chaque script, relire le `git diff` des zones touchées, pas seulement la compilation.
- **Rechute (2026-12-19, 4e fois)** : `"\${1}"` dans une chaîne passée à une fonction reste écrit tel quel. **Règle définitive : plus de scripts Perl à capture pour du code Rust ; utiliser l'outil Edit** (ancre exacte), Perl seulement pour un remplacement sans capture.

## 28. Perl encore : délimiteur `|` dans un motif qui contient `|` (2026-12-21)
- **Erreur (5e fois avec Perl)** : `s|…\|…|…|` sur `content.js` et `manifest.json` ; le motif contenait des `|` d'expression régulière JavaScript → remplacement inséré au mauvais endroit dans les deux fichiers (vu au `grep`, fichiers restaurés par `git checkout`).
- **Règle définitive** : aucun remplacement Perl/sed multi-lignes sur un fichier du projet. Outil **Edit** (ancre exacte) pour tout changement ; `sed -i` seulement pour une ligne entière sans caractère spécial, et relire le `git diff`.

## 29. Un filtre se valide sur la base réelle, pas seulement sur des exemples (2026-12-21)
- Le filtre « prestataires » de 5.1.4 passait ses tests mais laissait passer les monteurs qui publient « tags : recherche monteur ». Les publications **ignorées par l'utilisateur** dans `veille.db` (copie) sont la meilleure liste d'exemples ; après le changement, balayer toute la copie de la base et vérifier qu'aucune annonce « À contacter » ni offre d'emploi n'est écartée.
