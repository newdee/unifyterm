# Written by 'ut shell enable': changes here are lost. Read by init.sh in zsh alone.
#
# The prompt UnifyTerm's settings ask for (prompt.enabled): ut prompt writes it, told how the last
# command went, the right part in RPROMPT; when it says nothing (or is gone), the prompts are as
# they were. In UnifyTerm's tabs the tab's own hook writes it (its __unifyterm_written is there):
# this leaves it to the hook.
__unifyterm_init_ut=UNIFYTERM_UT
__unifyterm_init_running=0

__unifyterm_init_preexec() {
    __unifyterm_init_running=1
    __unifyterm_init_started=$SECONDS
}

# Both parts kept in variables the prompts name (prompt_subst): zsh expands them once and does
# not read a $ or a backtick in them again.
__unifyterm_init_precmd() {
    local code=$? ran=$__unifyterm_init_running out
    __unifyterm_init_running=0
    (( $+functions[__unifyterm_written] )) && return
    [[ -x "$__unifyterm_init_ut" ]] || return
    local -a arguments=(prompt --shell zsh --cwd "$PWD" --width "$COLUMNS")
    if (( ran )); then
        arguments+=(--status "$code" --took $(( (SECONDS - __unifyterm_init_started) * 1000 )))
    fi
    out="$("$__unifyterm_init_ut" "${arguments[@]}" 2>/dev/null)" || return
    [[ -n "$out" ]] || return
    __unifyterm_init_ps=${out%%$'\x1e'*}
    __unifyterm_init_rps=${out#*$'\x1e'}
    setopt prompt_subst
    PS1='${__unifyterm_init_ps}'
    RPS1='${__unifyterm_init_rps}'
}

autoload -Uz add-zsh-hook
add-zsh-hook preexec __unifyterm_init_preexec
add-zsh-hook precmd __unifyterm_init_precmd
