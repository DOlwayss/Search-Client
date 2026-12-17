# Vérifications avant chaque étape : formatage, clippy (avertissements = erreurs), tests.
# Usage : powershell -ExecutionPolicy Bypass -File check.ps1 [-Paquets search-core,search-server]
param([string]$Paquets = "")

# Continue : cargo écrit sa progression sur stderr ; le code de sortie est vérifié à chaque étape.
$ErrorActionPreference = 'Continue'
Set-Location -LiteralPath $PSScriptRoot

$liste = @($Paquets -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
$cible = if ($liste.Count -gt 0) { $liste | ForEach-Object { '-p'; $_ } } else { @('--workspace') }

function Invoke-Etape([string]$Nom, [string[]]$Arguments) {
    Write-Host "== $Nom" -ForegroundColor Cyan
    & cargo @Arguments
    if ($LASTEXITCODE -ne 0) {
        Write-Host "ÉCHEC : $Nom (code $LASTEXITCODE)" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

Invoke-Etape 'cargo fmt' (@('fmt') + $cible + @('--', '--check'))
Invoke-Etape 'cargo clippy' (@('clippy') + $cible + @('--all-targets', '--', '-D', 'warnings'))
Invoke-Etape 'cargo test' (@('test') + $cible)
Write-Host 'Tout est vert.' -ForegroundColor Green
