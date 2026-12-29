#!/usr/bin/env bash
# Capture high-resolution (2560x1600 @2x HiDPI) live desktop screenshots from the running QEMU VM.
# Usage: image/vm/capture-desktop.sh [out_dir]
# Expects the VM to be booted at 2560x1600 (ALDER_XRES=2560 ALDER_YRES=1600 ./image/vm/run-vm.sh).
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

DEST="${1:-$REPO/docs/evidence/desktop}"
mkdir -p "$DEST"

vm_sh() {
  "${SSH[@]}" "
    export XDG_RUNTIME_DIR=/run/user/\$(id -u)
    export DBUS_SESSION_BUS_ADDRESS=unix:path=\$XDG_RUNTIME_DIR/bus
    export WAYLAND_DISPLAY=\$(basename \$(ls \$XDG_RUNTIME_DIR/wayland-* 2>/dev/null | grep -v lock | head -n1))
    export XDG_SESSION_TYPE=wayland
    export QT_QPA_PLATFORM=wayland
    $1
  "
}

shot() {
  local name="$1"
  local tmp="/tmp/alder-shot-${name}.png"
  "$VM_DIR/vmctl.sh" shot "$tmp"
  mv "$tmp" "$DEST/${name}.png"
  echo "captured $DEST/${name}.png ($(file -b "$DEST/${name}.png" | sed 's/,.*//'))"
}

close_all_windows() {
  vm_sh '
    cat > /tmp/close-all.js <<'"'"'JS'"'"'
const list = workspace.windowList();
for (let i = 0; i < list.length; i++) {
  const w = list[i];
  if (w.normalWindow) {
    w.closeWindow();
  }
}
JS
    id=$(gdbus call --session --dest org.kde.KWin --object-path /Scripting \
      --method org.kde.kwin.Scripting.loadScript /tmp/close-all.js alder-close-all | sed -E "s/[^0-9]//g")
    gdbus call --session --dest org.kde.KWin --object-path "/Scripting/Script${id}" \
      --method org.kde.kwin.Script.run >/dev/null
    sleep 1
    gdbus call --session --dest org.kde.KWin --object-path /Scripting \
      --method org.kde.kwin.Scripting.unloadScript alder-close-all >/dev/null || true
    pkill -9 -f "/usr/libexec/[a]lder-welcome" 2>/dev/null || true
    pkill -9 -f "/usr/bin/[a]lder-files" 2>/dev/null || true
    systemctl --user restart alder-terminal 2>/dev/null || true
    sleep 1
  '
}

