# The made-up Docker of the story film's docker scenes, for the docker plugin's own pretend docker
# (fake_docker --fake-dir DIR reads DIR/world.json at each call). Written again every second for
# -Seconds: the containers' CPU and memory move (order-api's CPU jumps every half minute, the
# incident). order-api's log is the night's, the same lines as the shell's made-up docker prints
# (story-docker.ps1). With -Down, report-api is stopped until DIR/report-up exists (the shell's
# `docker compose up -d report-api` makes it). Once DIR/fixed exists (the fix deployed), order-api
# is calm. Nothing here is of this machine.
#
#   pwsh tools/promo/story-docker-world.ps1 -Dir U:\docker-demo [-Seconds 300] [-Down]
param([Parameter(Mandatory)][string]$Dir, [int]$Seconds = 300, [switch]$Down)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Dir | Out-Null

function Get-Id([string]$c) { "$c" * 64 }
$order = Get-Id 'a'; $report = Get-Id 'b'; $db = Get-Id 'c'; $cache = Get-Id 'd'

function Get-Container([string]$id, [string]$name, [string]$image, [string]$state, [string]$health, [string]$port) {
    $row = [ordered]@{
        Id = $id; Name = "/$name"; Created = '2026-12-01T00:00:00Z'; Path = 'run'; Args = @('--serve')
        State = [ordered]@{ Status = $state; ExitCode = [int]($state -eq 'exited'); StartedAt = '2026-12-01T06:00:00Z' }
        Config = [ordered]@{ Image = $image; Env = @('PATH=/bin'); Labels = @{ 'com.docker.compose.project' = 'shop' } }
        HostConfig = @{ RestartPolicy = @{ Name = 'unless-stopped' } }
        Mounts = @(); NetworkSettings = @{ Ports = @{}; Networks = @{} }
    }
    if ($port -and $state -eq 'running') { $row.NetworkSettings.Ports["$port/tcp"] = @(@{ HostIp = '0.0.0.0'; HostPort = $port }) }
    if ($health -and $state -eq 'running') { $row.State.Health = @{ Status = $health } }
    $row
}

# The night's log of order-api, from the shell's made-up docker (local times), as docker gives it (UTC).
$culture = [Globalization.CultureInfo]::InvariantCulture
$logs = foreach ($line in & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'story-docker.ps1') logs order-api) {
    $at = [DateTime]::ParseExact($line.Substring(0, 19), 'yyyy-MM-dd HH:mm:ss', $culture, [Globalization.DateTimeStyles]::AssumeLocal).ToUniversalTime()
    $text = $line.Substring(20)
    [ordered]@{ t = $at.ToString('yyyy-MM-ddTHH:mm:ss.fffffff00Z', $culture); text = $text; err = $text.StartsWith('ERROR') }
}

$random = [Random]::new(1208)
function Get-Load([double]$base, [double]$swing) { [math]::Max(0.1, $base + $random.NextDouble() * $swing) }
for ($tick = 0; $tick -le $Seconds; $tick++) {
    $up = -not $Down -or (Test-Path (Join-Path $Dir 'report-up'))
    $containers = @(
        (Get-Container $order 'order-api' 'shop/order-api:3.2' 'running' 'healthy' '8080'),
        (Get-Container $report 'report-api' 'shop/report-api:1.8' ($up ? 'running' : 'exited') 'healthy' '8090'),
        (Get-Container $db 'orders-db' 'postgres:16' 'running' 'healthy' '5432'),
        (Get-Container $cache 'cache' 'redis:7' 'running' '' '6379')
    )
    # order-api: busy all the time, and a jump every 30 seconds (requests waiting for a connection, retried).
    $jump = ($tick % 30) -lt 5
    $orderCpu = if (Test-Path (Join-Path $Dir 'fixed')) { 18 + $random.NextDouble() * 4 } else { ($jump ? 310 : 115) + $random.NextDouble() * 20 }
    $stats = [ordered]@{
        ($order.Substring(0, 12)) = @{ cpu = '{0:N2}%' -f $orderCpu; mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 620 30) }
        ($db.Substring(0, 12))    = @{ cpu = '{0:N2}%' -f (Get-Load 14 6); mem = '{0:N2}GiB / 7.6GiB' -f (Get-Load 1.3 0.1) }
        ($cache.Substring(0, 12)) = @{ cpu = '{0:N2}%' -f (Get-Load 2 2); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 64 6) }
    }
    if ($up) { $stats[$report.Substring(0, 12)] = @{ cpu = '{0:N2}%' -f (Get-Load 6 4); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 210 10) } }
    $world = [ordered]@{ version = '29.1.2'; cores = 8; containers = $containers; stats = $stats; logs = @{ $order = @($logs) }; refuse = @() }
    # Written beside, then put in place: a read never finds half a world.
    $next = Join-Path $Dir 'world.next.json'
    [IO.File]::WriteAllText($next, ($world | ConvertTo-Json -Depth 8 -Compress))
    Move-Item -LiteralPath $next -Destination (Join-Path $Dir 'world.json') -Force
    Start-Sleep -Seconds 1
}
