#!/usr/bin/env bash
# usage: check-branding.sh <release-image> [expected IMAGE_VERSION]
# Fedora's marks are not in the image (#72): none of its release or logo packages, no file named
# for them, and an os-release that is Alder's and complete. Run against the release image.
set -euo pipefail
img=${1:?usage: check-branding.sh <image> [image-version]}
want=${2:-}
fail=0
bad() { echo "branding: $*" >&2; fail=1; }
run() { podman run --rm "$img" sh -c "$1"; }

pk=$(run 'rpm -qa --qf "%{NAME}\n" | grep -E "^(fedora-logos|fedora-release|plasma-lookandfeel-fedora|fedora-bookmarks)" || true')
[ -z "$pk" ] || bad "Fedora branding packages are installed: $pk"
# generic-logos keeps Fedora's file names for its own generic artwork (it is the package Fedora
# publishes for derived systems); anything else with such a name is a mark.
files=$(run 'for f in $(find /usr/share /usr/lib /etc \( -iname "*fedora*logo*" -o -path "/usr/share/wallpapers/Fedora" -o -path "/usr/share/plasma/look-and-feel/org.fedoraproject.*" -o -name "org.fedoraproject.fedora*.desktop" \) 2>/dev/null); do rpm -qf "$f" 2>/dev/null | grep -q "^generic-logos-" || echo "$f"; done | head -20' || true)
[ -z "$files" ] || bad "files carry Fedora's mark: $files"

osr=$(run 'cat /usr/lib/os-release')
for key in NAME PRETTY_NAME ID VERSION VERSION_ID IMAGE_ID IMAGE_VERSION LOGO HOME_URL SUPPORT_URL BUG_REPORT_URL; do
  printf '%s\n' "$osr" | grep -q "^$key=." || bad "os-release has no $key"
done
printf '%s\n' "$osr" | grep -q '^NAME="Alder Linux"' || bad "os-release NAME is not Alder Linux"
printf '%s\n' "$osr" | grep -q '^ID=alder$' || bad "os-release ID is not alder"
if printf '%s\n' "$osr" | grep -v '^ID_LIKE=' | grep -qi fedora; then bad "os-release names Fedora outside ID_LIKE"; fi
[ -z "$want" ] || printf '%s\n' "$osr" | grep -qx "IMAGE_VERSION=$want" || bad "IMAGE_VERSION is not $want"
logo=$(printf '%s\n' "$osr" | sed -n 's/^LOGO=//p')
run "test -s /usr/share/icons/hicolor/scalable/apps/$logo.svg" || bad "the LOGO icon $logo is not installed"
for f in /etc/issue /usr/lib/issue /etc/motd /usr/lib/motd; do
  run "! grep -qi fedora $f 2>/dev/null" || bad "$f says Fedora"
done
[ "$fail" = 0 ] && echo "ok: no Fedora branding packages or logos; os-release is Alder's and complete"
exit "$fail"
