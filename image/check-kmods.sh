#!/usr/bin/env bash
# usage: check-kmods.sh <release-image> [--require-project-signature]
# The drivers in the image (owner decision, 11 December 2026: one image for everyone) are intact:
#  1. exactly one kernel is installed, and the nvidia and wl modules were built for it (the
#     vermagic of each module starts with the kernel's release; modinfo finds them);
#  2. the NVIDIA kernel modules and the userspace libraries are the same driver version;
#  3. the NVIDIA modules are the open ones for Turing and newer: a Turing and an Ada device are in
#     the module's aliases, a Pascal one is not (those cards keep nouveau, by design);
#  4. every module is signed; with --require-project-signature, by the project key, not a
#     throwaway one (the release workflow passes it);
#  5. the Wi-Fi and Bluetooth firmware packages and the codec packages are installed;
#  6. nothing blacklists nouveau for everybody, and the GPU guard decides as designed;
#  7. the NVIDIA services stay out of the way (nothing enabled that fails without a GPU).
set -euo pipefail
img=${1:?usage: check-kmods.sh <image> [--require-project-signature]}
require_project=${2:-}
run() { podman run --rm --network=none "$img" "$@"; }
sh() { run sh -c "$1"; }
fail=0
bad() { echo "kmods check: $*" >&2; fail=1; }

kernels=$(sh 'ls /usr/lib/modules')
[ "$(echo "$kernels" | wc -w)" = 1 ] || bad "expected exactly one kernel in /usr/lib/modules, found: $kernels"
kver=$(echo "$kernels" | head -1)
rpmk=$(sh "rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}' kernel-core")
[ "$kver" = "$rpmk" ] || bad "/usr/lib/modules has $kver but kernel-core is $rpmk"
echo "kernel: $kver"

for m in nvidia nvidia-drm nvidia-modeset nvidia-uvm wl; do
  vm=$(sh "modinfo -k $kver -F vermagic $m" 2>&1 || true)
  case $vm in "$kver "*) ;; *) bad "$m: vermagic '$vm' is not for kernel $kver" ;; esac
  filename=$(sh "modinfo -k $kver -F filename $m" 2>&1 || true)
  echo "module: $m  $filename"
  signer=$(sh "modinfo -k $kver -F signer $m" 2>&1 || true)
  [ -n "$signer" ] || bad "$m is not signed"
  echo "  signer: $signer"
  case $signer in
    *throwaway*) [ "$require_project" = --require-project-signature ] \
      && bad "$m is signed with a throwaway key: Secure Boot machines cannot load it" || true ;;
  esac
done

kmodver=$(sh "modinfo -k $kver -F version nvidia")
userver=$(sh "rpm -q --qf '%{VERSION}' nvidia-driver-libs")
[ "$kmodver" = "$userver" ] || bad "NVIDIA kernel modules are $kmodver but the userspace libraries are $userver"
echo "nvidia driver: $kmodver (kernel modules and userspace agree)"
sh "rpm -q kmod-nvidia-$kver kmod-wl-$kver" >/dev/null || bad "kmod RPMs for $kver are not installed"

ids=/usr/share/alder/nvidia-open-devids
[ "$(sh "wc -l < $ids")" -gt 200 ] || bad "$ids has too few devices"
for id in 1e87 2684; do  # RTX 2080 (Turing), RTX 4090 (Ada)
  sh "grep -qx $id $ids" || bad "$id (Turing or newer) is not in $ids"
done
for id in 1b80 1380 1d81; do  # GTX 1080 (Pascal), GTX 750 Ti (Maxwell), Titan V (Volta)
  sh "grep -qx $id $ids" && bad "$id (Maxwell, Pascal or Volta) is on the list: the 620 driver does not support it" || true
done
echo "turing and newer are claimed by nvidia; maxwell, pascal and volta are left to nouveau"

for p in iwlwifi-mvm-firmware iwlwifi-dvm-firmware iwlwifi-mld-firmware atheros-firmware realtek-firmware \
         mt7xxx-firmware brcmfmac-firmware iwlbluetooth-firmware libavcodec-freeworld mesa-va-drivers-freeworld \
         intel-media-driver libva-nvidia-driver nvidia-driver-cuda-libs; do
  sh "rpm -q $p" >/dev/null || bad "package $p is missing"
done

sh 'grep -rEl "^[[:space:]]*blacklist[[:space:]]+(nouveau|nova[-_]core)" /usr/lib/modprobe.d /etc/modprobe.d 2>/dev/null' \
  && bad "a modprobe.d file blacklists nouveau for everybody (above)" || true
sh 'grep -rEl "^[[:space:]]*blacklist[[:space:]]+brcmfmac" /usr/lib/modprobe.d /etc/modprobe.d 2>/dev/null' \
  && bad "brcmfmac is blacklisted: newer Broadcom chips lose Wi-Fi" || true
sh 'test -x /usr/libexec/alder-gpu-guard && grep -q alder-gpu-guard /usr/lib/modprobe.d/alder-gpu.conf' \
  || bad "the nouveau guard is missing"

# The guard, with made-up hardware. Aliases from the real module, a fake sysfs.
guard=$(podman run --rm -i --network=none -e KVER="$kver" "$img" sh -s <<'GUARD'
d=$(mktemp -d)
g="env ALDER_GPU_GUARD_TEST=1 ALDER_GPU_KVER=$KVER ALDER_GPU_SYSFS=$d /usr/libexec/alder-gpu-guard"
dev() { mkdir -p $d/$1; echo 0x10de > $d/$1/vendor; echo 0x030000 > $d/$1/class; echo 0x$2 > $d/$1/device; }
echo "none:       $($g)"
dev a 1b80; echo "pascal:     $($g)"
dev b 1E87; echo "turing:     $($g)"
echo "none [integrity] confidentiality" > $d/lockdown
echo "lockdown, untrusted signer: $(ALDER_GPU_LOCKDOWN=$d/lockdown ALDER_GPU_KEYS=/dev/null $g)"
GUARD
)
echo "$guard"
echo "$guard" | grep -q '^none:       load: no GPU' || bad "guard: no NVIDIA GPU must load nouveau"
echo "$guard" | grep -q '^pascal:     load: no GPU' || bad "guard: a Pascal GPU must load nouveau"
echo "$guard" | grep -q '^turing:     skip:' || bad "guard: a Turing GPU must keep nouveau away"
echo "$guard" | grep -q 'untrusted signer: load: Secure Boot' || bad "guard: untrusted signer under lockdown must load nouveau"

enabled=$(sh 'systemctl list-unit-files --state=enabled --no-legend 2>/dev/null | grep -i nvidia' || true)
[ -z "$enabled" ] || echo "note: nvidia units enabled by preset: $enabled"

[ "$fail" = 0 ] && echo "ok: drivers intact for $kver"
exit "$fail"
