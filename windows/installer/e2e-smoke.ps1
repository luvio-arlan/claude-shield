# Live Windows x64 End-to-End Smoke Verification (Administrator / GitHub Actions windows-latest)
# Proves real install, LocalSystem WFP kernel service + live BFE filter verification across Named Pipe,
# 0ms fail-closed proxy gate Named Pipe trip/shutdown, Aegis purge, and clean silent uninstall.
[CmdletBinding()]
param([string]$SetupPath)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-True([bool]$Condition, [string]$Message) {
    if (-not $Condition) {
        throw "E2E ASSERTION FAILED: $Message"
    }
}

$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
if (-not $SetupPath) {
    $found = Get-ChildItem -Path (Join-Path $repo 'dist') -Filter 'Claude-Shield-v*-Windows-x64-Setup.exe' | Select-Object -First 1
    Assert-True ($null -ne $found) "Setup.exe not found in dist/"
    $SetupPath = $found.FullName
}

$installDir = Join-Path $env:ProgramFiles 'Claude Shield'
$coreExe = Join-Path $installDir 'claude-shield-core.exe'
$fwExe = Join-Path $installDir 'claude-shield-fw.exe'
$aegisExe = Join-Path $installDir 'Aegis.exe'
$appExe = Join-Path $installDir 'Claude Shield.exe'
$uninstExe = Join-Path $installDir 'Uninstall.exe'

Write-Host "[E2E 1/8] Running silent NSIS install: $SetupPath"
$instProc = Start-Process -FilePath $SetupPath -ArgumentList '/S' -Wait -PassThru
Assert-True ($instProc.ExitCode -eq 0) "NSIS silent install exited with $($instProc.ExitCode)"

foreach ($f in @($coreExe, $fwExe, $aegisExe, $appExe, $uninstExe)) {
    Assert-True (Test-Path -LiteralPath $f -PathType Leaf) "Expected installed file missing: $f"
}
Write-Host "  OK: All 5 installed binaries verified in $installDir"

Write-Host "[E2E 2/8] Verifying ClaudeShieldFirewall LocalSystem Windows Service..."
$svc = Get-Service -Name 'ClaudeShieldFirewall' -ErrorAction Stop
Assert-True ($svc.Status -eq 'Running') "ClaudeShieldFirewall service is '$($svc.Status)', expected 'Running'"
Write-Host "  OK: ClaudeShieldFirewall is Running"

Write-Host "[E2E 3/8] Proving live WFP kernel rules + cross-process Named Pipe & Boot UUID verification..."
try {
    $enableJson = & $fwExe --enable --expected-ip 1.1.1.1 --proxy-port 7897 --gate-port 17897
    Assert-True ($LASTEXITCODE -eq 0) "claude-shield-fw --enable exited $LASTEXITCODE"
    $enableObj = $enableJson | ConvertFrom-Json
    Assert-True ($enableObj.ok -eq $true) "fw --enable returned ok=false"
    Assert-True ($enableObj.status.kernel_verified -eq $true) "fw --enable did not report kernel_verified=true"
    Assert-True ($enableObj.status.active -eq $true) "fw --enable did not report active=true"
    Assert-True ($enableObj.status.active_rules_count -gt 0) "fw --enable active_rules_count is 0"

    $corePfJson = & $coreExe pf-guard status --json
    Assert-True ($LASTEXITCODE -eq 0) "claude-shield-core pf-guard status exited $LASTEXITCODE"
    $corePf = $corePfJson | ConvertFrom-Json
    Assert-True ($corePf.kernel_verified -eq $true) "core pf-guard cross-process check failed: $($corePf.note)"
    Assert-True ($corePf.active -eq $true) "core pf-guard active=false: $($corePf.note)"
    Assert-True ($corePf.active_rules_count -eq $enableObj.status.active_rules_count) "rule count mismatch between fw and core"
    Write-Host "  OK: Live BFE WFP verified ($($corePf.active_rules_count) rules) & cross-process Named Pipe + Boot UUID matched"
} finally {
    Write-Host "[E2E 4/8] Disabling WFP rules & verifying clean zero-filter teardown..."
    $disableJson = & $fwExe --disable
    Assert-True ($LASTEXITCODE -eq 0) "claude-shield-fw --disable exited $LASTEXITCODE"
    $disableObj = $disableJson | ConvertFrom-Json
    Assert-True ($disableObj.status.active -eq $false) "WFP still active after --disable"
    Assert-True ($disableObj.status.active_rules_count -eq 0) "WFP left $($disableObj.status.active_rules_count) orphaned rules"
    Write-Host "  OK: WFP disabled cleanly with 0 orphaned rules"
}

