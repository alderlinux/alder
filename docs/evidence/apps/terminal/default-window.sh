set -uo pipefail
style=$1
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run XDG_DATA_HOME=/tmp/data XDG_DATA_DIRS=/tmp/share
export XDG_CONFIG_HOME=/tmp/config XDG_CACHE_HOME=/tmp/cache XDG_STATE_HOME=/tmp/state LC_ALL=C.UTF-8
export GTK_A11Y=none GDK_BACKEND=wayland GSK_RENDERER=cairo GSETTINGS_BACKEND=keyfile ALDER_BLUR=0
mkdir -m 700 -p "$HOME" /tmp/{run,config/alder,data/applications,share/icons,cache,state,bin}
ln -s /usr/share/{mime,glib-2.0} /tmp/share/
ln -s /usr/share/icons/{Adwaita,hicolor} /src/image/rootfs/usr/share/icons/Alder /tmp/share/icons/
ln -s /src/design/fonts /tmp/data/fonts
cp /src/apps/terminal/data/dev.alderlinux.Terminal.desktop /tmp/data/applications/
printf 'PS1="\\$ "\nPROMPT_COMMAND='"'"'printf "\\033]0;rust: ~/Projects\\007"'"'"'\n' >/tmp/rc
printf '#!/bin/sh\nexec bash --rcfile /tmp/rc\n' >/tmp/bin/groves; chmod +x /tmp/bin/groves
export PATH=/tmp/bin:$PATH
echo "output * resolution 1728x1080 bg #20303a solid_color" >/tmp/sway.conf
echo "default_border none" >>/tmp/sway.conf
echo "for_window [app_id=\".*\"] floating enable, move position 100 60" >>/tmp/sway.conf
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/sway.conf &
trap 'kill $(jobs -p) 2>/dev/null || :' EXIT
sleep 0.8
export WAYLAND_DISPLAY=$(basename /tmp/run/wayland-[0-9])
target/debug/fake-groves rust:running:fedora:45 web:stopped &
gdbus wait --session --timeout 5 dev.alderlinux.Groves
target/debug/alder-terminal --scheme "$style" 2>/tmp/term.log &
gdbus wait --session --timeout 5 dev.alderlinux.Terminal
sleep 3
wtype -d 30 "echo hi" -k Return; sleep 1
export SWAYSOCK=$(ls /tmp/run/sway-ipc.*.sock); swaymsg -t get_tree | grep -E '"(app_id|width|height)"' | head -20
grim /out/window-$style.png
cat /tmp/term.log | cut -c1-200 | head
