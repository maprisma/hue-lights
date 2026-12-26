param(
    [switch]$BundleOnly,
    [switch]$SkipSmoke
)

$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$WinApp = Join-Path $Root 'windows_app'
$Stage = Join-Path $Root 'windows_stage'
$OutZip = Join-Path $Root 'Maprisma-Lights-Windows-x64.zip'
$OutSha = "$OutZip.sha256"

# Pinned official CPython 3.13.9 embeddable amd64 runtime
$PyVersion = '3.13.9'
$PyUrl = "https://www.python.org/ftp/python/$PyVersion/python-$PyVersion-embed-amd64.zip"
$PyExpectedSha256 = '91d828c2da3a029b41699e918674a0cb379c02cf20dab9c501306885f837402a'
$PyZipCache = Join-Path ([System.IO.Path]::GetTempPath()) "maprisma-python-$PyVersion-embed-amd64.zip"

if (-not $BundleOnly) {
    Push-Location $WinApp
    try {
        cargo test --locked
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
        cargo build --release --locked --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

$ReleaseDir = Join-Path $WinApp 'target\x86_64-pc-windows-msvc\release'
$MainExe = Join-Path $ReleaseDir 'Maprisma-Lights.exe'
$CapExe = Join-Path $ReleaseDir 'maprisma-lights-capture.exe'
if (-not (Test-Path $MainExe)) { throw "Missing release binary: $MainExe" }
if (-not (Test-Path $CapExe)) { throw "Missing capture binary: $CapExe" }

$DownloadNeeded = $true
if (Test-Path $PyZipCache) {
    $CachedHash = (Get-FileHash -Algorithm SHA256 $PyZipCache).Hash.ToLowerInvariant()
    if ($CachedHash -eq $PyExpectedSha256) {
        $DownloadNeeded = $false
    } else {
        Remove-Item -Force $PyZipCache
    }
}
if ($DownloadNeeded) {
    Write-Host "Downloading official CPython $PyVersion embeddable runtime..."
    Invoke-WebRequest -Uri $PyUrl -OutFile $PyZipCache -UseBasicParsing
    $ActualHash = (Get-FileHash -Algorithm SHA256 $PyZipCache).Hash.ToLowerInvariant()
    if ($ActualHash -ne $PyExpectedSha256) {
        Remove-Item -Force $PyZipCache -ErrorAction SilentlyContinue
        throw "Python embeddable SHA-256 mismatch: expected $PyExpectedSha256, got $ActualHash"
    }
}

if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'runtime\python') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'runtime\bin') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'scripts') | Out-Null

Expand-Archive -Path $PyZipCache -DestinationPath (Join-Path $Stage 'runtime\python') -Force
Copy-Item $MainExe (Join-Path $Stage 'Maprisma-Lights.exe') -Force
Copy-Item $CapExe (Join-Path $Stage 'runtime\bin\maprisma-lights-capture.exe') -Force
Copy-Item (Join-Path $Root 'LICENSE') (Join-Path $Stage 'LICENSE.txt') -Force

foreach ($py in @('hue-lights.py', 'hue_platform.py', 'hue_providers.py', 'hue-ai.py', 'hue-mcp.py')) {
    $src = Join-Path $Root "scripts\$py"
    if (-not (Test-Path $src)) { throw "Missing script: $src" }
    Copy-Item $src (Join-Path $Stage "scripts\$py") -Force
}

if (-not $SkipSmoke) {
    $BundledPy = Join-Path $Stage 'runtime\python\python.exe'
    $PyCheck = & $BundledPy -I -B -X utf8 -c "import ssl, socket, json, msvcrt, ctypes; print('py-ok')"
    if ($LASTEXITCODE -ne 0 -or $PyCheck.Trim() -ne 'py-ok') {
        throw "Bundled Python stdlib verification failed"
    }

    $TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("hue-stage-smoke-" + [System.Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
    $OldXdg = $env:XDG_CONFIG_HOME
    try {
        $env:XDG_CONFIG_HOME = $TmpDir
        $StageExe = Join-Path $Stage 'Maprisma-Lights.exe'
        $ManifestRaw = Get-Content (Join-Path $WinApp 'Cargo.toml') -Raw
        if ($ManifestRaw -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
            throw "Could not parse package version from Cargo.toml"
        }
        $AppVersion = $Matches[1]
        $SmokePy = @'
import json, os, subprocess, sys
exe = sys.argv[1]
expected_ver = sys.argv[2]
payload = "\n".join([
    json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    json.dumps({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
    json.dumps({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "hue_status", "arguments": {}}}),
]).encode("utf-8") + b"\n"
proc = subprocess.run([exe, "--mcp"], input=payload, capture_output=True, timeout=15)
if proc.returncode != 0:
    raise SystemExit(f"MCP exited {proc.returncode}: {proc.stderr.decode('utf-8', 'replace')}")
lines = [ln for ln in proc.stdout.decode("utf-8").splitlines() if ln.strip()]
if len(lines) != 3:
    raise SystemExit(f"Expected 3 MCP responses, got {len(lines)}: {proc.stdout!r}")
r1, r2, r3 = (json.loads(ln) for ln in lines)
assert r1.get("id") == 1 and r1["result"]["protocolVersion"] == "2025-03-26" and r1["result"]["serverInfo"]["version"] == expected_ver, r1
assert r2.get("id") == 2 and "error" not in r2, r2
status_body = json.loads(r3["result"]["content"][0]["text"])
assert r3.get("id") == 3 and "error" not in r3 and status_body.get("phase") == "unpaired", r3
print("Staged MCP smoke test passed (3/3 validated JSON-RPC responses).")
'@
        $SmokePy | & $BundledPy -I -B -X utf8 - $StageExe $AppVersion
        if ($LASTEXITCODE -ne 0) {
            throw "Staged Maprisma-Lights.exe --mcp smoke test failed ($LASTEXITCODE)"
        }
    } finally {
        if ($null -eq $OldXdg) {
            Remove-Item Env:XDG_CONFIG_HOME -ErrorAction SilentlyContinue
        } else {
            $env:XDG_CONFIG_HOME = $OldXdg
        }
        Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
    }
}

if (Test-Path $OutZip) { Remove-Item -Force $OutZip }
Compress-Archive -Path "$Stage\*" -DestinationPath $OutZip -Force
$Hash = (Get-FileHash -Algorithm SHA256 $OutZip).Hash.ToLowerInvariant()
"$Hash  Maprisma-Lights-Windows-x64.zip" | Set-Content -NoNewline -Path $OutSha
Write-Host "Bundled $OutZip (sha256: $Hash)"
