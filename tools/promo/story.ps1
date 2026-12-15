# Records the terminal shots of the story film "How to Use UnifyTerm" (target/story-video/storyboard.md):
# each shot is UnifyTerm itself, driven through its window by tools/shot.ps1 (a picture every so often),
# then made a video of 12 pictures a second, the window's content alone, for the film's screen
# (target/story-video/film: a hand-drawn desk, the recording under its screen). Nothing touches the
# user's own data: every shot has a throwaway data directory and settings file, and runs on a drive of
# its own (subst) whose prompt shows no folder of this machine. The shell of each shot finds the
# made-up programs (docker) first on its PATH, set in that shell alone.
#
#   pwsh tools/promo/story.ps1 [-Exe target/release/unifyterm.exe] [-Out target/story-video/film/assets/rec] [-Only s02,s07]
param(
    [string]$Exe = (Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'target/release/unifyterm.exe'),
    [string]$Out = (Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'target/story-video/film/assets/rec'),
    [string[]]$Only = @()
)
$ErrorActionPreference = 'Stop'
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$root = Split-Path (Split-Path $PSScriptRoot)
$work = Join-Path ([IO.Path]::GetTempPath()) "unifyterm-story-$PID"
New-Item -ItemType Directory -Force $work, $Out | Out-Null
# 12 pictures a second; the window's size gives a content of 1280 by 720 (16:9, the film's screen).
$fps = 12
$size = '{SIZE:1296,759}'

