# Alder's interactive bash profile: the prompt, history, colour and the terminal title.
# Plain bash, no framework. It is sourced by /etc/bashrc and /etc/profile (so before ~/.bashrc):
# anything in the user's own ~/.bashrc wins. The "zz" keeps it after vte.sh, whose title it replaces.
#
# The prompt is the mockups' (design/mockups/src/thirdparty.js):
#     [user@alder dir]$        on the host
#     [user@rust dir]$         in a grove (Groves sets CONTAINER_ID to the grove's name)
# Brackets and "$" are dim, user@host is green, the directory is blue. The colours are the terminal
# palette's (bright black, green, blue), so Ghostty's "Alder Light" and "Alder Dark" themes decide the
# exact shade: ink-3, ok-text and info of design/tokens.json, in whichever appearance is active.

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
# Ghostty's and VTE's own shell integration already send OSC 7 and the OSC 133 marks; sending them
# twice would give every prompt two marks. Where neither is active (a grove entered with
# `groves enter`, a plain ssh, another terminal) the marks come from here.
__alder_marks=1
[ -z "${GHOSTTY_SHELL_FEATURES:-}" ] && [ -z "${VTE_VERSION:-}" ] || __alder_marks=

__alder_pre() {  # first in PROMPT_COMMAND: keeps $? for everyone and closes the previous command
    local rc=$?
    [ -z "$__alder_marks" ] || printf '\e]133;D;%s\a' "$rc"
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

# --- the prompt ---
__alder_open= __alder_close= __alder_c=
if [ -n "$__alder_marks" ]; then
    __alder_open='\[\e]133;A\a\]'
    __alder_close='\[\e]133;B\a\]'
    PS0='\[\e]133;C\a\]'
fi
PS1="${__alder_open}"'\[\e[90m\][\[\e[32m\]\u@'"${__alder_where}"'\[\e[0m\] \[\e[34m\]\W\[\e[90m\]]$\[\e[0m\] '"${__alder_close}"
PS2='\[\e[90m\]>\[\e[0m\] '

if [[ ${PROMPT_COMMAND@a} == *a* ]]; then
    PROMPT_COMMAND=(__alder_pre "${PROMPT_COMMAND[@]}" __alder_post)
else
    PROMPT_COMMAND="__alder_pre${PROMPT_COMMAND:+;$PROMPT_COMMAND};__alder_post"
fi
unset __alder_open __alder_close __alder_c
