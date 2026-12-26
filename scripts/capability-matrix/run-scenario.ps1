<#
.SYNOPSIS
Runs the isolated OUM-35 capability-matrix scenarios and emits sanitized JSON.

.DESCRIPTION
Each scenario reproduces the probe behind one agent's row in
scripts/capability-matrix/matrix.json. Output contains only versions, booleans,
counts, HTTP status codes and schema method names; it never contains secrets,
session or permission IDs, hostnames, personal paths or raw agent payloads.

Codex and OpenCode run live against fresh temporary state (temporary
CODEX_HOME, temporary XDG directories). Cursor, Copilot and Antigravity are
read-only version/help probes and marker scans of installed files; no GUI is
launched and no user configuration or hook is changed. All temporary files and
child process trees are removed in finally blocks.

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent all

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent codex
#>
[CmdletBinding()]
param(
    [ValidateSet('all', 'codex', 'opencode', 'cursor', 'copilot', 'antigravity')]
    [string]$Agent = 'all'
)

$ErrorActionPreference = 'Continue'

if (-not ('DevNotifyMarkerScan' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;

public static class DevNotifyMarkerScan
{
    public static long[] Count(string[] paths, string[] markers)
    {
        long[] totals = new long[markers.Length];
        byte[][] patterns = new byte[markers.Length][];
        for (int m = 0; m < markers.Length; m++)
        {
            patterns[m] = Encoding.UTF8.GetBytes(markers[m]);
        }
        foreach (string path in paths)
        {
            if (String.IsNullOrEmpty(path) || !File.Exists(path))
            {
                continue;
            }
            byte[] data = File.ReadAllBytes(path);
            for (int m = 0; m < markers.Length; m++)
            {
                byte[] pattern = patterns[m];
                if (pattern.Length == 0)
                {
                    continue;
                }
                int i = 0;
                int limit = data.Length - pattern.Length;
                long c = 0;
                while (i <= limit)
                {
                    int idx = Array.IndexOf<byte>(data, pattern[0], i, limit - i + 1);
                    if (idx < 0)
                    {
                        break;
                    }
                    bool ok = true;
                    for (int j = 1; j < pattern.Length; j++)
                    {
                        if (data[idx + j] != pattern[j])
                        {
                            ok = false;
                            break;
                        }
                    }
                    if (ok)
                    {
                        c++;
                        i = idx + pattern.Length;
                    }
                    else
                    {
                        i = idx + 1;
                    }
                }
                totals[m] += c;
            }
        }
        return totals;
    }
}
'@
}

# --------------------------------------------------------------------------
# Generic helpers
# --------------------------------------------------------------------------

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

function ConvertTo-QuotedArgument {
    param([string]$Value)
    if ($null -eq $Value -or $Value -eq '') { return '""' }
    if ($Value -notmatch '[\s"]') { return $Value }
    $escaped = $Value -replace '(\\*)"', '$1$1\"'
    $escaped = $escaped -replace '(\\+)$', '$1$1'
    return '"' + $escaped + '"'
}

function Invoke-ProcessCore {
    param(
        [string]$FileName,
        [string]$ArgumentLine = '',
        [hashtable]$Environment = $null,
        [int]$TimeoutMs = 15000
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FileName
    $psi.Arguments = $ArgumentLine
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $false
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    if ($Environment) {
        foreach ($key in $Environment.Keys) {
            $psi.EnvironmentVariables[[string]$key] = [string]$Environment[$key]
        }
    }
    $p = $null
    try {
        $p = [System.Diagnostics.Process]::Start($psi)
        $outTask = $p.StandardOutput.ReadToEndAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit($TimeoutMs)) {
            try { & taskkill.exe /PID $p.Id /T /F 2>$null | Out-Null } catch { }
            return @{ TimedOut = $true; ExitCode = $null; StdOut = ''; StdErr = ''; LaunchFailed = $false }
        }
        $stdout = ''
        $stderr = ''
        try { $stdout = $outTask.GetAwaiter().GetResult() } catch { }
        try { $stderr = $errTask.GetAwaiter().GetResult() } catch { }
        return @{ TimedOut = $false; ExitCode = $p.ExitCode; StdOut = $stdout; StdErr = $stderr; LaunchFailed = $false }
    } catch {
        return @{ TimedOut = $false; ExitCode = $null; StdOut = ''; StdErr = ''; LaunchFailed = $true }
    } finally {
        if ($p) {
            try { $p.Dispose() } catch { }
        }
    }
}

function Invoke-DirectCapture {
    param(
        [string]$FilePath,
        [string[]]$ArgumentList = @(),
        [hashtable]$Environment = $null,
        [int]$TimeoutMs = 15000
    )
    $argLine = (($ArgumentList | ForEach-Object { ConvertTo-QuotedArgument ([string]$_) }) -join ' ')
    return Invoke-ProcessCore -FileName $FilePath -ArgumentLine $argLine -Environment $Environment -TimeoutMs $TimeoutMs
}

function Invoke-CmdCapture {
    param(
        [string]$CmdPath,
        [string]$Arguments = '',
        [int]$TimeoutMs = 15000
    )
    $cmdLine = '/d /s /c ""' + $CmdPath + '" ' + $Arguments + '"'
    return Invoke-ProcessCore -FileName $env:ComSpec -ArgumentLine $cmdLine -TimeoutMs $TimeoutMs
}

function Get-SemVer {
    param([string]$Text)
    if ($Text -and ($Text -match '(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)')) {
        return $Matches[1]
    }
    return $null
}

function Get-JsonFile {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    try {
        return (Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json)
    } catch {
        return $null
    }
}

function Get-MarkerCounts {
    param(
        [string[]]$Paths,
        [System.Collections.Specialized.OrderedDictionary]$MarkerMap
    )
    $keys = @($MarkerMap.Keys)
    $patterns = New-Object string[] $keys.Count
    for ($i = 0; $i -lt $keys.Count; $i++) {
        $patterns[$i] = [string]$MarkerMap[$keys[$i]]
    }
    $counts = [DevNotifyMarkerScan]::Count([string[]]@($Paths), [string[]]$patterns)
    $result = [ordered]@{}
    for ($i = 0; $i -lt $keys.Count; $i++) {
        $result[$keys[$i]] = [long]$counts[$i]
    }
    return $result
}

function Stop-ProcessTree {
    param($Process)
    if (-not $Process) { return }
    try {
        if (-not $Process.HasExited) {
            try { $Process.StandardInput.Close() } catch { }
            if (-not $Process.WaitForExit(3000)) {
                try { & taskkill.exe /PID $Process.Id /T /F 2>$null | Out-Null } catch { }
                try { [void]$Process.WaitForExit(2000) } catch { }
            }
        }
    } catch { }
    try { $Process.Dispose() } catch { }
}

function Remove-TempDirectory {
    param([string]$Path)
    if (-not $Path) { return }
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        if (-not (Test-Path -LiteralPath $Path)) { return }
        try {
            Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
            return
        } catch {
            if ($attempt -eq 8) {
                try { & cmd.exe /d /s /c ('rd /s /q "' + $Path + '"') 2>$null | Out-Null } catch { }
            }
            Start-Sleep -Milliseconds 500
        }
    }
}

