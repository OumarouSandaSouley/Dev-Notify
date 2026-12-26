<#
.SYNOPSIS
Discovers installed Windows agent surfaces for the OUM-35 capability matrix.

.DESCRIPTION
Read-only discovery. It resolves installed versions and safe display paths
(environment placeholders instead of personal paths), installs nothing, and
does not read or modify user agent configuration.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'

function Get-SharedText {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $stream = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
        try {
            $reader = New-Object System.IO.StreamReader($stream)
            try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
    } catch {
        return ''
    }
}

function ConvertTo-DisplayPath {
    param([string]$Path)
    if (-not $Path) { return $null }
    $full = $Path
    $tokens = @(
        @($env:LOCALAPPDATA, '%LOCALAPPDATA%'),
        @($env:APPDATA, '%APPDATA%'),
        @($env:ProgramFiles, '%ProgramFiles%'),
        @(${env:ProgramFiles(x86)}, '%ProgramFiles(x86)%'),
        @($env:USERPROFILE, '%USERPROFILE%'),
        @($env:SystemRoot, '%SystemRoot%')
    )
    foreach ($pair in $tokens) {
        if ($pair[0] -and $full.StartsWith($pair[0], [System.StringComparison]::OrdinalIgnoreCase)) {
            $full = $pair[1] + $full.Substring($pair[0].Length)
            break
        }
    }
    $tempRoot = [System.IO.Path]::GetTempPath().TrimEnd('\')
    if ($tempRoot -and $full.StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        $full = '<TEMP>' + $full.Substring($tempRoot.Length)
    }
    return $full
}

function Get-SemVer {
    param([string]$Text)
    if ($Text -and ($Text -match '(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)')) {
        return $Matches[1]
    }
    return $null
}

function Get-NativeVersion {
    param([string]$FilePath, [string[]]$Arguments = @('--version'))
    if (-not $FilePath -or -not (Test-Path -LiteralPath $FilePath)) { return $null }
    try {
        $output = (& $FilePath @Arguments 2>$null | Out-String)
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { return $null }
        return (Get-SemVer $output)
    } catch {
        return $null
    }
}

function Find-OpenCodeExecutable {
    $command = Get-Command 'opencode' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command -and $command.Source -and ($command.Source -match '\.exe$')) {
        return $command.Source
    }
    $candidates = New-Object System.Collections.Generic.List[string]
    if ($command -and $command.Source) {
        $dir = Split-Path -Parent $command.Source
        $candidates.Add((Join-Path $dir 'node_modules\@opencode\cli\bin\opencode.exe'))
        $candidates.Add((Join-Path $dir '..\node_modules\@opencode\cli\bin\opencode.exe'))
    }
    if ($env:LOCALAPPDATA) {
        $candidates.Add((Join-Path $env:LOCALAPPDATA 'Programs\opencode\opencode.exe'))
        $nvmRoot = Join-Path $env:LOCALAPPDATA 'Author Software\nvm\installs'
        if (Test-Path -LiteralPath $nvmRoot) {
            Get-ChildItem -LiteralPath $nvmRoot -Directory -ErrorAction SilentlyContinue |
                Sort-Object Name -Descending |
                ForEach-Object {
                    $candidates.Add((Join-Path $_.FullName 'node_modules\@opencode\cli\bin\opencode.exe'))
                }
        }
    }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) {
            try { return (Resolve-Path -LiteralPath $candidate).Path } catch { return $candidate }
        }
    }
    if ($command -and $command.Source) { return $command.Source }
    return $null
}

function Find-CursorAppDirectory {
    $command = Get-Command 'cursor.cmd' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command -and $command.Source) {
        $cursorDir = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $command.Source)))
        if (Test-Path -LiteralPath (Join-Path $cursorDir 'Cursor.exe')) { return $cursorDir }
    }
    if ($env:LOCALAPPDATA) {
        $dir = Join-Path $env:LOCALAPPDATA 'Programs\cursor'
        if (Test-Path -LiteralPath (Join-Path $dir 'Cursor.exe')) { return $dir }
    }
    return $null
}

function Find-VSCodeDirectory {
    $candidates = New-Object System.Collections.Generic.List[string]
    if (${env:ProgramFiles}) { $candidates.Add((Join-Path ${env:ProgramFiles} 'Microsoft VS Code')) }
    if (${env:ProgramFiles(x86)}) { $candidates.Add((Join-Path ${env:ProgramFiles(x86)} 'Microsoft VS Code')) }
    if ($env:LOCALAPPDATA) { $candidates.Add((Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code')) }
    $command = Get-Command 'code.cmd' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command -and $command.Source) {
        $candidates.Add((Split-Path -Parent (Split-Path -Parent $command.Source)))
    }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath (Join-Path $candidate 'Code.exe'))) { return $candidate }
    }
    return $null
}

