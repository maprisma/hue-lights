param(
    [string]$Version = '',
    [string]$SourceDir = '',
    [string]$OutputDir = ''
)

$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ([string]::IsNullOrWhiteSpace($Version)) {
    $CargoToml = Join-Path $RepoRoot 'windows_app\Cargo.toml'
    $InPkg = $false
    foreach ($Line in Get-Content -LiteralPath $CargoToml) {
        if ($Line -match '^\s*\[([^\]]+)\]\s*$') { $InPkg = ($Matches[1].Trim() -eq 'package'); continue }
        if ($InPkg -and $Line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
    }
    if ([string]::IsNullOrWhiteSpace($Version)) { throw "Could not determine version from $CargoToml" }
}
$UsingDefaultSource = [string]::IsNullOrWhiteSpace($SourceDir)
if ($UsingDefaultSource) {
    $SourceDir = Join-Path $RepoRoot 'windows_stage'
}
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = $RepoRoot
}

if (-not (Test-Path -LiteralPath $SourceDir)) {
    throw "Source directory not found: $SourceDir"
}
$SourceDir = (Resolve-Path -LiteralPath $SourceDir).Path
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$OutputDir = (Resolve-Path -LiteralPath $OutputDir).Path

$MainExe = Join-Path $SourceDir 'Maprisma-Lights.exe'
if (-not (Test-Path -LiteralPath $MainExe)) {
    throw "Release executable not found: $MainExe. Build/stage the Windows release first."
}

$Iscc = $null
$Cmd = Get-Command iscc -ErrorAction SilentlyContinue
if ($Cmd) {
    $Iscc = $Cmd.Source
} else {
    foreach ($Candidate in @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )) {
        if ($Candidate -and (Test-Path -LiteralPath $Candidate)) {
            $Iscc = $Candidate
            break
        }
    }
}
if (-not $Iscc) {
    throw "Inno Setup 6 compiler (ISCC.exe) not found. Install JRSoftware.InnoSetup."
}

$IssPath = Join-Path $PSScriptRoot 'installer.iss'
& $Iscc "/DAppVersion=$Version" "/DSourceDir=$SourceDir" "/DOutputDir=$OutputDir" $IssPath
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe failed with exit code $LASTEXITCODE"
}

$OutName = 'Maprisma-Lights-Setup-Windows-x64.exe'
$OutExe = Join-Path $OutputDir $OutName
if (-not (Test-Path -LiteralPath $OutExe)) {
    throw "Expected installer was not created: $OutExe"
}

$Hash = (Get-FileHash -LiteralPath $OutExe -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$OutExe.sha256", "$Hash  $OutName`n", [Text.Encoding]::ASCII)
Write-Host "Built $OutExe ($Version) SHA-256 $Hash"
