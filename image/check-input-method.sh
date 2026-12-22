#!/usr/bin/env bash
# Issue 1472: the session sets GTK_IM_MODULE=simple unless an input method is on, and a
# GTK_IM_MODULE of the person's own wins. Stubs stand in for systemd, KWin's setting and pgrep.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
mkdir "$work/bin"
cat >"$work/bin/systemctl" <<'STUB'
#!/bin/sh
case "$2" in
    show-environment) cat "$STATE/manager" ;;
    unset-environment) shift 2; for v in "$@"; do sed -i "/^$v=/d" "$STATE/manager"; done ;;
esac
STUB
printf '#!/bin/sh\ncat "$STATE/kwin" 2>/dev/null\n' >"$work/bin/kreadconfig6"
printf '#!/bin/sh\n[ -e "$STATE/running" ]\n' >"$work/bin/pgrep"
printf '#!/bin/sh\n' >"$work/bin/logger"
chmod +x "$work/bin/"*

reset() {
    rm -rf "$work/state" "$work/home" "$work/system"
    mkdir -p "$work/state" "$work/home/.config/autostart" "$work/system"
    : >"$work/state/manager"
}
# result [VAR=value...]: GTK_IM_MODULE as the session would import it.
result() {
    env -u GTK_IM_MODULE -u ALDER_GTK_IM -u XDG_CONFIG_HOME PATH="$work/bin:$PATH" HOME="$work/home" \
        STATE="$work/state" ALDER_SYSTEM_AUTOSTART="$work/system" "$@" \
        sh -euc '. "$0"; alder_gtk_compose >/dev/null; echo "${GTK_IM_MODULE-unset}"' \
        "$here/rootfs/usr/libexec/alder-gtk-compose"
}
expect() { local want=$1 name=$2 got; shift 2; got=$(result "$@"); [ "$got" = "$want" ] || fail "$name: GTK_IM_MODULE is '$got', not '$want'"; echo "ok: $name"; }
entry() { printf '[Desktop Entry]\nType=Application\nExec=%s\n%s\n' "$2" "${3:-}" >"$1"; }

reset; expect simple "nothing configured"
reset; echo /usr/share/applications/x.desktop >"$work/state/kwin"; expect unset "KWin's InputMethod"
reset; touch "$work/state/running"; expect unset "Fcitx or IBus running"
reset; entry "$work/home/.config/autostart/org.fcitx.Fcitx5.desktop" "flatpak run org.fcitx.Fcitx5"; expect unset "the person's Fcitx autostart"
reset; entry "$work/system/ibus.desktop" "ibus-daemon -rxd"; expect unset "a system IBus autostart"
reset; entry "$work/system/ibus.desktop" "ibus-daemon -rxd"; entry "$work/home/.config/autostart/ibus.desktop" "ibus-daemon" "Hidden=true"; expect simple "an autostart the person switched off"
reset; entry "$work/home/.config/autostart/other.desktop" "/usr/bin/other"; expect simple "another autostart"
reset; expect xim "the person's own, from the login" GTK_IM_MODULE=xim
reset; expect "" "the person's own, set empty" GTK_IM_MODULE=
# From environment.d it is in the user manager, not in the script's environment: nothing to import.
reset; echo GTK_IM_MODULE=fcitx >"$work/state/manager"; expect unset "the person's own, in the user manager"
[ "$(cat "$work/state/manager")" = GTK_IM_MODULE=fcitx ] || fail "the person's value was touched"
reset; printf 'GTK_IM_MODULE=simple\nALDER_GTK_IM=1\n' >"$work/state/manager"; expect simple "left over from the last session"
reset; printf 'GTK_IM_MODULE=simple\nALDER_GTK_IM=1\n' >"$work/state/manager"; echo x >"$work/state/kwin"; expect unset "left over, then an input method turned on"
[ ! -s "$work/state/manager" ] || fail "the left-over value stayed"
reset; printf 'GTK_IM_MODULE=ibus\nALDER_GTK_IM=1\n' >"$work/state/manager"; expect unset "the person's value over an old marker"
grep -qx GTK_IM_MODULE=ibus "$work/state/manager" || fail "the person's value was removed"
