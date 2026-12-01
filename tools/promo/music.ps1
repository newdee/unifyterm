# A quiet ambient pad for under the promo's voice, made here with ffmpeg (no music file, no model):
# four chords in turn (Cmaj7, Am7, Fmaj7, G6), each 10 s, the next one fading in over the last 2 s
# of the one before. Each note is a sine with a little of its octave, the left and right a few
# thousandths apart (wide, slowly beating); then a low-pass, an echo for room, a fade in and out,
# and a loudness of -30 LUFS, well under a voice.
#
#   pwsh tools/promo/music.ps1 -Seconds 95 -Out pad.wav
param([Parameter(Mandatory)][double]$Seconds, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$work = Join-Path ([IO.Path]::GetTempPath()) "unifyterm-pad-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
try {
    # The notes of each chord, in Hz (C3 is 130.81).
    $chords = @(
        @(130.81, 164.81, 196.00, 246.94, 329.63),  # Cmaj7
        @(110.00, 130.81, 164.81, 196.00, 261.63),  # Am7
        @(87.31, 130.81, 164.81, 220.00, 261.63),   # Fmaj7
        @(98.00, 146.83, 196.00, 246.94, 329.63)    # G6
    )
    $span = 10.0; $overlap = 2.0
    $count = [math]::Ceiling(($Seconds - $overlap) / ($span - $overlap))
    $parts = for ($at = 0; $at -lt $count; $at++) {
        $notes = $chords[$at % $chords.Count]
        # A note: its sine, a quarter of its octave; the right channel a little sharp.
        $side = { param($sharp) ($notes | ForEach-Object { $f = $_ * $sharp; "sin(2*PI*$f*t)+0.25*sin(4*PI*$f*t)" }) -join '+' }
        $envelope = "min(t/2.5\,1)*min(($span-t)/2.5\,1)*(0.85+0.15*sin(2*PI*0.13*t))"
        $left = "0.035*($(& $side 1.0))*$envelope"
        $right = "0.035*($(& $side 1.004))*$envelope"
        $part = Join-Path $work "chord-$at.wav"
        ffmpeg -v error -y -f lavfi -i "aevalsrc=exprs=$left|$right`:s=48000:d=$span" $part
        $part
    }
    # The chords joined, each fading into the next.
    $inputs = $parts | ForEach-Object { '-i'; $_ }
    $chain = ''
    $last = '[0:a]'
    for ($at = 1; $at -lt $parts.Count; $at++) {
        $next = "[x$at]"
        $chain += "$last[$($at):a]acrossfade=d=$overlap`:c1=tri:c2=tri$next;"
        $last = $next
    }
    $fadeOut = [math]::Max(0, $Seconds - 4)
    $chain += "${last}lowpass=f=2200,aecho=0.8:0.6:90|180|360:0.35|0.25|0.15,atrim=0:$Seconds,afade=t=in:st=0:d=3,afade=t=out:st=$fadeOut`:d=4,loudnorm=I=-30:TP=-6:LRA=7[pad]"
    ffmpeg -v error -y @inputs -filter_complex $chain -map '[pad]' -ar 48000 -ac 2 $Out
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
