w() { command wtype -k Shift_L; sleep 0.25; command wtype "$@"; }
set -uo pipefail
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run XDG_DATA_HOME=/tmp/data XDG_DATA_DIRS=/tmp/share
export XDG_CONFIG_HOME=/tmp/config XDG_CACHE_HOME=/tmp/cache XDG_STATE_HOME=/tmp/state LC_ALL=C.UTF-8
export GTK_A11Y=none GDK_BACKEND=wayland GSK_RENDERER=cairo GSETTINGS_BACKEND=keyfile ALDER_BLUR=0
mkdir -m 700 -p "$HOME" /tmp/{run,config/alder,data/applications,share/icons,cache,state,bin}
ln -s /usr/share/{mime,glib-2.0} /tmp/share/
ln -s /usr/share/icons/{Adwaita,hicolor} /src/image/rootfs/usr/share/icons/Alder /tmp/share/icons/
ln -s /src/design/fonts /tmp/data/fonts
cp /src/apps/terminal/data/dev.alderlinux.Terminal.desktop /tmp/data/applications/
printf 'PS1="\\$ "\n' >/tmp/rc
printf '#!/bin/sh\nexec bash --rcfile /tmp/rc\n' >/tmp/bin/groves; chmod +x /tmp/bin/groves
export PATH=/tmp/bin:$PATH
printf 'output * resolution 1200x800 bg #20303a solid_color\ndefault_border none\nfor_window [app_id=".*"] floating enable, move position 0 0\n' >/tmp/sway.conf
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/sway.conf &
trap 'kill $(jobs -p) 2>/dev/null || :' EXIT
sleep 0.8
export WAYLAND_DISPLAY=$(basename /tmp/run/wayland-[0-9])
export SWAYSOCK=$(ls /tmp/run/sway-ipc.*.sock)
target/debug/fake-groves rust:running:fedora:45 &
gdbus wait --session --timeout 5 dev.alderlinux.Groves
target/debug/alder-terminal 2>/tmp/term.log &
gdbus wait --session --timeout 5 dev.alderlinux.Terminal
sleep 3
swaymsg -t get_tree | grep -E '"(app_id|width|height|x|y)"' | head -12
# a foreground command that dies on ^C and prints what it receives
sleep 2; w -d 40 "  echo zebra-token; cat -v" -k Return; sleep 1
grim /out/1-before.png
chord() { command wtype -M ctrl -M shift -k "$1" -m shift -m ctrl; sleep 0.6; }
chord f; sleep 0.5; w -d 60 "zebra"; sleep 0.5; w -k Return; sleep 0.5
grim /out/2-selected.png
w -k Escape; sleep 0.5
chord c
sleep 0.3; w -d 60 " "; sleep 0.3
chord v
sleep 0.3; w -k Return; sleep 0.5
grim /out/3-after-copy-paste.png
sleep 0.5; w -M ctrl -k c -m ctrl; sleep 0.8
w -d 30 "echo AFTER-PLAIN-CTRL-C" -k Return; sleep 0.8
grim /out/4-plain-ctrl-c.png
cat /tmp/term.log | cut -c1-200 | head
