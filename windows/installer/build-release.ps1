[CmdletBinding()]
param(
    [string]$Version,
    [switch]$SkipFrontendBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

function Get-Tool([string]$Name) {
    (Get-Command -Name $Name -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
}

function Invoke-Checked([string]$Tool, [string[]]$Arguments) {
    & $Tool @Arguments | Out-Host
    if ($LASTEXITCODE -ne 0) {
        throw "$(Split-Path -Leaf $Tool) exited with code $LASTEXITCODE."
    }
}

function Build-Binary([string]$Manifest, [string]$Bin, [string[]]$ExtraArguments) {
    $manifestPath = (Resolve-Path -LiteralPath (Join-Path $repo $Manifest)).Path
    $arguments = @('build', '--manifest-path', $manifestPath, '--release', '--target',
        'x86_64-pc-windows-msvc', '--message-format=json-render-diagnostics')
    if ($Bin) { $arguments += @('--bin', $Bin) }
    if ($ExtraArguments) { $arguments += $ExtraArguments }

    $executables = @(& $cargo @arguments | ForEach-Object {
        if ($_.TrimStart().StartsWith('{')) {
            $message = ConvertFrom-Json -InputObject $_
            if ($message.reason -eq 'compiler-artifact' -and $message.manifest_path -eq $manifestPath -and
                $message.executable -and $message.target.kind -contains 'bin' -and
                (!$Bin -or $message.target.name -eq $Bin)) {
                $message.executable
            }
        }
    })
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed for $Manifest (exit $LASTEXITCODE)." }
    if ($executables.Count -ne 1 -or !(Test-Path -LiteralPath $executables[0] -PathType Leaf)) {
        throw "Expected one release executable from $Manifest; found $($executables.Count)."
    }
    $executables[0]
}

function Invoke-CodeSigning([string]$Path) {
    if (!$signTool) { return }
    Write-Host "Signing $(Split-Path -Leaf $Path)..."
    Invoke-Checked $signTool (@('sign', '/fd', 'SHA256', '/td', 'SHA256') + $signOptions + @($Path))
    Invoke-Checked $signTool @('verify', '/pa', '/tw', $Path)
}

$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
if (!$PSBoundParameters.ContainsKey('Version')) {
    $manifest = Get-Content -LiteralPath (Join-Path $repo 'core/Cargo.toml') -Raw
    $Version = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
}
if ($Version -notmatch '^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\z' -or
    ($Version.Split('.') | Where-Object { [int]$_ -gt 65535 })) {
    throw 'Version must have three numeric components (0 through 65535), e.g. 4.5.7.'
}

if ($env:OS -ne 'Windows_NT') { throw 'Run the Windows release packager on Windows.' }
$tauriManifest = 'windows/app/src-tauri/Cargo.toml'
if (!(Test-Path -LiteralPath (Join-Path $repo $tauriManifest) -PathType Leaf)) {
    throw "Required Tauri backend manifest is missing: $tauriManifest."
}
$cargo = Get-Tool 'cargo.exe'
$pnpm = if ($SkipFrontendBuild) { $null } else { Get-Tool 'pnpm' }
$makensis = Get-Tool 'makensis.exe'

$azureMetadata = $env:WINDOWS_AZURE_SIGN_METADATA
$thumbprint = $env:WINDOWS_SIGN_THUMBPRINT
$timestamp = $env:WINDOWS_SIGN_TIMESTAMP_URL
$azureDlib = $env:WINDOWS_AZURE_SIGN_DLIB
$signTool = $null
$signOptions = @()
if ($azureMetadata -and $thumbprint) {
    throw 'Select one signing method: WINDOWS_AZURE_SIGN_METADATA or WINDOWS_SIGN_THUMBPRINT.'
}
if ($azureDlib -and !$azureMetadata) {
    throw 'WINDOWS_AZURE_SIGN_DLIB requires WINDOWS_AZURE_SIGN_METADATA.'
}
if ($timestamp -and !$thumbprint) {
    throw 'WINDOWS_SIGN_TIMESTAMP_URL requires WINDOWS_SIGN_THUMBPRINT.'
}
if ($azureMetadata) {
    $signTool = Get-Tool 'signtool.exe'
    if (!$azureDlib) {
        $azureDlib = Join-Path (Split-Path -Parent $signTool) 'Azure.CodeSigning.Dlib.dll'
    }
    $metadata = Get-Item -LiteralPath $azureMetadata
    $dlib = Get-Item -LiteralPath $azureDlib
    if ($metadata.PSIsContainer -or $dlib.PSIsContainer) {
        throw 'Trusted Signing requires a metadata JSON file and a signing client DLL.'
    }
    $signOptions = @('/tr', 'http://timestamp.acs.microsoft.com', '/dlib', $dlib.FullName, '/dmdf', $metadata.FullName)
} elseif ($thumbprint) {
    if ($thumbprint -notmatch '^[a-fA-F0-9]{40}\z') { throw 'Use a 40-digit Windows certificate thumbprint.' }
    $signTool = Get-Tool 'signtool.exe'
    if (!$timestamp) { $timestamp = 'http://timestamp.digicert.com' }
    $signOptions = @('/tr', $timestamp, '/sha1', $thumbprint, '/s', 'My')
} else {
    Write-Host 'Code signing skipped: neither WINDOWS_AZURE_SIGN_METADATA nor WINDOWS_SIGN_THUMBPRINT is set.'
}

$dist = Join-Path $repo 'dist'
$staging = Join-Path $dist 'windows-staging'
$work = Join-Path $dist ('.windows-release-' + [guid]::NewGuid().ToString('N'))
$stem = "Claude-Shield-v$Version-Windows-x64"
$setupName = "$stem-Setup.exe"
$zipName = "$stem.zip"
$sumsName = 'SHA256SUMS-Windows.txt'
$setup = Join-Path $work $setupName
$zip = Join-Path $work $zipName
$sums = Join-Path $dist $sumsName
$installer = Join-Path $PSScriptRoot 'claude-shield.nsi'

New-Item -ItemType Directory -Path $dist -Force | Out-Null
$lock = [System.IO.FileStream]::new((Join-Path $dist '.windows-release.lock'),
    [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite,
    [System.IO.FileShare]::None, 1, [System.IO.FileOptions]::DeleteOnClose)
try {
    Push-Location -LiteralPath $repo
    try {
        Write-Host "[1/4] Building Claude Shield core v$Version..."
        $core = Build-Binary 'core/Cargo.toml' 'claude-shield-core'
        Write-Host '[2/4] Building the firewall service...'
        $firewall = Build-Binary 'windows/firewall-svc/Cargo.toml'
        Write-Host '[3/4] Building Aegis...'
        $aegis = Build-Binary 'windows/aegis/Cargo.toml'
        Write-Host '[4/4] Building the console and tray...'
        Push-Location -LiteralPath (Join-Path $repo 'windows/app')
        try {
            if ($SkipFrontendBuild) {
                if (!(Test-Path -LiteralPath (Join-Path $repo 'windows/app/dist/index.html') -PathType Leaf)) {
                    throw '-SkipFrontendBuild specified but windows/app/dist/index.html is missing.'
                }
            } else {
                Invoke-Checked $pnpm @('install', '--frozen-lockfile')
                Invoke-Checked $pnpm @('run', 'build')
            }
            $app = Build-Binary $tauriManifest -ExtraArguments @('--features', 'tauri/custom-protocol')
        } finally {
            Pop-Location
        }
    } finally {
        Pop-Location
    }

    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    New-Item -ItemType Directory -Path $staging, $work | Out-Null
    $payload = [ordered]@{
        'claude-shield-fw.exe'   = $firewall
        'claude-shield-core.exe' = $core
        'Aegis.exe'              = $aegis
        'Claude Shield.exe'      = $app
    }
    foreach ($entry in $payload.GetEnumerator()) {
        $destination = Join-Path $staging $entry.Key
        Copy-Item -LiteralPath $entry.Value -Destination $destination
        Invoke-CodeSigning $destination
    }

    # MSVC can link the loader statically; include it only if a build ships it alongside an exe.
    $loaders = @($aegis, $app | ForEach-Object { Join-Path (Split-Path -Parent $_) 'WebView2Loader.dll' } |
        Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
    if ($loaders.Count -gt 1 -and (Get-FileHash -LiteralPath $loaders[0]).Hash -ne
        (Get-FileHash -LiteralPath $loaders[1]).Hash) {
        throw 'Aegis and Claude Shield produced different WebView2 loaders; cannot stage one shared DLL.'
    }
    if ($loaders.Count -gt 0) { Copy-Item -LiteralPath $loaders[0] -Destination $staging }
    foreach ($document in @('LICENSE', 'README.md')) {
        Copy-Item -LiteralPath (Join-Path $repo $document) -Destination $staging
    }

    Invoke-Checked $makensis @('/WX', "/DAPP_VERSION=$Version", "/DSTAGING_DIR=$staging", "/DOUT_FILE=$setup", $installer)
    Invoke-CodeSigning $setup
    $size = (Get-Item -LiteralPath $setup).Length
    $budgetJson = Get-Content -LiteralPath (Join-Path $repo 'perf/budget.json') -Raw | ConvertFrom-Json
    $maxMib = [double]$budgetJson.installers.windows_setup_max_mib
    $maxBytes = [int64][math]::Round($maxMib * 1048576)
    if ($size -gt $maxBytes) { throw "Installer is $size bytes; the perf/budget.json limit is $maxBytes bytes ($maxMib MiB)." }
    Compress-Archive -LiteralPath $staging -DestinationPath $zip -CompressionLevel Optimal

    # Publish only completed artifacts. A failed publish must not leave an old manifest next to new bytes.
    if (Test-Path -LiteralPath $sums) { Remove-Item -LiteralPath $sums -Force }
    Move-Item -LiteralPath $setup, $zip -Destination $dist -Force
    $checksums = foreach ($name in @($setupName, $zipName)) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $name"
    }
    $pendingSums = Join-Path $work $sumsName
    [System.IO.File]::WriteAllText($pendingSums, ($checksums -join "`n") + "`n", [System.Text.Encoding]::ASCII)
    Move-Item -LiteralPath $pendingSums -Destination $sums
    Write-Host "Release artifacts ready in ${dist}: $setupName, $zipName, $sumsName"
} finally {
    try {
        if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
        if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
    } finally {
        $lock.Dispose()
    }
}
