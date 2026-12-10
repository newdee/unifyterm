
# The prompt UnifyTerm's settings ask for (prompt.enabled): ut prompt writes it, told how the last
# command went; when it says nothing (or is gone), the prompt is the one there was. In UnifyTerm's
# tabs the tab's own hook writes it, and calls this only when ut said nothing.
$global:__unifyterm_init_ut = UNIFYTERM_UT
# Read twice (the profile dot-sourced again), the prompt there was is still the first one.
if (-not $global:__unifyterm_init_loaded) {
    $global:__unifyterm_init_loaded = $true
    $global:__unifyterm_init_own = $function:prompt
}
$global:__unifyterm_init_first = $true
$global:__unifyterm_init_seen = $null

function global:prompt {
    # First, before anything changes them: how the last command ended.
    $ok = $?
    $code = $global:LASTEXITCODE
    $location = $executionContext.SessionState.Path.CurrentLocation
    $arguments = @('prompt', '--shell', 'pwsh', '--width', $Host.UI.RawUI.WindowSize.Width)
    if ($location.Provider.Name -eq 'FileSystem') { $arguments += @('--cwd', $location.ProviderPath) }
    # A prompt with no new history entry tells of no command: Enter on an empty line, the first prompt.
    $last = Get-History -Count 1
    if ($global:__unifyterm_init_first) {
        $global:__unifyterm_init_first = $false
        $global:__unifyterm_init_seen = $last.Id
    }
    elseif ($last -and $last.Id -ne $global:__unifyterm_init_seen) {
        $global:__unifyterm_init_seen = $last.Id
        $exit = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
        $took = [long]($last.EndExecutionTime - $last.StartExecutionTime).TotalMilliseconds
        $arguments += @('--status', $exit, '--took', $took)
    }
    $text = $null
    if (Test-Path -LiteralPath $global:__unifyterm_init_ut) {
        $text = (& $global:__unifyterm_init_ut @arguments 2>$null) -join "`n"
    }
    # The prompt function must not change how the last command ended for whoever asks next.
    $global:LASTEXITCODE = $code
    if ($text) { $text }
    elseif ($global:__unifyterm_init_own) { & $global:__unifyterm_init_own }
    else { "PS $location$('>' * ($nestedPromptLevel + 1)) " }
}