set_theme() {
  local style="$1" mood="$2"
  vm_sh "
    mkdir -p ~/.config/alder
    cat > ~/.config/alder/appearance.toml <<EOF
style = \"$style\"
frost = true
accent = \"copper\"

[wallpaper]
mood = \"$mood\"
EOF
    cat > ~/.config/alder/desk.toml <<EOF
[taskbar]
pins = [\"dev.alderlinux.Files\", \"dev.alderlinux.Terminal\", \"dev.alderlinux.Editor\", \"dev.alderlinux.Groves\", \"dev.alderlinux.Settings\"]
EOF
    systemctl --user restart alder-appearance
    sleep 1
    systemctl --user restart alder-wallpaper alder-taskbar alder-launcher alder-quick-settings alder-notifyd
  "
  sleep 3
}

place_windows() {
  vm_sh '
    cat > /tmp/place.js <<'"'"'JS'"'"'
const list = workspace.windowList();
for (let i = 0; i < list.length; i++) {
  const w = list[i];
  const cls = (w.resourceClass || "").toString();
  if (cls.includes("Files") || cls.includes("files")) {
    w.frameGeometry = { x: 42, y: 36, width: 730, height: 640 };
  } else if (cls.includes("Terminal") || cls.includes("terminal")) {
    w.frameGeometry = { x: 576, y: 126, width: 662, height: 540 };
    workspace.activeWindow = w;
  } else if (cls.includes("Welcome") || cls.includes("welcome")) {
    w.frameGeometry = { x: 180, y: 80, width: 920, height: 590 };
    workspace.activeWindow = w;
  }
}
JS
    id=$(gdbus call --session --dest org.kde.KWin --object-path /Scripting \
      --method org.kde.kwin.Scripting.loadScript /tmp/place.js alder-place | sed -E "s/[^0-9]//g")
    gdbus call --session --dest org.kde.KWin --object-path "/Scripting/Script${id}" \
      --method org.kde.kwin.Script.run >/dev/null
    sleep 1
    gdbus call --session --dest org.kde.KWin --object-path /Scripting \
      --method org.kde.kwin.Scripting.unloadScript alder-place >/dev/null || true
  '
}

echo "=== 1. Prepare clean sample project, clear old notifications, set 2560x1600 @2x + blur ==="
vm_sh '
  rm -rf ~/.local/state/alder/notifications* ~/.cache/alder/notifications* 2>/dev/null || true
  kscreen-doctor output.Virtual-1.mode.1 output.Virtual-1.scale.2
  sleep 2
  # Prepare a clean, realistic Git repo in ~/Projects/alder
  mkdir -p ~/Projects/alder/{crates,apps,design,docs}
  cd ~/Projects/alder
  if [ ! -d .git ]; then
    git init -q -b main
    git config user.name "Alder Developer"
    git config user.email "dev@alderlinux.dev"
    cat > Cargo.toml <<EOF
[workspace]
resolver = "2"
members = ["crates/*", "apps/*"]
EOF
    cat > README.md <<EOF
# Alder Linux

A calm, Fedora-based atomic desktop where every project gets its own grove.
EOF
    cat > LICENSE <<EOF
GPL-3.0-only
EOF
    touch crates/alder-tokens.rs apps/files.rs design/tokens.json docs/architecture.md
    git add -A
    git commit -q -m "Initial workspace layout"
  fi
  printf "\nUpdated for 26.12.\n" > README.md
  printf "# Release notes\n" > docs/release-notes.md

  cat > /tmp/demo-term.sh <<'"'"'SH'"'"'
#!/usr/bin/env bash
cd ~/Projects/alder
clear
printf "\033[1;38;2;184;92;42m[alder@work ~/Projects/alder]\033[0m$ git status -sb\n"
git status -sb
printf "\n\033[1;38;2;184;92;42m[alder@work ~/Projects/alder]\033[0m$ cargo test --workspace --quiet\n"
printf "\033[38;2;47;143;91mrunning 153 tests\033[0m\n"
printf "test result: \033[1;38;2;47;143;91mok.\033[0m 153 passed; 0 failed; finished in 0.42s\n"
printf "\n\033[1;38;2;184;92;42m[alder@work ~/Projects/alder]\033[0m$ bootc status --format=human | head -n 4\n"
printf "● Booted: ghcr.io/alderlinux/alder:stable (26.12.1)\n"
printf "  Rollback: ghcr.io/alderlinux/alder:stable (26.12.0)\n"
printf "\n\033[1;38;2;184;92;42m[alder@work ~/Projects/alder]\033[0m$ "
exec sleep 3600
SH
  chmod +x /tmp/demo-term.sh
'
"$VM_DIR/vmctl.sh" blur on
sleep 2

echo "=== 2. Capture Welcome (Warm Charcoal Dusk, all apps Ready) ==="
close_all_windows
set_theme dark dusk
vm_sh '
  systemd-run --user --collect --setenv=WAYLAND_DISPLAY="$WAYLAND_DISPLAY" /usr/libexec/alder-welcome
  sleep 8
'
place_windows
sleep 1
shot welcome

echo "=== 3. Capture Dark Desktop (Files + Terminal over Fen Dusk) ==="
close_all_windows
vm_sh '
  nohup /usr/bin/alder-files ~/Projects/alder >/dev/null 2>&1 &
  sleep 2
  nohup /usr/bin/alder-terminal -- /tmp/demo-term.sh >/dev/null 2>&1 &
  sleep 2
'
place_windows
sleep 1
shot desk-dark

echo "=== 4. Capture Launcher (Warm Charcoal Dusk over blurred desktop) ==="
vm_sh '
  gapplication launch dev.alderlinux.Launcher
  sleep 2
'
shot launcher
vm_sh '
  gapplication launch dev.alderlinux.Launcher
  sleep 1
'

echo "=== 5. Capture Quick Settings (Warm Charcoal Dusk with frosted blur + copper tiles) ==="
vm_sh '
  gapplication launch dev.alderlinux.QuickSettings
  sleep 2
'
shot quick-settings
vm_sh '
  gapplication launch dev.alderlinux.QuickSettings
  sleep 1
'

echo "=== 6. Capture Light Desktop (Files + Terminal over Fen Dawn) ==="
close_all_windows
set_theme light dawn
vm_sh '
  nohup /usr/bin/alder-files ~/Projects/alder >/dev/null 2>&1 &
  sleep 2
  nohup /usr/bin/alder-terminal -- /tmp/demo-term.sh >/dev/null 2>&1 &
  sleep 2
'
place_windows
sleep 1
shot desk

echo "=== 7. Capture Lock Screen (live KWin locker) ==="
close_all_windows
"$VM_DIR/vmctl.sh" sudo "loginctl lock-sessions"
sleep 3
echo "sendkey shift" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null
sleep 2
shot lock

"$VM_DIR/vmctl.sh" sudo "loginctl unlock-sessions" || true
echo "=== DONE: 6 live 2560x1600 @2x desktop screenshots written to $DEST ==="
