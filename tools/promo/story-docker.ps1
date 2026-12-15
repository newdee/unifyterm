# The made-up docker of the story film's shell, as a command on the demo drive's PATH (docker.cmd runs
# this): `docker logs order-api ...` prints the order service's log of the night (errors from 2:10 on,
# the story's incident), `docker compose ... up` says it started the services, `docker ps` lists them.
# Nothing is of this machine; nothing is started. The log is the same at every run (its times are
# today's, or yesterday's before 9:00: the night just gone).
#
#   docker logs order-api [--since 8h] [--tail N]
$ErrorActionPreference = 'Stop'
$words = @($args)
$night = (Get-Date).Date
if ((Get-Date).Hour -lt 9) { $night = $night.AddDays(-1) }

function Write-Log {
    $random = [Random]::new(1208)
    $errors = @('upstream timeout (payment-gateway, 3s)', 'no free connection in pool (waited 3s)', 'inventory reservation failed', 'request cancelled by client')
    $infos = @('GET /api/orders 200', 'POST /api/orders 201', 'GET /api/orders/{id} 200', 'GET /healthz 200')
    $at = $night.AddHours(1).AddMinutes(30)
    $end = $night.AddHours(9).AddMinutes(10)
    while ($at -lt $end) {
        $after = $at -ge $night.AddHours(2).AddMinutes(10)
        $roll = $random.NextDouble()
        $line = if ($after -and $roll -lt 0.34) { "ERROR $($errors[0])" }
        elseif ($after -and $roll -lt 0.52) { "ERROR $($errors[1])" }
        elseif ($roll -lt 0.03) { "ERROR $($errors[2])" }
        elseif ($roll -lt 0.04) { "ERROR $($errors[3])" }
        else { "INFO  $($infos[$random.Next($infos.Count)]) $($random.Next(4, 60))ms" }
        '{0:yyyy-MM-dd HH:mm:ss} {1}' -f $at, $line
        $at = $at.AddSeconds($random.Next(20, 70))
    }
}

switch ($words[0]) {
    'logs' {
        $name = $words | Where-Object { $_ -notmatch '^-' -and $_ -ne 'logs' } | Select-Object -First 1
        if ($name -ne 'order-api') { [Console]::Error.WriteLine("Error response from daemon: No such container: $name"); exit 1 }
        $tail = [array]::IndexOf($words, '--tail')
        $lines = @(Write-Log)
        if ($tail -ge 0) { $lines = $lines | Select-Object -Last ([int]$words[$tail + 1]) }
        $lines
    }
    'compose' {
        $service = $words[-1]
        '[+] Running 2/2'
        ' ✔ Container orders-db       Running'
        " ✔ Container $service       Started"
        # report-api started: the story's docker world shows it running, and its health page (served on 8090
        # by the scene, 404 until now) answers.
        if ($service -eq 'report-api') {
            $drive = Split-Path -Qualifier $PSScriptRoot
            New-Item -ItemType File -Force "$drive\docker-demo\report-up" | Out-Null
            Set-Content -LiteralPath "$drive\report-health\healthz" -Value 'ok'
        }
    }
    'ps' {
        'CONTAINER ID   IMAGE                 STATUS                  PORTS                    NAMES'
        '4f1c2a9e7b30   shop/order-api:3.2    Up 7 hours (healthy)    0.0.0.0:8080->8080/tcp   order-api'
        '9a07d3e15c42   shop/report-api:1.8   Up 7 hours (healthy)    0.0.0.0:8090->8090/tcp   report-api'
        'b82e6f0c9d11   postgres:16           Up 9 days (healthy)     5432/tcp                 orders-db'
        '0c5d9e8a2f47   redis:7               Up 9 days               6379/tcp                 cache'
    }
    default { if ($words) { "docker $($words -join ' ')" } }
}
