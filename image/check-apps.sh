#!/usr/bin/env bash
# usage: check-apps.sh <image>
# The default apps are wired into the image (issues 138, 144): there is no Ghostty and no Zig build in it, the
# Flatpak preinstall list and the unit that runs it are in place, and the defaults point at them.
# What cannot be seen without a boot (the Flatpaks arriving) is checked by image/vm/drill.sh.
set -euo pipefail
img=${1:?usage: check-apps.sh <image>}
podman run --rm "$img" bash -euc '
  fail() { echo "apps check: $*" >&2; exit 1; }
  # Alder ships no Ghostty (owner decision, 12 December 2026): nothing of it, of its Zig build, or of the
  # things that existed only for it may be in the image, and no shortcut may point at a missing app.
  ! command -v ghostty >/dev/null || fail "Ghostty is in the image"
  ! command -v zig >/dev/null || fail "Zig is in the image"
  left=$(ls -d /usr/bin/ghostty /usr/share/ghostty /usr/share/alder/ghostty /opt/zig /zig-cache /usr/share/xdg-terminals.list \
    /usr/share/applications/*ghostty* /usr/share/applications/org.alder.TerminalSystem.desktop \
    /usr/share/icons/hicolor/*/apps/*ghostty* 2>/dev/null || true)
  test -z "$left" || fail "Ghostty or Zig leftovers in the image: $left"
  ! grep -rqi ghostty /etc/xdg /usr/share/applications 2>/dev/null || fail "something still names Ghostty"
  test ! -e /etc/xdg/kglobalshortcutsrc || ! grep -q "Terminal" /etc/xdg/kglobalshortcutsrc || fail "a terminal shortcut points at a missing app"
  # The default-grove logic stays for Alder Terminal (#367).
  test -x /usr/libexec/alder-terminal || fail "no alder-terminal helper"
  rc=0; groves default >/dev/null 2>&1 || rc=$?   # under set -e a bare non-zero exit would end the check
  test "$rc" -eq 1 || fail "groves default must exit 1 with no default grove (got $rc)"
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
echo "ok: no Ghostty, the Flatpak preinstall set and unit are in place, defaults point at them"
