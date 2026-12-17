# Search Clients

Application Windows de veille pour vidéastes. Elle repère les annonces publiées sur Facebook,
Instagram, X, LinkedIn et les sites d'emploi (Indeed, HelloWork, France Travail, Welcome to the
Jungle), aide à y répondre et à suivre les contacts. Elle propose aussi une carte des commerces
proches. Tout reste sur le PC de l'utilisateur.

100 % Rust, interface native GPUI ; extension navigateur Chrome / Brave / Edge.

## Structure

| Dossier | Contenu |
|---|---|
| `app-rust/crates/core` | Logique métier : base SQLite, règles de tri des annonces, carte, sauvegardes, migration depuis l'ancienne version |
| `app-rust/crates/server` | Serveur local (127.0.0.1) qui reçoit les annonces de l'extension, et serveur MCP |
| `app-rust/crates/app` | Application GPUI : écrans, zone de notification, mises à jour |
| `app-rust/packaging/nsis` | Modèle de l'installateur Windows |
| `Extension_Navigateur` | Extension navigateur (Manifest V3) |
| `docs` | Audit, spécification fonctionnelle, décisions d'architecture, installation |
| `tasks` | Suivi des tâches et leçons apprises |

## Développer

Depuis `app-rust` :

```powershell
cargo run -p search-app                        # lancer l'application
.\check.ps1                                    # fmt + clippy (-D warnings) + tests
cargo packager --release                       # installateurs .exe (NSIS) et .msi
cargo run -p search-app --example images_installateur   # régénérer les images de l'installateur
```

## Publier une version

Voir [docs/INSTALLATION.md](docs/INSTALLATION.md#mises-à-jour-bouton--mises-à-jour--de-la-barre-latérale) :
augmenter la version, puis lancer `.\publier.ps1 -Notes "…"`. Les applications installées la
proposent alors via leur bouton « Mises à jour ».
