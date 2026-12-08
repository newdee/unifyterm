# Speaks a line with VoiceStudio on this machine (its MCP endpoint, http://127.0.0.1:3900/mcp/),
# in a saved voice found by its name, and writes a WAV. Nothing leaves the machine.
#
#   pwsh tools/voicestudio.ps1 -Voice 'UnifyTerm English narrator' -Text '...' -Out line.wav [-Language en] [-Speed 0.9]
#
# The voice is one made once in VoiceStudio (cloned from a sample the owner chose), so every line
# of a video has the same voice. Prints the length of the line in seconds.
param(
    [Parameter(Mandatory)][string]$Voice,
    [Parameter(Mandatory)][string]$Text,
    [Parameter(Mandatory)][string]$Out,
    [string]$Language = 'Auto',
    # How fast it is said: 1 as the voice speaks, less slower (VoiceStudio takes 0.5 to 2).
    [ValidateRange(0.5, 2.0)][double]$Speed = 1.0,
    [string]$Url = 'http://127.0.0.1:3900/mcp/'
)
$ErrorActionPreference = 'Stop'
$headers = @{ 'X-OmniVoice-Client-Id' = 'unifyterm-promo'; 'Accept' = 'application/json, text/event-stream' }

# The last event of an answer (one JSON-RPC message, maybe over several data: lines).
function Read-Answer([string]$content) {
    $events = @(($content -replace "`r", '') -split "`n`n" | Where-Object { $_ -match '(^|\n)data:' })
    if (-not $events) { return ($content | ConvertFrom-Json) }
    $data = @($events[-1] -split "`n" | Where-Object { $_ -like 'data:*' } | ForEach-Object { $_.Substring(5).TrimStart() })
    ($data -join "`n") | ConvertFrom-Json
}
function Send-Rpc([string]$json, [int]$timeout = 60) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($json)
    Invoke-WebRequest -Uri $Url -Method Post -Headers $headers -ContentType 'application/json; charset=utf-8' -Body $bytes -TimeoutSec $timeout
}
function Invoke-Tool([string]$name, [hashtable]$arguments, [int]$timeout = 300) {
    $call = @{ jsonrpc = '2.0'; id = 3; method = 'tools/call'; params = @{ name = $name; arguments = $arguments } } | ConvertTo-Json -Depth 10 -Compress
    $answer = Read-Answer (Send-Rpc $call $timeout).Content
    if ($answer.error) { throw "voicestudio: ${name}: $($answer.error | ConvertTo-Json -Compress)" }
    $text = ($answer.result.content | Where-Object { $_.text } | Select-Object -First 1).text
    if ($answer.result.isError) { throw "voicestudio: ${name}: $text" }
    $text
}

$init = '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"unifyterm-promo","version":"1"}}}'
$started = Send-Rpc $init
$headers['Mcp-Session-Id'] = $started.Headers['Mcp-Session-Id'] | Select-Object -First 1
Send-Rpc '{"jsonrpc":"2.0","method":"notifications/initialized"}' | Out-Null

$voices = Invoke-Tool 'list_voices' @{} | ConvertFrom-Json
$chosen = @($voices | Where-Object { $_.name -eq $Voice }) | Select-Object -First 1
if (-not $chosen) { throw "voicestudio: no voice named '$Voice' (there are: $(($voices | ForEach-Object name) -join ', '))" }
$said = Invoke-Tool 'generate_speech' @{ text = $Text; language = $Language; profile_id = $chosen.id; steps = 32; speed = $Speed } 600 | ConvertFrom-Json
if (-not $said.wav_base64) { throw "voicestudio: no audio for '$Text'" }
[IO.File]::WriteAllBytes($Out, [Convert]::FromBase64String($said.wav_base64))
$said.audio_duration_s
