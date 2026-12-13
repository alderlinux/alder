#!/usr/bin/env bash
# Issue 282: the bash profile renders the mockups' prompt on the host and in a grove, sets the title
# and the shell-integration marks, and the user's ~/.bashrc still wins. Issue 757: under VTE the
# profile is the one sender of the marks and of VTE's terminal properties (OSC 666), whether or not
# vte.sh ran, and sends each once; checked on a real interactive bash on a pty.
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


# --- Issue 757: the exact bytes on a pty, a real interactive bash, with and without vte.sh ---
# vte.sh comes from the vte-profile package, which the image gets with Terminal. Install it here to
# check that its hooks are replaced; without it (no network) only the run without vte.sh happens.
have_vte_sh=
[ -f /etc/profile.d/vte.sh ] || dnf -y -q install vte-profile >/dev/null 2>&1 || true
[ ! -f /etc/profile.d/vte.sh ] || have_vte_sh=1
command -v python3 >/dev/null || dnf -y -q install python3 >/dev/null 2>&1 || true
command -v python3 >/dev/null || fail "python3 is needed to drive bash on a pty, and could not be installed"

drive() {  # drive <label> <expect properties: 1|0> <env assignments...>
    DRIVE_HOME=$home python3 -I -c "$drive_py" "$@" || fail "the bytes sent under VTE are not the expected ones ($1)"
}
read -r -d '' drive_py <<'PY' || true
import os, pty, re, select, sys, time
label, props, assigns = sys.argv[1], sys.argv[2] == "1", sys.argv[3:]
env = {"PATH": os.environ["PATH"], "HOME": os.environ["DRIVE_HOME"], "TERM": "xterm-256color", "USER": "root", "LANG": "C.UTF-8"}
for a in assigns:
    k, _, v = a.partition("=")
    env[k] = v
pid, fd = pty.fork()
if pid == 0:
    os.chdir(os.path.join(env["HOME"], "proj", "shell"))
    os.execvpe("bash", ["bash", "-i"], env)
out = b""
END_OF_PROMPT = b"\x1b]133;B\x07"
def until_prompt():
    global out
    start = len(out)
    deadline = time.time() + 20
    while time.time() < deadline and END_OF_PROMPT not in out[start:]:
        if select.select([fd], [], [], 0.2)[0]:
            try:
                chunk = os.read(fd, 65536)
            except OSError:
                return
            if not chunk:
                return
            out += chunk
until_prompt()
for line in ("true\n", "sh -c 'exit 101'\n", "\n", "exit\n"):
    os.write(fd, line.encode())
    until_prompt()
seen = [m.group(0) for m in re.finditer(rb"\x1b\](?:[^\x07\x1b]*)(?:\x07|\x1b\\)", out)]
# OSC 7 and the title name the host and the folder: their first bytes are checked, not the rest.
def norm(b):
    if b.startswith(b"\x1b]0;") and not b.startswith(b"\x1b]0;alder: "):
        return None                    # Fedora's own title hook in /etc/bashrc, not ours
    if b.startswith(b"\x1b]7;file://"):
        return b"OSC7"
    if b.startswith(b"\x1b]0;alder: ~/proj/shell"):
        return b"TITLE"
    return b
seen = [b for b in map(norm, seen) if b is not None]
D = lambda n: b"\x1b]133;D;%d\x07" % n
M = lambda c: b"\x1b]133;%s\x07" % c
P = lambda t: b"\x1b]666;%s\x1b\\" % t
tail = [b"OSC7", b"TITLE", M(b"A"), M(b"B")]
def cycle(rc, ran):
    want = [D(rc)]
    if props:
        if ran:
            want.append(P(b"vte.shell.postexec=%d" % rc))
        want.append(P(b"vte.shell.precmd!"))
    return want + tail
def ran():
    return [M(b"C")] + ([P(b"vte.shell.preexec!")] if props else [])
want = (cycle(0, False)                      # the first prompt: no command ran
        + ran() + cycle(0, True)             # true
        + ran() + cycle(101, True)           # exit status 101
        + cycle(101, False)                  # an empty line: no C, no preexec, no postexec
        + ran())                             # `exit`: it runs, so C and preexec; no prompt follows
if seen != want:
    print("expected and actual escape sequences, %s:" % label, file=sys.stderr)
    for i in range(max(len(seen), len(want))):
        a = want[i] if i < len(want) else None
        b = seen[i] if i < len(seen) else None
        print("  %s %r  %r" % ("  " if a == b else "!!", a, b), file=sys.stderr)
    sys.exit(1)
PY

run_all() {  # run_all <suffix>
    drive "VTE 0.85$1" 1 VTE_VERSION=8500
    drive "VTE 0.78$1" 1 VTE_VERSION=7800
    drive "VTE 0.77, no properties$1" 0 VTE_VERSION=7700
    drive "another terminal$1" 0
}
if [ -n "$have_vte_sh" ]; then
    run_all " with vte.sh"
    mv /etc/profile.d/vte.sh /etc/profile.d/vte.sh.off
    run_all " without vte.sh"
    mv /etc/profile.d/vte.sh.off /etc/profile.d/vte.sh
else
    echo "note: vte-profile is not installable here; only the run without vte.sh was checked" >&2
    run_all " without vte.sh"
fi

echo "ok: the prompt, title and shell-integration marks render on the host and in a grove; under VTE the marks and properties are sent once, with and without vte.sh; ~/.bashrc wins"
