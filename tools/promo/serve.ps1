# Serves the files of one folder on 127.0.0.1 only, for -Seconds: the promo's made-up calendars
# for the ics plugin, so that no scene asks the network for them.
#
#   pwsh tools/promo/serve.ps1 -Dir U:\ics-demo -Port 18123 [-Seconds 300]
param([Parameter(Mandatory)][string]$Dir, [Parameter(Mandatory)][int]$Port, [int]$Seconds = 300)
$ErrorActionPreference = 'Stop'
$listener = [Net.HttpListener]::new()
$listener.Prefixes.Add("http://127.0.0.1:$Port/")
$listener.Start()
$until = [DateTime]::UtcNow.AddSeconds($Seconds)
try {
    while ([DateTime]::UtcNow -lt $until) {
        $pending = $listener.GetContextAsync()
        while (-not $pending.Wait(500)) { if ([DateTime]::UtcNow -ge $until) { return } }
        $context = $pending.Result
        # Only a file of the folder, by its name: no path goes up out of it.
        $name = [IO.Path]::GetFileName($context.Request.Url.AbsolutePath)
        $file = Join-Path $Dir $name
        if ($name -and (Test-Path -LiteralPath $file -PathType Leaf)) {
            $bytes = [IO.File]::ReadAllBytes($file)
            $context.Response.ContentType = 'text/calendar; charset=utf-8'
            $context.Response.OutputStream.Write($bytes, 0, $bytes.Length)
        } else {
            $context.Response.StatusCode = 404
        }
        $context.Response.Close()
    }
} finally {
    $listener.Stop()
}