$demo = Join-Path $work 'demo'; New-Item -ItemType Directory -Force $demo | Out-Null
# A run that was killed left its drive behind: taken away, with its folder.
foreach ($mapped in @(subst)) {
    if ($mapped -match '^([A-Z]):\\: => (.+\\unifyterm-story-(\d+))\\demo$' -and -not (Get-Process -Id $Matches[3] -ErrorAction SilentlyContinue)) {
        subst "$($Matches[1]):" /d
        Remove-Item -LiteralPath $Matches[2] -Recurse -Force -ErrorAction SilentlyContinue
    }
}
$drive = @('U', 'V', 'W', 'X', 'Y', 'Z') | Where-Object { -not (Test-Path "${_}:\") } | Select-Object -First 1
if (-not $drive) { throw 'story: no free drive letter (U to Z) for the demo folder' }
subst "${drive}:" $demo
try {
    $hidden = New-Item -ItemType Directory -Force (Join-Path $demo '.promo')
    $hidden.Attributes = $hidden.Attributes -bor [IO.FileAttributes]::Hidden
    Copy-Item (Join-Path (Split-Path $Exe) 'ut.exe') $hidden
    $bin = New-Item -ItemType Directory -Force (Join-Path $hidden 'bin')
    Copy-Item (Join-Path $PSScriptRoot 'story-docker.ps1') (Join-Path $bin 'docker.ps1')
    [IO.File]::WriteAllText((Join-Path $bin 'docker.cmd'), "@pwsh -NoProfile -File `"%~dp0docker.ps1`" %*`r`n")
    # The server of the made-up health pages, and order-api's page (Start-Health serves them).
    Copy-Item (Join-Path $PSScriptRoot 'serve.ps1') $bin
    New-Item -ItemType Directory -Force (Join-Path $bin 'health') | Out-Null
    [IO.File]::WriteAllText((Join-Path $bin 'health\healthz'), 'ok')
    # The made-up gh of story 29: `gh pr merge 815` prints GitHub's words and, a while later, the fix is
    # out (the story's docker world calms order-api). It asks GitHub nothing.
    [IO.File]::WriteAllText((Join-Path $bin 'gh.ps1'), @'
if ($args[0] -ne 'pr' -or $args[1] -ne 'merge') { exit 0 }
"✓ Squashed and merged pull request shop/order-api#$($args[2]) (order-api: the pool back to 50)"
'✓ Deleted local branch pool-back-to-50 and switched to branch main'
"https://github.com/shop/order-api/pull/$($args[2])"
$drive = Split-Path -Qualifier $PSScriptRoot
Start-Process pwsh -ArgumentList "-NoProfile -Command Start-Sleep 6; New-Item -ItemType File -Force '$drive\docker-demo\fixed'" -WindowStyle Hidden
'@)
    [IO.File]::WriteAllText((Join-Path $bin 'gh.cmd'), "@pwsh -NoProfile -File `"%~dp0gh.ps1`" %*`r`n")
    # PowerShell keeps no history of the shot's lines and shows none of the user's as grey predictions;
    # the made-up programs come first on this shell's PATH. Then the screen is cleared.
    $quiet = "Set-PSReadLineOption -HistorySaveStyle SaveNothing -PredictionSource None; [cultureinfo]::CurrentUICulture = 'en-US'; `$env:PATH = '${drive}:\.promo\bin;' + `$env:PATH; cls{ENTER}{WAIT:1200}"
    $big = "[font]`nsize = 24`n"
    $secrets = "[secrets]`nkey_command = [`"cmd`", `"/c`", `"echo a key printed for the video only`"]`n"
    # What each shot's window gets instead of this machine's sign-ins: files that are not there, no keys.
    $none = "${drive}:\no-account"
    $noAccount = @{
        AWS_CONFIG_FILE = "$none\aws-config"; AWS_SHARED_CREDENTIALS_FILE = "$none\aws-credentials"; AWS_PROFILE = $null; AWS_DEFAULT_PROFILE = $null
        AWS_ACCESS_KEY_ID = $null; AWS_SECRET_ACCESS_KEY = $null; AWS_SESSION_TOKEN = $null
        GH_CONFIG_DIR = "$none\gh"; GH_TOKEN = $null; GITHUB_TOKEN = $null
        KUBECONFIG = "$none\kube"; DOCKER_HOST = 'npipe:////./pipe/no-docker-in-the-video'; DOCKER_CONFIG = "$none\docker"
        AZURE_CONFIG_DIR = "$none\azure"; CLOUDSDK_CONFIG = "$none\gcloud"; GOOGLE_APPLICATION_CREDENTIALS = $null
    }

    $script:frame = 0
    # A picture after every $chunk characters typed (a long statement in fewer pictures).
    function Typed([string]$shot, [string]$text, [int]$every = 60, [int]$chunk = 1) {
        $parts = for ($at = 0; $at -lt $text.Length; $at += $chunk) { $text.Substring($at, [math]::Min($chunk, $text.Length - $at)) }
        ($parts | ForEach-Object { $script:frame++; "$_{WAIT:$every}{SHOT:$shot-$('{0:d4}' -f $script:frame)}" }) -join ''
    }
    function Shots([string]$shot, [int]$count, [int]$every = 83) {
        (1..$count | ForEach-Object { $script:frame++; "{WAIT:$every}{SHOT:$shot-$('{0:d4}' -f $script:frame)}" }) -join ''
    }
    function Wanted([string]$shot) { -not $Only -or $Only -contains $shot }
    function Theme([string]$name) { "[theme]`nname = `"$name`"`n" }

    # Runs UnifyTerm with these settings and keys in the shot's own data directory (kept for the run:
    # a seed before it stays); the pictures of each shot named in $shots become its video.
    function Invoke-Window([string]$shot, [string]$toml, [string]$keys, [hashtable]$data = @{}, [string]$program = $Exe) {
        foreach ($mine in @($HOME, $root) | Where-Object { $_ }) {
            foreach ($written in $mine, ($mine -replace '\\', '\\'), ($mine -replace '\\', '/')) {
                if ($toml.IndexOf($written, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "story: the settings of $shot name a path of this machine ($written)" }
            }
        }
        $dir = Join-Path $work "data-$shot"; New-Item -ItemType Directory -Force $dir | Out-Null
        foreach ($file in $data.Keys) { [IO.File]::WriteAllText((Join-Path $dir $file), $data[$file]) }
        if (-not $toml.Contains('[updates]')) { $toml += "`n[updates]`ncheck = false`n" }
        if (-not $toml.Contains('[language]')) { $toml += "`n[language]`nshown = `"en`"`n" }
        $config = "${drive}:\settings.toml"
        [IO.File]::WriteAllText($config, $big + $toml + $secrets)
        $env:UNIFYTERM_DATA_DIR = $dir
        # Whatever the window starts (ut, a mail program, ut mcp) reads this shot's settings, never the user's.
        $env:UNIFYTERM_CONFIG = $config
        $noColor = $env:NO_COLOR; Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
        # No account of this machine reaches the window: a plugin left on its own settings (one installed
        # in the video) finds no AWS, GitHub, Kubernetes, Docker or cloud sign-in.
        $kept = @{}
        foreach ($name in $noAccount.Keys) { $kept[$name] = [Environment]::GetEnvironmentVariable($name); [Environment]::SetEnvironmentVariable($name, $noAccount[$name]) }
        Push-Location "${drive}:\"
        try { & pwsh -NoProfile -File (Join-Path $root 'tools/shot.ps1') -Exe $program -Out (Join-Path $work "$shot-end.png") -Type ($size + $quiet + $keys) -Wait 5 -After 0.5 -App:" --config `"$config`"" | Out-Null }
        finally {
            Pop-Location; Remove-Item Env:UNIFYTERM_DATA_DIR, Env:UNIFYTERM_CONFIG -ErrorAction SilentlyContinue
            if ($null -ne $noColor) { $env:NO_COLOR = $noColor }
            foreach ($name in $kept.Keys) { [Environment]::SetEnvironmentVariable($name, $kept[$name]) }
        }
        $dir
    }
    function Record([string]$shot, [string]$toml, [string]$keys, [hashtable]$data = @{}, [string[]]$also = @(), [string]$program = $Exe) {
        Invoke-Window $shot $toml $keys $data $program | Out-Null
        foreach ($each in @($shot) + $also) { Save-Shot $each }
    }
    # Commands run in the shot's data directory before it, then moved back in time by $days: the history
    # the shot finds is of days before (the list says when).
    function Add-History([string]$shot, [string[]]$commands, [double]$days) {
        $keys = ($commands | ForEach-Object { "$_{ENTER}{WAIT:1500}" }) -join ''
        $dir = Invoke-Window "$shot" '' $keys
        $back = [long]($days * 86400000)
        sqlite3 (Join-Path $dir 'history.db') "UPDATE runs SET at = at - $back; UPDATE commands SET last_at = last_at - $back;"
        if ($LASTEXITCODE -ne 0) { throw "story: the history of $shot was not moved back" }
        Get-ChildItem $work -Filter "$shot-*.png" | Remove-Item
    }
    # The shot's pictures as a video: the window's content (its frame cut off), 1280 by 720, 12 a second.
    function Save-Shot([string]$shot) {
        $frames = @(Get-ChildItem $work -Filter "$shot-0*.png" | Sort-Object Name)
        if (-not $frames) { throw "story: no pictures for $shot" }
        $list = Join-Path $work "$shot.txt"
        $lines = foreach ($f in $frames) { "file '$($f.FullName -replace '\\', '/')'"; "duration $([math]::Round(1 / $fps, 4))" }
        $lines += "file '$($frames[-1].FullName -replace '\\', '/')'"
        [IO.File]::WriteAllLines($list, $lines)
        $clip = Join-Path $Out "$shot.mp4"
        # A shot whose last picture is of the whole screen (F11) has no window frame to cut off: each
        # picture is cut the way its own size says (a frame of 8 a side and a title of 31, or none).
        Add-Type -AssemblyName System.Drawing
        $wide = { param($file) $image = [Drawing.Image]::FromFile($file); try { $image.Width } finally { $image.Dispose() } }
        $crop = if ((& $wide $frames[0].FullName) -gt 1400) { 'null' } else { 'crop=iw-16:ih-39:8:31' }
        ffmpeg -v error -y -f concat -safe 0 -i $list -vf "$crop,scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2:color=0x11131c,fps=$fps,format=yuv420p" -r $fps $clip
        "$shot $($frames.Count) pictures -> $clip"
    }

    # The laptop's settings after the morning (stories 2 and 3): the clay theme, UnifyTerm's prompt.
    $laptop = (Theme 'clay') + "[prompt]`nenabled = true`nshine = `"once`"`n"
    $office = Theme 'paper-dark'
    # A repository of the order service, for the prompt's branch and story 31's commit (its own name and
    # address: no commit carries this machine's).
    function New-Repo([string]$dir) {
        New-Item -ItemType Directory -Force $dir | Out-Null
        git -C $dir init -q -b main
        git -C $dir config user.name 'Zhang San'; git -C $dir config user.email 'zhangsan@example.com'; git -C $dir config core.autocrlf false
        [IO.File]::WriteAllText("$dir\README.md", "# order-api`n`nThe shop's order service.`n")
        git -C $dir add -A; git -C $dir commit -q -m 'order-api 3.2'
    }

    # 1. Opened from the Start menu: the user's own commands are there.
    if (Wanted 's01') {
        $script:frame = 0
        $keys = (Shots 's01' 8) + (Typed 's01' 'git --version') + '{ENTER}' + (Shots 's01' 14) + (Typed 's01' 'scoop --version') + '{ENTER}' + (Shots 's01' 30) +
            (Typed 's01' 'ut --version') + '{ENTER}' + (Shots 's01' 24)
        Record 's01' (Theme 'paper-dark') $keys
    }

    # 2. ut theme lists the themes; ut theme clay turns every window light.
    if (Wanted 's02') {
        $script:frame = 0
        $keys = (Shots 's02' 6) + (Typed 's02' 'ut theme') + '{ENTER}' + (Shots 's02' 30) + (Typed 's02' 'ut theme clay') + '{ENTER}' + (Shots 's02' 36)
        Record 's02' (Theme 'paper-dark') $keys
    }

    # 3. ut setting, shown in Chinese: the prompt found and turned on, its light once; a new tab shows it.
    # In Chinese for the Chinese film (its words say the settings are in Chinese), in English for the other.
    foreach ($one in @(@{ shot = 's03'; shown = 'zh'; search = '提示符' }, @{ shot = 's03-en'; shown = 'en'; search = 'prompt' })) {
        if (-not (Wanted $one.shot)) { continue }
        $script:frame = 0
        $k = $one.shot
        New-Repo "${drive}:\order-api"
        $keys = 'cd order-api{ENTER}cls{ENTER}{WAIT:800}' + (Shots $k 4) + (Typed $k 'ut setting') + '{ENTER}' + (Shots $k 14) + '/' + (Shots $k 3) +
            (Typed $k $one.search 200) + (Shots $k 12) + '{ENTER}' + (Shots $k 6) + '{ENTER}' + (Shots $k 16) + '{KEY:Q}' + (Shots $k 4) +
            '{KEY:CTRL+SHIFT+T}' + (Shots $k 12) + (Typed $k 'cd order-api') + '{ENTER}' + (Shots $k 14) + (Typed $k 'git log --oneline -1') + '{ENTER}' + (Shots $k 30)
        try { Record $k ((Theme 'clay') + "[language]`nshown = `"$($one.shown)`"`n") $keys } finally { Remove-Item "${drive}:\order-api" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 7. A command written on a Mac, pasted into PowerShell: grep, sort and head are UnifyTerm's.
    if (Wanted 's07') {
        $script:frame = 0
        $config = "${drive}:\config"; New-Item -ItemType Directory -Force $config | Out-Null
        [IO.File]::WriteAllText("$config\order-api.yaml", "pool:`n  max: 5`n  timeout: 3s`nupstream:`n  timeout: 3s`n  retries: 2`n")
        [IO.File]::WriteAllText("$config\report-api.yaml", "pool:`n  max: 20`nupstream:`n  timeout: 10s`n")
        [IO.File]::WriteAllText("$config\gateway.yaml", "routes:`n  - /orders`n  - /reports`nread_timeout: 30s`n")
        $keys = (Shots 's07' 6) + (Typed 's07' 'grep -rn "timeout" config/ | sort | head' 45) + '{ENTER}' + (Shots 's07' 40)
        try { Record 's07' $office $keys } finally { Remove-Item $config -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 8 and 9. The history as you type (last week's log command, chosen and changed); then a typo fixed
    # with no model (docker was run a moment before: the closest name).
    if (Wanted 's08') {
        $script:frame = 0
        Add-History 's08' @('docker ps', 'docker logs order-api --since 2h --tail 20', 'docker compose -f dev.yml up order-api') 6
        $keys = (Shots 's08' 6) + (Typed 's08' 'docker logs' 90) + (Shots 's08' 14) + '{KEY:CTRL+N}' + (Shots 's08' 10) + '{TAB}' + (Shots 's08' 8) +
            '{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}{LEFT}' + (Shots 's08' 3) + '{BACKSPACE}{BACKSPACE}' + (Typed 's08' '8h' 150) + (Shots 's08' 6) + '{ENTER}' + (Shots 's08' 30) +
            'cls{ENTER}{WAIT:600}' + (Shots 's09' 4) + (Typed 's09' 'dokcer logs order-api --since 8h' 55) + '{ENTER}' + (Shots 's09' 30) + '{ENTER}' + (Shots 's09' 24)
        Record 's08' $office $keys @{} @('s09')
    }

    # 10 and 11. A sentence becomes a command (a model on this machine: tools/fake-model.ps1 gives the
    # answer a model gave this sentence), then the command explained part by part, then run.
    if (Wanted 's10') {
        $script:frame = 0
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $command = "docker logs order-api --since 8h 2>&1 | grep ERROR | sed -E 's/.*ERROR.//' | sort | uniq -c | sort -rn | head -10"
        $asked = Join-Path $work 'asked.json'
        [IO.File]::WriteAllText($asked, (@{ 'the 10 most common errors in this log' = @{ command = $command; note = 'Counts each kind of ERROR line in the last 8 hours, most first.' } } | ConvertTo-Json -Depth 4))
        $meanings = Join-Path $work 'meanings.json'
        [IO.File]::WriteAllText($meanings, ([ordered]@{
                    'docker' = 'Docker''s command line'; 'logs' = 'print a container''s log'; 'order-api' = 'the container: the order service'
                    '--since' = 'only lines from the last...'; '8h' = '...8 hours'; '2>&1' = 'errors into the same stream, so grep sees them'
                    '|' = 'the output of the left goes to the right'; 'grep' = 'keep the lines that have...'; 'ERROR' = '...ERROR in them'
                    'sed' = 'edit each line'; '-E' = 'extended regular expressions'; "'s/.*ERROR.//'" = 'cut everything up to ERROR and the space after it: the error itself'
                    'sort' = 'sort the lines, so equal ones are together'; 'uniq' = 'merge equal lines that follow each other'; '-c' = 'with how many there were'
                    '-rn' = 'by number, largest first'; 'head' = 'only the first...'; '-10' = '...10 lines'
                } | ConvertTo-Json))
        $model = Start-Process pwsh -ArgumentList "-NoProfile -File `"$root\tools\fake-model.ps1`" -Port $port -Log `"$(Join-Path $work 'model.jsonl')`" -DelaySeconds 1 -Asked `"$asked`" -Meanings `"$meanings`"" -PassThru -WindowStyle Hidden
        Start-Sleep 2
        try {
            $env:UNIFYTERM_STORY_KEY = 'story'
            $ai = $office + "[history]`ncandidates = false`n[ai]`nprovider = `"anthropic`"`nmodel = `"claude-sonnet-5-5`"`nbase_url = `"http://localhost:$port`"`napi_key_env = `"UNIFYTERM_STORY_KEY`"`nsuggest = false`n"
            $keys = (Shots 's10' 6) + (Typed 's10' '# the 10 most common errors in this log' 55) + (Shots 's10' 4) + '{ENTER}' + (Shots 's10' 36) +
                (Shots 's11' 6) + '{KEY:CTRL+SHIFT+E}' + (Shots 's11' 50 120) + '{ESC}' + (Shots 's11' 4) + '{ENTER}' + (Shots 's11' 30)
            Record 's10' $ai $keys @{ 'ai-consent' = "Anthropic claude-sonnet-5-5 http://localhost:$port" } @('s11')
        } finally { Stop-Process -Id $model.Id -Force -ErrorAction SilentlyContinue; Remove-Item Env:UNIFYTERM_STORY_KEY -ErrorAction SilentlyContinue }
    }

    # 16. The commands in every shell: the setting that does it, found in ut setting.
    if (Wanted 's16') {
        $script:frame = 0
        $keys = (Shots 's16' 4) + (Typed 's16' 'ut setting') + '{ENTER}' + (Shots 's16' 10) + '/' + (Typed 's16' 'everywhere' 90) + (Shots 's16' 8) + '{ENTER}' + (Shots 's16' 4) + '{KEY:J}' + (Shots 's16' 40) + '{KEY:Q}' + (Shots 's16' 4)
        Record 's16' $office $keys
    }

    # 17. The history an agent searches through ut mcp, searched here by hand: last week's command, how it ended.
    if (Wanted 's17') {
        $script:frame = 0
        Add-History 's17' @('docker ps', 'docker compose -f dev.yml up order-api', 'docker logs order-api --since 2h --tail 20') 6
        $keys = (Shots 's17' 6) + (Typed 's17' 'ut history search docker --long') + '{ENTER}' + (Shots 's17' 48)
        Record 's17' $office $keys
    }

    # The made-up mailbox of the story (tools: crates/mail/examples/mailbox_from_files, on 127.0.0.1 with no
    # TLS): mail files written into a folder, at the story's times of today.
    $mailbox = Join-Path (Split-Path $Exe) 'examples\mailbox_from_files.exe'
    function New-Mail([string]$dir, [string]$file, [string]$from, [string]$subject, [string]$at, [string]$text, [string]$id, [string]$answers = '', [string]$html = '', [string]$to = 'Zhang San <zhangsan@example.com>') {
        $day, $clock = if ($at.Contains('/')) { $at -split '/' } else { '0', $at }
        $when = [DateTime]::Parse("$((Get-Date).AddDays([int]$day).ToString('yyyy-MM-dd')) $clock").ToString('ddd, dd MMM yyyy HH:mm:ss zzz', [Globalization.CultureInfo]::InvariantCulture).Remove(29, 1)
        $head = "Message-ID: <$id>`r`nFrom: $from`r`nTo: $to`r`nSubject: $subject`r`nDate: $when`r`nMIME-Version: 1.0`r`n"
        if ($answers) { $chain = @($answers -split ' '); $head += "In-Reply-To: <$($chain[-1])>`r`nReferences: $(($chain | ForEach-Object { "<$_>" }) -join ' ')`r`n" }
        $body = if ($html) {
            "Content-Type: multipart/alternative; boundary=`"b1`"`r`n`r`n--b1`r`nContent-Type: text/plain; charset=utf-8`r`n`r`n$text`r`n--b1`r`nContent-Type: text/html; charset=utf-8`r`n`r`n$html`r`n--b1--`r`n"
        } else { "Content-Type: text/plain; charset=utf-8`r`n`r`n$($text -replace "`n", "`r`n")`r`n" }
        New-Item -ItemType Directory -Force $dir | Out-Null
        [IO.File]::WriteAllText((Join-Path $dir $file), $head + $body)
    }
    $wang = 'Wang Lei <wanglei@example.com>'
    $customer = 'Li Na (Acme Retail) <lina@acme-retail.example>'
    $me = 'Zhang San <zhangsan@example.com>'
    function New-Morning([string]$dir) {
        New-Mail $dir 'seen-01.eml' 'Chen Yu <chenyu@example.com>' 'Release notes for 3.2' '-1/18:40' "The notes for 3.2 are in the wiki. Shout if anything is missing.`n`nChen Yu" 'notes-32@example.com'
        New-Mail $dir 'a-02.eml' 'CloudShop Deals <deals@shop-news.example>' 'Winter sale: 30% off everything' '06:30' 'Winter sale: 30% off everything until Sunday.' 'deals-1216@shop-news.example' '' `
            '<html><body><h2>Winter sale</h2><p>30% off everything until Sunday.</p><p><a href="https://shop-news.example/sale">Shop now</a></p><img src="http://track.shop-news.example/open.gif?u=8812" width="1" height="1"></body></html>'
        New-Mail $dir 'a-03.eml' $wang 'order-api latency alert since 2:10' '07:02' "The order service has had p99 latency alerts since 2:10 and they are still on.`n`nLet's go over it at 10 in Room 3.`n`nWang Lei" 'alert-0210@example.com'
    }
    $customerText = "Hello Zhang San,`n`nSince this morning many of our orders fail at checkout, or take very long. What happened, and when will it be fixed?`n`nLi Na`nAcme Retail"
    $draft = "Hello Li Na,`n`nSorry for the trouble this morning. A change to our order service at 2:10 made checkouts slow; we have found it and the fix is being tested now. I will write again once it is out today.`n`nZhang San"
    # The mailbox's settings: its servers on this machine, the password printed by a command (no secret kept).
    function Get-MailSettings([string]$dir, [string]$more = '') {
        $ports = (Get-Content (Join-Path $dir 'ports.txt')) -split ' '
        "[mail]`naddress = `"zhangsan@example.com`"`nimap = `"127.0.0.1:$($ports[0])`"`nsmtp = `"127.0.0.1:$($ports[1])`"`npassword_command = [`"cmd`", `"/c`", `"echo s3cret`"]`n$more"
    }
    function Start-Mailbox([string]$dir, [int]$slow = 0) {
        $server = Start-Process $mailbox -ArgumentList "`"$dir`" zhangsan@example.com s3cret $(if ($slow) { $slow })" -PassThru -WindowStyle Hidden
        for ($i = 0; $i -lt 50 -and -not (Test-Path (Join-Path $dir 'ports.txt')); $i++) { Start-Sleep -Milliseconds 100 }
        $server
    }

    # 4 and 5. The work mailbox added on the laptop by the form (servers by hand: the demo's on this machine),
    # each step ticked; then the mail as conversations, a newsletter's tracking image marked and not loaded.
    if (Wanted 's04') {
        $script:frame = 0
        $dir = "${drive}:\mail-demo"; New-Morning $dir
        # The servers' first answers late as across the internet, so the test's ticks come one by one.
        $server = Start-Mailbox $dir 600
        try {
            $ports = (Get-Content (Join-Path $dir 'ports.txt')) -split ' '
            $keys = (Shots 's04' 6) + '{KEY:CTRL+ALT+SHIFT+M}' + (Shots 's04' 8) + (Typed 's04' 'zhangsan@example.com' 140) + (Shots 's04' 14) + '{TAB}' + (Typed 's04' "127.0.0.1:$($ports[0])" 50) + '{TAB}' +
                (Typed 's04' "127.0.0.1:$($ports[1])" 50) + '{TAB}{TAB}' + (Typed 's04' 's3cret' 80) + (Shots 's04' 8) + '{ENTER}' + (Shots 's04' 40 100) + '{KEY:CTRL+SHIFT+M}' + (Shots 's04' 6) +
                (Shots 's05' 4) + '{KEY:CTRL+SHIFT+M}' + (Shots 's05' 14) + '{KEY:J}' + (Shots 's05' 6) + '{ENTER}' + (Shots 's05' 28) + '{ESC}' + (Shots 's05' 4) + '{KEY:J}' + (Shots 's05' 4) + '{ENTER}' + (Shots 's05' 34)
            Record 's04' $laptop $keys @{} @('s05')
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 18 and 19. The customer's mail comes; mail.on_new hands each new mail to a stand-in for the second agent,
    # which reads it and keeps a draft through ut mcp (mail_thread, mail_draft: the agents' own tools). Then
    # the draft opened, a line changed, sent after the question.
    if (Wanted 's18') {
        $script:frame = 0
        $dir = "${drive}:\mail-demo"; New-Morning $dir
        Get-ChildItem $dir -Filter 'a-*.eml' | Rename-Item -NewName { $_.Name -replace '^a-', 'seen-' }
        New-Mail (Join-Path $dir 'later') 'b-04.eml' $customer 'Orders failing this morning?' '11:05' $customerText 'acme-1216@acme-retail.example'
        $agent = Join-Path $hidden 'agent.ps1'
        [IO.File]::WriteAllText($agent, @"
# A stand-in for the second agent: for the customer's mail, the thread read and a draft kept through ut mcp.
param([string]`$Thread, [string]`$Subject)
if (`$Subject -notlike '*Orders failing*') { exit 0 }
`$calls = @(
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"stand-in","version":"1"}}}',
    '{"jsonrpc":"2.0","method":"notifications/initialized"}',
    ('{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"mail_thread","arguments":{"thread":' + `$Thread + '}}}'),
    ('{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"mail_draft","arguments":{"thread":' + `$Thread + ',"by":"claude","text":' + (ConvertTo-Json '$($draft -replace "'", "''")') + '}}}')
)
Start-Sleep -Seconds 3
`$calls | & '${drive}:\.promo\ut.exe' mcp | Out-Null
"@)
        $server = Start-Mailbox $dir
        try {
            $toml = $office + (Get-MailSettings $dir "on_new = [`"pwsh`", `"-NoProfile`", `"-File`", `"${drive}:\\.promo\\agent.ps1`", `"{thread}`", `"{subject}`"]`n")
            # The customer's mail comes some seconds after the mailbox is open.
            $later = Start-Job { param($from, $to) Start-Sleep -Seconds 22; Move-Item (Join-Path $from 'b-04.eml') $to } -ArgumentList (Join-Path $dir 'later'), (Join-Path $dir 'incoming')
            New-Item -ItemType Directory -Force (Join-Path $dir 'incoming') | Out-Null
            $keys = '{WAIT:1000}{KEY:CTRL+SHIFT+M}' + (Shots 's18' 90 150) + '{KEY:G}' + (Shots 's18' 3) + '{ENTER}' + (Shots 's18' 30 150) +
                (Shots 's19' 10) + '{KEY:SHIFT+E}' + (Shots 's19' 10) + '{KEY:CTRL+END}{ENTER}{ENTER}' + (Typed 's19' 'P.S. Sorry again for the trouble this morning.' 45) + (Shots 's19' 10) +
                '{KEY:CTRL+ENTER}' + (Shots 's19' 16) + '{KEY:Y}' + (Shots 's19' 30)
            Record 's18' $toml $keys @{} @('s19')
            Remove-Job $later -Force -ErrorAction SilentlyContinue
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 35. The laptop at night: the customer's answer to the mail sent in the afternoon.
    if (Wanted 's35') {
        $script:frame = 0
        $dir = "${drive}:\mail-demo"; New-Morning $dir
        Get-ChildItem $dir -Filter 'a-*.eml' | Rename-Item -NewName { $_.Name -replace '^a-', 'seen-' }
        New-Mail $dir 'seen-04.eml' $customer 'Orders failing this morning?' '11:05' $customerText 'acme-1216@acme-retail.example'
        New-Mail $dir 'sent-05.eml' $me 'Re: Orders failing this morning?' '13:20' ($draft + "`n`nP.S. Sorry again for the trouble this morning.") 'reply-1216@example.com' 'acme-1216@acme-retail.example' '' $customer
        New-Mail $dir 'b-06.eml' $customer 'Re: Orders failing this morning?' '19:12' "Got it, thanks. Checkouts look fine again on our side.`n`nLi Na" 'acme-1216b@acme-retail.example' 'acme-1216@acme-retail.example reply-1216@example.com'
        $server = Start-Mailbox $dir
        try {
            $keys = '{WAIT:1500}' + (Shots 's35' 4) + '{KEY:CTRL+SHIFT+M}' + (Shots 's35' 20) + '{ENTER}' + (Shots 's35' 40)
            Record 's35' ($laptop + (Get-MailSettings $dir)) $keys
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 36. Good night: the prompt's light crosses once more.
    if (Wanted 's36') {
        $script:frame = 0
        $keys = (Shots 's36' 6) + '{ENTER}' + (Shots 's36' 24) + '{ENTER}' + (Shots 's36' 24)
        Record 's36' $laptop $keys
    }

    # 15. The agents' sidebar (made-up agents: ut cat of a fixture, the way the tests show it), then its key
    # changed with ut setting and used at once.
    if (Wanted 's15') {
        $script:frame = 0
        $fixture = Join-Path $hidden 'agents.json'
        $agents = @(
            [ordered]@{ pane = '%3'; target = 'work:1.0'; agent = 'claude'; pid = 4242; model = 'claude-opus-5-5'; cost = 2.84; cost_partial = $false; tokens = [ordered]@{ input = 120; cache_read = 2400; cache_write = 300; output = 520; total = 3340 }; context = 380000; context_pct = 38; cpu = 9.6; mem = 512MB; tools = 24; turns = 31; transcripts = 1; limits = $null },
            [ordered]@{ pane = '%4'; target = 'work:2.0'; agent = 'claude'; pid = 4343; model = 'claude-sonnet-5-5'; cost = 0.42; cost_partial = $false; tokens = [ordered]@{ input = 40; cache_read = 600; cache_write = 90; output = 110; total = 840 }; context = 64000; context_pct = 6; cpu = 1.2; mem = 288MB; tools = 6; turns = 4; transcripts = 1; limits = $null }
        )
        [IO.File]::WriteAllText($fixture, (ConvertTo-Json @($agents) -Depth 5))
        $toml = $office + "[agents]`nsidebar = false`ncommand = ['${drive}:/.promo/ut.exe', 'cat', '${drive}:/.promo/agents.json']`n"
        $keys = (Shots 's15' 6) + '{KEY:CTRL+SHIFT+J}' + (Shots 's15' 36) + '{KEY:CTRL+SHIFT+J}' + (Shots 's15' 4) + (Typed 's15' 'ut setting set keys.agents ctrl-alt-a') + '{ENTER}' + (Shots 's15' 16) +
            '{KEY:CTRL+ALT+A}' + (Shots 's15' 30)
        Record 's15' $toml $keys
    }

    # 24. The agent's files of the afternoon: a chart drawn in the tab, a report laid out.
    if (Wanted 's24') {
        $script:frame = 0
        python (Join-Path $PSScriptRoot 'story-files.py') "${drive}:\incident"
        if ($LASTEXITCODE -ne 0) { throw 'story: the incident files were not made' }
        $keys = (Typed 's24' 'cd incident') + '{ENTER}' + (Shots 's24' 4) + (Typed 's24' 'ut view latency.png') + '{ENTER}' + (Shots 's24' 40) + 'cls{ENTER}{WAIT:500}' +
            (Typed 's24' 'ut md report.md') + '{ENTER}' + (Shots 's24' 44)
        try { Record 's24' $office $keys } finally { Remove-Item "${drive}:\incident" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 30 and 31. The postmortem read back with the tabs' row hidden and the book theme; then committed: git comit
    # fixed from git's command list (OpenCLI), added with ut program add before.
    if (Wanted 's30') {
        $script:frame = 0
        New-Repo "${drive}:\order-api"
        [IO.File]::WriteAllText("${drive}:\order-api\postmortem.md", @'
# Postmortem: order delays

**When** 2:10 to 15:20 · **Impact** checkout slow or failing for 13 hours

## Timeline

- **2:10** The nightly deploy ships PR #812: the connection pool goes from 50 to 5.
- **8:20** The alert is seen; the log shows upstream timeouts after 3 s.
- **14:30** PR #815 is checked on staging: connections back to about 50.
- **15:20** PR #815 merged and deployed; p99 back to 180 ms.

## What we change

1. A test fails when the pool is set below 20.
2. Config changes go out in the day, not with the nightly deploy.
'@)
        $verbs = 'add', 'commit', 'status', 'log', 'diff', 'push', 'pull', 'fetch', 'merge', 'rebase', 'switch', 'checkout', 'branch', 'restore', 'reset', 'stash', 'show', 'tag', 'clone', 'init'
        $git = [ordered]@{ opencli = '0.1'; info = [ordered]@{ title = 'git'; summary = 'the stupid content tracker' }; command = [ordered]@{ name = 'git'; description = 'the stupid content tracker'; commands = @($verbs | ForEach-Object { [ordered]@{ name = $_ } }) } }
        [IO.File]::WriteAllText((Join-Path $work 'git.json'), (ConvertTo-Json $git -Depth 6))
        $dir = Join-Path $work 'data-s30'; New-Item -ItemType Directory -Force $dir | Out-Null
        $env:UNIFYTERM_DATA_DIR = $dir
        try { & (Join-Path (Split-Path $Exe) 'ut.exe') program add (Join-Path $work 'git.json') | Out-Null } finally { Remove-Item Env:UNIFYTERM_DATA_DIR }
        $keys = 'cd order-api{ENTER}cls{ENTER}{WAIT:800}' + (Shots 's30' 6) + '{KEY:CTRL+SHIFT+B}' + (Shots 's30' 6) + (Typed 's30' 'ut md postmortem.md --theme book') + '{ENTER}' + (Shots 's30' 50) +
            '{KEY:CTRL+SHIFT+B}{WAIT:800}cls{ENTER}{WAIT:600}' + (Shots 's31' 4) + (Typed 's31' 'git add postmortem.md') + '{ENTER}' + (Shots 's31' 6) +
            (Typed 's31' 'git comit -m "docs: postmortem of the order delays"' 45) + '{ENTER}' + (Shots 's31' 30) + '{ENTER}' + (Shots 's31' 10) + '{ENTER}' + (Shots 's31' 24)
        try { Record 's30' $office $keys @{} @('s31') } finally { Remove-Item "${drive}:\order-api" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # The plugins of ut-plugins (a clone built with cargo build --release --workspace --bins --examples, in
    # STORY_PLUGINS or %TEMP%\ut-plugins-story) and their tests' pretend programs, on the demo drive: the
    # settings name no path of this machine. Each scene's plugin is shown over made-up data.
    $pluginRepo = if ($env:STORY_PLUGINS) { $env:STORY_PLUGINS } else { Join-Path ([IO.Path]::GetTempPath()) 'ut-plugins-story' }
    $plugins = "${drive}:\plugins"
    function Install-Plugins {
        if (Test-Path $plugins) { return }
        if (-not (Test-Path (Join-Path $pluginRepo 'target\release\unifyterm-docker.exe'))) { throw "story: no ut-plugins build at $pluginRepo" }
        New-Item -ItemType Directory -Force $plugins | Out-Null
        Get-ChildItem (Join-Path $pluginRepo 'target\release') -Filter 'unifyterm-*.exe' | Copy-Item -Destination $plugins
        Get-ChildItem (Join-Path $pluginRepo 'target\release\examples') -Filter 'fake_*.exe' | Where-Object Name -NotMatch '-' | Copy-Item -Destination $plugins
    }
    function Plugin([string]$name, [string]$settings = '') {
        "[plugins.$name]`ncommand = [`"${drive}:\\plugins\\unifyterm-$name.exe`"]`nbackground = true`npinned = true`n[plugins.$name.settings]`nlocale = `"en`"`n$settings"
    }
    # The scene's one plugin opened from the plugins' page.
    $open = '{WAIT:2500}{KEY:CTRL+SHIFT+P}{WAIT:1500}{ENTER}'
    # A folder served on 127.0.0.1 for a while (calendars, feeds): no scene asks the network for them.
    function Start-Serving([string]$dir, [int]$seconds = 300) {
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $server = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\serve.ps1`" -Dir `"$dir`" -Port $port -Seconds $seconds" -PassThru -WindowStyle Hidden
        Start-Sleep -Seconds 2
        @{ port = $port; process = $server }
    }
    # A call an agent makes through ut mcp (as claude-code) some seconds into the shot, to the window of the shot.
    function Start-AgentCall([string]$shot, [int]$after, [string]$tool, [string]$arguments) {
        $calls = @(
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"claude-code","version":"2"}}}',
            '{"jsonrpc":"2.0","method":"notifications/initialized"}',
            "{`"jsonrpc`":`"2.0`",`"id`":2,`"method`":`"tools/call`",`"params`":{`"name`":`"$tool`",`"arguments`":$arguments}}"
        )
        Start-Job {
            param($after, $calls, $ut, $config, $data)
            Start-Sleep -Seconds $after
            $env:UNIFYTERM_CONFIG = $config; $env:UNIFYTERM_DATA_DIR = $data
            $calls | & $ut mcp
        } -ArgumentList $after, $calls, "${drive}:\.promo\ut.exe", "${drive}:\settings.toml", (Join-Path $work "data-$shot")
    }

    # 6. The office's calendars of this week: the review at 10 in Room 3 today, then the week.
    if (Wanted 's06') {
        $script:frame = 0
        Install-Plugins
        $served = "${drive}:\ics-demo"; New-Item -ItemType Directory -Force $served | Out-Null
        $monday = (Get-Date).Date.AddDays(-(([int](Get-Date).DayOfWeek + 6) % 7))
        $today = ((Get-Date).Date - $monday).Days
        function Get-Calendar([string]$name, [object[]]$events) {
            $lines = @('BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//UnifyTerm story//EN', "X-WR-CALNAME:$name")
            $n = 0
            foreach ($event in $events) {
                $n++
                $start = $monday.AddDays($event[0]).AddHours($event[1]); $end = $start.AddMinutes($event[2])
                $lines += 'BEGIN:VEVENT', "UID:$name-$n@story.invalid", "DTSTAMP:$($monday.ToString('yyyyMMdd'))T000000Z",
                    "DTSTART:$($start.ToString('yyyyMMddTHHmmss'))", "DTEND:$($end.ToString('yyyyMMddTHHmmss'))", "SUMMARY:$($event[3])"
                if ($event.Count -gt 4) { $lines += "LOCATION:$($event[4])" }
                $lines += 'END:VEVENT'
            }
            ($lines + 'END:VCALENDAR') -join "`r`n"
        }
        $team = [Collections.Generic.List[object[]]]::new()
        foreach ($day in 0..4) { $team.Add(@($day, 9.5, 15, 'Standup', 'Room 4')) }
        $team.Add(@($today, 10, 45, 'Review: order-api latency', 'Room 3'))
        $team.Add(@(1, 14, 60, 'Release review', 'Room 2'))
        $team.Add(@(3, 16, 45, 'Retro'))
        $own = [Collections.Generic.List[object[]]]::new()
        $own.Add(@($today, 12, 45, 'Lunch', 'Noodle bar'))
        $own.Add(@(4, 18, 60, 'Climbing'))
        [IO.File]::WriteAllText("$served\team.ics", (Get-Calendar 'Team' $team))
        [IO.File]::WriteAllText("$served\me.ics", (Get-Calendar 'Me' $own))
        $server = Start-Serving $served
        try {
            $calendars = "calendars = [`n  { name = `"Team`", url = `"http://127.0.0.1:$($server.port)/team.ics`", color = `"blue`" },`n  { name = `"Me`", url = `"http://127.0.0.1:$($server.port)/me.ics`", color = `"green`" },`n]`n"
            $keys = $open + (Shots 's06' 12 120) + '{KEY:N}' + (Shots 's06' 18 120) + '{KEY:W}' + (Shots 's06' 30 120)
            Record 's06' ($office + (Plugin 'ics' $calendars)) $keys
        } finally { Stop-Process -Id $server.process.Id -Force -ErrorAction SilentlyContinue; Remove-Item $served -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 26. The staging database through the tunnel (a made-up SQLite file of its connections): the order
    # service has about fifty again, none waiting; a delete run read-only is refused by the database.
    if (Wanted 's26') {
        $script:frame = 0
        Install-Plugins
        $db = "${drive}:\staging-orders.db"
        $rows = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 62) " +
            "INSERT INTO connections (pid, service, state, since) SELECT 4100 + i, CASE WHEN i <= 50 THEN 'order-api' ELSE 'report-api' END, " +
            "CASE WHEN i % 4 = 0 THEN 'active' ELSE 'idle' END, time('14:31:00', '-' || (i * 7) || ' seconds') FROM n;"
        sqlite3 $db "CREATE TABLE connections (pid INTEGER PRIMARY KEY, service TEXT NOT NULL, state TEXT NOT NULL, since TEXT NOT NULL); $rows"
        if ($LASTEXITCODE -ne 0) { throw 'story: the staging database was not made' }
        $toml = $office + (Plugin 'db' "[[plugins.db.settings.connections]]`nname = `"staging-orders`"`nengine = `"sqlite`"`naddress = `"${drive}:\\staging-orders.db`"`n")
        $keys = $open + (Shots 's26' 8) + '{KEY:R}' + (Shots 's26' 6) + '{TAB}{ENTER}' + (Typed 's26' "select service, count(*) as connections, sum(state = 'waiting') as waiting from connections group by service" 40 4) +
            '{ESC}{KEY:CTRL+ENTER}' + (Shots 's26' 30) + '{KEY:R}' + (Shots 's26' 4) + '{TAB}{ENTER}' + (Typed 's26' "delete from connections where service = 'order-api'" 40 3) + '{ESC}{KEY:CTRL+ENTER}' + (Shots 's26' 36)
        try { Record 's26' $toml $keys } finally { Remove-Item $db -ErrorAction SilentlyContinue }
    }

    # 32. The feeds while CI runs: an agent proposes the payment gateway's status feed (rss_propose through
    # ut mcp); y opens the add form filled in, and Zhang San adds it.
    if (Wanted 's32') {
        $script:frame = 0
        Install-Plugins
        $served = "${drive}:\rss-demo"; New-Item -ItemType Directory -Force $served | Out-Null
        $now = [DateTime]::UtcNow
        function Get-Feed([string]$title, [object[]]$posts) {
            $entries = foreach ($i in 0..($posts.Count - 1)) {
                $p = $posts[$i]; $when = $now.AddHours(-$p[1]).ToString('yyyy-MM-ddTHH:mm:ssZ')
                "<entry><title>$([Security.SecurityElement]::Escape($p[0]))</title><id>urn:story:$title-$i</id><link href=`"http://127.0.0.1/$i`"/><updated>$when</updated><author><name>$title</name></author><content type=`"html`">$([Security.SecurityElement]::Escape("<p>$($p[0]).</p>"))</content></entry>"
            }
            "<?xml version=`"1.0`" encoding=`"utf-8`"?><feed xmlns=`"http://www.w3.org/2005/Atom`"><title>$title</title><id>urn:story:$title</id><updated>$($now.ToString('yyyy-MM-ddTHH:mm:ssZ'))</updated>$($entries -join '')</feed>"
        }
        [IO.File]::WriteAllText("$served\blog.xml", (Get-Feed 'Shop engineering' @(@('How we cut the checkout''s time in half', 30), @('Moving the shop to Postgres 16', 100), @('A year of the order API', 220))))
        [IO.File]::WriteAllText("$served\status.xml", (Get-Feed 'Payment gateway status' @(@('Resolved: slow answers in the EU region', 5), @('Planned work on Sunday 02:00', 50))))
        $server = Start-Serving $served
        try {
            $toml = $office + (Plugin 'rss' "feeds = [`n  { url = `"http://127.0.0.1:$($server.port)/blog.xml`" },`n]`n")
            $call = Start-AgentCall 's32' 12 'rss_propose' "{`"view`":`"feeds`",`"fields`":{`"url`":`"http://127.0.0.1:$($server.port)/status.xml`",`"name`":`"Payment gateway status`"}}"
            $keys = $open + (Shots 's32' 10) + '{KEY:RBRACKET}' + (Shots 's32' 40 150) + '{KEY:J}' + (Shots 's32' 6) + '{KEY:Y}' + (Shots 's32' 14) + '{KEY:CTRL+ENTER}' + (Shots 's32' 24) + '{KEY:LBRACKET}' + (Shots 's32' 24)
            Record 's32' $toml $keys
            Remove-Job $call -Force -ErrorAction SilentlyContinue
        } finally { Stop-Process -Id $server.process.Id -Force -ErrorAction SilentlyContinue; Remove-Item $served -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 34. The laptop's updates: scoop's and winget's outdated software (made-up lists from the tests'
    # pretend manager and a stand-in winget), UnifyTerm among them; a winget one upgraded in a tab (the
    # stand-in prints winget's words). scoop's upgrades would run the machine's own scoop: none is pressed.
    if (Wanted 's34') {
        $script:frame = 0
        Install-Plugins
        $managers = "${drive}:\managers"; New-Item -ItemType Directory -Force $managers | Out-Null
        $scoopList = @(
            [ordered]@{ Name = 'unifyterm'; 'Installed Version' = '0.39.0'; 'Latest Version' = '0.40.0'; 'Missing Dependencies' = ''; Info = '' },
            [ordered]@{ Name = 'ffmpeg'; 'Installed Version' = '8.0'; 'Latest Version' = '8.0.1'; 'Missing Dependencies' = ''; Info = '' },
            [ordered]@{ Name = 'ripgrep'; 'Installed Version' = '15.0.0'; 'Latest Version' = '15.1.0'; 'Missing Dependencies' = ''; Info = '' }
        )
        [IO.File]::WriteAllText("$managers\scoop.out", (ConvertTo-Json $scoopList -Compress))
        $winget = @'
@echo off
if "%1 %2"=="upgrade --accept-source-agreements" goto list
echo Found Git [Git.Git] Version 2.53.0
echo This application is licensed to you by its owner.
echo Downloading https://github.com/git-for-windows/git/releases/download/v2.53.0.windows.1/Git-2.53.0-64-bit.exe
ping -n 3 127.0.0.1 >nul
echo   ##############################  66.2 MB / 66.2 MB
echo Successfully verified installer hash
echo Starting package install...
ping -n 3 127.0.0.1 >nul
echo Successfully installed
goto :eof
:list
echo Name                     Id                    Version   Available Source
echo -----------------------------------------------------------------------
echo Git                      Git.Git               2.52.0    2.53.0    winget
echo PowerShell 7.5.4.0-x64   Microsoft.PowerShell  7.5.4.0   7.6.0.0   winget
echo 2 upgrades available.
'@
        [IO.File]::WriteAllText("$managers\winget.cmd", $winget.Replace("`n", "`r`n"))
        $off = ($('choco', 'npm', 'cargo', 'rustup') | ForEach-Object { "$_ = false" }) -join "`n"
        $toml = $laptop + (Plugin 'updates' "scoop = [`"${drive}:\\plugins\\fake_manager.exe`", `"${drive}:\\managers`", `"scoop`"]`nwinget = `"${drive}:\\managers\\winget.cmd`"`n$off`n")
        # The tree: winget (Git, PowerShell), then scoop. One row down is Git; u there, y to the question. Never u on a
        # scoop row: the plugin upgrades scoop's packages with the machine's own scoop, whatever the settings say
        # (2026-12-16: five rows down ran the real scoop update; its bucket was pulled).
        $keys = $open + (Shots 's34' 30 120) + '{KEY:J}' + (Shots 's34' 14) + '{KEY:U}' + (Shots 's34' 12) + '{KEY:Y}' + (Shots 's34' 50 120)
        try { Record 's34' $toml $keys } finally { Remove-Item $managers -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 25. The hosts of a made-up SSH folder (the ssh plugin's demo kit: its keys, its banners on 127.0.0.1
    # 2201 to 2203, its pretend ssh): staging connected in a new tab, then the staging database's tunnel.
    # A stand-in ssh answers the tab with a login (the pretend one would only say "nothing to do"); every
    # other call (-G readings, -N tunnels) goes to the pretend one. Nothing logs in anywhere.
    if (Wanted 's25') {
        $script:frame = 0
        Install-Plugins
        $kit = Join-Path $pluginRepo 'ssh\demo'
        $world = "${drive}:\ssh-demo"; New-Item -ItemType Directory -Force "$world\ssh\conf.d" | Out-Null
        Copy-Item "$kit\ssh\*.pub" "$world\ssh"; Copy-Item "$kit\agent.txt" $world
        [IO.File]::WriteAllText("$world\ssh\config", "# The story's made-up hosts.`nInclude conf.d/*`n`nHost git`n    HostName git.example.com`n    User git`n")
        [IO.File]::WriteAllText("$world\ssh\conf.d\work", @"
Host bastion
    HostName 127.0.0.1
    Port 2203
    User zhangsan
    IdentityFile id_ed25519

Host staging
    HostName 127.0.0.1
    Port 2201
    User zhangsan
    IdentityFile id_ed25519

Host staging-db
    HostName 127.0.0.1
    Port 2203
    User zhangsan
    IdentityFile id_ed25519
    LocalForward 15432 10.0.1.20:5432

Host prod-1
    HostName 10.0.0.11
    User deploy
    IdentityFile deploy_ed25519
    ProxyJump bastion
"@)
        [IO.File]::WriteAllText("$world\ssh\conf.d\home", "Host nas`n    HostName 192.0.2.30`n    User admin`n    IdentityFile backup_rsa`n")
        $log = "${drive}:\ssh-demo\calls.log"
        [IO.File]::WriteAllText("$hidden\ssh.ps1", @"
# The story's stand-in ssh: a login for a tab; the rest to the plugin's pretend ssh.
if (`$args -contains '-G' -or `$args -contains '-N') { & '${drive}:\plugins\fake_ssh.exe' --as ssh --log '$log' @args; exit `$LASTEXITCODE }
'Welcome to Ubuntu 24.04.3 LTS (GNU/Linux 6.8.0-88-generic x86_64)'
''
'  order-api 3.2 (staging)   load: 0.41   memory: 38%'
''
'Last login: ' + (Get-Date).AddHours(-20).ToString('ddd MMM d HH:mm:ss yyyy', [Globalization.CultureInfo]::InvariantCulture) + ' from 10.0.0.5'
while (`$true) {
    [Console]::Write('zhangsan@staging:~`$ '); `$line = [Console]::ReadLine()
    if (`$line -eq 'exit') { break }
    if (`$line -like 'uptime*') { ' ' + (Get-Date).ToString('HH:mm:ss') + ' up 12 days,  3:41,  1 user,  load average: 0.41, 0.38, 0.35' }
}
"@)
        [IO.File]::WriteAllText("$hidden\ssh.cmd", "@pwsh -NoProfile -File `"%~dp0ssh.ps1`" %*`r`n")
        $banners = Start-Process pwsh -ArgumentList "-NoProfile -File `"$kit\banners.ps1`" -Seconds 300" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $fake = "`"${drive}:\\plugins\\fake_ssh.exe`""
            $toml = $office + (Plugin 'ssh' ("folder = `"${drive}:/ssh-demo/ssh`"`nssh = [`"${drive}:\\.promo\\ssh.cmd`"]`n" +
                    "ssh_add = [$fake, `"--as`", `"ssh-add`", `"--log`", `"${drive}:\\ssh-demo\\calls.log`", `"--agent`", `"${drive}:\\ssh-demo\\agent.txt`"]`n"))
            $keys = $open + (Shots 's25' 10) + '{KEY:SHIFT+P}' + (Shots 's25' 24 120) + ('{KEY:J}{WAIT:150}' * 4) + (Shots 's25' 10) + '{KEY:C}' + (Shots 's25' 10) + '{KEY:Y}' + (Shots 's25' 24 120) +
                (Typed 's25' 'uptime') + '{ENTER}' + (Shots 's25' 12) + '{KEY:CTRL+SHIFT+P}{WAIT:1500}{ENTER}' + (Shots 's25' 6) + '{KEY:RBRACKET}' + (Shots 's25' 8) + '{KEY:U}' + (Shots 's25' 40 150)
            Record 's25' $toml $keys
        } finally {
            Stop-Process -Id $banners.Id -Force -ErrorAction SilentlyContinue
            Get-Process fake_ssh -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "${drive}:\plugins\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
            Remove-Item $world, "$hidden\ssh.ps1", "$hidden\ssh.cmd" -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # 20. Feishu (the plugin's pretend lark-cli over the story's made-up chats): the product manager asks
    # whether the customer got an answer; r replies, and the window asks before it goes.
    if (Wanted 's20') {
        $script:frame = 0
        Install-Plugins
        $world = "${drive}:\feishu-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        $n = 0
        function Get-Said([string]$chat, [string]$at, [string]$who, [string]$name, [string]$text) {
            $script:n++
            [ordered]@{ message_id = "om_story_$script:n"; chat_id = $chat; message_position = "$script:n"; create_time = "today $at"; msg_type = 'text'; deleted = $false
                content = $text; sender = [ordered]@{ id = $who; name = $name; sender_type = 'user' } }
        }
        $feishu = [ordered]@{
            me = 'ou_story_me'; me_name = '张三'
            chats = @(
                [ordered]@{ chat_id = 'oc_story_pm'; name = '陈静'; chat_mode = 'p2p'; chat_status = 'normal'; p2p_target_type = 'user' },
                [ordered]@{ chat_id = 'oc_story_oncall'; name = '订单服务值班'; chat_mode = 'group'; chat_status = 'normal' },
                [ordered]@{ chat_id = 'oc_story_bot'; name = '构建机器人'; chat_mode = 'p2p'; chat_status = 'normal'; p2p_target_type = 'bot' }
            )
            messages = @(
                (Get-Said 'oc_story_oncall' '09:40' 'ou_story_wang' '王磊' '延迟从 2:10 开始，我先看日志'),
                (Get-Said 'oc_story_oncall' '10:52' 'ou_story_me' '张三' '原因找到了：昨晚的发布把连接池上限从 50 改成了 5'),
                (Get-Said 'oc_story_oncall' '10:53' 'ou_story_wang' '王磊' '收到，修复交给 agent 了吗？'),
                (Get-Said 'oc_story_bot' '12:58' 'ou_story_bot' '构建机器人' 'order-api #815 构建通过'),
                (Get-Said 'oc_story_pm' '13:02' 'ou_story_chen' '陈静' 'Acme 那边回复了吗？他们老板在问')
            )
            events = @(); read = @('om_story_1', 'om_story_2', 'om_story_3')
        }
        [IO.File]::WriteAllText("$world\world.json", (ConvertTo-Json $feishu -Depth 6))
        $toml = $office + (Plugin 'feishu' "lark_cli = [`"${drive}:\\plugins\\fake_lark.exe`", `"--fake-dir`", `"${drive}:\\feishu-demo`"]`n").Replace('locale = "en"', 'locale = "zh-CN"')
        $keys = $open + (Shots 's20' 10 120) + '{ENTER}' + (Shots 's20' 14 120) + '{KEY:R}' + (Shots 's20' 6) + (Typed 's20' '回了，已经说明原因，修复今天上线' 120) + (Shots 's20' 6) + '{KEY:CTRL+ENTER}' + (Shots 's20' 14) + '{KEY:Y}' + (Shots 's20' 30 120)
        try { Record 's20' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # 12 and 13. Docker (the plugin's pretend docker over the story's world, tools/promo/story-docker-world.ps1):
    # order-api's CPU red, its night's log with the errors' volume over it, only the lines with timeout;
    # then the CPU chart, a jump every half minute. The world runs 5 minutes before the view opens (no
    # pictures): the charts have that much behind them.
    if (Wanted 's12') {
        $script:frame = 0
        Install-Plugins
        $world = "${drive}:\docker-demo"
        $mover = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\story-docker-world.ps1`" -Dir $world -Seconds 600" -PassThru -WindowStyle Hidden
        try {
            for ($i = 0; $i -lt 100 -and -not (Test-Path "$world\world.json"); $i++) { Start-Sleep -Milliseconds 100 }
            $toml = $office + (Plugin 'docker' "docker = [`"${drive}:\\plugins\\fake_docker.exe`", `"--fake-dir`", `"${drive}:\\docker-demo`"]`nrefresh_seconds = 2`n")
            $keys = '{WAIT:300000}' + $open + (Shots 's12' 14 120) + '{KEY:J}{WAIT:200}{KEY:J}' + (Shots 's12' 10) + '{KEY:L}' + (Shots 's12' 24 120) + '/' + (Shots 's12' 3) + (Typed 's12' 'timeout' 90) + '{ENTER}' + (Shots 's12' 6) + '&' + (Shots 's12' 24 120) +
                '/{WAIT:300}{ESC}{WAIT:300}{KEY:LBRACKET}' + (Shots 's13' 12) + '{KEY:RBRACKET}' + (Shots 's13' 40 150)
            Record 's12' $toml $keys @{} @('s13')
        } finally { Stop-Process -Id $mover.Id -Force -ErrorAction SilentlyContinue; Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # The story's GitHub (for the plugin's pretend gh): PR #812, merged last night at 23:50, set the order
    # service's pool from 50 to 5; PR #815, Zhang San's, sets it back, its checks green.
    function Get-Utc([int]$days, [string]$clock) {
        [DateTime]::Parse("$((Get-Date).Date.AddDays($days).ToString('yyyy-MM-dd')) $clock").ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    }
    function New-GitHubWorld([string]$dir) {
        New-Item -ItemType Directory -Force $dir | Out-Null
        $merged = Get-Utc -1 '23:50'; $opened = (Get-Date).ToUniversalTime().AddMinutes(-40).ToString('yyyy-MM-ddTHH:mm:ssZ')
        $green = @('test (linux)', 'test (windows)', 'pool limits', 'lint') | ForEach-Object { [ordered]@{ name = $_; conclusion = 'SUCCESS'; completedAt = $opened } }
        $run = { param($id, $title, $at) [ordered]@{ id = $id; name = 'CI'; workflow_id = 1; event = 'push'; status = 'completed'; conclusion = 'success'; run_attempt = 1
                created_at = $at; run_started_at = $at; updated_at = $at; head_branch = 'main'; display_title = $title; actor = @{ login = 'zhangsan' }
                html_url = "https://github.com/shop/order-api/actions/runs/$id" } }
        $world = [ordered]@{
            me = 'zhangsan'
            notifications = @(
                [ordered]@{ id = '401'; unread = $true; reason = 'subscribed'; updated_at = $merged; participating = $false
                    subject = [ordered]@{ title = 'order-api: tune the database pool'; type = 'PullRequest'; url = 'https://api.github.com/repos/shop/order-api/pulls/812' }
                    repository = @{ full_name = 'shop/order-api' } },
                [ordered]@{ id = '402'; unread = $false; reason = 'review_requested'; updated_at = (Get-Utc -1 '18:40'); participating = $true
                    subject = [ordered]@{ title = 'Release notes for 3.2'; type = 'PullRequest'; url = 'https://api.github.com/repos/shop/order-api/pulls/811' }
                    repository = @{ full_name = 'shop/order-api' } }
            )
            prs = @(
                [ordered]@{ number = 815; title = 'order-api: the pool back to 50'; url = 'https://github.com/shop/order-api/pull/815'; updatedAt = $opened; isDraft = $false
                    reviews = @{ nodes = @(@{ state = 'APPROVED'; author = @{ login = 'wanglei' } }) }; repository = @{ nameWithOwner = 'shop/order-api' }
                    commits = @{ nodes = @(@{ commit = @{ statusCheckRollup = @{ state = 'SUCCESS' } } }) } }
            )
            pulls = [ordered]@{
                'shop/order-api#812' = [ordered]@{ number = 812; title = 'order-api: tune the database pool'; state = 'MERGED'; isDraft = $false; author = @{ login = 'liuwei' }
                    url = 'https://github.com/shop/order-api/pull/812'; body = 'Fewer idle connections on the database. Goes out with the nightly deploy at 2:00.'
                    createdAt = (Get-Utc -1 '17:30'); headRefName = 'tune-pool'; baseRefName = 'main'; additions = 1; deletions = 1; changedFiles = 1; comments = @()
                    reviews = @(@{ author = @{ login = 'chenyu' }; state = 'APPROVED'; body = 'LGTM'; submittedAt = (Get-Utc -1 '23:45') })
                    statusCheckRollup = @(@{ name = 'test (linux)'; conclusion = 'SUCCESS'; completedAt = (Get-Utc -1 '23:40') }); headRefOid = 'a812' }
                'shop/order-api#815' = [ordered]@{ number = 815; title = 'order-api: the pool back to 50'; state = 'OPEN'; isDraft = $false; author = @{ login = 'zhangsan' }
                    url = 'https://github.com/shop/order-api/pull/815'; body = "Sets the pool back to 50 and adds a test that fails below 20.`n`nWhy: see the report (latency.png, bug-1208.mp4, the SLA's page 3)."
                    createdAt = $opened; headRefName = 'pool-back-to-50'; baseRefName = 'main'; additions = 24; deletions = 1; changedFiles = 2; comments = @()
                    reviews = @(@{ author = @{ login = 'wanglei' }; state = 'APPROVED'; body = 'Ship it.'; submittedAt = $opened })
                    statusCheckRollup = @($green); headRefOid = 'f815' }
            }
            issues = @{}
            diffs = [ordered]@{
                'shop/order-api#812' = "diff --git a/config/pool.yaml b/config/pool.yaml`n--- a/config/pool.yaml`n+++ b/config/pool.yaml`n@@ -3,3 +3,3 @@ database:`n-  max_connections: 50`n+  max_connections: 5`n   idle_timeout: 300s`n   acquire_timeout: 3s`n"
                'shop/order-api#815' = "diff --git a/config/pool.yaml b/config/pool.yaml`n--- a/config/pool.yaml`n+++ b/config/pool.yaml`n@@ -1,6 +1,6 @@`n database:`n   host: orders-db`n-  max_connections: 5`n+  max_connections: 50`n   idle_timeout: 300s`n"
            }
            runs = [ordered]@{ a812 = @(@{ databaseId = 40; conclusion = 'success'; status = 'completed' }); f815 = @(@{ databaseId = 41; conclusion = 'success'; status = 'completed' }) }
            workflow_runs = @{}; jobs = @{}
            my_repos = @(@{ full_name = 'shop/order-api' })
            repo_runs = @{ 'shop/order-api' = @((& $run 901 'order-api: the pool back to 50' $opened), (& $run 900 'order-api: tune the database pool' $merged)) }
            run = @{}
        }
        [IO.File]::WriteAllText("$dir\world.json", (ConvertTo-Json $world -Depth 10))
    }
    function Get-GitHub { Plugin 'github' "gh = [`"${drive}:\\plugins\\fake_gh.exe`", `"--fake-dir`", `"${drive}:\\gh-demo`"]`nmark_read = false`n" }

    # 14. GitHub's notifications: PR #812, merged last night at 23:50, out with the deploy at 2:00; Enter
    # shows its change: the pool from 50 to 5.
    if (Wanted 's14') {
        $script:frame = 0
        Install-Plugins
        New-GitHubWorld "${drive}:\gh-demo"
        $keys = $open + (Shots 's14' 14 120) + '{ENTER}' + (Shots 's14' 40 120)
        try { Record 's14' ($office + (Get-GitHub)) $keys } finally { Remove-Item "${drive}:\gh-demo" -Recurse -Force -ErrorAction SilentlyContinue }
    }


    # 21 to 23. The shared folder in the files plugin: QA's recording, its first frame in the details (21);
    # l plays it whole, Space stops it on the spinner, h back; the SLA report's pages turned with j (22);
    # both marked with Space and given to the agents with y (23).
    if (Wanted 's21') {
        $script:frame = 0
        Install-Plugins
        $share = "${drive}:\share\order-incident"
        python (Join-Path $PSScriptRoot 'story-share.py') $share
        if ($LASTEXITCODE -ne 0) { throw 'story: the shared files were not made' }
        $toml = $office + (Plugin 'files' "start = `"${drive}:\\share\\order-incident`"`nicons = `"emoji`"`n")
        $keys = $open + (Shots 's21' 40 100) +
            '{KEY:L}' + (Shots 's22' 30 100) + '{KEY:SPACE}' + (Shots 's22' 16 100) + '{KEY:H}' + (Shots 's22' 8) + '{KEY:J}' + (Shots 's22' 10) + '{KEY:L}' + (Shots 's22' 14) +
            '{KEY:J}' + (Shots 's22' 10) + '{KEY:J}' + (Shots 's22' 20) + '{KEY:H}' + (Shots 's22' 8) +
            '{KEY:SPACE}' + (Shots 's23' 6) + '{KEY:K}' + (Shots 's23' 4) + '{KEY:SPACE}' + (Shots 's23' 10) + '{KEY:Y}' + (Shots 's23' 12) + '{KEY:Y}' + (Shots 's23' 30 120)
        try { Record 's21' $toml $keys -also 's22', 's23' } finally { Remove-Item "${drive}:\share" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # The story's staging health pages on 127.0.0.1 (the address a check names): order-api's answers on
    # 8080; report-api's on 8090 is not found (404) until the shell's made-up docker starts report-api
    # (it puts healthz into the folder served).
    function Start-Health {
        New-Item -ItemType Directory -Force "${drive}:\report-health" | Out-Null
        Remove-Item "${drive}:\report-health\healthz" -ErrorAction SilentlyContinue
        @((Start-Process pwsh -ArgumentList "-NoProfile -File `"$bin\serve.ps1`" -Dir `"$bin\health`" -Port 8080 -Seconds 600" -PassThru -WindowStyle Hidden),
            (Start-Process pwsh -ArgumentList "-NoProfile -File `"$bin\serve.ps1`" -Dir `"${drive}:\report-health`" -Port 8090 -Seconds 600" -PassThru -WindowStyle Hidden))
    }
    function Stop-Health([object[]]$servers) {
        foreach ($server in $servers) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
        Remove-Item "${drive}:\report-health" -Recurse -Force -ErrorAction SilentlyContinue
    }
    # 27. The plugins' page: checks installed from the Available view (downloaded from its release,
    # into the shot's data folder), then a check added for staging's report-api, found down at once.
    if (Wanted 's27') {
        $script:frame = 0
        $keys = '{WAIT:2500}{KEY:CTRL+SHIFT+P}' + (Shots 's27' 8) + '{KEY:RBRACKET}' + (Shots 's27' 30) + '/' + (Typed 's27' 'checks' 90) + '{ENTER}' + (Shots 's27' 8) + '{KEY:J}' + (Shots 's27' 8) + '{ENTER}' + (Shots 's27' 6) + '{KEY:Y}' + (Shots 's27' 40 200) +
            '{KEY:LBRACKET}' + (Shots 's27' 6) + '{ENTER}' + (Shots 's27' 12) + '{KEY:A}' + (Shots 's27' 8) + '{ENTER}' + (Typed 's27' 'report-api' 60) + '{ESC}{TAB}' + (Shots 's27' 4) + '{TAB}{ENTER}' +
            (Typed 's27' 'http://127.0.0.1:8090/healthz' 40 3) + '{ESC}' + (Shots 's27' 6) + '{KEY:CTRL+ENTER}' + (Shots 's27' 40 150)
        Record 's27' $office $keys
    }

    # 28. The side column (Docker's containers) while report-api is started from the shell; then in the
    # checks, c checks its row again: green.
    if (Wanted 's28') {
        $script:frame = 0
        Install-Plugins
        $world = "${drive}:\docker-demo"
        $mover = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\story-docker-world.ps1`" -Dir $world -Seconds 600 -Down" -PassThru -WindowStyle Hidden
        $health = Start-Health
        try {
            for ($i = 0; $i -lt 100 -and -not (Test-Path "$world\world.json"); $i++) { Start-Sleep -Milliseconds 100 }
            $checks = "checks = [`n  { name = `"order-api`", kind = `"http`", target = `"http://127.0.0.1:8080/healthz`", group = `"staging`", every = 10 },`n" +
                "  { name = `"report-api`", kind = `"http`", target = `"http://127.0.0.1:8090/healthz`", group = `"staging`", every = 60 },`n]`n"
            $toml = $office + (Plugin 'docker' "docker = [`"${drive}:\\plugins\\fake_docker.exe`", `"--fake-dir`", `"${drive}:\\docker-demo`"]`nrefresh_seconds = 2`n") + (Plugin 'checks' $checks)
            $keys = '{WAIT:8000}' + (Shots 's28' 4) + '{KEY:CTRL+SHIFT+K}' + (Shots 's28' 16) + '{KEY:Q}' + (Shots 's28' 3) + (Typed 's28' 'docker compose up -d report-api' 40 2) + '{ENTER}' + (Shots 's28' 30 120) +
                '{KEY:CTRL+SHIFT+P}{WAIT:1500}{ENTER}{WAIT:800}{KEY:RBRACKET}' + (Shots 's28' 10) + '{KEY:J}{WAIT:150}{KEY:J}' + (Shots 's28' 8) + '{KEY:C}' + (Shots 's28' 50 120)
            Record 's28' $toml $keys
        } finally {
            Stop-Process -Id $mover.Id -Force -ErrorAction SilentlyContinue; Stop-Health $health
            Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # 29. PR #815's checks green; merged from the shell (the made-up gh), its link underlined under Ctrl;
    # minutes later the fix is out and order-api's line in the side column calms (the story's docker world).
    if (Wanted 's29') {
        $script:frame = 0
        Install-Plugins
        New-GitHubWorld "${drive}:\gh-demo"
        $world = "${drive}:\docker-demo"
        $mover = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\story-docker-world.ps1`" -Dir $world -Seconds 600" -PassThru -WindowStyle Hidden
        try {
            for ($i = 0; $i -lt 100 -and -not (Test-Path "$world\world.json"); $i++) { Start-Sleep -Milliseconds 100 }
            $toml = $office + (Plugin 'docker' "docker = [`"${drive}:\\plugins\\fake_docker.exe`", `"--fake-dir`", `"${drive}:\\docker-demo`"]`nrefresh_seconds = 2`n") + (Get-GitHub)
            # A minute first (no pictures): the side column's line has its jumps behind it. The plugins' page
            # lists Docker, then GitHub.
            $keys = '{WAIT:60000}{KEY:CTRL+SHIFT+P}{WAIT:1500}{KEY:J}{WAIT:300}{ENTER}' + (Shots 's29' 8) + '{KEY:RBRACKET}' + (Shots 's29' 8) + '{ENTER}' + (Shots 's29' 24 120) +
                '{KEY:Q}{WAIT:400}{KEY:CTRL+SHIFT+K}{WAIT:800}{KEY:Q}' + (Shots 's29' 6) + (Typed 's29' 'gh pr merge 815 --squash' 40 2) + '{ENTER}' + (Shots 's29' 12) +
                '{CTRLMOVE:200,187}' + (Shots 's29' 12) + '{MOVE:900,600}' + (Shots 's29' 50 300)
            Record 's29' $toml $keys
        } finally {
            Stop-Process -Id $mover.Id -Force -ErrorAction SilentlyContinue
            Remove-Item $world, "${drive}:\gh-demo" -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # 33. The laptop in the evening: a UnifyTerm one version behind (the same code, numbered 0.39.0) asks
    # GitHub, and the row of tabs says a newer one is out.
    if (Wanted 's33') {
        $script:frame = 0
        $older = Join-Path ([IO.Path]::GetTempPath()) 'unifyterm-story-old\target\release\unifyterm.exe'
        if (-not (Test-Path $older)) { throw "story: no UnifyTerm numbered 0.39.0 at $older (build a copy of the code with that version first)" }
        New-Repo "${drive}:\order-api"
        $keys = 'cd order-api{ENTER}cls{ENTER}{WAIT:800}' + (Shots 's33' 30 200) + (Typed 's33' 'git log --oneline -1') + '{ENTER}' + (Shots 's33' 40 200)
        try { Record 's33' ($laptop + "[updates]`ncheck = true`n") $keys @{} @() $older } finally { Remove-Item "${drive}:\order-api" -Recurse -Force -ErrorAction SilentlyContinue }
    }
} finally {
    subst "${drive}:" /d
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
