
# The prompt UnifyTerm's settings ask for (prompt.enabled): ut prompt writes it, told how the last
# command went, the part after \x1e on the right; when it says nothing (or is gone), the prompts
# are the ones there were. In UnifyTerm's tabs the tab's own hook, read after this, writes its own.
set -g __unifyterm_init_ut UNIFYTERM_UT
set -g __unifyterm_init_right ''
set -g __unifyterm_init_said 0
# Read twice (config.fish read again), the prompts there were are still the first ones.
if not set -q __unifyterm_init_loaded
    set -g __unifyterm_init_loaded 1
    functions -q fish_prompt; and functions -c fish_prompt __unifyterm_init_own
    functions -q fish_right_prompt; and functions -c fish_right_prompt __unifyterm_init_own_right
end

function __unifyterm_init_postexec --on-event fish_postexec
    set -g __unifyterm_init_ran 1
end

function fish_prompt
    set -l code $status
    set -l out
    if test -x $__unifyterm_init_ut
        set -l arguments prompt --shell fish --cwd $PWD --width $COLUMNS
        if set -q __unifyterm_init_ran
            set -a arguments --status $code --took $CMD_DURATION
        end
        set out ($__unifyterm_init_ut $arguments 2>/dev/null | string collect)
    end
    set -e __unifyterm_init_ran
    if test -z "$out"
        set -g __unifyterm_init_said 0
        if functions -q __unifyterm_init_own
            __unifyterm_init_own
        else
            printf '> '
        end
        return
    end
    set -g __unifyterm_init_said 1
    set -l parts (string split \x1e -- $out)
    set -g __unifyterm_init_right $parts[2]
    printf '%s' $parts[1]
end

function fish_right_prompt
    if test "$__unifyterm_init_said" = 1
        printf '%s' $__unifyterm_init_right
    else if functions -q __unifyterm_init_own_right
        __unifyterm_init_own_right
    end
end
