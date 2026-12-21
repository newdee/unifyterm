# Makes the promotional video and GIF from the real program: each scene is
# UnifyTerm itself, driven through its window by tools/shot.ps1 (a frame for
# every typed character), set on a 1280×720 card with a caption, then joined
# with ffmpeg. Nothing is mocked up, and nothing touches the user's own data:
# every scene has a throwaway data directory and settings file.
#
#   pwsh tools/promo.ps1 [-Cut first|fifth|sixth] [-Exe target/release/unifyterm.exe] [-Out docs/media] [-Stills site/img] [-Narrate] [-Only s2,s3]
#
# Two videos. `first` (0.2.4: the commands, the history, pictures, a model's explanation, the agents,
# the settings) is the README's GIF; its voice is edge-tts. `fifth` (0.20: each plugin of ut-plugins,
# its plugins from PROMO_PLUGINS) is the site's video; its voice is VoiceStudio's on this machine
# (tools/voicestudio.ps1), with a quiet pad made here under it (tools/promo/music.ps1). The videos
# made for 0.3 to 0.14 were taken out of this script on 2026-12-02 (git history has them). `sixth` (0.37:
# every plugin of ut-plugins, each shown in full) is the full video: its cards and captions in each
# language, its voice VoiceStudio's a little slower (-Speed 0.85), a short crossfade between scenes;
# it writes OUT/unifyterm-promo-6-zh.mp4 and -en.mp4 (always with -Narrate) and a short English cut for
# X (OUT/unifyterm-promo-6-x.mp4, at most 2:20) with its GIF.
# Writes OUT/unifyterm-promo.mp4 and OUT/unifyterm-promo.gif (the first: no sound); the fifth video's
# files are named unifyterm-promo-5, its mp4 with the pad. With -Narrate also OUT/<name>-zh.mp4 and
# -en.mp4. With -Stills (first video), also one picture of the window for each scene (the site's
# pictures, cut to the rows that have something in them): hero.png, commands.png, history.png,
# media.png, explain.png, agents.png, settings.png. Needs ffmpeg and Microsoft Edge (for the cards).
# -Only records the scenes named and joins them alone, without the cards: for trying a scene out.
param(
    [ValidateSet('first', 'fifth', 'sixth')][string]$Cut = 'first',
    [string]$Exe = (Join-Path (Split-Path $PSScriptRoot) 'target/release/unifyterm.exe'),
    [string]$Out = (Join-Path (Split-Path $PSScriptRoot) 'docs/media'),
    [string]$Stills = '',
    # Speak each part's line in each language (see $narration), and write a video for each.
    [switch]$Narrate,
    [string[]]$Only = @()
)
$ErrorActionPreference = 'Stop'
# The sixth video is its voices: always narrated.
if ($Cut -eq 'sixth') { $Narrate = $true }
# -Only a,b through pwsh -File comes as one word: the scenes are the parts between its commas.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$root = Split-Path $PSScriptRoot
$work = Join-Path ([IO.Path]::GetTempPath()) "unifyterm-promo-$PID"
New-Item -ItemType Directory -Force $work, $Out | Out-Null
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw 'promo: Microsoft Edge renders the cards, and it is not here' }
$fps = 12
# The scenes run in a folder of their own, mounted as a drive of its own: the prompt shows only
# that drive, no user's name or folders. A small git repository in it (author "demo").
$demo = Join-Path $work 'demo'; New-Item -ItemType Directory -Force $demo | Out-Null
Copy-Item (Join-Path $root 'Cargo.toml'), (Join-Path $root 'README.md') $demo
Copy-Item (Join-Path $root 'docs/brand/unifyterm-512.png') (Join-Path $demo 'unifyterm.png')
[IO.File]::WriteAllText((Join-Path $demo 'notes.md'), "# Release notes`n`n- **Same** commands everywhere`n- History you can *search*`n`n| system | shell |`n|---|---|`n| Windows | pwsh |`n| macOS | zsh |`n")
foreach ($message in 'Start the notes', 'Add the release table', 'Say which shells') {
    Add-Content (Join-Path $demo 'log.txt') $message
    git -C $demo -c init.defaultBranch=main init -q 2>$null
    git -C $demo add -A; git -C $demo -c user.name=demo -c user.email=demo@example.com commit -qm $message
}
# A run that was killed left its drive behind (a finally does not run then): taken away, with its folder.
foreach ($mapped in @(subst)) {
    if ($mapped -match '^([A-Z]):\\: => (.+\\unifyterm-promo-(\d+))\\demo$' -and -not (Get-Process -Id $Matches[3] -ErrorAction SilentlyContinue)) {
        subst "$($Matches[1]):" /d
        Remove-Item -LiteralPath $Matches[2] -Recurse -Force -ErrorAction SilentlyContinue
    }
}
$drive = @('U', 'V', 'W', 'X', 'Y', 'Z') | Where-Object { -not (Test-Path "${_}:\") } | Select-Object -First 1
if (-not $drive) { throw 'promo: no free drive letter (U to Z) for the demo folder' }
subst "${drive}:" $demo
# The drive and the folder go however the run ends: an error, Ctrl-C.
try {
    # ut and the agents' fixture on the demo drive too: a scene's settings name no path of this machine (see Record).
    # In a folder whose name begins with a dot: ls in a scene does not list it.
    $hidden = New-Item -ItemType Directory -Force (Join-Path $demo '.promo')
    # On Windows ls lists a dot folder all the same: it is hidden the Windows way too, which ls leaves out.
    $hidden.Attributes = $hidden.Attributes -bor [IO.FileAttributes]::Hidden
    # Nor does git: the prompt's count of untracked files stays as it was.
    Add-Content (Join-Path $demo '.git/info/exclude') '.promo/'
    Copy-Item (Join-Path (Split-Path $Exe) 'ut.exe') $hidden
    Copy-Item (Join-Path $root 'crates/unifyterm/tests/fixtures/agents.json') $hidden
    $demoUt = "${drive}:/.promo/ut.exe"
    $demoFixture = "${drive}:/.promo/agents.json"
    # Larger letters than the default: the window is shown smaller in the video and the GIF.
    $big = "[font]`nsize = 20`n"
    # The words on the cards, one line a scene (written by an agent from the README, checked against it).
    # The sixth video's words (tools/promo/sixth-words.json): the line over each scene and what is said, in each
    # language. Its scenes are joined once for each language, with that language's cards and captions.
    $words6 = if ($Cut -eq 'sixth') { Get-Content (Join-Path $PSScriptRoot 'promo/sixth-words.json') -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable } else { $null }
    $captions6 = if ($words6) { [ordered]@{ en = $words6.captions.en; zh = $words6.captions.zh } } else { [ordered]@{} }
    $caption = if ($Cut -eq 'sixth') { $captions6.en } elseif ($Cut -eq 'fifth') { @{
        # The fifth video's words: one line for each plugin, written from the plugins' READMEs.
        subtitle = 'Six plugins, used in the terminal'
        points   = 'Docker &middot; Processes &middot; GitHub &middot; Calendars &middot; RSS &middot; Feishu'
        docker   = 'Docker: containers, their logs and their CPU, as they change'
        procs    = 'Processes: the busiest first, and the machine''s charts'
        github   = 'GitHub: notifications and your pull requests, with their checks'
        ics      = 'Calendars from ICS links, by day and by week'
        rss      = 'RSS and Atom feeds, articles read as text'
        feishu   = 'Feishu chats: a conversation read before shows at once'
        install_end = 'Windows &middot; macOS &middot; Linux &middot; MITNC-1.0'
    } } else { @{
        subtitle = 'One terminal for Windows, macOS and Linux'
        points   = '99+ Unix commands &middot; Searchable history &middot; Media previews &middot; Agent sidebar'
        s2       = 'Run 99 bundled Unix commands in Windows PowerShell'
        s3       = 'Select with <b>Ctrl-N</b> and insert with <b>Enter</b>'
        s4       = 'View images, videos and Markdown in the terminal'
        s5       = 'Press <b>Ctrl-Shift-E</b> to explain each command part'
        s6       = 'Check agent models, costs and context usage'
        s7       = 'Change the terminal font immediately with <b>ut setting</b>'
        s8       = 'Enable commands in new shells with <b>ut shell enable</b>'
        s9       = 'Enter full screen with <b>F11</b> (<b>Cmd-Enter</b> on macOS)'
        s10      = 'Tab bar shows new versions and how to upgrade'
        install  = 'Install it from the UnifyTerm website'
    } }
    # What is said over each part, one line a part, in each language (written by an agent from the README).
    # With -Narrate each language's lines are spoken (edge-tts: the words go to Microsoft's speech service)
    # and each part lasts until its longest line is said; OUT/unifyterm-promo-<language>.mp4 has that voice.
    # The voice of a language's lines: VoiceStudio's saved voice, and how fast (the sixth video a little slower than the fifth: it spoke too fast).
    function Get-Spoken([string]$voice, [hashtable]$lines) {
        $all = @{ engine = 'voicestudio'; voice = $voice; speed = 0.85 }
        foreach ($key in $lines.Keys) { $all[$key] = $lines[$key] }
        $all
    }
    # The Chinese voice from the sixth video on (chosen by the owner 2026-12-10: a woman of about 30,
    # low and mature); the fifth keeps the voice it was made with.
    $narration = if ($Cut -eq 'sixth') { [ordered]@{
        zh = Get-Spoken 'UnifyTerm 中文旁白 成熟' $words6.narration.zh
        en = Get-Spoken 'UnifyTerm English narrator' $words6.narration.en
    } } elseif ($Cut -eq 'fifth') { [ordered]@{
        zh = @{
            engine = 'voicestudio'
            voice  = 'UnifyTerm 中文旁白'
            title  = 'UnifyTerm 0.20，这里是六个插件，都在终端里使用。'
            docker = 'Docker 插件列出容器和它们的 CPU、内存。按 l 看日志，按右方括号看所有容器的 CPU 曲线。'
            procs  = '进程插件把最忙的进程排在前面。按右方括号，切到整台机器的图表。'
            github = 'GitHub 插件显示你的通知和拉取请求，每个检查是否通过都能看到。'
            ics    = '日历插件读取 ICS 链接，按天或者按周显示日程。'
            rss    = 'RSS 插件订阅网站，文章以纯文本显示，没读过的排在前面。'
            feishu = '飞书插件把聊天带进终端。切回读过的会话，内容马上显示。'
            end    = '支持 Windows、macOS 和 Linux，采用 MITNC-1.0 许可证。'
        }
        en = @{
            engine = 'voicestudio'
            voice  = 'UnifyTerm English narrator'
            title  = 'UnifyTerm 0.20. Here are six plugins, all used in the terminal.'
            docker = 'The Docker plugin lists the containers with their CPU and memory. Press l for the logs, and the right bracket for every container''s CPU.'
            procs  = 'The processes plugin puts the busiest first. Press the right bracket for the whole machine''s charts.'
            github = 'The GitHub plugin shows your notifications and pull requests, and whether each check passed.'
            ics    = 'The calendar plugin reads ICS links, and shows the events by day or by week.'
            rss    = 'The RSS plugin follows websites. Articles are shown as text, the unread ones first.'
            feishu = 'The Feishu plugin brings your chats into the terminal. A conversation you read before shows at once.'
            end    = 'Available on Windows, macOS, and Linux, under the MITNC-1.0.'
        }
    } } else { [ordered]@{
        zh = @{
            voice = 'zh-CN-XiaoxiaoNeural'
            title = '这个终端在 Windows、macOS 和 Linux 上都能用。'
            s2    = '这里是在 Windows 上，直接用 grep 查文本。'
            s3    = '打几个字，选中以前用过的命令，回车就填好了。'
            s4    = '图片可以直接看，文档也能按原来的排版读。'
            s5    = '配好模型并确认后，就能逐段查看命令的含义。'
            s6    = '打开侧栏，就能看每个助手的模型、费用和上下文用量。'
            s7    = '用方向键选个本机字体，窗口马上就换好了。'
            s8    = '启用后，新开的窗格和助手的终端也能用这些命令。'
            s9    = '切到全屏后，终端会盖住任务栏。'
            s10   = '有新版时，看标签栏就知道怎么升级。'
            end   = '安装方法在官网，网址见视频结尾和简介。'
        }
        en = @{
            voice = 'en-US-AriaNeural'
            title = 'UnifyTerm runs on Windows, macOS and Linux.'
            s2    = 'Here on Windows, you can run Unix commands like grep directly in PowerShell.'
            s3    = 'Start typing, pick a command from your history, then press Enter to fill it in.'
            s4    = 'You can view a picture here, then read a Markdown file with its formatting.'
            s5    = 'Once you configure a model and give permission, it can explain the command piece by piece.'
            s6    = "Open the sidebar to see each agent's model, cost and context usage."
            s7    = 'Pick an installed font with the arrow keys. The window changes as soon as you apply it.'
            s8    = 'Once enabled, the commands also work in new keepane panes and in new shells opened by agents.'
            s9    = 'Switch to full screen and the terminal covers the taskbar.'
            s10   = 'When a new version is available, the tab bar tells you how to update.'
            end   = "The website has installation instructions. You'll find the link on screen and in the description."
        }
    } }
    # Each part's least length in seconds: its longest spoken line, a little before it and after it. None without -Narrate.
    $least = @{}
    if ($Narrate) {
        foreach ($language in $narration.Keys) {
            $lines = $narration[$language]
            # With -Only, the lines of the scenes named alone (and none of the cards).
            foreach ($part in $lines.Keys | Where-Object { $_ -notin 'voice', 'engine', 'speed' -and (-not $Only -or $_ -in $Only) }) {
                $spoken = 0
                if ($lines.engine -eq 'voicestudio') {
                    # VoiceStudio on this machine, in the voice the owner chose: nothing goes over the network.
                    $wav = Join-Path $work "say-$language-$part.wav"
                    pwsh -NoProfile -File (Join-Path $PSScriptRoot 'voicestudio.ps1') -Voice $lines.voice -Text $lines[$part] -Out $wav -Language $language -Speed ($lines.speed ?? 1.0) | Out-Null
                    if (Test-Path $wav) { $spoken = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $wav 2>$null) }
                    if ($spoken -le 0) { throw "promo: VoiceStudio said nothing for $language $part" }
                } else {
                    $mp3 = Join-Path $work "say-$language-$part.mp3"
                    # The speech service is over the network: a file cut short has no length ffprobe can read; ask again.
                    for ($try = 1; $try -le 3 -and $spoken -le 0; $try++) {
                        Remove-Item $mp3 -ErrorAction SilentlyContinue
                        uvx edge-tts --voice $lines.voice --text $lines[$part] --write-media $mp3 2>&1 | Out-Null
                        if (Test-Path $mp3) { $spoken = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $mp3 2>$null) }
                    }
                    if ($spoken -le 0) { throw "promo: edge-tts said nothing for $language $part" }
                }
                # The sixth video's parts overlap by its crossfade (0.5 s): a line is said before its part fades out.
                $seconds = $spoken + 0.9 + $(if ($Cut -eq 'sixth') { 0.5 } else { 0 })
                $least[$part] = [math]::Max($seconds, ($least[$part] ?? 0))
            }
        }
    }
    # PowerShell writes every typed line to the user's history file unless told not to, and shows lines from that
    # file in grey as you type (its predictions): neither, so no command of the user's is seen. The screen is cleared after.
    $quiet = "Set-PSReadLineOption -HistorySaveStyle SaveNothing -PredictionSource None; cls # password: not for your history{ENTER}{WAIT:800}"
    $mark = [IO.File]::ReadAllText((Join-Path $root 'docs/brand/unifyterm-mark.svg'))
    $font = '"Segoe UI Variable Display","Segoe UI","SF Pro Display","Helvetica Neue",Arial,sans-serif'
    $mono = '"Cascadia Code","JetBrains Mono",Consolas,monospace'

    function Save-Card([string]$name, [string]$body) {
        $page = Join-Path $work "$name.html"
        $html = "<!doctype html><html><head><meta charset='utf-8'><style>html,body{margin:0;width:1280px;height:720px;overflow:hidden;background:radial-gradient(ellipse at 30% 0%,#2a2925 0%,#121211 70%);color:#cecabe;font-family:$font}b{color:#ece7dc}code{font-family:$mono;color:#dd625e}</style></head><body>$body</body></html>"
        [IO.File]::WriteAllText($page, $html, [Text.UTF8Encoding]::new($false))
        $png = Join-Path $work "$name.png"
        & $edge --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 --window-size=1280,720 --screenshot="$png" "file:///$($page -replace '\\', '/')" 2>&1 | Out-Null
        for ($i = 0; $i -lt 30 -and -not (Test-Path $png); $i++) { Start-Sleep -Milliseconds 200 }
        $png
    }
    # A scene's background: the caption across the top, room for the window below.
    function Save-Backdrop([string]$name, [string]$caption) {
        Save-Card $name "<div style='height:52px;display:flex;align-items:center;justify-content:center;gap:12px;font-size:26px;font-weight:600'><div style='width:30px;height:30px'>$mark</div>$caption</div>"
    }
    # Types text one character at a time, a picture after each.
    $script:frame = 0
    function Typed([string]$scene, [string]$text) {
        ($text.ToCharArray() | ForEach-Object { $script:frame++; "$_{WAIT:40}{SHOT:$scene-$('{0:d4}' -f $script:frame)}" }) -join ''
    }
    function Shots([string]$scene, [int]$count, [int]$every = 80) {
        (1..$count | ForEach-Object { $script:frame++; "{WAIT:$every}{SHOT:$scene-$('{0:d4}' -f $script:frame)}" }) -join ''
    }
    # Runs UnifyTerm with these settings and keys; its pictures land in $work. The settings file
    # is $config when given (on the demo drive: a scene that shows its name shows no path of this machine).
    # No scene asks GitHub for a newer version unless its settings say so: the pictures do not depend on the network.
    function Record([string]$scene, [string]$toml, [string]$keys, [hashtable]$data = @{}, [string]$config = '') {
        # What the settings hold, the window may show (a plugin's program in the plugins' panel): no path of
        # this machine, its user's folder or this repository, goes in; what a scene needs is on the demo drive.
        foreach ($mine in @($HOME, $root) | Where-Object { $_ }) {
            foreach ($written in $mine, ($mine -replace '\\', '\\'), ($mine -replace '\\', '/')) {
                if ($toml.IndexOf($written, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "promo: the settings of $scene name a path of this machine ($written): put it on the demo drive" }
            }
        }
        $dir = Join-Path $work "data-$scene"; New-Item -ItemType Directory -Force $dir | Out-Null
        foreach ($file in $data.Keys) { [IO.File]::WriteAllText((Join-Path $dir $file), $data[$file]) }
        if (-not $toml.Contains('[updates]')) { $toml += "`n[updates]`ncheck = false`n" }
        if (-not $config) { $config = Join-Path $work "$scene.toml" }
        [IO.File]::WriteAllText($config, $big + $toml)
        $env:UNIFYTERM_DATA_DIR = $dir
        Push-Location "${drive}:\"
        try { & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'shot.ps1') -Exe $Exe -Out (Join-Path $work "$scene-end.png") -Type ($quiet + $keys) -Wait 5 -After 0.5 -App:" --config `"$config`"" | Out-Null }
        finally { Pop-Location; Remove-Item Env:UNIFYTERM_DATA_DIR -ErrorAction SilentlyContinue }
    }
    # One scene as video: its frames on its backdrop, the last held for $hold seconds.
    # With -Fit the window's picture (a window of another size than the others) is scaled into the place, not cut to it.
    function Join-Scene([string]$scene, [string]$backdrop, [double]$hold, [switch]$Fit) {
        $frames = @(Get-ChildItem $work -Filter "$scene-0*.png" | Sort-Object Name)
        if (-not $frames) { throw "promo: no pictures for $scene" }
        $hold = [math]::Max($hold, ($least[$scene] ?? 0) - $frames.Count / $fps)
        $list = Join-Path $work "$scene.txt"
        $lines = foreach ($f in $frames) { "file '$($f.FullName -replace '\\', '/')'"; "duration $([math]::Round(1 / $fps, 4))" }
        $lines += "file '$($frames[-1].FullName -replace '\\', '/')'"; $lines += "duration $hold"; $lines += "file '$($frames[-1].FullName -replace '\\', '/')'"
        [IO.File]::WriteAllLines($list, $lines)
        $clip = Join-Path $work "$scene.mp4"
        $cut = if ($Fit) { 'crop=iw-16:ih-39:8:31,scale=960:620:force_original_aspect_ratio=decrease,pad=960:620:(ow-iw)/2:(oh-ih)/2:color=0x121211' } else { 'crop=960:620:8:31' }
        ffmpeg -v error -y -i $backdrop -f concat -safe 0 -i $list -filter_complex "[1:v]$cut,fps=$fps[w];[0:v][w]overlay=160:72,format=yuv420p,fade=t=in:st=0:d=0.3[v]" -map '[v]' -r $fps $clip
        $clip
    }
    # The window's own picture at one moment of a scene (the last frame unless told which), without the frame around it.
    function Save-Still([string]$scene, [string]$name, [int]$height, [int]$frame = 0) {
        if (-not $Stills) { return }
        $frames = @(Get-ChildItem $work -Filter "$scene-0*.png" | Sort-Object Name)
        $pick = if ($frame -gt 0) { $frames[$frame - 1] } else { $frames[-1] }
        New-Item -ItemType Directory -Force $Stills | Out-Null
        ffmpeg -v error -y -i $pick.FullName -vf "crop=960:${height}:8:31" -frames:v 1 (Join-Path $Stills "$name.png")
    }
    # A scene whose window changes size (full screen): each picture fitted into the place a window has,
    # a window's picture cut to its content first as in Join-Scene, a full screen's scaled down whole.
    function Join-Fitted([string]$scene, [string]$backdrop, [double]$hold) {
        $frames = @(Get-ChildItem $work -Filter "$scene-0*.png" | Sort-Object Name)
        if (-not $frames) { throw "promo: no pictures for $scene" }
        $hold = [math]::Max($hold, ($least[$scene] ?? 0) - $frames.Count / $fps)
        $fitted = foreach ($f in $frames) {
            # A PNG's width: four bytes, high first, at byte 16.
            $head = [IO.File]::ReadAllBytes($f.FullName)[16..19]
            $width = ([int]$head[0] -shl 24) -bor ([int]$head[1] -shl 16) -bor ([int]$head[2] -shl 8) -bor [int]$head[3]
            $cut = if ($width -le 1000) { 'crop=960:620:8:31' } else { 'scale=960:620:force_original_aspect_ratio=decrease,pad=960:620:(ow-iw)/2:(oh-ih)/2:color=0x11131c' }
            $out = Join-Path $work "fit-$($f.Name)"
            ffmpeg -v error -y -i $f.FullName -vf $cut $out
            $out
        }
        $list = Join-Path $work "$scene.txt"
        $lines = foreach ($f in $fitted) { "file '$($f -replace '\\', '/')'"; "duration $([math]::Round(1 / $fps, 4))" }
        $lines += "file '$($fitted[-1] -replace '\\', '/')'"; $lines += "duration $hold"; $lines += "file '$($fitted[-1] -replace '\\', '/')'"
        [IO.File]::WriteAllLines($list, $lines)
        $clip = Join-Path $work "$scene.mp4"
        ffmpeg -v error -y -i $backdrop -f concat -safe 0 -i $list -filter_complex "[1:v]fps=$fps[w];[0:v][w]overlay=160:72,format=yuv420p,fade=t=in:st=0:d=0.3[v]" -map '[v]' -r $fps $clip
        $clip
    }
    function Join-Card([string]$card, [double]$seconds, [string]$name, [string]$part) {
        $seconds = [math]::Max($seconds, ($least[$part] ?? 0))
        $clip = Join-Path $work "$name.mp4"
        ffmpeg -v error -y -loop 1 -t $seconds -i $card -vf "format=yuv420p,fade=t=in:st=0:d=0.4,fade=t=out:st=$($seconds - 0.4):d=0.4" -r $fps $clip
        $clip
    }

    $clips = @()
    # 1. The name and what it is (the sixth video's cards are made for each language, after its scenes).
    if (-not $Only -and $Cut -ne 'sixth') {
        $title = Save-Card 'title' "<div style='height:720px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:26px'><div style='width:200px;height:200px'>$mark</div><div style='font-size:76px;font-weight:700;letter-spacing:-2px;color:#ece7dc'>Unify<b>Term</b></div><div style='font-size:30px;opacity:.9'>$($caption.subtitle)</div><div style='font-size:21px;opacity:.6'>$($caption.points)</div></div>"
        $clips += Join-Card $title 3.2 'c-title' 'title'
    }

    if ($Cut -eq 'first') {

    # 2. The same commands on Windows.
    $script:frame = 0
    $keys = (Typed 's2' "cat Cargo.toml | grep -n version") + "{ENTER}" + (Shots 's2' 10) + (Typed 's2' "echo '[1,2,3]' | jq add") + "{ENTER}" + (Shots 's2' 10) + (Typed 's2' "ls | wc -l") + "{ENTER}" + (Shots 's2' 8)
    Record 's2' "" $keys
    $clips += Join-Scene 's2' (Save-Backdrop 'b2' $caption.s2) 1.6
    Save-Still 's2' 'commands' 310

    # 3. The history, as you type.
    $script:frame = 0
    $seed = "git --version{ENTER}{WAIT:900}git log --oneline -3{ENTER}{WAIT:900}git show --stat HEAD{ENTER}{WAIT:900}cls{ENTER}{WAIT:700}"
    $keys = $seed + (Typed 's3' "git") + (Shots 's3' 6) + "{KEY:CTRL+N}" + (Shots 's3' 4) + "{KEY:CTRL+N}" + (Shots 's3' 6) + "{ENTER}" + (Shots 's3' 4) + "{ENTER}" + (Shots 's3' 10)
    Record 's3' "" $keys
    $clips += Join-Scene 's3' (Save-Backdrop 'b3' $caption.s3) 1.6
    # Frame 19: "git" typed, the list open, the second command chosen (3 + 6 + 4 + 6 pictures in).
    Save-Still 's3' 'history' 300 19

    # 4. Pictures and markdown.
    $script:frame = 0
    $keys = (Typed 's4' "ut view unifyterm.png --width 12") + "{ENTER}" + (Shots 's4' 12) + (Typed 's4' "ut md notes.md") + "{ENTER}" + (Shots 's4' 10)
    Record 's4' "" $keys
    $clips += Join-Scene 's4' (Save-Backdrop 'b4' $caption.s4) 1.8
    Save-Still 's4' 'media' 620

    # 5. What a command means (a model on this machine: tools/fake-model.ps1).
    $script:frame = 0
    $port = 8766
    $meanings = Join-Path $work 'meanings.json'
    [IO.File]::WriteAllText($meanings, (@{
        'tar' = 'the tape archiver: packs files into one archive'
        '-czf' = 'c: create an archive, z: compress it with gzip, f: into the file named next'
        'site.tgz' = 'the archive it writes'
        'public' = 'the folder that goes into it'
    } | ConvertTo-Json))
    $model = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\fake-model.ps1`" -Port $port -Log `"$(Join-Path $work 'model.jsonl')`" -DelaySeconds 0 -Meanings `"$meanings`"" -PassThru -WindowStyle Hidden
    Start-Sleep 2
    try {
        $env:UNIFYTERM_PROMO_KEY = 'promo'
        $ai = "[history]`ncandidates = false`n[ai]`nprovider = `"anthropic`"`nmodel = `"claude-haiku-5-5`"`nbase_url = `"http://localhost:$port`"`napi_key_env = `"UNIFYTERM_PROMO_KEY`"`nsuggest = false"
        $keys = (Typed 's5' "tar -czf site.tgz public") + (Shots 's5' 4) + "{KEY:CTRL+SHIFT+E}" + (Shots 's5' 18 100)
        Record 's5' $ai $keys @{ 'ai-consent' = "Anthropic claude-haiku-5-5 http://localhost:$port" }
    } finally { Stop-Process -Id $model.Id -Force -ErrorAction SilentlyContinue; Remove-Item Env:UNIFYTERM_PROMO_KEY -ErrorAction SilentlyContinue }
    $clips += Join-Scene 's5' (Save-Backdrop 'b5' $caption.s5) 1.6
    Save-Still 's5' 'explain' 300

    # 6. The agents beside the terminal (made-up agents, from the tests' fixture).
    $script:frame = 0
    $fixture = $demoFixture
    $ut = $demoUt
    $agents = "[agents]`nsidebar = true`ncommand = ['$ut', 'cat', '$fixture']"
    $keys = (Shots 's6' 4 200) + (Typed 's6' "cat notes.md | head -4") + "{ENTER}" + (Shots 's6' 8)
    Record 's6' $agents $keys
    $clips += Join-Scene 's6' (Save-Backdrop 'b6' $caption.s6) 1.6
    Save-Still 's6' 'agents' 330

    # 7. The settings screen: the font chosen from this system's, the window changes at once. The
    # settings file is on the demo drive (the screen names it); `ut setting` changes the one the window reads.
    $script:frame = 0
    $noColor = $env:NO_COLOR; Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
    try {
        $keys = (Typed 's7' "ut setting") + "{ENTER}" + (Shots 's7' 8 150) + "{ENTER}" + (Shots 's7' 6 150) + (Typed 's7' "courier") + (Shots 's7' 4 150) + "{ENTER}" + (Shots 's7' 12 150) + "q" + (Shots 's7' 4 150)
        Record 's7' "" $keys @{} "${drive}:\settings.toml"
    } finally { if ($null -ne $noColor) { $env:NO_COLOR = $noColor }; Remove-Item "${drive}:\settings.toml" -ErrorAction SilentlyContinue }
    $clips += Join-Scene 's7' (Save-Backdrop 'b7' $caption.s7) 1.6

    # 8. The commands in every shell, and the skill file that tells an agent about them. `ut shell enable`
    # itself is not run here: it would change this machine's profiles and PATH.
    $script:frame = 0
    $keys = (Typed 's8' "ut shell --help | head -3") + "{ENTER}" + (Shots 's8' 10) + (Typed 's8' "ut skill | head -4") + "{ENTER}" + (Shots 's8' 12)
    Record 's8' "" $keys
    $clips += Join-Scene 's8' (Save-Backdrop 'b8' $caption.s8) 1.8

    # 9. Full screen, and back.
    $script:frame = 0
    $keys = (Typed 's9' "ls") + "{ENTER}" + (Shots 's9' 4) + "{F11}" + (Shots 's9' 24 150) + "{F11}" + (Shots 's9' 8 150)
    Record 's9' "" $keys
    $clips += Join-Fitted 's9' (Save-Backdrop 'b9' $caption.s9) 1.0

    # 10. A newer version named in the row of tabs: what the check learned today is kept (update.json), so
    # nothing is asked of GitHub here. The version is one for the picture, after this one.
    $script:frame = 0
    $today = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    # The next minor version after the workspace's: a fixed one stops being newer once a release passes it.
    $current = [version][regex]::Match([IO.File]::ReadAllText((Join-Path $root 'Cargo.toml')), '(?m)^version = "([^"]+)"').Groups[1].Value
    $later = "$($current.Major).$($current.Minor + 1).0"
    $keys = (Shots 's10' 6 200) + (Typed 's10' "ut --version") + "{ENTER}" + (Shots 's10' 10)
    Record 's10' "[updates]`ncheck = true`n" $keys @{ 'update.json' = "{`"checked`": $today, `"latest`": `"$later`", `"dismissed`": null}" }
    $clips += Join-Scene 's10' (Save-Backdrop 'b10' $caption.s10) 1.8

    # For the site alone: one picture with two commands and a picture in the terminal.
    if ($Stills) {
        $script:frame = 0
        $keys = "cat Cargo.toml | grep -n version{ENTER}{WAIT:700}echo '[1,2,3]' | jq add{ENTER}{WAIT:700}ut view unifyterm.png --width 10{ENTER}{WAIT:1500}" + (Shots 'sh' 2 300)
        Record 'sh' "" $keys
        Save-Still 'sh' 'hero' 430

        # The settings screen, on a file of the demo folder's own (the picture names it: no path of this machine).
        # With colors: this script's own shell may ask for none (NO_COLOR), the picture is of what a person sees.
        $script:frame = 0
        [IO.File]::WriteAllText("${drive}:\config.toml", "[font]`nsize = 16`n")
        $noColor = $env:NO_COLOR; Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
        try { Record 'ss' "" ("ut setting --config config.toml{ENTER}{WAIT:1500}{DOWN}{WAIT:400}" + (Shots 'ss' 2 300) + "q{WAIT:500}") }
        finally { if ($null -ne $noColor) { $env:NO_COLOR = $noColor }; Remove-Item "${drive}:\config.toml" -ErrorAction SilentlyContinue }
        Save-Still 'ss' 'settings' 620
    }
    } elseif ($Cut -eq 'fifth') {
    # The fifth video: each plugin of ut-plugins, as it is released, from PROMO_PLUGINS (a checkout of
    # ut-plugins built with `cargo build --release --workspace --bins` and `--examples`). Nothing is of
    # this machine but the processes: docker and github are their tests' pretend docker and gh over
    # made-up worlds (tools/promo/), the calendars are made up and served on 127.0.0.1, the feed is
    # the owner's site's, Feishu is its demo's made-up chats. The procs scene shows this machine's
    # processes: look at every frame before the video goes out.
    # Each settings file names a key_command: no scene reads or makes a key in this machine's keychain.
    function Wanted([string]$scene) { -not $Only -or $Only -contains $scene }
    function Record-Fifth([string]$scene, [string]$toml, [string]$keys) {
        $config = "${drive}:\settings.toml"
        $noColor = $env:NO_COLOR; Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
        $secrets = "[secrets]`nkey_command = [`"cmd`", `"/c`", `"echo a key printed for the video only`"]`n"
        try { Record $scene ($toml + $secrets) $keys @{} $config }
        finally {
            if ($null -ne $noColor) { $env:NO_COLOR = $noColor }
            Remove-Item $config -ErrorAction SilentlyContinue
        }
    }
    function Theme([string]$name) { "[theme]`nname = `"$name`"`n" }
    $repo = $env:PROMO_PLUGINS
    if (-not $repo -or -not (Test-Path (Join-Path $repo 'target\release\unifyterm-docker.exe'))) {
        throw 'promo: PROMO_PLUGINS names no ut-plugins checkout built with cargo build --release (the fifth video records its plugins)'
    }
    # The plugins and the pretend programs on the demo drive: the settings name no path of this machine.
    $plugins = "${drive}:\plugins"; New-Item -ItemType Directory -Force $plugins | Out-Null
    foreach ($name in 'docker', 'procs', 'github', 'ics', 'rss', 'feishu') { Copy-Item (Join-Path $repo "target\release\unifyterm-$name.exe") $plugins }
    foreach ($name in 'fake_docker', 'fake_gh', 'fake_lark') { Copy-Item (Join-Path $repo "target\release\examples\$name.exe") $plugins }
    function Plugin([string]$name, [string]$settings) {
        "[plugins.$name]`ncommand = [`"${drive}:\\plugins\\unifyterm-$name.exe`"]`nbackground = true`npinned = true`n[plugins.$name.settings]`nlocale = `"en`"`n$settings"
    }

    # Docker: the made-up containers of a shop, their log, a container's CPU.
    if (Wanted 'docker') {
        $script:frame = 0
        $world = "${drive}:\docker-demo"
        $mover = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\promo\docker-world.ps1`" -Dir $world -Seconds 480" -PassThru -WindowStyle Hidden
        try {
            for ($i = 0; $i -lt 50 -and -not (Test-Path "$world\world.json"); $i++) { Start-Sleep -Milliseconds 100 }
            $toml = (Theme 'paper-dark') + (Plugin 'docker' "docker = [`"${drive}:\\plugins\\fake_docker.exe`", `"--fake-dir`", `"${drive}:\\docker-demo`"]`nrefresh_seconds = 2`n")
            # Five minutes before the view opens (no pictures taken): the charts have that much behind them,
            # a third of their 15 minutes. Enter closes the details (the CPU and memory columns show), the
            # cursor goes down from grafana to shop-api-1 (its log grows a line a second); ] from the log is the
            # CPU chart of every container.
            $keys = '{WAIT:300000}{KEY:CTRL+ALT+D}' + (Shots 'docker' 10 150) + '{ENTER}' + (Shots 'docker' 8 150) + '{DOWN}' + (Shots 'docker' 8 150) + '{KEY:L}' + (Shots 'docker' 22 200) + '{KEY:RBRACKET}' + (Shots 'docker' 20 250)
            Record-Fifth 'docker' $toml $keys
        } finally { Stop-Process -Id $mover.Id -Force -ErrorAction SilentlyContinue; Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
        $clips += Join-Scene 'docker' (Save-Backdrop 'b-docker' $caption.docker) 1.2
    }

    # Processes: this machine's, the busiest first, then the machine's charts with ].
    if (Wanted 'procs') {
        $script:frame = 0
        # Four busy processes of neutral names (procs' own spin example, renamed), the busiest: they head the
        # table. The rest of the rows are this machine's: the owner agreed to their names (2026-12-02); the
        # details, with a program's path, are closed before the first picture.
        $busy = "${drive}:\procs-demo"; New-Item -ItemType Directory -Force $busy | Out-Null
        $spinning = foreach ($name in 'shop-api', 'postgres', 'node', 'cargo') {
            Copy-Item (Join-Path $repo 'target\release\examples\spin.exe') "$busy\$name.exe"
            Start-Process "$busy\$name.exe" -ArgumentList 'busy 480 promo' -PassThru -WindowStyle Hidden
        }
        try {
            $toml = (Theme 'whale') + (Plugin 'procs' "refresh_seconds = 2`n")
            # Five minutes before the view opens, as the docker scene: the machine's charts have that much behind them.
            $keys = '{WAIT:300000}{KEY:CTRL+ALT+P}{WAIT:1500}{ENTER}' + (Shots 'procs' 16 200) + '{KEY:RBRACKET}' + (Shots 'procs' 18 250) + '{KEY:RBRACKET}' + (Shots 'procs' 12 250)
            Record-Fifth 'procs' $toml $keys
        } finally {
            $spinning | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Milliseconds 500
            Remove-Item $busy -Recurse -Force -ErrorAction SilentlyContinue
        }
        $clips += Join-Scene 'procs' (Save-Backdrop 'b-procs' $caption.procs) 1.2
    }

    # GitHub: the made-up notifications of acme/shop, one opened, then the pull requests with ].
    if (Wanted 'github') {
        $script:frame = 0
        $world = "${drive}:\gh-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Item "$PSScriptRoot\promo\github-world.json" "$world\world.json"
        $toml = (Theme 'paper-dark') + (Plugin 'github' "gh = [`"${drive}:\\plugins\\fake_gh.exe`", `"--fake-dir`", `"${drive}:\\gh-demo`"]`nmark_read = false`n")
        $keys = '{WAIT:3000}{KEY:CTRL+ALT+G}' + (Shots 'github' 14 150) + '{ENTER}' + (Shots 'github' 16 150) + '{KEY:RBRACKET}' + (Shots 'github' 8 150) + '{DOWN}' + (Shots 'github' 14 150)
        try { Record-Fifth 'github' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
        $clips += Join-Scene 'github' (Save-Backdrop 'b-github' $caption.github) 1.2
    }

    # Calendars: two made-up ones of this week, served on 127.0.0.1; the day, then the week.
    if (Wanted 'ics') {
        $script:frame = 0
        $served = "${drive}:\ics-demo"; New-Item -ItemType Directory -Force $served | Out-Null
        $monday = (Get-Date).Date.AddDays(-(([int](Get-Date).DayOfWeek + 6) % 7))
        function Get-Calendar([string]$name, [object[]]$events) {
            $lines = @('BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//UnifyTerm promo//EN', "X-WR-CALNAME:$name")
            $n = 0
            foreach ($event in $events) {
                $n++
                $start = $monday.AddDays($event[0]).AddHours($event[1]); $end = $start.AddMinutes($event[2])
                $lines += 'BEGIN:VEVENT', "UID:$name-$n@promo.invalid", "DTSTAMP:$($monday.ToString('yyyyMMdd'))T000000Z",
                    "DTSTART:$($start.ToString('yyyyMMddTHHmmss'))", "DTEND:$($end.ToString('yyyyMMddTHHmmss'))", "SUMMARY:$($event[3])"
                if ($event.Count -gt 4) { $lines += "LOCATION:$($event[4])" }
                $lines += 'END:VEVENT'
            }
            ($lines + 'END:VCALENDAR') -join "`r`n"
        }
        # Each event: the day from Monday, the hour, minutes, what, where.
        $team = [Collections.Generic.List[object[]]]::new()
        foreach ($day in 0..4) { $team.Add(@($day, 9.5, 15, 'Standup', 'Room 4')) }
        $team.Add(@(1, 14, 60, 'Release review', 'Room 2'))
        $team.Add(@(2, 11, 60, 'Design review: checkout'))
        $team.Add(@(3, 16, 45, 'Retro'))
        $team.Add(@(4, 10.5, 30, 'Ship 2.5'))
        $own = [Collections.Generic.List[object[]]]::new()
        $own.Add(@(1, 8, 30, 'Dentist'))
        $own.Add(@(2, 12.5, 60, 'Lunch with Alex', 'Noodle bar'))
        $own.Add(@(4, 18, 60, 'Climbing'))
        [IO.File]::WriteAllText("$served\team.ics", (Get-Calendar 'Team' $team))
        [IO.File]::WriteAllText("$served\me.ics", (Get-Calendar 'Me' $own))
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $server = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\promo\serve.ps1`" -Dir $served -Port $port -Seconds 120" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $calendars = "calendars = [`n  { name = `"Team`", url = `"http://127.0.0.1:$port/team.ics`", color = `"blue`" },`n  { name = `"Me`", url = `"http://127.0.0.1:$port/me.ics`", color = `"green`" },`n]`n"
            $toml = (Theme 'day') + (Plugin 'ics' $calendars)
            $keys = '{WAIT:3500}{KEY:CTRL+ALT+C}' + (Shots 'ics' 12 150) + '{KEY:J}' + (Shots 'ics' 6) + '{KEY:L}' + (Shots 'ics' 8) + '{KEY:W}' + (Shots 'ics' 16 150)
            Record-Fifth 'ics' $toml $keys
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $served -Recurse -Force -ErrorAction SilentlyContinue }
        $clips += Join-Scene 'ics' (Save-Backdrop 'b-ics' $caption.ics) 1.2
    }

    # RSS: the owner's site's feed (the network), its articles, one read as text.
    if (Wanted 'rss') {
        $script:frame = 0
        $toml = (Theme 'paper-dark') + (Plugin 'rss' "feeds = [`n  { url = `"https://dfine.tech/atom.xml`" },`n]`n")
        $keys = '{WAIT:5000}{KEY:CTRL+ALT+R}' + (Shots 'rss' 14 150) + '{DOWN}' + (Shots 'rss' 6) + '{ENTER}' + (Shots 'rss' 20 150)
        Record-Fifth 'rss' $toml $keys
        $clips += Join-Scene 'rss' (Save-Backdrop 'b-rss' $caption.rss) 1.2
    }

    # Feishu: its demo's made-up chats; one read, another, and the first again at once.
    if (Wanted 'feishu') {
        $script:frame = 0
        $world = "${drive}:\feishu-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Item (Join-Path $repo 'feishu\demo\world.json') $world -Force
        $toml = (Theme 'paper-dark') + "[plugins.feishu]`ncommand = [`"${drive}:\\plugins\\unifyterm-feishu.exe`"]`nbackground = true`npinned = true`n" +
            "[plugins.feishu.settings]`nlark_cli = [`"${drive}:\\plugins\\fake_lark.exe`", `"--fake-dir`", `"${drive}:\\feishu-demo`"]`nlocale = `"zh-CN`"`n"
        $keys = '{WAIT:3000}{KEY:CTRL+ALT+F}' + (Shots 'feishu' 12 150) + '{DOWN}' + (Shots 'feishu' 12 150) + '{DOWN}' + (Shots 'feishu' 12 150) + '{UP}' + (Shots 'feishu' 12 150)
        try { Record-Fifth 'feishu' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
        $clips += Join-Scene 'feishu' (Save-Backdrop 'b-feishu' $caption.feishu) 1.2
    }
    Remove-Item $plugins -Recurse -Force -ErrorAction SilentlyContinue
    } elseif ($Cut -eq 'sixth') {
    # The sixth video: every plugin of ut-plugins, from PROMO_PLUGINS (a checkout of ut-plugins at its
    # newest releases, built with `cargo build --release --workspace --bins --examples`). Each plugin is
    # shown over made-up data on the demo drive: the tests' pretend programs over made-up worlds (docker,
    # gh, lark; and the demo kits of tailscale, temporal, mcp, ssh, discovery), made-up repositories
    # (tools/promo/git-world.ps1), a made-up SQLite file (tools/promo/db-world.ps1), made-up calendars
    # served on 127.0.0.1, the owner's site's feed. The procs scene shows this machine's process names
    # (the owner agreed, 2026-12-02), with its details closed and its connections never opened; the files
    # scene never opens Places (it names the home folder). Look at every frame before the video goes out.
    # Each settings file names a key_command: no scene reads or makes a key in this machine's keychain.
    function Wanted([string]$scene) { -not $Only -or $Only -contains $scene }
    $scenes6 = [Collections.Generic.List[string]]::new()
    function Record-Plugin([string]$scene, [string]$toml, [string]$keys) {
        $config = "${drive}:\settings.toml"
        $noColor = $env:NO_COLOR; Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
        $secrets = "[secrets]`nkey_command = [`"cmd`", `"/c`", `"echo a key printed for the video only`"]`n"
        try { Record $scene ($toml + $secrets) $keys @{} $config }
        finally {
            if ($null -ne $noColor) { $env:NO_COLOR = $noColor }
            Remove-Item $config -ErrorAction SilentlyContinue
        }
        $scenes6.Add($scene)
    }
    function Theme([string]$name) { "[theme]`nname = `"$name`"`n" }
    $repo = $env:PROMO_PLUGINS
    if (-not $repo -or -not (Test-Path (Join-Path $repo 'target\release\unifyterm-git.exe'))) {
        throw 'promo: PROMO_PLUGINS names no ut-plugins checkout built with cargo build --release --workspace --bins --examples (the sixth video records its plugins)'
    }
    # The plugins and the pretend programs on the demo drive: the settings name no path of this machine.
    $plugins = "${drive}:\plugins"; New-Item -ItemType Directory -Force $plugins | Out-Null
    Get-ChildItem (Join-Path $repo 'target\release') -Filter 'unifyterm-*.exe' | Copy-Item -Destination $plugins
    Get-ChildItem (Join-Path $repo 'target\release\examples') -Filter 'fake_*.exe' | Copy-Item -Destination $plugins
    $names6 = @(Get-ChildItem $plugins -Filter 'unifyterm-*.exe' | ForEach-Object { $_.BaseName -replace '^unifyterm-', '' })
    function Plugin([string]$name, [string]$settings, [string]$locale = 'en') {
        "[plugins.$name]`ncommand = [`"${drive}:\\plugins\\unifyterm-$name.exe`"]`nbackground = true`npinned = true`n[plugins.$name.settings]`nlocale = `"$locale`"`n$settings"
    }
    # The one plugin of a scene, opened from the plugins' page (each scene's settings have that one alone).
    $open = '{WAIT:2500}{KEY:CTRL+SHIFT+P}{WAIT:1500}{ENTER}'

    # The plugins' page: every plugin installed, one after another with what it is and does.
    if (Wanted 'page') {
        $script:frame = 0
        $toml = (Theme 'paper-dark') + (($names6 | ForEach-Object { "[plugins.$_]`ncommand = [`"${drive}:\\plugins\\unifyterm-$_.exe`"]`n" }) -join '')
        $keys = '{WAIT:2500}{KEY:CTRL+SHIFT+P}' + (Shots 'page' 14 150) + ((1..5 | ForEach-Object { '{KEY:J}' + (Shots 'page' 7 150) }) -join '')
        Record-Plugin 'page' $toml $keys
    }

    # Docker: the made-up containers of a shop, the CPU chart under them, a container's log.
    if (Wanted 'docker') {
        $script:frame = 0
        $world = "${drive}:\docker-demo"
        $mover = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\promo\docker-world.ps1`" -Dir $world -Seconds 480" -PassThru -WindowStyle Hidden
        try {
            for ($i = 0; $i -lt 50 -and -not (Test-Path "$world\world.json"); $i++) { Start-Sleep -Milliseconds 100 }
            $toml = (Theme 'paper-dark') + (Plugin 'docker' "docker = [`"${drive}:\\plugins\\fake_docker.exe`", `"--fake-dir`", `"${drive}:\\docker-demo`"]`nrefresh_seconds = 2`n")
            # Five minutes before the view opens (no pictures taken): the charts have that much behind them.
            # The containers with the CPU chart under them, the cursor down two (the chart follows), then l: the log.
            $keys = '{WAIT:300000}' + $open + (Shots 'docker' 16 150) + '{KEY:J}' + (Shots 'docker' 14 150) + '{KEY:J}' + (Shots 'docker' 14 150) + '{KEY:L}' + (Shots 'docker' 18 200)
            Record-Plugin 'docker' $toml $keys
        } finally { Stop-Process -Id $mover.Id -Force -ErrorAction SilentlyContinue; Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Processes: this machine's, four busy ones of neutral names first; then the machine's charts.
    if (Wanted 'procs') {
        $script:frame = 0
        $busy = "${drive}:\procs-demo"; New-Item -ItemType Directory -Force $busy | Out-Null
        $spinning = foreach ($name in 'shop-api', 'postgres', 'node', 'cargo') {
            Copy-Item (Join-Path $repo 'target\release\examples\spin.exe') "$busy\$name.exe"
            Start-Process "$busy\$name.exe" -ArgumentList 'busy 480 promo' -PassThru -WindowStyle Hidden
        }
        try {
            $toml = (Theme 'paper-dark') + (Plugin 'procs' "refresh_seconds = 2`n")
            # A narrower window: the table hides its User column (this machine's account name). The details (a
            # program's path) closed with Enter before the first picture; the four busy ones lead (Busy would show
            # none: one spinning thread is a few percent of this machine). Then the views' tabs are clicked, not counted
            # with ] (] ] ] landed on the memory chart twice and once on the listening ports, which show this
            # machine's addresses; the connections and the listening ports must never be shown): CPU, then memory.
            # The points are of this window's size (860 by 680): the processes' view has a line of numbers over it.
            $keys = '{SIZE:860,680}{WAIT:300000}' + $open + '{WAIT:1500}{ENTER}{WAIT:1200}' + (Shots 'procs' 16 200) + '{CLICK:122,153}{WAIT:800}' + (Shots 'procs' 18 250) + '{CLICK:177,122}{WAIT:800}' + (Shots 'procs' 12 250)
            Record-Plugin 'procs' $toml $keys
            # Under the four busy ones, the table lists this machine's other programs (a proxy, keepane...): their
            # names are blurred in the table's 16 pictures, the rows from the fifth down (in the window's picture,
            # before Join-Scene -Fit scales it: the name column from x 254, the fifth row's top at y 303 to the table's foot at 486).
            foreach ($f in Get-ChildItem $work -Filter 'procs-0*.png' | Sort-Object Name | Select-Object -First 16) {
                $blurred = Join-Path $work "blur-$($f.Name)"
                ffmpeg -v error -y -i $f.FullName -filter_complex '[0:v]split[a][b];[b]crop=246:183:254:303,boxblur=10:3[c];[a][c]overlay=254:303' $blurred
                Move-Item -Force $blurred $f.FullName
            }
        } finally {
            $spinning | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Milliseconds 500
            Remove-Item $busy -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # A demo kit's file with its times moved by as much as now is from the kits' own now, 2026-12-09 10:00 UTC
    # (their READMEs: the times are written around it). Recorded at another hour, they would show times to come
    # or days gone; a time after it (a key that expires soon) stays as far after now. Only times of this century
    # move: 0001-01-01 (Go's zero time) means "never".
    function Copy-Moved([string]$from, [string]$to) {
        $text = [IO.File]::ReadAllText($from)
        $pattern = '2\d{3}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z'
        $culture = [Globalization.CultureInfo]::InvariantCulture
        $utc = [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal
        $shift = [DateTime]::UtcNow - [DateTime]::new(2026, 12, 9, 10, 0, 0, [DateTimeKind]::Utc)
        $moved = [regex]::Replace($text, $pattern, {
                param($m)
                $when = [DateTime]::Parse($m.Value, $culture, $utc).Add($shift)
                if ($m.Groups[1].Success) { $when.ToString('yyyy-MM-ddTHH:mm:ss.fffZ', $culture) } else { $when.ToString('yyyy-MM-ddTHH:mm:ssZ', $culture) }
            }.GetNewClosure())
        [IO.File]::WriteAllText($to, $moved)
    }

    # GitHub: its demo kit (acme/shop): the notifications, one opened, then the pull requests.
    if (Wanted 'github') {
        $script:frame = 0
        $world = "${drive}:\gh-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Moved (Join-Path $repo 'github\demo\world.json') "$world\world.json"
        $toml = (Theme 'paper-dark') + (Plugin 'github' "gh = [`"${drive}:\\plugins\\fake_gh.exe`", `"--fake-dir`", `"${drive}:\\gh-demo`"]`nmark_read = false`n")
        $keys = $open + '{WAIT:1500}' + (Shots 'github' 14 150) + '{ENTER}' + (Shots 'github' 20 150) + '{KEY:RBRACKET}' + (Shots 'github' 8 150) + '{KEY:J}{WAIT:200}{KEY:J}' + (Shots 'github' 10 150) + '{KEY:SHIFT+A}' + (Shots 'github' 18 150)
        try { Record-Plugin 'github' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Tailscale: its demo kit (a made-up tailnet, example.com): the machines, one pinged through a relay.
    # Never w (it opens Tailscale's real admin console); the ssh setting only prints.
    if (Wanted 'tailscale') {
        $script:frame = 0
        $world = "${drive}:\tailscale-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Moved (Join-Path $repo 'tailscale\demo\status.json') "$world\status.json"
        Copy-Item (Join-Path $repo 'tailscale\demo\ping.json') $world
        $toml = (Theme 'paper-dark') + (Plugin 'tailscale' ("tailscale = [`"${drive}:\\plugins\\fake_tailscale.exe`", `"--fake-dir`", `"${drive}:\\tailscale-demo`"]`n" +
                "ssh = [`"cmd`", `"/c`", `"echo`", `"ssh`"]`n"))
        $keys = $open + (Shots 'tailscale' 14 150) + '{KEY:J}' + (Shots 'tailscale' 8 150) + '{KEY:J}' + (Shots 'tailscale' 8 150) + '{KEY:P}' + (Shots 'tailscale' 18 150)
        try { Record-Plugin 'tailscale' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Temporal: its demo kit (a shop's workflows): the stuck one's why, its history as a timeline, the queues.
    # Never w (the kit has no Web UI); nothing is written (writes stay off).
    if (Wanted 'temporal') {
        $script:frame = 0
        $world = "${drive}:\temporal-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Moved (Join-Path $repo 'temporal\demo\world.json') "$world\world.json"
        $toml = (Theme 'paper-dark') + (Plugin 'temporal' "temporal = [`"${drive}:\\plugins\\fake_temporal.exe`", `"--fake-dir`", `"${drive}:\\temporal-demo`"]`n")
        $keys = $open + '{WAIT:1500}' + (Shots 'temporal' 14 150) + ('{KEY:J}{WAIT:250}' * 4) + (Shots 'temporal' 18 150) + '{KEY:T}' + (Shots 'temporal' 18 150) + '{ESC}{WAIT:400}{KEY:RBRACKET}' + (Shots 'temporal' 14 150)
        try { Record-Plugin 'temporal' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # MCP: its demo kit (four agents' files naming the pretend server) in a home folder of the demo drive, so a
    # server's details name no path of this machine; every server probed, one's tools.
    if (Wanted 'mcp') {
        $script:frame = 0
        $home6 = "${drive}:\mcp-home"
        Copy-Item (Join-Path $repo 'mcp\demo\home') $home6 -Recurse -Force
        $fake = "${drive}:/plugins/fake_mcp.exe"
        Get-ChildItem -LiteralPath $home6 -Recurse -Force -File | ForEach-Object {
            [IO.File]::WriteAllText($_.FullName, [IO.File]::ReadAllText($_.FullName).Replace('@FAKE_MCP@', $fake))
        }
        $toml = (Theme 'paper-dark') + (Plugin 'mcp' "home = `"${drive}:/mcp-home`"`napp_data = `"${drive}:/mcp-home`"`nprobe_seconds = 5`n")
        $keys = $open + (Shots 'mcp' 10 150) + '{KEY:SHIFT+P}' + (Shots 'mcp' 28 250) + '{KEY:J}' + (Shots 'mcp' 22 150)
        try { Record-Plugin 'mcp' $toml $keys } finally { Remove-Item $home6 -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # SSH: its demo kit (a made-up SSH folder, the pretend ssh and ssh-add, banners on 127.0.0.1 2201 to 2203):
    # every host probed, a tunnel started, the keys.
    if (Wanted 'ssh') {
        $script:frame = 0
        $world = "${drive}:\ssh-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Item (Join-Path $repo 'ssh\demo\ssh') $world -Recurse -Force
        Copy-Item (Join-Path $repo 'ssh\demo\agent.txt') $world
        $banners = Start-Process pwsh -ArgumentList "-NoProfile -File `"$(Join-Path $repo 'ssh\demo\banners.ps1')`" -Seconds 300" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $fake = "`"${drive}:\\plugins\\fake_ssh.exe`""
            $log = "`"--log`", `"${drive}:\\ssh-demo\\calls.log`""
            $toml = (Theme 'paper-dark') + (Plugin 'ssh' ("folder = `"${drive}:/ssh-demo/ssh`"`nssh = [$fake, `"--as`", `"ssh`", $log]`n" +
                    "ssh_add = [$fake, `"--as`", `"ssh-add`", $log, `"--agent`", `"${drive}:\\ssh-demo\\agent.txt`"]`n"))
            $keys = $open + (Shots 'ssh' 10 150) + '{KEY:SHIFT+P}' + (Shots 'ssh' 30 200) + '{KEY:RBRACKET}' + (Shots 'ssh' 8 150) + '{KEY:U}' + (Shots 'ssh' 26 150) +
                '{KEY:RBRACKET}' + (Shots 'ssh' 14 150)
            Record-Plugin 'ssh' $toml $keys
        } finally { Stop-Process -Id $banners.Id -Force -ErrorAction SilentlyContinue; Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Discovery: its demo kit (a pretend Nacos on 127.0.0.1, the pretend grpcurl): the services and their
    # instances, one service's instances probed, its methods.
    if (Wanted 'discovery') {
        $script:frame = 0
        $world = "${drive}:\nacos-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Item (Join-Path $repo 'discovery\demo\nacos.ps1'), (Join-Path $repo 'discovery\demo\services.json') $world
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $nacos = Start-Process pwsh -ArgumentList "-NoProfile -File `"$world\nacos.ps1`" -Port $port -Seconds 300" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $toml = (Theme 'paper-dark') + (Plugin 'discovery' ("grpcurl = `"${drive}:\\plugins\\fake_grpcurl.exe`"`n" +
                    "registries = [`n  { name = `"dev`", address = `"http://127.0.0.1:$port`", namespace = `"dev`" },`n]`n"))
            $keys = $open + (Shots 'discovery' 14 150) + '{KEY:P}' + (Shots 'discovery' 12 150) + '{KEY:J}' + (Shots 'discovery' 10 150) + '{KEY:J}' + (Shots 'discovery' 10 150)
            Record-Plugin 'discovery' $toml $keys
        } finally { Stop-Process -Id $nacos.Id -Force -ErrorAction SilentlyContinue; Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Databases: a made-up shop's SQLite file; the tables as a tree, a table's rows (v), a statement written in the form (r) and its result.
    if (Wanted 'db') {
        $script:frame = 0
        pwsh -NoProfile -File "$PSScriptRoot\promo\db-world.ps1" -Out "${drive}:\shop.db" | Out-Null
        $toml = (Theme 'paper-dark') + (Plugin 'db' "[[plugins.db.settings.connections]]`nname = `"shop`"`nengine = `"sqlite`"`naddress = `"${drive}:\\shop.db`"`n")
        $keys = $open + (Shots 'db' 8 150) + '{KEY:RBRACKET}' + (Shots 'db' 10 150) + ('{KEY:J}{WAIT:150}' * 5) + (Shots 'db' 8 150) + '{KEY:V}' + (Shots 'db' 16 150) +
            '{KEY:R}' + (Shots 'db' 6 150) + '{TAB}{ENTER}' + 'select customer, status, total from order_totals order by total desc limit 8' + (Shots 'db' 8 150) + '{ESC}{KEY:CTRL+ENTER}' + (Shots 'db' 12 150)
        try { Record-Plugin 'db' $toml $keys } finally { Remove-Item "${drive}:\shop.db" -ErrorAction SilentlyContinue }
    }

    # Git: the made-up repositories of the shop, those with work left first; one's changes.
    if (Wanted 'git') {
        $script:frame = 0
        pwsh -NoProfile -File "$PSScriptRoot\promo\git-world.ps1" -Dir "${drive}:\src" | Out-Null
        $toml = (Theme 'paper-dark') + (Plugin 'git' "roots = [`"${drive}:\\src`"]`n")
        $keys = $open + (Shots 'git' 12 150) + '{KEY:J}' + (Shots 'git' 12 150) + '{KEY:RBRACKET}' + (Shots 'git' 6 150) + '{KEY:J}{KEY:J}{ENTER}' + (Shots 'git' 18 150)
        try { Record-Plugin 'git' $toml $keys } finally { Remove-Item "${drive}:\src", "${drive}:\src-upstreams" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Files: the made-up repositories as folders, into one with l, a file shown beside, back up with h.
    if (Wanted 'files') {
        $script:frame = 0
        pwsh -NoProfile -File "$PSScriptRoot\promo\git-world.ps1" -Dir "${drive}:\src" | Out-Null
        $toml = (Theme 'paper-dark') + (Plugin 'files' "start = `"${drive}:\\src`"`n")
        # shop-api (the third row), then its src (its first row), main.rs shown beside; h back up to shop-api.
        $keys = $open + (Shots 'files' 10 150) + '{KEY:J}{KEY:J}' + (Shots 'files' 8 150) + '{KEY:L}' + (Shots 'files' 10 150) + '{KEY:L}' + (Shots 'files' 10 150) +
            '{KEY:J}' + (Shots 'files' 14 150) + '{KEY:J}' + (Shots 'files' 10 150) + '{KEY:H}' + (Shots 'files' 12 150)
        try { Record-Plugin 'files' $toml $keys } finally { Remove-Item "${drive}:\src", "${drive}:\src-upstreams" -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Calendars: two made-up ones of this week, served on 127.0.0.1; the day, then the week.
    if (Wanted 'ics') {
        $script:frame = 0
        $served = "${drive}:\ics-demo"; New-Item -ItemType Directory -Force $served | Out-Null
        $monday = (Get-Date).Date.AddDays(-(([int](Get-Date).DayOfWeek + 6) % 7))
        function Get-Calendar([string]$name, [object[]]$events) {
            $lines = @('BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//UnifyTerm promo//EN', "X-WR-CALNAME:$name")
            $n = 0
            foreach ($event in $events) {
                $n++
                $start = $monday.AddDays($event[0]).AddHours($event[1]); $end = $start.AddMinutes($event[2])
                $lines += 'BEGIN:VEVENT', "UID:$name-$n@promo.invalid", "DTSTAMP:$($monday.ToString('yyyyMMdd'))T000000Z",
                    "DTSTART:$($start.ToString('yyyyMMddTHHmmss'))", "DTEND:$($end.ToString('yyyyMMddTHHmmss'))", "SUMMARY:$($event[3])"
                if ($event.Count -gt 4) { $lines += "LOCATION:$($event[4])" }
                $lines += 'END:VEVENT'
            }
            ($lines + 'END:VCALENDAR') -join "`r`n"
        }
        $team = [Collections.Generic.List[object[]]]::new()
        foreach ($day in 0..4) { $team.Add(@($day, 9.5, 15, 'Standup', 'Room 4')) }
        $team.Add(@(1, 14, 60, 'Release review', 'Room 2'))
        $team.Add(@(2, 11, 60, 'Design review: checkout'))
        $team.Add(@(3, 16, 45, 'Retro'))
        $team.Add(@(4, 10.5, 30, 'Ship 2.5'))
        $own = [Collections.Generic.List[object[]]]::new()
        $own.Add(@(1, 8, 30, 'Dentist'))
        $own.Add(@(2, 12.5, 60, 'Lunch with Alex', 'Noodle bar'))
        $own.Add(@(4, 18, 60, 'Climbing'))
        [IO.File]::WriteAllText("$served\team.ics", (Get-Calendar 'Team' $team))
        [IO.File]::WriteAllText("$served\me.ics", (Get-Calendar 'Me' $own))
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $server = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\promo\serve.ps1`" -Dir $served -Port $port -Seconds 120" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $calendars = "calendars = [`n  { name = `"Team`", url = `"http://127.0.0.1:$port/team.ics`", color = `"blue`" },`n  { name = `"Me`", url = `"http://127.0.0.1:$port/me.ics`", color = `"green`" },`n]`n"
            $toml = (Theme 'day') + (Plugin 'ics' $calendars)
            $keys = $open + (Shots 'ics' 12 150) + '{KEY:J}' + (Shots 'ics' 6) + '{KEY:L}' + (Shots 'ics' 8) + '{KEY:W}' + (Shots 'ics' 16 150)
            Record-Plugin 'ics' $toml $keys
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $served -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # RSS: a made-up team blog's feed served on 127.0.0.1 (no network, nothing of anyone's), its articles,
    # the unread first, one read as text.
    if (Wanted 'rss') {
        $script:frame = 0
        $served = "${drive}:\rss-demo"; New-Item -ItemType Directory -Force $served | Out-Null
        $now = [DateTime]::UtcNow
        $posts = @(
            @('Order totals in 2.5', 'Orders now show their total as you add items, and the receipt lists each line.', 1),
            @('How we cut the checkout''s time in half', 'Three slow queries, one missing index, and a cache we did not need. What we measured and what we changed.', 2),
            @('Free shipping week', 'From Monday to Sunday, every order ships free. Here is how the banner and the totals know.', 3),
            @('Moving the shop to Postgres 16', 'The steps, the one rollback, and what we would do again.', 5),
            @('A year of the shop''s API', 'What the API serves now, what we took out, and what comes next.', 9)
        )
        $entries = foreach ($i in 0..($posts.Count - 1)) {
            $p = $posts[$i]; $when = $now.AddDays(-$p[2]).ToString('yyyy-MM-ddTHH:mm:ssZ')
            "<entry><title>$([Security.SecurityElement]::Escape($p[0]))</title><id>urn:promo:post-$i</id><link href=`"http://127.0.0.1/posts/$i`"/><updated>$when</updated><published>$when</published><author><name>Shop team</name></author><content type=`"html`">$([Security.SecurityElement]::Escape("<p>$($p[1])</p><p>$($p[1])</p>"))</content></entry>"
        }
        [IO.File]::WriteAllText("$served\atom.xml", "<?xml version=`"1.0`" encoding=`"utf-8`"?><feed xmlns=`"http://www.w3.org/2005/Atom`"><title>Shop engineering</title><id>urn:promo:feed</id><updated>$($now.ToString('yyyy-MM-ddTHH:mm:ssZ'))</updated>$($entries -join '')</feed>")
        $port = Get-Random -Minimum 20000 -Maximum 40000
        $server = Start-Process pwsh -ArgumentList "-NoProfile -File `"$PSScriptRoot\promo\serve.ps1`" -Dir $served -Port $port -Seconds 120" -PassThru -WindowStyle Hidden
        try {
            Start-Sleep -Seconds 2
            $toml = (Theme 'paper-dark') + (Plugin 'rss' "feeds = [`n  { url = `"http://127.0.0.1:$port/atom.xml`" },`n]`n")
            $keys = '{WAIT:1500}' + $open + (Shots 'rss' 14 150) + '{KEY:J}' + (Shots 'rss' 6) + '{ENTER}' + (Shots 'rss' 20 150)
            Record-Plugin 'rss' $toml $keys
        } finally { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue; Remove-Item $served -Recurse -Force -ErrorAction SilentlyContinue }
    }

    # Feishu: its demo's made-up chats; one read, another; then its calendar by the week.
    if (Wanted 'feishu') {
        $script:frame = 0
        $world = "${drive}:\feishu-demo"; New-Item -ItemType Directory -Force $world | Out-Null
        Copy-Item (Join-Path $repo 'feishu\demo\world.json') $world -Force
        $toml = (Theme 'paper-dark') + (Plugin 'feishu' "lark_cli = [`"${drive}:\\plugins\\fake_lark.exe`", `"--fake-dir`", `"${drive}:\\feishu-demo`"]`n" 'zh-CN')
        $keys = $open + (Shots 'feishu' 12 150) + '{DOWN}' + (Shots 'feishu' 12 150) + '{DOWN}' + (Shots 'feishu' 12 150) + '{KEY:RBRACKET}' + (Shots 'feishu' 10 150) + '{KEY:W}' + (Shots 'feishu' 14 150)
        try { Record-Plugin 'feishu' $toml $keys } finally { Remove-Item $world -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Remove-Item $plugins -Recurse -Force -ErrorAction SilentlyContinue

    # Each language's video: its cards and captions, the scenes in their order, a short crossfade between
    # each two, its voice (each line starting 0.3 s into its part, the overlap taken off the part before),
    # the quiet pad under it, lower while the voice speaks. Then the short English cut for X, and its GIF.
    $fade = 0.5
    $order6 = @('page', 'docker', 'procs', 'github', 'tailscale', 'temporal', 'mcp', 'ssh', 'discovery', 'db', 'git', 'files', 'ics', 'rss', 'feishu') | Where-Object { $scenes6.Contains($_) }
    $xOrder = @('page', 'docker', 'github', 'git', 'files', 'feishu') | Where-Object { $scenes6.Contains($_) }
    function Join-Faded([string[]]$parts, [string]$language, [string]$out) {
        $clipOf = @{}
        foreach ($part in $parts) { $clipOf[$part] = Join-Path $work "c6-$language-$part.mp4" }
        $spans = @($parts | ForEach-Object { [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $clipOf[$_]) })
        $inputs = @($parts | ForEach-Object { '-i'; $clipOf[$_] })
        # Where each part begins (each the overlap earlier than the end of the one before): OUT/<name>.chapters.txt, for a
        # description's chapters.
        $begin = 0.0
        $chapters = for ($i = 0; $i -lt $parts.Count; $i++) {
            '{0:00}:{1:00} {2}' -f [math]::Floor($begin / 60), [math]::Floor($begin % 60), $parts[$i]
            $begin += $spans[$i] - $fade
        }
        [IO.File]::WriteAllLines([IO.Path]::ChangeExtension($out, '.chapters.txt'), @($chapters))
        # One part alone (-Only with one scene): nothing to fade into.
        $filter = if ($parts.Count -eq 1) { '[0:v]null[v]' } else { '' }; $last = '[0:v]'; $at = 0.0
        for ($i = 1; $i -lt $parts.Count; $i++) {
            $at += $spans[$i - 1] - $fade
            $next = if ($i -eq $parts.Count - 1) { '[v]' } else { "[x$i]" }
            $filter += "$last[$($i):v]xfade=transition=fade:duration=${fade}:offset=$([math]::Round($at, 3))$next;"
            $last = $next
        }
        $silent = Join-Path $work "silent6-$language-$([IO.Path]::GetFileNameWithoutExtension($out)).mp4"
        ffmpeg -v error -y @inputs -filter_complex $filter.TrimEnd(';') -map '[v]' -c:v libx264 -preset slow -crf 20 -pix_fmt yuv420p -r $fps $silent
        # The voice: each part's line over its part, the part before the overlap long (the last whole).
        $pieces = for ($i = 0; $i -lt $parts.Count; $i++) {
            $span = if ($i -lt $parts.Count - 1) { $spans[$i] - $fade } else { $spans[$i] }
            $piece = Join-Path $work "v6-$language-$($parts[$i]).wav"
            $said = @(Get-ChildItem $work -Filter "say-$language-$($parts[$i]).*")[0].FullName
            ffmpeg -v error -y -i $said -af "adelay=300|300,apad=whole_dur=$span,atrim=0:$span" -ar 48000 -ac 2 $piece
            "file '$($piece -replace '\\', '/')'"
        }
        $voiceList = Join-Path $work "v6-$language.txt"; [IO.File]::WriteAllLines($voiceList, @($pieces))
        $voice = Join-Path $work "v6-$language.wav"
        ffmpeg -v error -y -f concat -safe 0 -i $voiceList -c copy $voice
        $seconds = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $silent)
        $pad = Join-Path $work "pad6-$language.wav"
        pwsh -NoProfile -File (Join-Path $PSScriptRoot 'promo\music.ps1') -Seconds $seconds -Out $pad
        $ducked = '[1:a]asplit=2[v][key];[2:a][key]sidechaincompress=threshold=0.02:ratio=8:attack=30:release=500[bed];[v][bed]amix=inputs=2:normalize=0:duration=first[a]'
        ffmpeg -v error -y -i $silent -i $voice -i $pad -filter_complex $ducked -map 0:v -map '[a]' -c:v copy -c:a aac -b:a 160k -shortest -movflags +faststart $out
        "promo: {0} ({1:N1} s)" -f $out, [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $out)
    }
    foreach ($language in $captions6.Keys) {
        $words = $captions6[$language]
        # The cards and each scene on its backdrop, in this language. A clip lasts as its line needs, with the overlap.
        $title = Save-Card "title-$language" "<div style='height:720px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:26px'><div style='width:200px;height:200px'>$mark</div><div style='font-size:76px;font-weight:700;letter-spacing:-2px;color:#ece7dc'>Unify<b>Term</b></div><div style='font-size:30px;opacity:.9'>$($words.subtitle)</div><div style='font-size:21px;opacity:.6'>$($words.points)</div></div>"
        Copy-Item (Join-Card $title 3.6 "card-title-$language" 'title') (Join-Path $work "c6-$language-title.mp4") -Force
        foreach ($scene in $order6) {
            Copy-Item (Join-Scene $scene (Save-Backdrop "b6-$scene-$language" $words[$scene]) 1.4 -Fit:($scene -eq 'procs')) (Join-Path $work "c6-$language-$scene.mp4") -Force
        }
        $end = Save-Card "end-$language" "<div style='height:720px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:20px'><div style='display:flex;align-items:center;gap:18px'><div style='width:84px;height:84px'>$mark</div><div style='font-size:56px;font-weight:700;letter-spacing:-1.5px;color:#ece7dc'>Unify<b>Term</b></div></div><div style='font-size:28px'>$($words.install_end)</div><div style='font-size:26px;line-height:1.7;text-align:center'><b>https://dfine.tech/unifyterm/</b><br>https://github.com/newdee/unifyterm</div></div>"
        Copy-Item (Join-Card $end 3.8 "card-end-$language" 'end') (Join-Path $work "c6-$language-end.mp4") -Force
        $parts = if ($Only) { @($order6) } else { @('title') + $order6 + @('end') }
        Join-Faded $parts $language (Join-Path $Out "unifyterm-promo-6-$language.mp4")
        # X takes at most 2:20 from most accounts: a short English cut of the scenes that show the most.
        if ($language -eq 'en' -and -not $Only) {
            $x = Join-Path $Out 'unifyterm-promo-6-x.mp4'
            Join-Faded (@('title') + $xOrder + @('end')) $language $x
            $gif = Join-Path $Out 'unifyterm-promo-6-x.gif'
            ffmpeg -v error -y -i $x -t 40 -vf "fps=8,scale=800:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle" $gif
            "promo: {0} ({1:N1} MB)" -f $gif, ((Get-Item $gif).Length / 1MB)
        }
    }
    }

    # 7. How to get it.
    if (-not $Only -and $Cut -ne 'sixth') {
        $end = Save-Card 'end' "<div style='height:720px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:20px'><div style='display:flex;align-items:center;gap:18px'><div style='width:84px;height:84px'>$mark</div><div style='font-size:56px;font-weight:700;letter-spacing:-1.5px;color:#ece7dc'>Unify<b>Term</b></div></div><div style='font-size:28px'>$(if ($Cut -eq 'fifth') { $caption.install_end } else { $caption.install })</div><div style='font-size:26px;line-height:1.7;text-align:center'><b>https://dfine.tech/unifyterm/</b><br>https://github.com/newdee/unifyterm</div></div>"
        $clips += Join-Card $end 3.4 'c-end' 'end'
    }

    # All of it, then the GIF (the sixth video made its own above).
    if ($Cut -ne 'sixth') {
    $name = if ($Only) { 'unifyterm-promo-try' } elseif ($Cut -eq 'fifth') { 'unifyterm-promo-5' } else { 'unifyterm-promo' }
    $list = Join-Path $work 'all.txt'
    [IO.File]::WriteAllLines($list, @($clips | ForEach-Object { "file '$($_ -replace '\\', '/')'" }))
    $mp4 = Join-Path $Out "$name.mp4"
    ffmpeg -v error -y -f concat -safe 0 -i $list -c:v libx264 -preset slow -crf 20 -pix_fmt yuv420p -movflags +faststart $mp4
    # The fifth video has a quiet pad under it (tools/promo/music.ps1, made here): under the pictures alone,
    # and under each voice, lower still while the voice speaks.
    $pad = $null
    if ($Cut -eq 'fifth') {
        $pad = Join-Path $work 'pad.wav'
        $seconds = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $mp4)
        pwsh -NoProfile -File (Join-Path $PSScriptRoot 'promo\music.ps1') -Seconds $seconds -Out $pad
        $silent = Join-Path $work 'silent.mp4'
        Move-Item $mp4 $silent
        ffmpeg -v error -y -i $silent -i $pad -map 0:v -map 1:a -c:v copy -c:a aac -b:a 160k -shortest -movflags +faststart $mp4
    }
    $gif = Join-Path $Out "$name.gif"
    ffmpeg -v error -y -i $mp4 -vf "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle" $gif
    # Each language's voice over the same pictures: a part's line starts 0.3 s into its clip, silence fills the rest.
    if ($Narrate) {
        foreach ($language in $narration.Keys) {
            $pieces = foreach ($clip in $clips) {
                $part = [IO.Path]::GetFileNameWithoutExtension($clip) -replace '^c-', ''
                $span = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $clip)
                $piece = Join-Path $work "voice-$language-$part.wav"
                $said = @(Get-ChildItem $work -Filter "say-$language-$part.*")[0].FullName
                ffmpeg -v error -y -i $said -af "adelay=300|300,apad=whole_dur=$span,atrim=0:$span" -ar 48000 -ac 2 $piece
                "file '$($piece -replace '\\', '/')'"
            }
            $voiceList = Join-Path $work "voice-$language.txt"; [IO.File]::WriteAllLines($voiceList, @($pieces))
            $voice = Join-Path $work "voice-$language.wav"
            ffmpeg -v error -y -f concat -safe 0 -i $voiceList -c copy $voice
            $spoken = Join-Path $Out "$name-$language.mp4"
            if ($pad) {
                $ducked = '[1:a]asplit=2[v][key];[2:a][key]sidechaincompress=threshold=0.02:ratio=8:attack=30:release=500[bed];[v][bed]amix=inputs=2:normalize=0:duration=first[a]'
                ffmpeg -v error -y -i $mp4 -i $voice -i $pad -filter_complex $ducked -map 0:v -map '[a]' -c:v copy -c:a aac -b:a 160k -shortest -movflags +faststart $spoken
            } else {
                ffmpeg -v error -y -i $mp4 -i $voice -map 0:v -map 1:a -c:v copy -c:a aac -b:a 160k -shortest -movflags +faststart $spoken
            }
            "promo: {0} ({1:N1} s)" -f $spoken, [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $spoken)
        }
    }
    $length = [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $mp4)
    "promo: {0} ({1:N1} s, {2:N1} MB), {3} ({4:N1} MB)" -f $mp4, $length, ((Get-Item $mp4).Length / 1MB), $gif, ((Get-Item $gif).Length / 1MB)
    }
} finally {
    subst "${drive}:" /d | Out-Null
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
