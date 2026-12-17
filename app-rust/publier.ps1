<#
  Publie une nouvelle version de Search Clients sur GitHub Releases : c'est là que le bouton
  « Mises à jour » de l'application va la chercher.

  Usage, depuis app-rust :
      .\publier.ps1 -Notes "Ce qui change dans cette version"
      .\publier.ps1 -Notes "..." -Brouillon     # Release en brouillon, à relire sur GitHub

  Avant : augmenter la version dans Cargo.toml ([workspace.package] version) ET dans
  Packager.toml (les deux doivent être égales), commiter et pousser.

  Prérequis : gh connecté (gh auth status) ; clé privée de signature dans
  %USERPROFILE%\.search-clients\cle-mise-a-jour.key. Elle ne doit jamais aller dans le dépôt :
  sans elle, plus aucune mise à jour ne peut être publiée pour les installations existantes.
#>
param(
    [Parameter(Mandatory = $true)][string]$Notes,
    [string]$Cle = (Join-Path $env:USERPROFILE ".search-clients\cle-mise-a-jour.key"),
    [switch]$Brouillon
)
# Continue : sous Windows PowerShell 5.1, la moindre sortie d'erreur d'un programme (gh, cargo)
# deviendrait fatale avec « Stop ». Le code de retour de chaque commande est vérifié à la main.
$ErrorActionPreference = 'Continue'
Set-Location $PSScriptRoot
$depot = 'DOlwayss/Search-Client'

function Lire-Version($fichier) {
    $m = Select-String -Path $fichier -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $m) { throw "Version introuvable dans $fichier" }
    $m.Matches[0].Groups[1].Value
}
$version = Lire-Version 'Cargo.toml'
$versionPaquet = Lire-Version 'Packager.toml'
if ($version -ne $versionPaquet) { throw "Versions différentes : Cargo.toml $version, Packager.toml $versionPaquet" }
if (-not (Test-Path $Cle)) { throw "Clé privée introuvable : $Cle" }
$tag = "v$version"

& gh release view $tag --repo $depot *> $null
if ($LASTEXITCODE -eq 0) { throw "La release $tag existe déjà : augmente la version dans Cargo.toml et Packager.toml." }
if (git status --porcelain) { Write-Warning "Des modifications ne sont pas commitées : la Release sera faite sur le dernier commit poussé." }

Write-Host "Vérifications (tests)…"
cargo test --workspace --quiet
if ($LASTEXITCODE -ne 0) { throw "Tests en échec : publication annulée." }

Write-Host "Installateurs signés de la version $version…"
cargo packager --release -k $Cle --password=
if ($LASTEXITCODE -ne 0) { throw "cargo packager a échoué." }

$dossier = 'target\installateurs'
$exe = Join-Path $dossier "Search_${version}_x64-setup.exe"
$msi = Join-Path $dossier "Search_${version}_x64_fr-FR.msi"
$sig = "$exe.sig"
foreach ($f in @($exe, $msi, $sig)) { if (-not (Test-Path $f)) { throw "Fichier attendu absent : $f" } }

# Manifeste lu par l'application (format « static » de cargo-packager-updater).
$manifeste = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
            signature = (Get-Content $sig -Raw).Trim()
            url       = "https://github.com/$depot/releases/download/$tag/Search_${version}_x64-setup.exe"
            format    = 'nsis'
        }
    }
}
$json = Join-Path $dossier 'latest.json'
# UTF-8 sans BOM : un BOM rendrait le manifeste illisible pour l'application.
[IO.File]::WriteAllText((Resolve-Path $dossier).Path + '\latest.json', ($manifeste | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

$options = @('--repo', $depot, '--title', "Search Clients $version", '--notes', $Notes)
if ($Brouillon) { $options += '--draft' }
& gh release create $tag $exe $msi $json @options
if ($LASTEXITCODE -ne 0) { throw "gh release create a échoué." }
Write-Host "Publié : https://github.com/$depot/releases/tag/$tag"
if ($Brouillon) { Write-Host "Brouillon : les applications ne la verront qu'une fois publiée sur GitHub." }
