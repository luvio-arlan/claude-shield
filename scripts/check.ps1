# Single Source of Truth Quality Gate for Claude Shield on Windows (Local + CI + Release)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$env:PYTHONUTF8 = "1"
$env:PYTHONIOENCODING = "utf-8"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Resolve-Path (Join-Path $ScriptDir "..")
Set-Location $RepoRoot

function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$Label,
        [Parameter(Mandatory = $true)][scriptblock]$Action
    )
    Write-Host $Label
    $global:LASTEXITCODE = 0
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed ($LASTEXITCODE): $Label"
    }
}

$PythonCmd = if (Get-Command python3 -ErrorAction SilentlyContinue) { "python3" } else { "python" }

Invoke-Checked "[1/4] Running AI-Native Garden guardrails..." {
    & $PythonCmd (Join-Path $RepoRoot "scripts/garden-guard.py")
}

Invoke-Checked "[2/4] Testing Guardian Registry & Phone Check Relay..." {
    & $PythonCmd -B -m unittest discover -s server/guardian-registry -p "test_*.py"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    node --test (Join-Path $RepoRoot "server/phone-check-relay/test_relay.mjs")
}

Invoke-Checked "[3/4] Running Rust clippy (-D warnings) on core..." {
    cargo clippy --manifest-path (Join-Path $RepoRoot "core/Cargo.toml") --all-targets --quiet -- -D warnings
}

Invoke-Checked "[4/4] Running Rust test suite on core..." {
    cargo test --manifest-path (Join-Path $RepoRoot "core/Cargo.toml") --quiet
}

$WinFwManifest = Join-Path $RepoRoot "windows/firewall-svc/Cargo.toml"
if (Test-Path $WinFwManifest) {
    Invoke-Checked "[Win-FW] Clippy + tests on windows/firewall-svc..." {
        cargo clippy --manifest-path $WinFwManifest --all-targets --quiet -- -D warnings
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo test --manifest-path $WinFwManifest --quiet
    }
}

$WinAegisManifest = Join-Path $RepoRoot "windows/aegis/Cargo.toml"
if (Test-Path $WinAegisManifest) {
    Invoke-Checked "[Win-Aegis] Clippy + tests on windows/aegis..." {
        cargo clippy --manifest-path $WinAegisManifest --all-targets --quiet -- -D warnings
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo test --manifest-path $WinAegisManifest --quiet
    }
}

$WinAppDir = Join-Path $RepoRoot "windows/app"
$WinTauriManifest = Join-Path $WinAppDir "src-tauri/Cargo.toml"
if (Test-Path (Join-Path $WinAppDir "package.json")) {
    Invoke-Checked "[Win-UI] Typecheck, lint, unit tests & production build..." {
        Push-Location $WinAppDir
        try {
            pnpm run typecheck
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            pnpm run lint
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            pnpm run test:unit
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            pnpm run build
        } finally {
            Pop-Location
        }
    }
}
if (Test-Path $WinTauriManifest) {
    Invoke-Checked "[Win-Tauri] Clippy + tests on windows/app/src-tauri..." {
        cargo clippy --manifest-path $WinTauriManifest --all-targets --quiet -- -D warnings
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo test --manifest-path $WinTauriManifest --quiet
    }
}

Write-Host "All Claude Shield Windows quality gates passed."
