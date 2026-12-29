#!/usr/bin/env bash
# usage: check-settings.sh <image>
# Alder Settings enters the image and replaces KDE System Settings in launchers (#1403, ST2):
# the binary, desktop entry, D-Bus service and icon are installed; the default taskbar pin names
# dev.alderlinux.Settings; systemsettings.desktop stays installed for fallback KCMs but is hidden
# with NoDisplay=true; and every KDE module mapped in apps/settings/model/src/pages.rs is listed
# by kcmshell6 --list.
set -euo pipefail
img=${1:?usage: check-settings.sh <image>}
repo_root=$(cd "$(dirname "$0")/.." && pwd)
pages_rs="$repo_root/apps/settings/model/src/pages.rs"
if [[ -f "$pages_rs" ]]; then
  modules=$(sed -n 's/.*Home::Module("\([^"]*\)").*/\1/p' "$pages_rs" | tr ' ' '\n' | sort -u | tr '\n' ' ')
else
  modules="kcm_bluetooth kcm_componentchooser kcm_keyboard kcm_kscreen kcm_kwinoptions kcm_mouse kcm_networkmanagement kcm_nightlight kcm_notifications kcm_screenlocker kcm_touchpad kcm_users"
fi

podman run --rm -e "ALDER_SETTINGS_MODULES=$modules" "$img" bash -euc '
  fail() { echo "settings check: $*" >&2; exit 1; }

  # Binary and shared libraries.
  test -x /usr/bin/alder-settings || fail "no /usr/bin/alder-settings"
  missing=$(ldd /usr/bin/alder-settings | grep "not found" || true)
  test -z "$missing" || fail "alder-settings has unresolved libraries: $missing"

  # Desktop entry: visible in launchers, D-Bus activatable, using its own icon.
  d=/usr/share/applications/dev.alderlinux.Settings.desktop
  test -f "$d" || fail "no $d"
  grep -qx "Exec=alder-settings" "$d" || fail "$d does not run alder-settings"
  grep -qx "Icon=dev.alderlinux.Settings" "$d" || fail "$d does not ask for dev.alderlinux.Settings icon"
  grep -qx "DBusActivatable=true" "$d" || fail "$d is not DBusActivatable"
  ! grep -qE "^(NoDisplay|Hidden)=true" "$d" || fail "Alder Settings is hidden from launchers"

  # D-Bus service file.
  svc=/usr/share/dbus-1/services/dev.alderlinux.Settings.service
  test -f "$svc" || fail "no $svc"
  grep -qx "Name=dev.alderlinux.Settings" "$svc" || fail "$svc does not claim dev.alderlinux.Settings"
  grep -qx "Exec=/usr/bin/alder-settings --gapplication-service" "$svc" || fail "$svc does not run /usr/bin/alder-settings --gapplication-service"

  # Icon installed and present in hicolor cache.
  icon=/usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Settings.svg
  test -s "$icon" || fail "no $icon"
  test /usr/share/icons/hicolor/icon-theme.cache -nt "$icon" || fail "hicolor icon cache is older than $icon"
  grep -aq "dev.alderlinux.Settings" /usr/share/icons/hicolor/icon-theme.cache || fail "hicolor icon cache does not list dev.alderlinux.Settings"

  # Default taskbar pin points at Alder Settings.
  grep -q "\"dev.alderlinux.Settings\"" /usr/share/alder/defaults/desk.toml || fail "desk.toml defaults do not pin dev.alderlinux.Settings"
  ! grep -q "\"systemsettings\"" /usr/share/alder/defaults/desk.toml || fail "desk.toml defaults still pin systemsettings"

  # KDE System Settings stays installed for fallback KCMs, but is hidden from launchers.
  kde=/usr/share/applications/systemsettings.desktop
  test -f "$kde" || fail "systemsettings.desktop is missing (needed for fallback KCMs)"
  grep -qx "NoDisplay=true" "$kde" || fail "systemsettings.desktop is not hidden with NoDisplay=true"

  # Every fallback KCM mapped by apps/settings/model/src/pages.rs is installed (ST2).
  command -v kcmshell6 >/dev/null || fail "kcmshell6 is not installed"
  listed=$(QT_QPA_PLATFORM=offscreen kcmshell6 --list)
  test -n "$ALDER_SETTINGS_MODULES" || fail "no fallback modules extracted"
  for m in $ALDER_SETTINGS_MODULES; do
    echo "$listed" | grep -qE "^[[:space:]]*${m}([[:space:]]|$)" || fail "fallback KCM missing from kcmshell6 --list: $m"
  done
'
echo "ok: Alder Settings is installed, default-pinned, systemsettings is hidden, and every fallback KCM is available"