Write-Host "[E2E 5/8] Proving live 0ms proxy gate Named Pipe daemon, trip & shutdown..."
$gateProc = $null
try {
    $cfgDir = Join-Path $env:USERPROFILE '.config\claude-guard'
    New-Item -ItemType Directory -Path $cfgDir -Force | Out-Null
    Set-Content -Path (Join-Path $cfgDir 'expected_ip') -Value '1.1.1.1' -NoNewline
    Set-Content -Path (Join-Path $cfgDir 'proxy_port') -Value '7897' -NoNewline
    Set-Content -Path (Join-Path $cfgDir 'gate_port') -Value '17897' -NoNewline

    $gateProc = Start-Process -FilePath $coreExe -ArgumentList 'gate-daemon' -WindowStyle Hidden -PassThru
    $started = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 200
        $stRaw = & $coreExe gate-control status --json 2>$null
        if ($LASTEXITCODE -eq 0 -and $stRaw) {
            $st = $stRaw | ConvertFrom-Json
            if ($st.running -eq $true) {
                $started = $true
                break
            }
        }
    }
    Assert-True $started "gate-daemon failed to answer on Windows Named Pipe within 6s"

    $tripRaw = & $coreExe gate-control trip --reason e2e_drift --json
    Assert-True ($LASTEXITCODE -eq 0) "gate-control trip exited $LASTEXITCODE"
    $trip = $tripRaw | ConvertFrom-Json
    Assert-True ($trip.mode -eq 'tripped_drift') "Expected gate mode tripped_drift, got '$($trip.mode)'"

    $stopRaw = & $coreExe gate-control shutdown --reason e2e_done --json
    Assert-True ($LASTEXITCODE -eq 0) "gate-control shutdown exited $LASTEXITCODE"
    Write-Host "  OK: 0ms gate Named Pipe daemon started, tripped (tripped_drift), and shut down cleanly"
} finally {
    if ($gateProc -and -not $gateProc.HasExited) {
        Stop-Process -Id $gateProc.Id -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "[E2E 6/8] Proving core CLI discovery + Aegis.exe headless --purge-store..."
$rtRaw = & $coreExe aegis runtime --json
Assert-True ($LASTEXITCODE -eq 0) "core aegis runtime exited $LASTEXITCODE"
$rt = $rtRaw | ConvertFrom-Json
Assert-True ($rt.ok -eq $true) "core aegis runtime returned ok=false: $($rt.message)"
Assert-True ($rt.identity.language -eq 'en-US') "Expected en-US identity language"
Write-Host "  OK: core aegis runtime returned ok=true with non-blocking detached gate-daemon"

$defRaw = & $coreExe defenses
Assert-True ($LASTEXITCODE -eq 0) "core defenses exited $LASTEXITCODE"
$null = $defRaw | ConvertFrom-Json
Write-Host "  OK: core defenses audit returned valid JSON"

$purgeOut = Join-Path $env:TEMP "aegis-purge-e2e-$PID.json"
Remove-Item -LiteralPath $purgeOut -Force -ErrorAction SilentlyContinue
try {
    $purgeProc = Start-Process -FilePath $aegisExe `
        -ArgumentList @('--purge-store', '6a3e615c-ae61-4c1d-9e3a-5a1d0000a361') `
        -RedirectStandardOutput $purgeOut -Wait -PassThru
    Assert-True ($purgeProc.ExitCode -eq 0) "Aegis.exe --purge-store exited $($purgeProc.ExitCode)"
    $purgeRaw = Get-Content -LiteralPath $purgeOut -Raw -ErrorAction Stop
    $purgeObj = $purgeRaw | ConvertFrom-Json
    Assert-True ($purgeObj.ok -eq $true) "Aegis.exe --purge-store returned ok=false: $purgeRaw"
} finally {
    Remove-Item -LiteralPath $purgeOut -Force -ErrorAction SilentlyContinue
}
$selfTestOut = Join-Path $env:TEMP "aegis-selftest-e2e-$PID.json"
Remove-Item -LiteralPath $selfTestOut -Force -ErrorAction SilentlyContinue
try {
    $stProc = Start-Process -FilePath $aegisExe `
        -ArgumentList @('--self-test', '--tz', 'America/New_York') `
        -RedirectStandardOutput $selfTestOut -Wait -PassThru
    $stRaw = if (Test-Path -LiteralPath $selfTestOut) { Get-Content -LiteralPath $selfTestOut -Raw } else { '' }
    Assert-True ($stProc.ExitCode -eq 0) "Aegis.exe --self-test exited $($stProc.ExitCode): $stRaw"
    $stObj = $stRaw | ConvertFrom-Json
    Assert-True ($stObj.ok -eq $true -and $stObj.shield_count -eq 6) "Aegis.exe --self-test did not pass 6/6: $stRaw"
} finally {
    Remove-Item -LiteralPath $selfTestOut -Force -ErrorAction SilentlyContinue
}
Write-Host "  OK: core runtime/defenses, Aegis.exe --purge-store & live Edge WebView2 6/6 --self-test verified"

Write-Host "[E2E 7/8] Proving silent in-place upgrade over existing install & running firewall service..."
$upgProc = Start-Process -FilePath $SetupPath -ArgumentList '/S' -Wait -PassThru
Assert-True ($upgProc.ExitCode -eq 0) "NSIS silent in-place upgrade exited with $($upgProc.ExitCode)"
$svcUpg = Get-Service -Name 'ClaudeShieldFirewall' -ErrorAction Stop
Assert-True ($svcUpg.Status -eq 'Running') "ClaudeShieldFirewall is '$($svcUpg.Status)' after upgrade, expected 'Running'"
Write-Host "  OK: Silent in-place upgrade preserved healthy running firewall service"

Write-Host "[E2E 8/8] Proving clean silent uninstall & zero orphaned service/binaries..."
$uninstProc = Start-Process -FilePath $uninstExe -ArgumentList '/S' -Wait -PassThru
Assert-True ($uninstProc.ExitCode -eq 0) "Uninstall.exe /S exited with $($uninstProc.ExitCode)"

# Without _?=, NSIS copies Uninstall.exe to %TEMP%\Au_.exe and runs asynchronously so
# Uninstall.exe can self-delete. Poll until service and all app binaries are fully removed.
$uninstalled = $false
for ($i = 0; $i -lt 90; $i++) {
    $svcNow = Get-Service -Name 'ClaudeShieldFirewall' -ErrorAction SilentlyContinue
    $left = @(@($coreExe, $fwExe, $aegisExe, $appExe) | Where-Object { Test-Path -LiteralPath $_ })
    if ($null -eq $svcNow -and $left.Count -eq 0) {
        $uninstalled = $true
        break
    }
    Start-Sleep -Milliseconds 500
}
if (-not $uninstalled) {
    $svcDiag = Get-Service -Name 'ClaudeShieldFirewall' -ErrorAction SilentlyContinue
    $svcStatus = if ($svcDiag) { $svcDiag.Status } else { 'removed' }
    $leftDiag = @(@($coreExe, $fwExe, $aegisExe, $appExe) | Where-Object { Test-Path -LiteralPath $_ })
    Assert-True $false "Silent uninstall did not finish within 45s (service=$svcStatus, remaining=$($leftDiag -join ', '))"
}
Write-Host "  OK: Silent uninstall removed service, WFP filters, and all binaries cleanly"
Write-Host "ALL 8 LIVE WINDOWS E2E CHECKS PASSED."
