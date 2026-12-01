# The made-up Docker of the promo's docker scene, for the docker plugin's own pretend docker
# (fake_docker --fake-dir DIR, which reads DIR/world.json at each call). Written again every second
# for -Seconds: the running containers' CPU and memory move, and the API's log grows a line, so
# that the table, the log and the charts move as a real one's would. Nothing here is of this machine.
#
#   pwsh tools/promo/docker-world.ps1 -Dir U:\docker-demo [-Seconds 90]
param([Parameter(Mandatory)][string]$Dir, [int]$Seconds = 90)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Dir | Out-Null

function Get-Id([string]$c) { "$c" * 64 }
$api = Get-Id 'a'; $web = Get-Id 'b'; $db = Get-Id 'c'; $cache = Get-Id 'd'; $worker = Get-Id 'e'; $grafana = Get-Id 'f'

function Get-Container([string]$id, [string]$name, [string]$image, [string]$state, [string]$health, [string]$project, [string]$port) {
    $labels = @{}
    if ($project) { $labels['com.docker.compose.project'] = $project }
    $row = [ordered]@{
        Id = $id; Name = "/$name"; Created = '2026-11-30T00:00:00Z'; Path = 'run'; Args = @('--serve')
        State = [ordered]@{ Status = $state; ExitCode = [int]($state -eq 'exited'); StartedAt = '2026-12-01T06:00:00Z' }
        Config = [ordered]@{ Image = $image; Env = @('PATH=/bin'); Labels = $labels }
        HostConfig = @{ RestartPolicy = @{ Name = 'unless-stopped' } }
        Mounts = @(); NetworkSettings = @{ Ports = @{}; Networks = @{} }
    }
    if ($port) { $row.NetworkSettings.Ports["$port/tcp"] = @(@{ HostIp = '0.0.0.0'; HostPort = $port }) }
    if ($health) { $row.State.Health = @{ Status = $health } }
    $row
}

$containers = @(
    (Get-Container $api 'shop-api-1' 'shop/api:2.4' 'running' 'healthy' 'shop' '8080'),
    (Get-Container $web 'shop-web-1' 'shop/web:2.4' 'running' 'healthy' 'shop' '3000'),
    (Get-Container $db 'shop-db-1' 'postgres:16' 'running' 'healthy' 'shop' '5432'),
    (Get-Container $cache 'shop-cache-1' 'redis:7' 'running' '' 'shop' '6379'),
    (Get-Container $worker 'shop-worker-1' 'shop/worker:2.4' 'exited' '' 'shop' ''),
    (Get-Container $grafana 'grafana' 'grafana/grafana:11' 'running' '' '' '3001')
)
# What the API says, a line a second, round.
$said = @(
    'INFO GET /api/products 200 12ms', 'INFO GET /api/cart 200 8ms', 'INFO POST /api/cart/items 201 21ms',
    'INFO GET /api/products/42 200 6ms', 'WARN slow query: orders by customer (412ms)', 'INFO POST /api/checkout 201 88ms',
    'INFO GET /api/orders 200 15ms', 'ERROR payment gateway timeout, retrying', 'INFO payment confirmed for order 10293',
    'INFO GET /healthz 200 1ms'
)
$logs = [Collections.Generic.List[object]]::new()
$start = [DateTime]::UtcNow
foreach ($line in 'INFO starting shop-api 2.4.1', 'INFO connected to postgres at shop-db:5432', 'INFO listening on :8080') {
    $logs.Add([ordered]@{ t = $start.AddSeconds(-30 + $logs.Count).ToString('yyyy-MM-ddTHH:mm:ss.fffffff00Z'); text = $line; err = $false })
}
$random = [Random]::new(7)
for ($tick = 0; $tick -le $Seconds; $tick++) {
    # Each container's CPU and memory: a slow wave and a little noise.
    function Get-Load([double]$base, [double]$swing, [double]$period) { [math]::Max(0.1, $base + $swing * [math]::Sin($tick * 2 * [math]::PI / $period) + $random.NextDouble() * $swing / 3) }
    $stats = [ordered]@{
        ($api.Substring(0, 12))     = @{ cpu = '{0:N2}%' -f (Get-Load 38 22 12); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 410 40 20) }
        ($web.Substring(0, 12))     = @{ cpu = '{0:N2}%' -f (Get-Load 12 8 9); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 180 20 15) }
        ($db.Substring(0, 12))      = @{ cpu = '{0:N2}%' -f (Get-Load 18 14 16); mem = '{0:N2}GiB / 7.6GiB' -f (Get-Load 1.4 0.1 25) }
        ($cache.Substring(0, 12))   = @{ cpu = '{0:N2}%' -f (Get-Load 3 2 7); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 64 6 11) }
        ($grafana.Substring(0, 12)) = @{ cpu = '{0:N2}%' -f (Get-Load 1 0.6 10); mem = '{0:N0}MiB / 7.6GiB' -f (Get-Load 96 4 13) }
    }
    $line = $said[$tick % $said.Count]
    $logs.Add([ordered]@{ t = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffffff00Z'); text = $line; err = $line.StartsWith('ERROR') })
    $world = [ordered]@{ version = '29.1.2'; cores = 8; containers = $containers; stats = $stats; logs = @{ $api = @($logs) }; refuse = @() }
    # Written beside, then put in place: a read never finds half a world.
    $next = Join-Path $Dir 'world.next.json'
    [IO.File]::WriteAllText($next, ($world | ConvertTo-Json -Depth 8 -Compress))
    Move-Item -LiteralPath $next -Destination (Join-Path $Dir 'world.json') -Force
    Start-Sleep -Seconds 1
}