# --------------------------------------------------------------------------
# Install / executable discovery (mirrors discover.ps1, read-only)
# --------------------------------------------------------------------------

function Find-CodexExecutable {
    $codexPackage = Get-AppxPackage -Name 'OpenAI.Codex' -ErrorAction SilentlyContinue |
        Sort-Object Version -Descending | Select-Object -First 1
    if ($codexPackage) {
        $candidate = Join-Path $codexPackage.InstallLocation 'app\resources\codex.exe'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    $command = Get-Command 'codex' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command -and $command.Source) { return $command.Source }
    return $null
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

function Find-VSCodeInstallDirectory {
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

function Find-VSCodeAppRoot {
    param([string]$InstallDir)
    $roots = New-Object System.Collections.Generic.List[string]
    $roots.Add((Join-Path $InstallDir 'resources\app'))
    Get-ChildItem -LiteralPath $InstallDir -Directory -ErrorAction SilentlyContinue |
        ForEach-Object { $roots.Add((Join-Path $_.FullName 'resources\app')) }
    foreach ($root in $roots) {
        if (Test-Path -LiteralPath (Join-Path $root 'extensions\copilot\package.json')) { return $root }
    }
    foreach ($root in $roots) {
        if (Test-Path -LiteralPath (Join-Path $root 'out\vs\workbench\workbench.desktop.main.js')) { return $root }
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
    $probe = Invoke-DirectCapture -FilePath $python.Source -ArgumentList @(
        '-c', "import importlib.util; print('yes' if importlib.util.find_spec('google.antigravity') else 'no')"
    ) -TimeoutMs 10000
    if ($probe.LaunchFailed -or $probe.TimedOut) { return $false }
    return (($probe.StdOut.Trim()) -eq 'yes')
}

# --------------------------------------------------------------------------
# Codex scenario: isolated app-server JSON-RPC
# --------------------------------------------------------------------------

function Start-CodexServer {
    param([string]$Exe, [string]$TempHome)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = 'app-server'
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    $psi.WorkingDirectory = $TempHome
    $psi.EnvironmentVariables['CODEX_HOME'] = $TempHome
    $p = [System.Diagnostics.Process]::Start($psi)
    $null = $p.StandardError.ReadToEndAsync()
    return $p
}

function Send-CodexJson {
    param($Process, $Message)
    $json = ($Message | ConvertTo-Json -Depth 10 -Compress)
    $Process.StandardInput.WriteLine($json)
    $Process.StandardInput.Flush()
}

function Read-CodexLine {
    param([int]$WaitMs)
    if ($null -eq $script:cxPending) {
        $script:cxPending = $script:cxReader.ReadLineAsync()
    }
    $task = $script:cxPending
    if ($task.Wait($WaitMs)) {
        $script:cxPending = $null
        $line = $null
        try { $line = $task.Result } catch { return $null }
        if ($null -eq $line) { return $null }
        $obj = $null
        try { $obj = $line | ConvertFrom-Json } catch { return $null }
        if ($obj.PSObject.Properties['method'] -and $obj.method) {
            [void]$script:codexNotifications.Add([string]$obj.method)
            return $null
        }
        return $obj
    }
    return $null
}

function Wait-CodexResponse {
    param([int]$RequestId, [int]$TimeoutMs)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        $remain = [int]($deadline - [DateTime]::UtcNow).TotalMilliseconds
        if ($remain -lt 1) { break }
        $obj = Read-CodexLine -WaitMs ([Math]::Min($remain, 500))
        if ($null -ne $obj -and $obj.PSObject.Properties['id'] -and ($obj.id -eq $RequestId)) { return $obj }
    }
    return $null
}

function Wait-CodexNotifications {
    param([int]$DurationMs)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($DurationMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        $remain = [int]($deadline - [DateTime]::UtcNow).TotalMilliseconds
        if ($remain -lt 1) { break }
        [void](Read-CodexLine -WaitMs ([Math]::Min($remain, 150)))
    }
}

function Add-SchemaMethods {
    param($Set, [string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $text = [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
    foreach ($m in [regex]::Matches($text, '"(?:method|const)"\s*:\s*"([^"]+)"')) {
        [void]$Set.Add($m.Groups[1].Value)
    }
    foreach ($m in [regex]::Matches($text, '"enum"\s*:\s*\[([^\]]*)\]')) {
        foreach ($s in [regex]::Matches($m.Groups[1].Value, '"([^"]+)"')) {
            [void]$Set.Add($s.Groups[1].Value)
        }
    }
}

function Invoke-CodexScenario {
    $result = [ordered]@{ agent = 'codex'; status = 'error'; observed = $null }
    $exe = Find-CodexExecutable
    if (-not $exe) {
        $result.status = 'not-installed'
        return $result
    }
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('devnotify-codex-' + [guid]::NewGuid().ToString('N'))
    $schemaDir = Join-Path $tmp 'schema'
    New-Item -ItemType Directory -Path $tmp -Force | Out-Null
    $observed = [ordered]@{
        initialize_ok = $false
        platform_reported = $false
        thread_start_ok = $false
        turn_start_ok = $false
        interrupt_result_ok = $false
        interrupt_error_ok = $false
        notifications = @()
        notification_flags = [ordered]@{}
        followup_turn_start_ok = $false
        rollout_file_written = $false
        restart_resume_ok = $false
        resume_same_thread = $false
        schema_generated = $false
        schema_methods = [ordered]@{}
    }
    $p1 = $null
    $p2 = $null
    $script:codexNotifications = New-Object 'System.Collections.Generic.HashSet[string]'
    try {
        $p1 = Start-CodexServer -Exe $exe -TempHome $tmp
        $script:cxReader = $p1.StandardOutput
        $script:cxPending = $null
        Send-CodexJson $p1 ([ordered]@{
            jsonrpc = '2.0'; id = 1; method = 'initialize'
            params = [ordered]@{ clientInfo = [ordered]@{ name = 'devnotify-probe'; version = '0.1.0' } }
        })
        $response = Wait-CodexResponse -RequestId 1 -TimeoutMs 15000
        if ($response -and $response.PSObject.Properties['result'] -and $response.result) {
            $observed.initialize_ok = $true
            if ($response.result.PSObject.Properties['platformOs'] -and $response.result.platformOs) {
                $observed.platform_reported = $true
            }
        }
        Send-CodexJson $p1 ([ordered]@{ jsonrpc = '2.0'; method = 'initialized'; params = [ordered]@{} })
        $threadId = $null
        Send-CodexJson $p1 ([ordered]@{
            jsonrpc = '2.0'; id = 2; method = 'thread/start'
            params = [ordered]@{ cwd = $tmp }
        })
        $response = Wait-CodexResponse -RequestId 2 -TimeoutMs 15000
        if ($response -and $response.PSObject.Properties['result'] -and $response.result.thread -and $response.result.thread.id) {
            $threadId = [string]$response.result.thread.id
            $observed.thread_start_ok = $true
        }
        if ($threadId) {
            $turnId = $null
            Send-CodexJson $p1 ([ordered]@{
                jsonrpc = '2.0'; id = 3; method = 'turn/start'
                params = [ordered]@{
                    threadId = $threadId
                    input = @([ordered]@{ type = 'text'; text = 'devnotify probe' })
                }
            })
            $response = Wait-CodexResponse -RequestId 3 -TimeoutMs 15000
            if ($response -and $response.PSObject.Properties['result'] -and $response.result.turn -and $response.result.turn.id) {
                $turnId = [string]$response.result.turn.id
                $observed.turn_start_ok = $true
            }
            if ($turnId) {
                Send-CodexJson $p1 ([ordered]@{
                    jsonrpc = '2.0'; id = 4; method = 'turn/interrupt'
                    params = [ordered]@{ threadId = $threadId; turnId = $turnId }
                })
                $response = Wait-CodexResponse -RequestId 4 -TimeoutMs 8000
                if ($response -and $response.PSObject.Properties['result']) {
                    $observed.interrupt_result_ok = $true
                } elseif ($response -and $response.PSObject.Properties['error']) {
                    $observed.interrupt_error_ok = $true
                }
            }
            Wait-CodexNotifications -DurationMs 2000
            Send-CodexJson $p1 ([ordered]@{
                jsonrpc = '2.0'; id = 5; method = 'turn/start'
                params = [ordered]@{
                    threadId = $threadId
                    input = @([ordered]@{ type = 'text'; text = 'devnotify follow-up' })
                }
            })
            $response = Wait-CodexResponse -RequestId 5 -TimeoutMs 15000
            if ($response -and $response.PSObject.Properties['result'] -and $response.result.turn) {
                $observed.followup_turn_start_ok = $true
            }
            Wait-CodexNotifications -DurationMs 1200
        }
        Stop-ProcessTree $p1
        $p1 = $null
        $rollouts = @(Get-ChildItem -LiteralPath $tmp -Recurse -Filter '*.jsonl' -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\sessions\\' })
        $observed.rollout_file_written = ($rollouts.Count -gt 0)
        if ($threadId) {
            $p2 = Start-CodexServer -Exe $exe -TempHome $tmp
            $script:cxReader = $p2.StandardOutput
            $script:cxPending = $null
            Send-CodexJson $p2 ([ordered]@{
                jsonrpc = '2.0'; id = 1; method = 'initialize'
                params = [ordered]@{ clientInfo = [ordered]@{ name = 'devnotify-probe'; version = '0.1.0' } }
            })
            [void](Wait-CodexResponse -RequestId 1 -TimeoutMs 15000)
            Send-CodexJson $p2 ([ordered]@{ jsonrpc = '2.0'; method = 'initialized'; params = [ordered]@{} })
            Send-CodexJson $p2 ([ordered]@{
                jsonrpc = '2.0'; id = 2; method = 'thread/resume'
                params = [ordered]@{ threadId = $threadId }
            })
            $response = Wait-CodexResponse -RequestId 2 -TimeoutMs 15000
            if ($response -and $response.PSObject.Properties['result'] -and $response.result) {
                $observed.restart_resume_ok = $true
                if ($response.result.thread -and ([string]$response.result.thread.id -eq $threadId)) {
                    $observed.resume_same_thread = $true
                }
            }
            Wait-CodexNotifications -DurationMs 600
            Stop-ProcessTree $p2
            $p2 = $null
        }

        $generated = Invoke-DirectCapture -FilePath $exe -ArgumentList @('app-server', 'generate-json-schema', '--out', $schemaDir) -Environment @{ CODEX_HOME = $tmp } -TimeoutMs 30000
        $clientPath = Join-Path $schemaDir 'ClientRequest.json'
        $serverPath = Join-Path $schemaDir 'ServerRequest.json'
        $notificationPath = Join-Path $schemaDir 'ServerNotification.json'
        if ((-not $generated.TimedOut) -and (Test-Path -LiteralPath $clientPath) -and (Test-Path -LiteralPath $serverPath) -and (Test-Path -LiteralPath $notificationPath)) {
            $observed.schema_generated = $true
            $clientSet = New-Object 'System.Collections.Generic.HashSet[string]'
            $serverSet = New-Object 'System.Collections.Generic.HashSet[string]'
            $notificationSet = New-Object 'System.Collections.Generic.HashSet[string]'
            Add-SchemaMethods -Set $clientSet -Path $clientPath
            Add-SchemaMethods -Set $serverSet -Path $serverPath
            Add-SchemaMethods -Set $notificationSet -Path $notificationPath
            $methods = [ordered]@{
                client_thread_start = $clientSet.Contains('thread/start')
                client_thread_resume = $clientSet.Contains('thread/resume')
                client_thread_read = $clientSet.Contains('thread/read')
                client_turn_start = $clientSet.Contains('turn/start')
                client_turn_steer = $clientSet.Contains('turn/steer')
                client_turn_interrupt = $clientSet.Contains('turn/interrupt')
                server_command_execution_approval = $serverSet.Contains('item/commandExecution/requestApproval')
                server_file_change_approval = $serverSet.Contains('item/fileChange/requestApproval')
                server_permissions_approval = $serverSet.Contains('item/permissions/requestApproval')
                server_tool_request_user_input = $serverSet.Contains('item/tool/requestUserInput')
                server_apply_patch_approval = $serverSet.Contains('applyPatchApproval')
                server_exec_command_approval = $serverSet.Contains('execCommandApproval')
                notification_turn_started = $notificationSet.Contains('turn/started')
                notification_turn_completed = $notificationSet.Contains('turn/completed')
                notification_item_started = $notificationSet.Contains('item/started')
                notification_item_completed = $notificationSet.Contains('item/completed')
                notification_error = $notificationSet.Contains('error')
            }
            $observed.schema_methods = $methods
        }

        $flags = [ordered]@{}
        foreach ($name in @('thread/status/changed', 'thread/started', 'turn/started', 'item/started', 'item/completed', 'turn/completed', 'error')) {
            $flags[($name -replace '[^A-Za-z0-9]+', '_')] = $script:codexNotifications.Contains($name)
        }
        $observed.notification_flags = $flags
        $observed.notifications = @($script:codexNotifications | Sort-Object)
        $result.observed = $observed
        $result.status = 'completed'
    } catch {
        $result.observed = $observed
        $result.status = 'error'
    } finally {
        if ($p1) { Stop-ProcessTree $p1 }
        if ($p2) { Stop-ProcessTree $p2 }
        Remove-TempDirectory -Path $tmp
    }
    return $result
}

# --------------------------------------------------------------------------
# OpenCode scenario: isolated local server API
# --------------------------------------------------------------------------

function Invoke-OpencodeScenario {
    $result = [ordered]@{ agent = 'opencode'; status = 'error'; observed = $null }
    $exe = Find-OpenCodeExecutable
    if (-not $exe) {
        $result.status = 'not-installed'
        return $result
    }
    $observed = [ordered]@{
        version = $null
        serve_started = $false
        unauthenticated_openapi_status = $null
        openapi_status = $null
        openapi_path_count = 0
        openapi_routes = [ordered]@{}
        prompt_schema = [ordered]@{}
        permission_reply_contract = [ordered]@{}
        permission_reply_decisions = @()
        session_create_status = $null
        session_id_returned = $false
        session_get_status = $null
        session_get_matches = $false
        prompt_status = $null
        prompt_delivery_present = $false
        followup_prompt_status = $null
        interrupt_status = $null
        interrupt_reported = $false
        permission_create_status = $null
        permission_effect_allow = $false
        permission_pending_count = $null
        permission_reply_status = $null
        permission_request_list_status = $null
        sse_status = $null
        sse_content_type = $null
        sse_first_event_type = $null
        delete_status = $null
        cli_run_has_session_flag = $false
        cli_run_has_continue_flag = $false
    }
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('devnotify-opencode-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp -Force | Out-Null
    $oldEnv = @{}
    $envNames = @('XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME')
    foreach ($name in $envNames) { $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name) }
    $proc = $null
    try {
        $versionProbe = Invoke-DirectCapture -FilePath $exe -ArgumentList @('--version') -TimeoutMs 15000
        $observed.version = Get-SemVer ($versionProbe.StdOut + ' ' + $versionProbe.StdErr)

        $env:XDG_CONFIG_HOME = Join-Path $tmp 'config'
        $env:XDG_DATA_HOME = Join-Path $tmp 'data'
        $env:XDG_CACHE_HOME = Join-Path $tmp 'cache'
        $env:XDG_STATE_HOME = Join-Path $tmp 'state'
        $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, 0)
        $listener.Start()
        $port = $listener.LocalEndpoint.Port
        $listener.Stop()
        $outLog = Join-Path $tmp 'server.out.log'
        $errLog = Join-Path $tmp 'server.err.log'
        $proc = Start-Process -FilePath $exe -ArgumentList @('serve', '--hostname', '127.0.0.1', '--port', "$port") -RedirectStandardOutput $outLog -RedirectStandardError $errLog -PassThru -WindowStyle Hidden
        foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $oldEnv[$name]) }

        $deadline = (Get-Date).AddSeconds(15)
        $password = $null
        while (((Get-Date) -lt $deadline) -and (-not $password)) {
            Start-Sleep -Milliseconds 250
            foreach ($logPath in @($outLog, $errLog)) {
                $clean = (Get-SharedText -Path $logPath) -replace "`e\[[0-9;?]*[ -/]*[@-~]", ''
                if ($clean -match '(?im)password\s*[:=]?\s*([A-Za-z0-9._~+/-]{8,})') {
                    $password = $Matches[1]
                    break
                }
            }
        }
        if (-not $password) { throw 'server credential was not discovered' }
        $observed.serve_started = $true

        Add-Type -AssemblyName System.Net.Http
        $base = "http://127.0.0.1:$port"
        $credential = [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes('opencode:' + $password))

        $unauthClient = New-Object System.Net.Http.HttpClient
        try {
            $unauthResponse = $unauthClient.GetAsync("$base/openapi.json").GetAwaiter().GetResult()
            $observed.unauthenticated_openapi_status = [int]$unauthResponse.StatusCode
            $unauthResponse.Dispose()
        } catch {
            $observed.unauthenticated_openapi_status = 0
        } finally {
            $unauthClient.Dispose()
        }

        $client = New-Object System.Net.Http.HttpClient
        $client.DefaultRequestHeaders.Authorization = New-Object System.Net.Http.Headers.AuthenticationHeaderValue('Basic', $credential)
        $client.Timeout = [TimeSpan]::FromSeconds(15)

        function Invoke-ApiRequest {
            param([string]$Method, [string]$Uri, [string]$Body = $null)
            if ($Method -eq 'GET') {
                $response = $client.GetAsync($Uri).GetAwaiter().GetResult()
            } elseif ($Method -eq 'DELETE') {
                $response = $client.DeleteAsync($Uri).GetAwaiter().GetResult()
            } else {
                $content = New-Object System.Net.Http.StringContent($Body, [System.Text.Encoding]::UTF8, 'application/json')
                $response = $client.PostAsync($Uri, $content).GetAwaiter().GetResult()
            }
            $text = ''
            try { $text = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult() } catch { }
            $status = [int]$response.StatusCode
            $response.Dispose()
            return @{ Status = $status; Text = $text }
        }

        try {
            $openapiResponse = Invoke-ApiRequest -Method 'GET' -Uri "$base/openapi.json"
            $observed.openapi_status = $openapiResponse.Status
            if ($openapiResponse.Status -eq 200 -and $openapiResponse.Text) {
                $doc = $openapiResponse.Text | ConvertFrom-Json
                $paths = @($doc.paths.PSObject.Properties.Name)
                $observed.openapi_path_count = $paths.Count
                $routes = [ordered]@{
                    event = ($paths -contains '/api/event')
                    session = ($paths -contains '/api/session')
                    prompt = ($paths -contains '/api/session/{sessionID}/prompt')
                    interrupt = ($paths -contains '/api/session/{sessionID}/interrupt')
                    permission = ($paths -contains '/api/session/{sessionID}/permission')
                    permission_reply = ($paths -contains '/api/session/{sessionID}/permission/{requestID}/reply')
                    permission_request_list = ($paths -contains '/api/permission/request')
                }
                $observed.openapi_routes = $routes

                $promptOperation = $doc.paths.'/api/session/{sessionID}/prompt'.post
                $promptProperties = @($promptOperation.requestBody.content.'application/json'.schema.properties.PSObject.Properties.Name)
                $observed.prompt_schema = [ordered]@{
                    has_resume = ($promptProperties -contains 'resume')
                    has_delivery = ($promptProperties -contains 'delivery')
                    has_text = ($promptProperties -contains 'text')
                }

                $replyOperation = $doc.paths.'/api/session/{sessionID}/permission/{requestID}/reply'.post
                $replyStatuses = @($replyOperation.responses.PSObject.Properties.Name)
                $observed.permission_reply_contract = [ordered]@{
                    status_204 = ($replyStatuses -contains '204')
                    status_400 = ($replyStatuses -contains '400')
                    status_401 = ($replyStatuses -contains '401')
                    status_404 = ($replyStatuses -contains '404')
                }
                $decisionProperty = $replyOperation.requestBody.content.'application/json'.schema.properties.decision
                if ($decisionProperty -and $decisionProperty.'$ref') {
                    $schemaName = ([string]$decisionProperty.'$ref' -split '/')[-1]
                    $decisionSchema = $doc.components.schemas.PSObject.Properties[$schemaName].Value
                    if ($decisionSchema -and $decisionSchema.enum) {
                        $observed.permission_reply_decisions = @($decisionSchema.enum | ForEach-Object { [string]$_ })
                    }
                }
            }
        } catch { }

        try {
            $agentList = Invoke-ApiRequest -Method 'GET' -Uri "$base/api/agent"
            $observed.agent_list_status = $agentList.Status
        } catch { }

        $sessionId = $null
        try {
            $listing = Invoke-ApiRequest -Method 'GET' -Uri "$base/api/session"
            $observed.session_list_status = $listing.Status
            $create = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session" -Body '{}'
            $observed.session_create_status = $create.Status
            if ($create.Status -eq 200 -and $create.Text) {
                $created = $create.Text | ConvertFrom-Json
                if ($created.data -and $created.data.id) {
                    $sessionId = [string]$created.data.id
                    $observed.session_id_returned = $true
                }
            }
        } catch { }

        if ($sessionId) {
            try {
                $getSession = Invoke-ApiRequest -Method 'GET' -Uri "$base/api/session/$sessionId"
                $observed.session_get_status = $getSession.Status
                if ($getSession.Status -eq 200 -and $getSession.Text) {
                    $sessionDoc = $getSession.Text | ConvertFrom-Json
                    $getSessionId = if ($sessionDoc.data -and $sessionDoc.data.id) { [string]$sessionDoc.data.id } elseif ($sessionDoc.id) { [string]$sessionDoc.id } else { $null }
                    $observed.session_get_matches = ($getSessionId -eq $sessionId)
                }
            } catch { }

            try {
                $prompt = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session/$sessionId/prompt" -Body '{"text":"devnotify probe"}'
                $observed.prompt_status = $prompt.Status
                if ($prompt.Status -eq 200 -and $prompt.Text) {
                    $promptDoc = $prompt.Text | ConvertFrom-Json
                    if ($promptDoc.data -and $promptDoc.data.PSObject.Properties['delivery']) {
                        $observed.prompt_delivery_present = $true
                    }
                }
                $followup = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session/$sessionId/prompt" -Body '{"text":"devnotify follow-up"}'
                $observed.followup_prompt_status = $followup.Status
            } catch { }

            try {
                $interrupt = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session/$sessionId/interrupt?resume=true" -Body '{}'
                $observed.interrupt_status = $interrupt.Status
                if ($interrupt.Status -eq 200 -and $interrupt.Text) {
                    $interruptDoc = $interrupt.Text | ConvertFrom-Json
                    if ($interruptDoc.interrupted -eq $true) { $observed.interrupt_reported = $true }
                }
            } catch { }

            $createdPermissionId = $null
            try {
                $permissionCreate = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session/$sessionId/permission" -Body '{"action":"devnotify.probe","resources":["probe"]}'
                $observed.permission_create_status = $permissionCreate.Status
                if ($permissionCreate.Status -eq 200 -and $permissionCreate.Text) {
                    $permissionDoc = $permissionCreate.Text | ConvertFrom-Json
                    if ($permissionDoc.data) {
                        if ($permissionDoc.data.effect -eq 'allow') { $observed.permission_effect_allow = $true }
                        if ($permissionDoc.data.id) { $createdPermissionId = [string]$permissionDoc.data.id }
                    }
                }
                $permissionList = Invoke-ApiRequest -Method 'GET' -Uri "$base/api/session/$sessionId/permission"
                if ($permissionList.Status -eq 200 -and $permissionList.Text) {
                    $permissionListDoc = $permissionList.Text | ConvertFrom-Json
                    if ($null -eq $permissionListDoc.data) { $observed.permission_pending_count = 0 }
                    else { $observed.permission_pending_count = @($permissionListDoc.data).Count }
                }
                $requestList = Invoke-ApiRequest -Method 'GET' -Uri "$base/api/permission/request"
                $observed.permission_request_list_status = $requestList.Status
                if ($createdPermissionId) {
                    $reply = Invoke-ApiRequest -Method 'POST' -Uri "$base/api/session/$sessionId/permission/$createdPermissionId/reply" -Body '{"decision":"once"}'
                    $observed.permission_reply_status = $reply.Status
                }
            } catch { }

            try {
                $sseClient = New-Object System.Net.Http.HttpClient
                $sseClient.DefaultRequestHeaders.Authorization = New-Object System.Net.Http.Headers.AuthenticationHeaderValue('Basic', $credential)
                $sseClient.Timeout = [TimeSpan]::FromSeconds(10)
                $sseResponse = $sseClient.GetAsync("$base/api/event", [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
                $observed.sse_status = [int]$sseResponse.StatusCode
                if ($sseResponse.Content.Headers.ContentType) {
                    $observed.sse_content_type = [string]$sseResponse.Content.Headers.ContentType.MediaType
                }
                if ([int]$sseResponse.StatusCode -eq 200) {
                    $stream = $sseResponse.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
                    $reader = New-Object System.IO.StreamReader($stream)
                    $lineTask = $reader.ReadLineAsync()
                    if ($lineTask.Wait(4000)) {
                        $firstLine = $lineTask.Result
                        if ($firstLine -and ($firstLine -match '"type"\s*:\s*"([^"]+)"')) {
                            $observed.sse_first_event_type = $Matches[1]
                        }
                    }
                    try { $reader.Dispose() } catch { }
                }
                try { $sseResponse.Dispose() } catch { }
                try { $sseClient.CancelPendingRequests() } catch { }
                try { $sseClient.Dispose() } catch { }
            } catch { }

            try {
                $deleteSession = Invoke-ApiRequest -Method 'DELETE' -Uri "$base/api/session/$sessionId"
                $observed.delete_status = $deleteSession.Status
            } catch { }
        }
        try { $client.Dispose() } catch { }

        $runHelp = Invoke-DirectCapture -FilePath $exe -ArgumentList @('run', '--help') -TimeoutMs 15000
        $helpText = $runHelp.StdOut + "`n" + $runHelp.StdErr
        $observed.cli_run_has_session_flag = ($helpText -match '--session')
        $observed.cli_run_has_continue_flag = ($helpText -match '--continue')

        $result.observed = $observed
        $result.status = 'completed'
    } catch {
        $result.observed = $observed
        $result.status = 'error'
    } finally {
        foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $oldEnv[$name]) }
        if ($proc) { Stop-ProcessTree $proc }
        Remove-TempDirectory -Path $tmp
    }
    return $result
}

# --------------------------------------------------------------------------
# Cursor scenario: read-only CLI/help and marker scan
# --------------------------------------------------------------------------

function Invoke-CursorScenario {
    $result = [ordered]@{ agent = 'cursor'; status = 'error'; observed = $null }
    $cursorDir = Find-CursorAppDirectory
    if (-not $cursorDir) {
        $result.status = 'not-installed'
        return $result
    }
    $observed = [ordered]@{
        version = $null
        help_lists_agent_subcommand = $false
        standalone_agent_cli_on_path = $false
        marker_counts = [ordered]@{}
    }
    try {
        $cursorCmd = Join-Path $cursorDir 'resources\app\bin\cursor.cmd'
        $versionResult = Invoke-CmdCapture -CmdPath $cursorCmd -Arguments '--version' -TimeoutMs 15000
        $observed.version = Get-SemVer ($versionResult.StdOut + ' ' + $versionResult.StdErr)

        $helpResult = Invoke-CmdCapture -CmdPath $cursorCmd -Arguments '--help' -TimeoutMs 15000
        $helpText = $helpResult.StdOut + "`n" + $helpResult.StdErr
        $observed.help_lists_agent_subcommand = [bool]($helpText -match '(?m)^\s*agent\s+Start the .+ agent in your terminal')

        $standalone = Get-Command 'cursor-agent', 'agent' -ErrorAction SilentlyContinue | Select-Object -First 1
        $observed.standalone_agent_cli_on_path = [bool]$standalone

        $cliMarkers = [ordered]@{
            desktop_bridge_name = 'cliDesktopBridge'
            desktop_ls = 'desktop ls'
            desktop_send = 'desktop send'
            force_flag = '--force'
            stdin_flag = '--stdin'
            force_description = 'Submit immediately, interrupting a running turn'
        }
        $cliPath = Join-Path $cursorDir 'resources\app\out\cli.js'
        $cliCounts = Get-MarkerCounts -Paths @($cliPath) -MarkerMap $cliMarkers

        $hookMarkers = [ordered]@{
            execute_hook_for_step = 'executeHookForStep'
            fail_closed_hooks_for_step = 'FailClosedHooksForStep'
            permission_allow = 'permission:"allow"'
            permission_deny = 'permission:"deny"'
            permission_ask_case = 'case"ask"'
            permission_ask_compare = '"ask"===e.permission'
            user_message = 'user_message'
            agent_message = 'agent_message'
            updated_input = 'updated_input'
            pre_tool_use = 'preToolUse'
            post_tool_use = 'postToolUse'
            before_shell_execution = 'beforeShellExecution'
            after_shell_execution = 'afterShellExecution'
            before_mcp_execution = 'beforeMCPExecution'
            after_mcp_execution = 'afterMCPExecution'
            before_read_file = 'beforeReadFile'
            after_file_edit = 'afterFileEdit'
            after_agent_response = 'afterAgentResponse'
            after_agent_thought = 'afterAgentThought'
            before_submit_prompt = 'beforeSubmitPrompt'
            after_tab_file_edit = 'afterTabFileEdit'
            before_tab_file_read = 'beforeTabFileRead'
            subagent_start = 'subagentStart'
            subagent_stop = 'subagentStop'
            pre_compact = 'preCompact'
        }
        $hookDist = Join-Path $cursorDir 'resources\app\extensions\cursor-agent-host\dist'
        $hookPaths = @(Get-ChildItem -LiteralPath $hookDist -Filter '*.js' -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
        $hookCounts = Get-MarkerCounts -Paths $hookPaths -MarkerMap $hookMarkers
        $observed.marker_counts = [ordered]@{ cli = $cliCounts; hooks = $hookCounts }

        $result.observed = $observed
        $result.status = 'completed'
    } catch {
        $result.observed = $observed
        $result.status = 'error'
    }
    return $result
}

# --------------------------------------------------------------------------
# GitHub Copilot scenario: read-only VS Code/extension inspection
# --------------------------------------------------------------------------

function Invoke-CopilotScenario {
    $result = [ordered]@{ agent = 'copilot'; status = 'error'; observed = $null }
    $installDir = Find-VSCodeInstallDirectory
    $appRoot = if ($installDir) { Find-VSCodeAppRoot -InstallDir $installDir } else { $null }
    if (-not $appRoot) {
        $result.status = 'not-installed'
        return $result
    }
    $observed = [ordered]@{
        vscode_version = $null
        extension_version = $null
        bundled_sdk_version = $null
        copilot_command_source = 'none'
        standalone_cli_exit_code = $null
        standalone_cli_installed = $false
        standalone_cli_reports_missing = $false
        marker_counts = [ordered]@{}
    }
    try {
        $product = Get-JsonFile -Path (Join-Path $appRoot 'product.json')
        if ($product -and $product.version) { $observed.vscode_version = Get-SemVer ([string]$product.version) }
        $extension = Get-JsonFile -Path (Join-Path $appRoot 'extensions\copilot\package.json')
        if ($extension -and $extension.version) { $observed.extension_version = Get-SemVer ([string]$extension.version) }
        $sdk = Get-JsonFile -Path (Join-Path $appRoot 'extensions\copilot\node_modules\@github\copilot\package.json')
        if ($sdk -and $sdk.version) { $observed.bundled_sdk_version = Get-SemVer ([string]$sdk.version) }

        $copilotCommand = Get-Command 'copilot' -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($copilotCommand -and $copilotCommand.Source) {
            $observed.copilot_command_source = if ($copilotCommand.Source -match 'copilot-shim') { 'vscode-shim' } else { 'path' }
            if ($copilotCommand.Source -match '\.(cmd|bat)$') {
                $versionProbe = Invoke-CmdCapture -CmdPath $copilotCommand.Source -Arguments '--version' -TimeoutMs 8000
            } else {
                $versionProbe = Invoke-DirectCapture -FilePath $copilotCommand.Source -ArgumentList @('--version') -TimeoutMs 8000
            }
            $observed.standalone_cli_exit_code = $versionProbe.ExitCode
            $observed.standalone_cli_installed = (($versionProbe.ExitCode -eq 0) -and (-not $versionProbe.TimedOut))
            $observed.standalone_cli_reports_missing = [bool](($versionProbe.StdOut + ' ' + $versionProbe.StdErr) -match 'was not found')
        }

        $workbenchMarkers = [ordered]@{
            use_hooks_setting = 'chat.useHooks'
            hook_files_locations_setting = 'chat.hookFilesLocations'
            github_hooks_location = '.github/hooks'
            copilot_hooks_location = '~/.copilot/hooks'
            github_copilot_mapping = 'github-copilot'
            permission_request_mapping = 'PermissionRequest:"permissionRequest"'
            permission_request_key = 'permissionRequest'
            permission_decision = 'permissionDecision'
        }
        $workbenchPath = Join-Path $appRoot 'out\vs\workbench\workbench.desktop.main.js'
        $workbenchCounts = Get-MarkerCounts -Paths @($workbenchPath) -MarkerMap $workbenchMarkers

        $extensionMarkers = [ordered]@{
            permission_requested = 'permission.requested'
            assistant_turn_start = 'assistant.turn_start'
            assistant_turn_end = 'assistant.turn_end'
            session_idle = 'session.idle'
            session_error = 'session.error'
            tool_execution_start = 'tool.execution_start'
            tool_execution_complete = 'tool.execution_complete'
            hooks_executed = 'hooks.executed'
        }
        $extensionPath = Join-Path $appRoot 'extensions\copilot\dist\extension.js'
        $extensionCounts = Get-MarkerCounts -Paths @($extensionPath) -MarkerMap $extensionMarkers
        $observed.marker_counts = [ordered]@{ workbench = $workbenchCounts; extension = $extensionCounts }

        $result.observed = $observed
        $result.status = 'completed'
    } catch {
        $result.observed = $observed
        $result.status = 'error'
    }
    return $result
}

# --------------------------------------------------------------------------
# Antigravity scenario: read-only app/binary inspection
# --------------------------------------------------------------------------

function Invoke-AntigravityScenario {
    $result = [ordered]@{ agent = 'antigravity'; status = 'error'; observed = $null }
    $appDir = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Programs\antigravity' } else { $null }
    if ((-not $appDir) -or (-not (Test-Path -LiteralPath (Join-Path $appDir 'Antigravity.exe')))) {
        $result.status = 'not-installed'
        return $result
    }
    $observed = [ordered]@{
        version = $null
        language_server_present = $false
        language_server_help_timed_out = $false
        language_server_help_exit_code = $null
        language_server_help_flags = [ordered]@{}
        antigravity_cli_on_path = $false
        python_sdk_installed = $false
        marker_counts = [ordered]@{}
    }
    try {
        $package = Get-AsarPackageJson -AsarPath (Join-Path $appDir 'resources\app.asar')
        if ($package -and $package.version) { $observed.version = Get-SemVer ([string]$package.version) }

        $languageServer = Join-Path $appDir 'resources\bin\language_server.exe'
        $observed.language_server_present = Test-Path -LiteralPath $languageServer
        if ($observed.language_server_present) {
            $helpResult = Invoke-DirectCapture -FilePath $languageServer -ArgumentList @('--help') -TimeoutMs 10000
            $observed.language_server_help_timed_out = [bool]$helpResult.TimedOut
            $observed.language_server_help_exit_code = $helpResult.ExitCode
            $helpText = $helpResult.StdOut + "`n" + $helpResult.StdErr
            $observed.language_server_help_flags = [ordered]@{
                api_server_url = ($helpText -match 'api_server_url')
                csrf_token = ($helpText -match 'csrf_token')
                app_data_dir = ($helpText -match 'app_data_dir')
                config_dir = ($helpText -match 'config_dir')
                standalone = ($helpText -match 'standalone')
            }
            $markers = [ordered]@{
                agents_hooks_path = '.agents/hooks'
                hooks_json = 'hooks.json'
                pre_tool_use = 'PreToolUse'
                permission_request = 'PermissionRequest'
                remote_control_camel = 'remoteControl'
                remote_control_kebab = 'remote-control'
            }
            $observed.marker_counts = Get-MarkerCounts -Paths @($languageServer) -MarkerMap $markers
        }

        $agyCommand = Get-Command 'agy', 'antigravity' -ErrorAction SilentlyContinue | Select-Object -First 1
        $observed.antigravity_cli_on_path = [bool]$agyCommand
        $observed.python_sdk_installed = Test-PythonAntigravitySdk

        $result.observed = $observed
        $result.status = 'completed'
    } catch {
        $result.observed = $observed
        $result.status = 'error'
    }
    return $result
}

# --------------------------------------------------------------------------
# Dispatch
# --------------------------------------------------------------------------

$selected = if ($Agent -eq 'all') { @('codex', 'opencode', 'cursor', 'copilot', 'antigravity') } else { @($Agent) }
$results = New-Object System.Collections.Generic.List[object]
foreach ($name in $selected) {
    switch ($name) {
        'codex' { $results.Add((Invoke-CodexScenario)) }
        'opencode' { $results.Add((Invoke-OpencodeScenario)) }
        'cursor' { $results.Add((Invoke-CursorScenario)) }
        'copilot' { $results.Add((Invoke-CopilotScenario)) }
        'antigravity' { $results.Add((Invoke-AntigravityScenario)) }
    }
}
$document = [ordered]@{
    scenario_version = 1
    platform = 'windows'
    results = $results
}
$document | ConvertTo-Json -Depth 16
