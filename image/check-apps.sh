#!/usr/bin/env bash
# usage: check-apps.sh <image>
# The default apps are wired into the image (issues 138, 144): there is no Ghostty and no Zig build in it, the
# Flatpak preinstall list and the unit that runs it are in place, and the defaults point at them.
# What cannot be seen without a boot (the Flatpaks arriving) is checked by image/vm/drill.sh.
set -euo pipefail
img=${1:?usage: check-apps.sh <image>}
# The KDE modules Settings opens for the pages Alder has not written, from the model's own list
# (#1403), so the two cannot drift.
pages="$(dirname "$0")/../apps/settings/model/src/pages.rs"
modules=$(sed -n 's/.*Home::Module("\([^"]*\)").*/\1/p' "$pages" | tr " " "\n" | sort -u | tr "\n" " ")
[[ -n "${modules// /}" ]] || { echo "apps check: no modules read from $pages" >&2; exit 1; }
podman run --rm -e SETTINGS_MODULES="$modules" "$img" bash -euc '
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
  # Alder Terminal is the terminal of the desk (#377), and the only one. The shell wrapper it replaced is gone.
  test ! -e /usr/libexec/alder-terminal || fail "the old alder-terminal helper is still in the image"
  test -x /usr/bin/alder-terminal || fail "no /usr/bin/alder-terminal"
  d=/usr/share/applications/dev.alderlinux.Terminal.desktop
  grep -q "^Exec=alder-terminal$" "$d" || fail "Terminal has no launcher"
  grep -q "^X-TerminalArgExec=--$" "$d" || fail "Terminal does not say how xdg-terminal-exec passes a command"
  grep -q "^Categories=.*TerminalEmulator" "$d" || fail "Terminal is not a TerminalEmulator"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Terminal.svg || fail "Terminal has no icon"
  grep -q "^Exec=/usr/bin/alder-terminal --gapplication-service" /usr/share/dbus-1/services/dev.alderlinux.Terminal.service || fail "Terminal has no bus service"
  test -s /usr/share/alder/commands/dev.alderlinux.Terminal.json || fail "Terminal has no command table"
  test -f /usr/share/alder/defaults/apps/terminal.toml || fail "Terminal has no default configuration"
  rpm -q vte291-gtk4 vte-profile >/dev/null || fail "no VTE"
  test "$(grep -v "^#" /etc/xdg/xdg-terminals.list | head -n1)" = dev.alderlinux.Terminal.desktop || fail "Terminal is not first in xdg-terminals.list"
  # xdg-terminal-exec resolves to Terminal, with and without a command, from a clean environment.
  test "$(env -i PATH=$PATH HOME=/tmp xdg-terminal-exec --print-id)" = dev.alderlinux.Terminal.desktop || fail "xdg-terminal-exec does not pick Terminal"
  cmd=$(env -i PATH=$PATH HOME=/tmp xdg-terminal-exec --print-cmd echo "a b")
  test "$cmd" = "$(printf "alder-terminal\n--\necho\na b")" || fail "xdg-terminal-exec builds the wrong command: $cmd"
  rc=0; groves default >/dev/null 2>&1 || rc=$?   # under set -e a bare non-zero exit would end the check
  test "$rc" -eq 1 || fail "groves default must exit 1 with no default grove (got $rc)"
  command -v xdg-terminal-exec >/dev/null || fail "no xdg-terminal-exec"
  command -v code >/dev/null || fail "no code command for Groves"
  # podman-docker (#720): tools that expect `docker` (a VS Code that is not the Flatpak, Dev Containers,
  # scripts) get Podman. nodocker keeps it from printing the emulation notice on every call. Groves does
  # not use it: it talks to the user podman.socket (check-groves.sh), which this leaves alone.
  test -x /usr/bin/docker || fail "no docker command (podman-docker)"
  docker --version | grep -qi podman || fail "docker is not Podman: $(docker --version)"
  test -e /etc/containers/nodocker || fail "docker would print the Podman emulation notice"
  command -v gnome-console >/dev/null && fail "GNOME Console is still installed"
  for app in io.github.kolunmi.Bazaar com.google.Chrome com.visualstudio.code \
      org.gnome.Calendar org.gnome.Contacts org.gnome.clocks org.gnome.Weather org.gnome.Maps \
      org.gnome.Characters org.gnome.font-viewer org.gnome.Showtime org.gnome.Music org.gnome.Decibels \
      org.gnome.Snapshot org.gnome.SimpleScan org.gnome.baobab \
      org.gnome.Logs org.gnome.Connections; do
    grep -q "^\[Flatpak Preinstall $app\]" /usr/share/flatpak/preinstall.d/alder.preinstall || fail "$app is not in preinstall.d"
  done
  # Flatpak apps get codecs (H.264, H.265, AAC, ...) from the runtime codecs-extra extension, which Flatpak
  # does not fetch with an app: it is listed as a runtime for the branch the media apps use.
  grep -A3 "^\[Flatpak Preinstall org.freedesktop.Platform.codecs-extra\]" /usr/share/flatpak/preinstall.d/alder.preinstall | grep -q "^IsRuntime=true" \
    || fail "the Flatpak codecs extension is not in preinstall.d as a runtime"
  grep -A3 "^\[Flatpak Preinstall org.freedesktop.Platform.codecs-extra\]" /usr/share/flatpak/preinstall.d/alder.preinstall | grep -q "^Branch=26.08-extra" \
    || fail "the Flatpak codecs extension is not on the branch of the apps runtime (26.08-extra)"
  flatpak preinstall --help >/dev/null || fail "this flatpak has no preinstall command"
  systemctl is-enabled alder-flatpak-preinstall.service >/dev/null || fail "the preinstall unit is not enabled"
  systemd-analyze verify /usr/lib/systemd/system/alder-flatpak-preinstall.service
  systemctl is-enabled flatpak-add-fedora-repos.service 2>&1 | grep -qE "^masked" || fail "Fedora Flatpak remotes would be added at boot"
  flatpak remotes --system | grep -q flathub || fail "Flathub is not configured system-wide"
  # Settings (#1403): the binary, its launcher, icon and bus service, and every KDE module a page of
  # its falls back to. KDE System Settings stays installed for those, out of the launchers.
  test -x /usr/bin/alder-settings || fail "no alder-settings"
  grep -q "^Exec=alder-settings$" /usr/share/applications/dev.alderlinux.Settings.desktop || fail "Settings has no launcher"
  grep -q "^Exec=/usr/bin/alder-settings --gapplication-service" /usr/share/dbus-1/services/dev.alderlinux.Settings.service || fail "Settings has no bus service"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Settings.svg || fail "Settings has no icon"
  ! ldd /usr/bin/alder-settings | grep -q "not found" || fail "alder-settings misses a library: $(ldd /usr/bin/alder-settings | grep "not found")"
  listed=$(HOME=/tmp QT_QPA_PLATFORM=offscreen kcmshell6 --list 2>/dev/null) || fail "kcmshell6 cannot list its modules"
  for m in $SETTINGS_MODULES; do
    grep -qE "^$m +- " <<<"$listed" || fail "Settings opens $m, which is not installed"
  done
  grep -q "^NoDisplay=true" /usr/share/applications/systemsettings.desktop || fail "KDE System Settings is shown in the launcher"
  grep -q "\"dev.alderlinux.Settings\"\]" /usr/share/alder/defaults/desk.toml || fail "Settings is not pinned by default"
  # Every app icon Alder installs is listed in hicolor'"'"'s cache, or a stale cache hides it (#1302). Alder
  # Monitor is not in the image yet.
  for a in Files Terminal Editor Groves Settings Welcome; do
    test /usr/share/icons/hicolor/icon-theme.cache -nt /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.$a.svg || fail "icon cache is older than the $a icon"
    grep -aq "dev.alderlinux.$a" /usr/share/icons/hicolor/icon-theme.cache || fail "icon cache does not list the $a icon"
  done
  ! rpm -q gnome-software plasma-discover >/dev/null 2>&1 || fail "a software centre is installed"
  # GNOME everyday apps (#281): the ones that are packages are there with their launchers visible...
  for app in org.gnome.DiskUtility org.gnome.Loupe org.gnome.Papers org.gnome.Calculator; do
    f=/usr/share/applications/$app.desktop
    test -f "$f" || fail "no launcher for $app"
    ! grep -qE "^(NoDisplay|Hidden)=true" "$f" || fail "$app is hidden from the launcher"
    ! grep -q "^OnlyShowIn=" "$f" || fail "$app is limited to some desktops"
  done
  # ...and so are the services the Flatpak ones reach over D-Bus (gvfs, EDS, GOA, geoclue, localsearch, keyring).
  for u in /usr/libexec/gvfsd /usr/libexec/evolution-calendar-factory /usr/libexec/evolution-addressbook-factory \
      /usr/libexec/evolution-source-registry /usr/libexec/goa-daemon /usr/libexec/geoclue \
      /usr/libexec/localsearch-3 /usr/bin/gnome-keyring-daemon; do
    test -x "$u" || fail "service binary missing: $u"
  done
  for u in /usr/lib/systemd/user/gvfs-daemon.service /usr/lib/systemd/user/localsearch-3.service; do test -f "$u" || fail "missing $u"; done
  # geoclue needs an agent outside GNOME Shell: its demo agent autostarts, and not only under GNOME.
  grep -q "^Exec=/usr/libexec/geoclue-2.0/demos/agent" /etc/xdg/autostart/geoclue-demo-agent.desktop || fail "no geoclue agent autostart"
  ! grep -qE "^OnlyShowIn=" /etc/xdg/autostart/geoclue-demo-agent.desktop || fail "the geoclue agent is limited to some desktops"
  # ...nothing of what the owner left out (Files, Editor and Monitor wait for the Alder apps), and no KDE launcher in the launchers.
  for pkg in gnome-software gnome-tweaks refine gnome-shell gnome-shell-extension-prefs gnome-extensions-app \
      gnome-console gnome-terminal gnome-system-monitor ptyxis nautilus gnome-text-editor kate konsole dolphin gwenview okular ark kcalc; do
    ! rpm -q "$pkg" >/dev/null 2>&1 || fail "$pkg is installed"
  done
  # Editor (#394): the binary, its launcher, icon and service, and it is the default for text.
  test -x /usr/bin/alder-editor || fail "no alder-editor"
  grep -q "^Exec=alder-editor %U" /usr/share/applications/dev.alderlinux.Editor.desktop || fail "Editor has no launcher"
  grep -q "^Exec=/usr/bin/alder-editor --gapplication-service" /usr/share/dbus-1/services/dev.alderlinux.Editor.service || fail "Editor has no service file"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Editor.svg || fail "Editor has no icon"
  ! ldd /usr/bin/alder-editor | grep -q "not found" || fail "alder-editor misses a library: $(ldd /usr/bin/alder-editor | grep "not found")"
  for t in text/plain text/markdown application/toml application/x-yaml application/json; do
    test "$(XDG_DATA_DIRS=/usr/share gio mime $t | sed -n "s/^Default application for .*: //p")" = dev.alderlinux.Editor.desktop || fail "Editor is not the default for $t"
  done
  # Files (#410): the binary, its launcher, icon and both bus services; it is the default for folders and the only
  # FileManager1 provider (GNOME Files is not in the image).
  test -x /usr/bin/alder-files || fail "no alder-files"
  grep -q "^Exec=alder-files %F" /usr/share/applications/dev.alderlinux.Files.desktop || fail "Files has no launcher"
  grep -q "^Exec=/usr/bin/alder-files --gapplication-service" /usr/share/dbus-1/services/dev.alderlinux.Files.service || fail "Files has no service file"
  grep -q "^Exec=/usr/bin/alder-files --gapplication-service" /usr/share/dbus-1/services/org.freedesktop.FileManager1.service || fail "Files does not provide FileManager1"
  test "$(grep -l "^Name=org.freedesktop.FileManager1" /usr/share/dbus-1/services/*.service /usr/share/dbus-1/system-services/*.service 2>/dev/null | wc -l)" -eq 1 || fail "FileManager1 has more than one provider"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Files.svg || fail "Files has no icon"
  ! ldd /usr/bin/alder-files | grep -q "not found" || fail "alder-files misses a library: $(ldd /usr/bin/alder-files | grep "not found")"
  test "$(XDG_DATA_DIRS=/usr/share gio mime inode/directory | sed -n "s/^Default application for .*: //p")" = dev.alderlinux.Files.desktop || fail "Files is not the default for inode/directory"
  ! ls /usr/share/applications/org.gnome.Nautilus*.desktop >/dev/null 2>&1 || fail "GNOME Files has a launcher"
  # Welcome (#190): a binary, a launcher, an icon, and an autostart entry that opens it only while its switch is on.
  test -x /usr/libexec/alder-welcome || fail "no alder-welcome"
  grep -q "^Exec=/usr/libexec/alder-welcome --autostart" /etc/xdg/autostart/dev.alderlinux.Welcome.desktop || fail "Welcome is not started at sign-in"
  grep -q "^Exec=/usr/libexec/alder-welcome$" /usr/share/applications/dev.alderlinux.Welcome.desktop || fail "Welcome has no launcher"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Welcome.svg || fail "Welcome has no icon"
  cfg=$(mktemp -d); mkdir -p "$cfg/alder/apps"; printf "show_at_sign_in = false\n" > "$cfg/alder/apps/welcome.toml"
  XDG_CONFIG_HOME="$cfg" timeout 20 /usr/libexec/alder-welcome --autostart || fail "Welcome with its switch off must exit quietly (rc $?)"
  for d in org.gnome.Software org.gnome.tweaks org.gnome.Tweaks org.gnome.Extensions org.gnome.Console \
      org.gnome.Terminal org.gnome.SystemMonitor gnome-system-monitor-kde org.gnome.Nautilus org.gnome.TextEditor org.gnome.Ptyxis io.missioncenter.MissionCenter; do
    test ! -e /usr/share/applications/$d.desktop || fail "$d has a launcher"
  done
  for f in /usr/share/applications/org.kde.*.desktop /usr/share/applications/kcm_*.desktop /usr/share/applications/k*.desktop; do
    test -f "$f" || continue
    grep -qE "^(NoDisplay|Hidden)=true" "$f" || fail "KDE launcher is shown: $f"
  done
'
echo "ok: no Ghostty, the Flatpak preinstall set (GNOME everyday apps) and unit are in place, the host-side GNOME apps and services are there, the excluded apps are not"