function Get-AsarPackageJson {
    param([string]$AsarPath)
    if (-not (Test-Path -LiteralPath $AsarPath)) { return $null }
    try {
        $bytes = [System.IO.File]::ReadAllBytes($AsarPath)
        if ($bytes.Length -lt 16) { return $null }
        $pickleSize = [BitConverter]::ToUInt32($bytes, 4)
        $jsonLength = [BitConverter]::ToUInt32($bytes, 12)
        if (($jsonLength -le 0) -or ((16 + $jsonLength) -gt $bytes.Length)) { return $null }
        $header = [System.Text.Encoding]::UTF8.GetString($bytes, 16, [int]$jsonLength) | ConvertFrom-Json
        $node = $header.files.'package.json'
        if (-not $node) { return $null }
        $offset = ([int64](8 + $pickleSize)) + [int64]$node.offset
        $size = [int]$node.size
        if (($offset -lt 0) -or (($offset + $size) -gt $bytes.Length)) { return $null }
        $jsonText = [System.Text.Encoding]::UTF8.GetString($bytes, [int]$offset, $size)
        return ($jsonText | ConvertFrom-Json)
    } catch {
        return $null
    }
}

function Test-PythonAntigravitySdk {
    $python = Get-Command 'python' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $python) { return $false }
    try {
        $result = (& $python.Source -c "import importlib.util; print('yes' if importlib.util.find_spec('google.antigravity') else 'no')" 2>$null | Out-String).Trim()
        return ($result -eq 'yes')
    } catch {
        return $false
    }
}

$agents = New-Object System.Collections.Generic.List[object]

# Codex
$codexInfo = [ordered]@{
    id = 'codex'
    installed = $false
    version = $null
    surfaces = @()
    notes = @()
}
$codexPackage = Get-AppxPackage -Name 'OpenAI.Codex' -ErrorAction SilentlyContinue |
    Sort-Object Version -Descending | Select-Object -First 1
if ($codexPackage) {
    $codexExe = Join-Path $codexPackage.InstallLocation 'app\resources\codex.exe'
    if (Test-Path -LiteralPath $codexExe) {
        $codexInfo.installed = $true
        $codexInfo.version = Get-NativeVersion -FilePath $codexExe
        $codexInfo.surfaces = @([ordered]@{
            id = 'codex-cli-app-server'
            kind = 'cli+app-server'
            install_token = 'MSIX:OpenAI.Codex'
            executable = ConvertTo-DisplayPath $codexExe
            package_version = [string]$codexPackage.Version
        })
    }
} else {
    $codexCommand = Get-Command 'codex' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($codexCommand -and $codexCommand.Source) {
        $codexInfo.installed = $true
        $codexInfo.version = Get-NativeVersion -FilePath $codexCommand.Source
        $codexInfo.surfaces = @([ordered]@{
            id = 'codex-cli-app-server'
            kind = 'cli+app-server'
            install_token = 'PATH'
            executable = ConvertTo-DisplayPath $codexCommand.Source
        })
    } else {
        $codexInfo.notes = @('No OpenAI.Codex MSIX package or codex command found.')
    }
}
$agents.Add($codexInfo)

# OpenCode
$openCodeExe = Find-OpenCodeExecutable
$openCodeInfo = [ordered]@{
    id = 'opencode'
    installed = [bool]$openCodeExe
    version = $null
    surfaces = @()
    notes = @()
}
if ($openCodeExe) {
    $openCodeInfo.version = Get-NativeVersion -FilePath $openCodeExe
    $openCodeInfo.surfaces = @([ordered]@{
        id = 'opencode-cli-server'
        kind = 'cli+local-server'
        install_token = 'PATH/nvm/npm bundled CLI'
        executable = ConvertTo-DisplayPath $openCodeExe
    })
} else {
    $openCodeInfo.notes = @('No opencode command or bundled executable found.')
}
$agents.Add($openCodeInfo)

# Cursor
$cursorDir = Find-CursorAppDirectory
$cursorInfo = [ordered]@{
    id = 'cursor'
    installed = [bool]$cursorDir
    version = $null
    surfaces = @()
    notes = @()
}
if ($cursorDir) {
    $cursorCmd = Join-Path $cursorDir 'resources\app\bin\cursor.cmd'
    $cursorInfo.version = Get-NativeVersion -FilePath $cursorCmd
    $cursorInfo.surfaces = @([ordered]@{
        id = 'cursor-desktop-bundled-cli'
        kind = 'desktop+bundled-cli'
        install_token = 'per-user Cursor install'
        app_dir = ConvertTo-DisplayPath $cursorDir
    })
    $standalone = @(Get-Command 'cursor-agent', 'agent' -ErrorAction SilentlyContinue)
    $cursorInfo.notes = @("standalone_cursor_cli_on_path=$([bool]($standalone | Where-Object { $_.Name -in @('cursor-agent','agent') }))")
} else {
    $cursorInfo.notes = @('No per-user Cursor installation found.')
}
$agents.Add($cursorInfo)

