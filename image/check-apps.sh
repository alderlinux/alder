#!/usr/bin/env bash
# usage: check-apps.sh <image>
# The default apps are wired into the image (issues 138, 144): Ghostty is in it and starts, the
# Flatpak preinstall list and the unit that runs it are in place, and the defaults point at them.
# What cannot be seen without a boot (the Flatpaks arriving) is checked by image/vm/drill.sh.
set -euo pipefail
img=${1:?usage: check-apps.sh <image>}
podman run --rm "$img" bash -euc '
  fail() { echo "apps check: $*" >&2; exit 1; }
  ghostty --version | head -1
  missing=$(ldd /usr/bin/ghostty | grep "not found" || true)
  test -z "$missing" || fail "ghostty has unresolved libraries: $missing"
  test -f /usr/share/applications/com.mitchellh.ghostty.desktop || fail "no Ghostty desktop file"
  grep -q "^Exec=/usr/bin/ghostty" /usr/share/applications/com.mitchellh.ghostty.desktop || fail "Ghostty desktop file does not name /usr/bin/ghostty"
  test -f /usr/share/icons/hicolor/128x128/apps/com.mitchellh.ghostty.png || fail "no Ghostty icon"
  grep -qx "com.mitchellh.ghostty.desktop" /usr/share/xdg-terminals.list || fail "Ghostty is not the default terminal"
  for th in "Alder Light" "Alder Dark"; do test -s "/usr/share/ghostty/themes/$th" || fail "no Ghostty theme $th"; done
  # Ghostty itself must accept the seeded configuration and find its themes.
  d=$(mktemp -d); mkdir -p "$d/ghostty"; cp /usr/share/alder/ghostty/config "$d/ghostty/config"
  out=$(XDG_CONFIG_HOME=$d ghostty +validate-config 2>&1) || fail "Ghostty rejects the seeded config: $out"
  # Terminals open in the default grove (issue 184): the helper, its seed, the host entry, the keys.
  test -x /usr/libexec/alder-terminal || fail "no alder-terminal helper"
  grep -qx "command = /usr/libexec/alder-terminal" /usr/share/alder/ghostty/config || fail "Ghostty does not run the helper"
  rc=0; groves default >/dev/null 2>&1 || rc=$?   # under set -e a bare non-zero exit would end the check
  test "$rc" -eq 1 || fail "groves default must exit 1 with no default grove (got $rc)"
  grep -q "^Name=Terminal (Alder system)" /usr/share/applications/org.alder.TerminalSystem.desktop || fail "no Terminal (Alder system) entry"
  ! command -v desktop-file-validate >/dev/null || desktop-file-validate /usr/share/applications/org.alder.TerminalSystem.desktop || fail "invalid Terminal (Alder system) entry"
  grep -q "^_launch=Ctrl+Alt+T" /etc/xdg/kglobalshortcutsrc || fail "no terminal shortcut"
  # With no default grove the helper falls back to the host shell and says so.
  out=$(SHELL=/bin/echo /usr/libexec/alder-terminal 2>&1) || fail "alder-terminal fallback failed: $out"
  echo "$out" | grep -q "No grove yet" || fail "alder-terminal fallback hint missing: $out"
  command -v xdg-terminal-exec >/dev/null || fail "no xdg-terminal-exec"
  command -v code >/dev/null || fail "no code command for Groves"
  command -v gnome-console >/dev/null && fail "GNOME Console is still installed"
  for app in io.github.kolunmi.Bazaar com.google.Chrome com.visualstudio.code; do
    grep -q "^\[Flatpak Preinstall $app\]" /usr/share/flatpak/preinstall.d/alder.preinstall || fail "$app is not in preinstall.d"
  done
  flatpak preinstall --help >/dev/null || fail "this flatpak has no preinstall command"
  systemctl is-enabled alder-flatpak-preinstall.service >/dev/null || fail "the preinstall unit is not enabled"
  systemd-analyze verify /usr/lib/systemd/system/alder-flatpak-preinstall.service
  flatpak remotes --system | grep -q flathub || fail "Flathub is not configured system-wide"
  ! rpm -q gnome-software plasma-discover >/dev/null 2>&1 || fail "a software centre is installed"
'
echo "ok: Ghostty runs, the Flatpak preinstall set and unit are in place, defaults point at them"
