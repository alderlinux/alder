# Alder's interactive bash profile: the prompt, history, colour and the terminal title.
# Plain bash, no framework. It is sourced by /etc/bashrc and /etc/profile (so before ~/.bashrc):
# anything in the user's own ~/.bashrc wins. The "zz" keeps it after vte.sh, whose title it replaces.
#
# The prompt is the mockups' (design/mockups/src/thirdparty.js):
#     [user@alder dir]$        on the host
#     [user@rust dir]$         in a grove (Groves sets CONTAINER_ID to the grove's name)
# Brackets and "$" are dim, user@host is green, the directory is blue. The colours are the terminal
# palette's (bright black, green, blue), so the terminal's "Alder Light" and "Alder Dark" themes decide
# the exact shade: ink-3, ok-text and info of design/tokens.json, in whichever appearance is active.

case $- in *i*) ;; *) return 0 2>/dev/null || exit 0 ;; esac
[ -n "${BASH_VERSION:-}" ] || return 0 2>/dev/null
[ -z "${__ALDER_PROFILE_LOADED:-}" ] || return 0
__ALDER_PROFILE_LOADED=1

# --- who we are: "alder" on the host, the grove's name inside one ---
if [ "${container:-}" = podman ] && [ -n "${CONTAINER_ID:-}" ]; then
    __alder_where=$CONTAINER_ID
else
    __alder_where=alder
fi
__alder_where=${__alder_where//[^A-Za-z0-9._-]/_}

# --- history ---
HISTSIZE=50000
HISTFILESIZE=100000
HISTCONTROL=ignoreboth:erasedups
HISTTIMEFORMAT='%F %T  '
shopt -s histappend checkwinsize cmdhist 2>/dev/null

# --- colour ---
if [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then
    alias ls >/dev/null 2>&1 || alias ls='ls --color=auto'
    alias grep >/dev/null 2>&1 || alias grep='grep --color=auto'
    alias egrep >/dev/null 2>&1 || alias egrep='grep -E --color=auto'
    alias fgrep >/dev/null 2>&1 || alias fgrep='grep -F --color=auto'
    alias diff >/dev/null 2>&1 || alias diff='diff --color=auto'
fi

# --- terminal integration ---
# This file is the one sender of the shell-integration marks, on the host and in every grove,
# whether or not vte.sh ran: OSC 7 for the folder, OSC 133 A, B, C and D for any terminal that reads
# them, and, under VTE 0.78 or later (VTE_VERSION 7800), the terminal properties VTE publishes to its
# application: vte.shell.preexec before a command runs, then vte.shell.postexec=<status> and
# vte.shell.precmd before the next prompt (OSC 666, VTE's own forms). VTE ignores OSC 133 D, so the
# properties are how Alder Terminal learns a command's status. vte.sh sends the same things from
# PROMPT_COMMAND and PS0; its hooks are removed below, so nothing is sent twice. The one terminal
# whose own integration is left alone is Ghostty's.
__alder_marks=1
[ -z "${GHOSTTY_SHELL_FEATURES:-}" ] || __alder_marks=
__alder_props=
case ${VTE_VERSION:-} in
    '' | *[!0-9]*) ;;
    *) [ "$VTE_VERSION" -lt 7800 ] || __alder_props=1 ;;
esac

__alder_pre() {  # first in PROMPT_COMMAND: keeps $? for everyone and closes the previous command
    local rc=$?
    if [ -n "$__alder_marks" ]; then
        printf '\e]133;D;%s\a' "$rc"
        if [ -n "$__alder_props" ]; then
            # A command ran only if PS0 was expanded since the last prompt: an empty line has no
            # postexec, and no preexec either.
            [ -z "${__alder_ran+x}" ] || printf '\e]666;vte.shell.postexec=%s\e\\' "$rc"
            printf '\e]666;vte.shell.precmd!\e\\'
        fi
    fi
    unset __alder_ran
    return "$rc"
}

__alder_post() {  # last in PROMPT_COMMAND: cwd, then title
    local rc=$? path=${PWD/#"$HOME"/\~}
    if [ -n "$__alder_marks" ]; then
        local LC_ALL=C i c enc=
        for ((i = 0; i < ${#PWD}; i++)); do
            c=${PWD:i:1}
            case $c in [a-zA-Z0-9/._~-]) enc+=$c ;; *) printf -v c '%%%02X' "'$c"; enc+=$c ;; esac
        done
        printf '\e]7;file://%s%s\a' "${HOSTNAME:-localhost}" "$enc"
    fi
    printf '\e]0;%s: %s\a' "$__alder_where" "$path"
    history -a 2>/dev/null
    return "$rc"
}

# vte.sh's hooks, which this file replaces (an array PROMPT_COMMAND on bash 5.1 and later, the
# whole string on older ones).
__alder_without_vte() {
    local hook kept=()
    if [[ ${PROMPT_COMMAND@a} == *a* ]]; then
        for hook in "${PROMPT_COMMAND[@]}"; do
            case $hook in __vte_precmd | __vte_osc7 | __vte_prompt_command) ;; *) kept+=("$hook") ;; esac
        done
        PROMPT_COMMAND=("${kept[@]}")
    else
        case ${PROMPT_COMMAND:-} in __vte_prompt_command) PROMPT_COMMAND= ;; esac
    fi
}
__alder_without_vte
unset -f __alder_without_vte

# --- the prompt ---
__alder_open= __alder_close= __alder_c=
if [ -n "$__alder_marks" ]; then
    __alder_open='\[\e]133;A\a\]'
    __alder_close='\[\e]133;B\a\]'
    # PS0 is expanded when a command is about to run (not for an empty line): the mark that the
    # output begins, the preexec property, and a note for __alder_pre that a command ran. Bash
    # does not take \[ \] here. vte.sh's PS0 is replaced, not added to; any other PS0 is kept.
    # The assignment comes first: after a trailing "\\" the "$" of "${" would be taken as escaped.
    __alder_ps0='${__alder_ran=}\e]133;C\a'
    [ -z "$__alder_props" ] || __alder_ps0+='\e]666;vte.shell.preexec!\e\\'
    case ${PS0:-} in
        *133\;C* | *vte.shell.preexec*) PS0=$__alder_ps0 ;;
        *) PS0=$__alder_ps0${PS0:-} ;;
    esac
    unset __alder_ps0
fi
PS1="${__alder_open}"'\[\e[90m\][\[\e[32m\]\u@'"${__alder_where}"'\[\e[0m\] \[\e[34m\]\W\[\e[90m\]]$\[\e[0m\] '"${__alder_close}"
PS2='\[\e[90m\]>\[\e[0m\] '

if [[ ${PROMPT_COMMAND@a} == *a* ]]; then
    PROMPT_COMMAND=(__alder_pre "${PROMPT_COMMAND[@]}" __alder_post)
else
    PROMPT_COMMAND="__alder_pre${PROMPT_COMMAND:+;$PROMPT_COMMAND};__alder_post"
fi
unset __alder_open __alder_close __alder_c
