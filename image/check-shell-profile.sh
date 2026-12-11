#!/usr/bin/env bash
# Issue 282: the bash profile renders the mockups' prompt on the host and in a grove, sets the title
# and the shell-integration marks, and the user's ~/.bashrc still wins.
# Run it in a Fedora container (CI does), or: podman run --rm -v "$PWD:/src:ro" fedora:45 /src/image/check-shell-profile.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
snippet=$here/rootfs/etc/profile.d/zz-alder-prompt.sh
fail() { echo "FAIL: $*" >&2; exit 1; }
esc=$'\e'

# Install it where the image does, so Fedora's own /etc/bashrc is what loads it.
install -m 0644 "$snippet" /etc/profile.d/zz-alder-prompt.sh
home=$(mktemp -d); export HOME=$home; export TERM=xterm-256color
cd "$home"; mkdir -p proj/shell; cp /etc/skel/.bashrc "$home/.bashrc" 2>/dev/null || echo '[ -f /etc/bashrc ] && . /etc/bashrc' > "$home/.bashrc"

# Starts an interactive bash, runs one prompt cycle and prints what the prompt would show and emit.
# One prompt cycle: every PROMPT_COMMAND entry (Fedora's /etc/bashrc makes it an array), in order.
cycle_def='cycle() { local c rc=${1:-0}; for c in "${PROMPT_COMMAND[@]}"; do (exit "$rc"); eval "$c"; done; }'
probe() {  # probe <env assignments...>
    env -u GHOSTTY_SHELL_FEATURES -u VTE_VERSION -u container -u CONTAINER_ID "$@" \
        bash -i -c "$cycle_def; cd ~/proj/shell; cycle 1; printf '\\nPS1=%s\\n' \"\$(printf %s \"\${PS1@P}\" | tr -d '\\001\\002')\"; printf 'RAW=%q\\n' \"\$PS1\"" 2>/dev/null
}

has() { grep -qF -- "$2" <<<"$1" || fail "$3: expected $(printf %q "$2") in: $(printf %q "$1")"; }

host=$(probe USER=root)
has "$host" "$(printf '%s[90m[%s[32mroot@alder%s[0m %s[34mshell%s[90m]$%s[0m ' "$esc" "$esc" "$esc" "$esc" "$esc" "$esc")" "host prompt"
has "$host" "${esc}]0;alder: ~/proj/shell"$'\a' "host title"
has "$host" "${esc}]7;file://" "host OSC 7"
has "$host" "${esc}]133;D;1"$'\a' "OSC 133 D carries the status of the previous command"
has "$host" "133;A" "OSC 133 A in PS1"
has "$host" "133;B" "OSC 133 B in PS1"

grove=$(probe USER=root container=podman CONTAINER_ID=rust)
has "$grove" "root@rust" "grove prompt"
has "$grove" "${esc}]0;rust: ~/proj/shell"$'\a' "grove title"
grep -q 'root@alder' <<<"$grove" && fail "a grove prompt must not say alder"

# Ghostty's own integration is active: no second set of marks, the prompt and title stay ours.
gh=$(probe USER=root GHOSTTY_SHELL_FEATURES=cursor,title)
grep -q '133;A' <<<"$gh" && fail "marks sent twice under Ghostty's integration"
has "$gh" "root@alder" "prompt under Ghostty integration"

# A path that needs percent-encoding.
mkdir -p "$home/a b"
enc=$(env -u GHOSTTY_SHELL_FEATURES -u VTE_VERSION bash -i -c "$cycle_def; cd ~/'a b'; cycle" 2>/dev/null)
has "$enc" "/a%20b"$'\a' "OSC 7 percent-encodes"

# The user's ~/.bashrc wins.
cp "$home/.bashrc" "$home/.bashrc.orig"
printf '%s\nPS1="mine> "\n' "$(cat "$home/.bashrc.orig")" > "$home/.bashrc"
mine=$(probe USER=root)
has "$mine" "PS1=mine> " "user .bashrc override"
cp "$home/.bashrc.orig" "$home/.bashrc"

# Non-interactive shells are untouched, and sourcing twice is harmless.
out=$(bash -c '. /etc/profile.d/zz-alder-prompt.sh; echo "[${PS1-unset}]"')
[ "$out" = "[unset]" ] || fail "non-interactive shell got a prompt: $out"
n=$(bash -i -c '. /etc/profile.d/zz-alder-prompt.sh; . /etc/profile.d/zz-alder-prompt.sh; echo "${PROMPT_COMMAND[*]}"' 2>/dev/null | grep -o __alder_pre | wc -l)
[ "$n" = 1 ] || fail "hook installed $n times"

echo "ok: the prompt, title and shell-integration marks render on the host and in a grove; ~/.bashrc wins"
