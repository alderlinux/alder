set -uo pipefail
style=$1
export XDG_RUNTIME_DIR=/tmp/run XDG_DATA_HOME=/tmp/data XDG_DATA_DIRS=/tmp/share
export XDG_CONFIG_HOME=/tmp/config XDG_CACHE_HOME=/tmp/cache XDG_STATE_HOME=/tmp/state LC_ALL=C.UTF-8
export GTK_A11Y=none GDK_BACKEND=wayland GSK_RENDERER=cairo GSETTINGS_BACKEND=keyfile
export ALDER_BLUR=0 RUST_LOG=info
mkdir -m 700 -p "$HOME" /tmp/{run,config/alder,data/applications,share/icons,cache,state,bin}
ln -s /usr/share/{mime,glib-2.0} /tmp/share/
ln -s /usr/share/icons/{Adwaita,hicolor} /src/image/rootfs/usr/share/icons/Alder /tmp/share/icons/
ln -s /src/design/fonts /tmp/data/fonts
cp /src/apps/terminal/data/dev.alderlinux.Terminal.desktop /tmp/data/applications/
printf '#!/bin/sh\nexec bash --norc\n' >/tmp/bin/groves; chmod +x /tmp/bin/groves
export PATH=/tmp/bin:$PATH
echo "output * resolution 1728x1080 bg #20303a solid_color" >/tmp/sway.conf
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/sway.conf &
trap 'kill $(jobs -p) 2>/dev/null || :' EXIT
sleep 0.8
export WAYLAND_DISPLAY=$(basename /tmp/run/wayland-[0-9])
/w/fakekga & sleep 0.3
target/debug/fake-groves work:running:fedora:45 rust:stopped &
gdbus wait --session --timeout 5 dev.alderlinux.Groves
target/debug/alder-terminal --scheme "$style" 2>/tmp/term.log &
TP=$!
gdbus wait --session --timeout 5 dev.alderlinux.Terminal
sleep 2
echo "--- kga log after start"; cat /tmp/kga.log
snap() { sleep "${2:-1}"; echo "$(date +%T) snap $1" >&2; grim "/out/$1-$style.png"; }
snap main-only 0.5
echo "$(date +%T) action" >&2; gdbus call --session --dest dev.alderlinux.Terminal --object-path /dev/alderlinux/Terminal --method org.freedesktop.Application.ActivateAction toggle-quick "[]" "{}"
sleep 4; wtype -d 30 "echo hello-quick" -k Return; snap quick-open 1

echo "$(date +%T) --- F12 hide"
pkill -USR1 fakekga; sleep 0.8; snap quick-hidden 0.3
echo "--- F12 press again: show, tab kept"
pkill -USR1 fakekga; sleep 1; snap quick-again 0.5
echo "--- app log"; cat /tmp/term.log | cut -c1-200 | head -20
