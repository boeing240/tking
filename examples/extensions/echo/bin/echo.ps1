$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$logPath = $env:TKING_ECHO_LOG
$scriptPath = $env:TKING_ECHO_SCRIPT
$utf8 = New-Object System.Text.UTF8Encoding($false)

function Emit([string]$text) {
    Write-Host $text
    if ($logPath) {
        try { [System.IO.File]::AppendAllText($logPath, $text + "`n", $utf8) } catch {}
    }
}

$bridge = $env:TKING_BRIDGE
$token = $env:TKING_BRIDGE_TOKEN
Emit "echo extension: surface=$($env:TKING_SURFACE) pane=$($env:TKING_PANE) cwd=$((Get-Location).Path)"
if (-not $bridge) {
    Emit "echo: no bridge in the environment"
    exit 0
}

$pipeName = $bridge -replace '^\\\\\.\\pipe\\', ''
$client = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName, [System.IO.Pipes.PipeDirection]::InOut)
$client.Connect(5000)
$reader = New-Object System.IO.StreamReader($client, [System.Text.Encoding]::UTF8)
$writer = New-Object System.IO.StreamWriter($client, (New-Object System.Text.UTF8Encoding($false)))
$writer.AutoFlush = $true
$script:nextId = 0

function Send-Request([string]$method, $params) {
    $script:nextId++
    $id = $script:nextId
    $payload = @{ id = $id; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8
    $writer.WriteLine($payload)
    while ($true) {
        $line = $reader.ReadLine()
        if ($null -eq $line) {
            Emit "echo: bridge closed"
            return
        }
        if (-not $line.Trim()) { continue }
        try {
            $message = $line | ConvertFrom-Json
        } catch {
            Emit ("echo: bad json: " + $line)
            continue
        }
        if ($message.PSObject.Properties.Name -contains 'event') {
            Emit ("EVENT " + $message.event + " " + ($message.params | ConvertTo-Json -Compress -Depth 8))
            continue
        }
        if ([int]$message.id -eq $id) {
            if ($message.PSObject.Properties.Name -contains 'error') {
                Emit ("ERROR " + $method + ": " + $message.error)
            } else {
                Emit ("RESULT " + $method + ": " + ($message.result | ConvertTo-Json -Compress -Depth 8))
            }
            return
        }
        Emit ("STRAY " + $line)
    }
}

function Run-Line([string]$line) {
    $line = $line.Trim()
    if ($line -eq '') { return $true }
    if ($line -eq 'quit' -or $line -eq 'exit') { return $false }
    $parts = $line -split ' ', 2
    $cmd = $parts[0]
    $arg = if ($parts.Length -gt 1) { $parts[1] } else { '' }
    switch ($cmd) {
        'context' { Send-Request 'context.pane' @{} }
        'type' { Send-Request 'pane.type' @{ text = $arg } }
        'run' { Send-Request 'pane.run' @{ text = $arg } }
        'keys' { Send-Request 'pane.keys' @{ keys = $arg } }
        'list' { Send-Request 'workspace.list' @{} }
        'open' {
            if ($arg) { Send-Request 'workspace.open' @{ cwd = $arg } }
            else { Send-Request 'workspace.open' @{} }
        }
        'focus' { Send-Request 'workspace.focus' @{ pane = [int]$arg } }
        'close' { Send-Request 'workspace.close' @{ pane = [int]$arg } }
        'confirm' { Send-Request 'dialog.confirm' @{ title = 'Echo'; message = $arg } }
        'message' { Send-Request 'dialog.message' @{ title = 'Echo'; message = $arg } }
        'notify' { Send-Request 'notify' @{ title = 'Echo'; body = $arg } }
        'wait' { Start-Sleep -Milliseconds ([int]$arg) }
        'raw' { $writer.WriteLine($arg) }
        default { Emit "echo: unknown command $cmd" }
    }
    return $true
}

Send-Request 'hello' @{ token = $token; api = 2 }
Send-Request 'events.subscribe' @{ events = @('command_finished', 'focus_changed', 'pane_closed', 'theme_changed') }
Send-Request 'context.pane' @{}

if ($scriptPath -and (Test-Path -LiteralPath $scriptPath)) {
    Emit "echo: script $scriptPath"
    $stop = $false
    foreach ($line in Get-Content -LiteralPath $scriptPath) {
        if (-not (Run-Line $line)) { $stop = $true; break }
    }
    if ($stop) { exit 0 }
    Emit "echo: script done"
}

while ($true) {
    Write-Host "echo> "
    $line = [Console]::In.ReadLine()
    if ($null -eq $line) { break }
    if (-not (Run-Line $line)) { break }
}
