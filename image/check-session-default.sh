#!/usr/bin/env bash
# usage: check-session-default.sh <image>
# The login screen preselects Alder for an account that has not chosen a session (#1111). This
# repeats the greeter's rule (Plasma Login Manager 6.8.4, SessionModel and GreeterState): a
# configured PreselectedSession wins, then the remembered session, then row 0, where rows are
# files named plasma* first and then by display name. It does not run the greeter.
set -euo pipefail
img=${1:?usage: check-session-default.sh <image>}
podman run --rm "$img" bash -euc '
  fail() { echo "session-default check: $*" >&2; exit 1; }
  shopt -s nullglob
  files=(/usr/share/wayland-sessions/*.desktop /usr/share/xsessions/*.desktop /usr/local/share/wayland-sessions/*.desktop /usr/local/share/xsessions/*.desktop)
  for f in "${files[@]}"; do
    case ${f##*/} in plasma*) fail "$f sorts before every other session";; esac
  done
  # No locale here may put another name first: every other session is named in one language only.
  first=$(for f in "${files[@]}"; do printf "%s\t%s\n" "$(sed -n "s/^Name=//p" "$f" | head -1)" "${f##*/}"; done | LC_ALL=C sort -f | head -1)
  [[ $first == "Alder"$'"'"'\t'"'"'alder.desktop ]] || fail "row 0 of the session list is: $first"
  for f in "${files[@]}"; do
    grep -q "^Name\[" "$f" && fail "$f has translated names; check how they sort against Alder"
  done
  grep -rqs "^PreselectedSession=." /etc/plasmalogin.conf /etc/plasmalogin.conf.d /usr/lib/plasmalogin && fail "PreselectedSession is set: it overrides every remembered choice"
  test -f /usr/share/wayland-sessions/kde-plasma.desktop || fail "the Plasma fallback session is gone"
  grep -rqs "^Session=." /usr/lib/plasmalogin && fail "the release image configures autologin"
  true
'
echo "ok: the login screen's first session is Alder, and the Plasma fallback is still offered"
