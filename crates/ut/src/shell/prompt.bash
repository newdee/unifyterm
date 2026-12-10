# Written by 'ut shell enable': changes here are lost. Read by init.sh in bash alone.
#
# The prompt UnifyTerm's settings ask for (prompt.enabled): ut prompt writes it, told how the last
# command went; when it says nothing (or is gone), PS1 is as it was. In UnifyTerm's tabs the tab's
# own hook writes it (its __unifyterm_written is there): this leaves it to the hook.
__unifyterm_init_ut=UNIFYTERM_UT

# The last command's exit code, when a command ran since the last prompt (a new history number).
__unifyterm_init_status() {
    local code=$? last number
    __unifyterm_init_code=
    last=$(HISTTIMEFORMAT= history 1)
    number=${last%%[!0-9 ]*}
    number=${number// /}
    if [ -n "$number" ] && [ "$number" != "${__unifyterm_init_seen-}" ]; then
        [ -n "${__unifyterm_init_seen+set}" ] && __unifyterm_init_code=$code
        __unifyterm_init_seen=$number
    fi
    return $code
}

# Kept in a variable that PS1 names: bash expands it once, so a $ or a backtick in a folder's
# name is only a character.
__unifyterm_init_ps1() {
    declare -F __unifyterm_written >/dev/null && return
    [ -x "$__unifyterm_init_ut" ] || return
    local arguments=(prompt --shell bash --cwd "$PWD")
    [ -n "${COLUMNS-}" ] && arguments+=(--width "$COLUMNS")
    if [ -n "$__unifyterm_init_code" ]; then
        arguments+=(--status "$__unifyterm_init_code")
        [ -n "${__unifyterm_init_started-}" ] && arguments+=(--took "$(( (SECONDS - __unifyterm_init_started) * 1000 ))")
    fi
    __unifyterm_init_started=
    __unifyterm_init_ps=$("$__unifyterm_init_ut" "${arguments[@]}" 2>/dev/null)
    [ -n "$__unifyterm_init_ps" ] && PS1='${__unifyterm_init_ps}'
}

# When a command starts (in an arithmetic expansion, which runs in this shell): the second it
# started at, for how long it took.
# Once, though .bashrc is read again: twice, the second would find no command ran.
if [ -z "${__unifyterm_init_loaded-}" ]; then
    __unifyterm_init_loaded=1
    PS0='${__unifyterm_init_none[__unifyterm_init_started=SECONDS]-}'"${PS0-}"
    PROMPT_COMMAND="__unifyterm_init_status;${PROMPT_COMMAND:+$PROMPT_COMMAND;}__unifyterm_init_ps1"
fi
