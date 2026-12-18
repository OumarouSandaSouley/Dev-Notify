<# 
.SYNOPSIS
Build and verify Windows distribution artifacts for DevNotify.
.PARAMETER IncludeDesktop
Also build the Tauri NSIS installer. Requires Node.js, npm and the UI dependencies.
.PARAMETER Target
Optional installed Windows MSVC Rust target. Defaults to the host target.
#>
[CmdletBinding()]
param(
    [switch]$IncludeDesktop,
    [string]$Target
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this script on Windows.' }
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $hostLine = (& rustc -vV | Where-Object { $_ -like 'host:*' })
    if ($LASTEXITCODE -ne 0 -or -not $hostLine) { throw 'Could not determine the Rust host target.' }
    $hostTarget = ($hostLine -replace '^host:\s*', '').Trim()
    if (-not $Target) { $Target = $hostTarget }
    if ($Target -notin @('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc')) {
        throw "Unsupported Windows target: $Target"
    }
    if ($IncludeDesktop -and $Target -ne $hostTarget) {
        throw 'Build the desktop installer on a matching Windows host.'
    }

    $metadataJson = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $metadata = $metadataJson | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object { $_.name -eq 'devnotify-cli' }).version
    $targetDir = $metadata.target_directory
    $cargoArgs = @('build', '--locked', '--release', '-p', 'devnotify-cli')
    $releaseDir = Join-Path $targetDir 'release'
    if ($Target -ne $hostTarget) {
        $cargoArgs += @('--target', $Target)
        $releaseDir = Join-Path (Join-Path $targetDir $Target) 'release'
    }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw 'CLI build failed.' }
    $exe = Join-Path $releaseDir 'devnotify.exe'
    if ($Target -eq $hostTarget) {
        & $exe --version
        if ($LASTEXITCODE -ne 0) { throw 'CLI version smoke test failed.' }
        & $exe --help | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'CLI help smoke test failed.' }
    } else {
        Write-Warning 'Cross-built CLI must be smoke-tested on a matching Windows host.'
    }

    $out = Join-Path $targetDir "distribution/windows/$version/$Target"
    $stage = Join-Path $out 'cli'
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'devnotify.exe') -Force
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $stage -Force
    @"
DevNotify $version ($Target)

Extract this archive to a folder of your choice and add that folder to PATH.
Run devnotify --version to verify the installation.
Run devnotify --help for usage.
"@ | Set-Content -LiteralPath (Join-Path $stage 'INSTALL.txt') -Encoding UTF8
    $archive = Join-Path $out "devnotify-cli-$version-$Target.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $archive -Force
    $artifacts = @($archive)

    if ($IncludeDesktop) {
        $ui = Join-Path $root 'crates/ui'
        $tauri = Join-Path $ui 'node_modules/.bin/tauri.cmd'
        if (-not (Test-Path $tauri)) { throw 'Run npm ci --prefix crates/ui first.' }
        Push-Location (Join-Path $root 'crates/devnotify-desktop')
        try {
            & $tauri build --bundles nsis
            if ($LASTEXITCODE -ne 0) { throw 'Tauri installer build failed.' }
        } finally { Pop-Location }
        $bundle = Join-Path $releaseDir 'bundle/nsis'
        $installer = Get-ChildItem -LiteralPath $bundle -Filter "*_${version}_*-setup.exe" -File |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $installer) { throw 'Versioned NSIS installer not found.' }
        $installerPath = Join-Path $out $installer.Name
        Copy-Item -LiteralPath $installer.FullName -Destination $installerPath -Force
        $artifacts += $installerPath
    }

    $manifest = [ordered]@{
        version = $version
        target = $Target
        artifacts = @($artifacts | ForEach-Object {
            [ordered]@{
                name = Split-Path -Leaf $_
                sha256 = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
            }
        })
    }
    $manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $out 'manifest.json') -Encoding UTF8
    Write-Output "Artifacts: $out"
} finally { Pop-Location }
