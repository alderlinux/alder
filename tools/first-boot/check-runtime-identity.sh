#!/usr/bin/env bash
# usage: check-runtime-identity.sh <runtime-image>
# The installer runtime does not present itself as Fedora (#1194): the live root's os-release and
# /.buildstamp name Alder, the same buildstamp and os-release are in the initramfs, and Fedora's
# release and logo packages are not installed. Source only: it reads the built image, boots nothing.
set -euo pipefail
img=${1:?usage: check-runtime-identity.sh <runtime-image>}
fail=0
bad() { echo "identity: $*" >&2; fail=1; }
run() { podman run --rm --network=none "$img" sh -c "$1"; }

pk=$(run 'rpm -qa --qf "%{NAME}\n" | grep -E "^(fedora-logos|fedora-release|console-login-helper-messages-issuegen)" || true')
[ -z "$pk" ] || bad "Fedora branding packages are installed: $pk"
run 'rpm -q generic-logos generic-release >/dev/null' || bad "generic-logos or generic-release is missing"

osr=$(run 'cat /etc/os-release')
printf '%s\n' "$osr" | grep -q '^NAME="Alder Linux"$' || bad "os-release NAME is not Alder Linux"
printf '%s\n' "$osr" | grep -q '^PRETTY_NAME="Alder Linux ' || bad "os-release PRETTY_NAME is not Alder Linux"
if printf '%s\n' "$osr" | grep -iE '^(NAME|PRETTY_NAME|VERSION|LOGO|HOME_URL|SUPPORT_URL|BUG_REPORT_URL|DOCUMENTATION_URL)=.*fedora'; then bad "a display field of os-release says Fedora"; fi

bs=$(run 'cat /.buildstamp')
printf '%s\n' "$bs" | grep -qx 'Product=Alder Linux' || bad ".buildstamp Product is not Alder Linux"
printf '%s\n' "$bs" | grep -qx 'IsFinal=False' || bad ".buildstamp IsFinal is not False"
printf '%s\n' "$bs" | grep -qi fedora && bad ".buildstamp says Fedora"

ird=$(run 'm=$(echo /usr/lib/modules/*); lsinitrd -f usr/lib/initrd-release $m/initramfs.img; echo ---; lsinitrd -f .buildstamp $m/initramfs.img')
printf '%s\n' "$ird" | grep -q '^NAME="Alder Linux"$' || bad "initramfs initrd-release is not Alder Linux"
printf '%s\n' "$ird" | grep -qx 'Product=Alder Linux' || bad "initramfs .buildstamp is not Alder Linux"

# The WebUI success screen links to Alder's tracker, not Fedora's forum (#1271).
run '! grep -rIlF discussion.fedoraproject.org /usr/share/cockpit/anaconda-webui; zcat /usr/share/cockpit/anaconda-webui/index.js.gz | grep -qF https://github.com/alderlinux/alder/issues' \
  || bad "the WebUI still links to Fedora's discussion forum, or lacks the Alder tracker link"
run 'zcat /usr/share/cockpit/anaconda-webui/index.js.gz | { ! grep -qiE "discussion\.fedora|fedoraproject\.org/tag"; }' || bad "the WebUI bundle names a Fedora forum"

for f in /etc/issue /etc/issue.net /usr/lib/issue /etc/motd; do
  run "! grep -qi fedora $f 2>/dev/null" || bad "$f says Fedora"
done
[ "$fail" = 0 ] && echo "ok: the runtime identifies as Alder Linux in the live root and the initramfs; no Fedora release or logo packages"
exit "$fail"