# GitHub Copilot (VS Code extension + standalone CLI presence)
$vsCodeDir = Find-VSCodeDirectory
$copilotInfo = [ordered]@{
    id = 'copilot'
    installed = $false
    version = $null
    surfaces = @()
    notes = @()
}
if ($vsCodeDir) {
    $codeCmd = Join-Path $vsCodeDir 'bin\code.cmd'
    $vsCodeVersion = Get-NativeVersion -FilePath $codeCmd
    $vsCodeAppRoots = New-Object System.Collections.Generic.List[string]
    $vsCodeAppRoots.Add((Join-Path $vsCodeDir 'resources\app'))
    Get-ChildItem -LiteralPath $vsCodeDir -Directory -ErrorAction SilentlyContinue | ForEach-Object {
        $vsCodeAppRoots.Add((Join-Path $_.FullName 'resources\app'))
    }
    $vsCodeAppRoot = $null
    foreach ($candidateRoot in $vsCodeAppRoots) {
        if (Test-Path -LiteralPath (Join-Path $candidateRoot 'extensions\copilot\package.json')) {
            $vsCodeAppRoot = $candidateRoot
            break
        }
        if (-not $vsCodeAppRoot -and (Test-Path -LiteralPath (Join-Path $candidateRoot 'out\vs\workbench\workbench.desktop.main.js'))) {
            $vsCodeAppRoot = $candidateRoot
        }
    }
    $extensionPackagePath = if ($vsCodeAppRoot) { Join-Path $vsCodeAppRoot 'extensions\copilot\package.json' } else { $null }
    $extensionVersion = $null
    $sdkVersion = $null
    if ($extensionPackagePath -and (Test-Path -LiteralPath $extensionPackagePath)) {
        try {
            $extensionPackage = Get-Content -LiteralPath $extensionPackagePath -Raw -Encoding UTF8 | ConvertFrom-Json
            $extensionVersion = $extensionPackage.version
        } catch { $extensionVersion = $null }
    }
    $sdkPackagePath = if ($vsCodeAppRoot) { Join-Path $vsCodeAppRoot 'extensions\copilot\node_modules\@github\copilot\package.json' } else { $null }
    if ($sdkPackagePath -and (Test-Path -LiteralPath $sdkPackagePath)) {
        try {
            $sdkPackage = Get-Content -LiteralPath $sdkPackagePath -Raw -Encoding UTF8 | ConvertFrom-Json
            $sdkVersion = $sdkPackage.version
        } catch { $sdkVersion = $null }
    }
    if ($extensionVersion) {
        $copilotInfo.installed = $true
        $copilotInfo.version = $extensionVersion
        $copilotInfo.surfaces = @([ordered]@{
            id = 'copilot-vscode-extension'
            kind = 'ide-extension'
            host_version = $vsCodeVersion
            extension_version = $extensionVersion
            bundled_sdk_version = $sdkVersion
            install_token = 'bundled VS Code extension'
        })
    }
    $copilotCommand = Get-Command 'copilot' -ErrorAction SilentlyContinue | Select-Object -First 1
    $standaloneInstalled = $false
    $sourceKind = 'none'
    if ($copilotCommand -and $copilotCommand.Source) {
        $sourceKind = if ($copilotCommand.Source -match 'copilot-shim') { 'vscode-shim' } else { 'path' }
        try {
            & $copilotCommand.Source --version 2>$null | Out-Null
            $standaloneInstalled = ($LASTEXITCODE -eq 0)
        } catch { $standaloneInstalled = $false }
    }
    $copilotInfo.notes = @(
        "standalone_cli_installed=$standaloneInstalled",
        "copilot_command_source=$sourceKind"
    )
} else {
    $copilotInfo.notes = @('No Visual Studio Code installation found.')
}
$agents.Add($copilotInfo)

# Antigravity
$antigravityDir = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Programs\antigravity' } else { $null }
$antigravityInfo = [ordered]@{
    id = 'antigravity'
    installed = $false
    version = $null
    surfaces = @()
    notes = @()
}
if ($antigravityDir -and (Test-Path -LiteralPath (Join-Path $antigravityDir 'Antigravity.exe'))) {
    $asarPath = Join-Path $antigravityDir 'resources\app.asar'
    $package = Get-AsarPackageJson -AsarPath $asarPath
    $antigravityInfo.installed = $true
    if ($package -and $package.version) { $antigravityInfo.version = [string]$package.version }
    $antigravityInfo.surfaces = @([ordered]@{
        id = 'antigravity-desktop-app'
        kind = 'desktop'
        install_token = 'per-user Antigravity install'
        app_dir = ConvertTo-DisplayPath $antigravityDir
        has_language_server = (Test-Path -LiteralPath (Join-Path $antigravityDir 'resources\bin\language_server.exe'))
    })
    $agyCommand = Get-Command 'agy', 'antigravity' -ErrorAction SilentlyContinue | Select-Object -First 1
    $sdkPresent = Test-PythonAntigravitySdk
    $antigravityInfo.notes = @(
        "antigravity_cli_on_path=$([bool]$agyCommand)",
        "python_sdk_installed=$sdkPresent"
    )
} else {
    $antigravityInfo.notes = @('No per-user Antigravity installation found.')
}
$agents.Add($antigravityInfo)

$result = [ordered]@{
    discovery_version = 1
    platform = 'windows'
    agents = $agents
}
$result | ConvertTo-Json -Depth 10
