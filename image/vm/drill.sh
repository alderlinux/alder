#!/usr/bin/env bash
# Phase 0 A -> B -> A drill for the Alder dev image.
# Needs: dev images localhost:5000/alder:{a,b} in rootless podman (build.sh a; build.sh b, with a
# change between them), a registry on 127.0.0.1:5000 (docker container alder-dev-registry), QEMU
# with KVM and OVMF. SKIP_INSTALL=1 reuses the disk in $ALDER_OUT.
# A_TAG and B_TAG name the two images (default a and b); FILESYSTEM defaults to btrfs, the layout
# the owner decided on (#253, #256).
set -euo pipefail
A=${A_TAG:-a}; B=${B_TAG:-b}; FILESYSTEM=${FILESYSTEM:-btrfs}
# zstd compression for btrfs comes from a kernel argument: bootc install does not set mount options.
KARGS=; [[ "$FILESYSTEM" == btrfs ]] && KARGS="--karg=rootflags=compress=zstd:1"
# Every expectation below is fatal; that is the point of the drill. DRILL_SABOTAGE=<name> breaks
# one thing on purpose so the matching assertion can be seen to fail (the CI "control" input):
#   no-upgrade    never publish B: the machine must still run A, "expected B" fails
#   lose-home     delete the marker in /var/home before the upgrade: "did not survive" fails
#   lose-apps     delete a preinstalled app's desktop file before the upgrade: apps_present fails
#   no-rollback   skip bootc rollback: "expected A" fails
#   esp-over-boot mount the EFI partition over /boot before the restart (the original fault):
#                 the /boot check fails
# DRILL_SELFTEST=1 only runs the checks on canned journal text and exits (no VM).
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
log() { printf '[drill %(%H:%M:%S)T] %s\n' -1 "$*"; }
vm_sudo() { "${SSH[@]}" "echo alder | sudo -S -p '' $*"; }

wait_ssh() {
  for _ in $(seq 1 120); do
    if "${SSH[@]}" true 2>/dev/null; then return 0; fi
    sleep 5
  done
  log "VM did not come up on SSH"; return 1
}
boot_id() { "${SSH[@]}" cat /proc/sys/kernel/random/boot_id 2>/dev/null; }
nap() { sleep "$1"; }
# The machine is up on a different boot than `before`: the old system has gone down and a new one
# answers. Waiting for "ssh answers" is not enough: a machine that is still shutting down (the
# staged deployment is finalised at the very end of shutdown) answers ssh too, and would be judged
# as if it had rebooted without the update (#502).
await_new_boot() { # await_new_boot <boot id before the reboot>
  local before=$1 id
  [[ -n "$before" ]] || { log "no boot id to compare with"; return 1; }
  for _ in $(seq 1 "${BOOT_TRIES:-180}"); do
    id=$(boot_id) || id=
    if [[ -n "$id" && "$id" != "$before" ]]; then return 0; fi
    nap 5
  done
  log "VM did not come back on a new boot"; return 1
}
reboot_vm() {
  local before; before=$(boot_id) || before=
  vm_sudo systemctl reboot || true   # ssh is cut as the machine goes down
  await_new_boot "$before" || exit 1
}
build_marker() { "${SSH[@]}" cat /usr/lib/alder-build; }
fail() { log "FAIL: $*"; exit 1; }
# What the previous boot did at shutdown, for the day a staged update is not there after the
# reboot (#502): the finalize unit's journal, the whole journal saved beside the other logs, and
# what the boot loader was given. Printed, not judged.
boot_evidence() {
  log "   evidence from the previous boot (the full journal is in previous-boot-journal.log):"
  vm_sudo journalctl -b -1 --no-pager -o short-precise >"$OUT/previous-boot-journal.log" 2>&1 || true
  vm_sudo journalctl -b -1 -u ostree-finalize-staged -u ostree-finalize-staged-hold --no-pager -o short-precise 2>&1 | tail -25 | sed 's/^/   | /'
  "${SSH[@]}" 'echo "- ostree admin status:"; ostree admin status 2>&1; echo "- /boot/loader/entries:"; ls -l /boot/loader/entries 2>&1; echo "- /run/ostree:"; ls -la /run/ostree 2>&1; echo "- findmnt /boot:"; findmnt /boot 2>&1' | sed 's/^/   | /'
}
expect_build() { # expect_build <tag> <what>
  local got; got=$("${SSH[@]}" grep '^ALDER_BUILD=' /usr/lib/alder-build)
  if [[ "$got" != "ALDER_BUILD=$1" ]]; then boot_evidence; fail "$2: expected ALDER_BUILD=$1, the machine runs $got"; fi
  [[ "$("${SSH[@]}" cat /var/home/alder/drill-marker 2>/dev/null)" == drill-home-survives ]] \
    || fail "$2: the file in /var/home did not survive"
}
sabotage() { [[ "${DRILL_SABOTAGE:-}" == "$1" ]]; }
# The journal of the unit that finalises a staged deployment at shutdown, judged. Reads stdin.
finalize_verdict() {
  local j; j=$(cat)
  grep -q 'ostree-finalize-staged.service: Deactivated successfully' <<<"$j" \
    || { echo "ostree-finalize-staged did not succeed at shutdown"; return 1; }
  if grep -qiE 'Remounting /boot|Failed to start ostree-finalize-staged|ostree-finalize-staged.service: Failed' <<<"$j"; then
    echo "ostree-finalize-staged complained about /boot or failed"; return 1
  fi
}
# /boot must be a directory of the root filesystem. systemd-gpt-auto-generator, unmasked, can put
# the EFI partition (vfat) over it. Reads `findmnt -no FSTYPE,SOURCE /boot` text on stdin.
boot_verdict() {
  local f; f=$(cat)
  if grep -qiE 'vfat|fat32' <<<"$f"; then echo "/boot is the EFI partition: $f"; return 1; fi
}
check_boot() { # check_boot <when>; judges every mount stacked on /boot
  local f v; # Reading /boot first wakes an automount (what gpt-auto sets up) so the check sees what a program sees.
  f=$("${SSH[@]}" 'ls /boot >/dev/null; findmnt -no FSTYPE,SOURCE /boot' | paste -sd';')
  log "   $1: /boot is: $f"
  v=$(tr ';' '\n' <<<"$f" | boot_verdict) || fail "$1: $v"
}
# What gpt-auto did on this boot: the evidence, not an assertion.
gpt_auto_evidence() {
  "${SSH[@]}" 'ls -l /etc/systemd/system-generators/ 2>&1; echo "- generated mount units:"; ls /run/systemd/generator/*.mount /run/systemd/generator.early/*.mount 2>&1; echo "- gpt-auto log:"; journalctl -b -o cat --no-pager | grep -i "gpt-auto" | head; echo "- mounts on /boot, /efi:"; grep -E " /(boot|efi)( |/)" /proc/self/mountinfo; echo "- automounts:"; systemctl list-units --all --no-legend "*.automount" 2>&1; ls /run/systemd/generator* | grep -E "boot|efi"; echo "- boot/efi units:"; systemctl list-units --all --no-legend "boot.mount" "efi.mount" "boot-efi.mount" 2>&1; echo "- LoaderDevicePartUUID:"; ls /sys/firmware/efi/efivars/ 2>/dev/null | grep -i LoaderDevicePart || echo none' | sed 's/^/   /'
}
start_vm() {
  # A fresh WSL session picks up the kvm group; WSL interop is occasionally flaky, so retry.
  for attempt in 1 2 3 4 5; do
    if command -v wsl.exe >/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then
      wsl.exe -d "$WSL_DISTRO_NAME" -u "$USER" -- bash -lc "ALDER_OUT='$OUT' '$VM_DIR/run-vm.sh'" >"$OUT/qemu.log" 2>&1 &
    else
      "$VM_DIR/run-vm.sh" >"$OUT/qemu.log" 2>&1 &
    fi
    sleep 15
    if pgrep -f '^qemu-system-x86_64 -name alder-dev' >/dev/null; then return 0; fi
    log "   QEMU did not start (attempt $attempt): $(tail -1 "$OUT/qemu.log")"
  done
  return 1
}

if [[ "${DRILL_SELFTEST:-0}" == 1 ]]; then
  ok='ostree-finalize-staged.service: Deactivated successfully.'
  finalize_verdict <<<"$ok" || fail "selftest: a good journal was rejected"
  ! finalize_verdict <<<"" >/dev/null || fail "selftest: an empty journal passed"
  ! finalize_verdict <<<'ostree-finalize-staged[1]: Remounting /boot read-write: Invalid argument
ostree-finalize-staged.service: Failed with result exit-code' >/dev/null || fail "selftest: the /boot fault passed"
  ! finalize_verdict <<<"$ok
Remounting /boot read-write: Invalid argument" >/dev/null || fail "selftest: Remounting /boot after success passed"
  echo 'btrfs /dev/vda3[/ostree/deploy]' | boot_verdict || fail "selftest: a btrfs /boot was rejected"
  ! echo 'vfat /dev/vda2' | boot_verdict >/dev/null || fail "selftest: a vfat /boot passed"
  # The wait for a reboot: the same boot (still shutting down, or down) is not enough, a new one is.
  st=$(mktemp); nap() { :; }
  boot_id() { local n; n=$(cat "$st"); echo $((n + 1)) > "$st"; case $n in [0-2]) echo old ;; [3-4]) return 1 ;; *) echo new ;; esac; }
  echo 0 > "$st"; await_new_boot old || fail "selftest: a machine that came back new was not recognised"
  [[ $(cat "$st") == 6 ]] || fail "selftest: the old boot answering was taken for the new one"
  boot_id() { echo old; }; BOOT_TRIES=3
  ! await_new_boot old >/dev/null 2>&1 || fail "selftest: the same boot passed as rebooted"
  ! await_new_boot "" >/dev/null 2>&1 || fail "selftest: no boot id passed"
  rm -f "$st"
  log "selftest: the journal and /boot verdicts accept good input and reject the fault, and a reboot is a new boot id"; exit 0
fi
# The default apps (issues 138, 144): the three Flatpaks arrive by
# themselves after first boot (alder-flatpak-preinstall.service, from Flathub, over the VM's NAT).
apps_present() { # apps_present <what>
  # What the image lists (Bazaar, Chrome, VS Code and GNOME's everyday apps, #281), read from the VM
  # itself, so the list lives in one place. The count guards against an empty list passing.
  local want have app
  want=$("${SSH[@]}" "sed -n 's/^\[Flatpak Preinstall \(.*\)\]\$/\1/p' /usr/share/flatpak/preinstall.d/*.preinstall" | tr '\n' ' ')
  [[ $(wc -w <<<"$want") -ge 18 ]] || fail "$1: the image lists too few preinstalled apps: $want"
  ! grep -qE "MissionCenter|Nautilus|TextEditor" <<<"$want" || fail "$1: the image lists an app that Alder replaces with its own"
  for _ in $(seq 1 180); do   # up to 30 minutes: Chrome and VS Code are a few hundred MB each, GNOME's runtime about a gigabyte
    have=$("${SSH[@]}" "flatpak list --system --columns=application" 2>/dev/null || true)
    missing=; for app in $want; do grep -qx "$app" <<<"$have" || missing="$missing $app"; done
    [[ -z "$missing" ]] && break
    # A unit that has restarted five times is not waiting for a download: stop with its first lines.
    n=$("${SSH[@]}" "systemctl show -p NRestarts --value alder-flatpak-preinstall" 2>/dev/null || echo 0)
    [[ "${n:-0}" -ge 5 ]] && { vm_sudo journalctl -u alder-flatpak-preinstall --no-pager | head -40
      fail "$1: alder-flatpak-preinstall keeps failing (restarted $n times)"; }
    sleep 10
  done
  [[ -z "$missing" ]] || { vm_sudo journalctl -u alder-flatpak-preinstall --no-pager | tail -20; fail "$1: Flatpaks missing:$missing"; }
  for app in $want; do
    [[ $app == org.freedesktop.Platform.* ]] && continue   # runtimes (the codecs extension) export no launcher
    "${SSH[@]}" "test -f /var/lib/flatpak/exports/share/applications/$app.desktop" || fail "$1: $app exports no desktop file"
  done
  log "   $want are installed"
}

if [[ "${SKIP_INSTALL:-0}" != 1 ]]; then
log "1. install image A onto a fresh disk (tracking 10.0.2.2:5000/alder:dev)"
podman tag localhost:5000/alder:$A localhost:5000/alder:dev
podman push -q --tls-verify=false localhost:5000/alder:dev
rm -rf "$OUT/alder-oci" "$OUT/alder-dev.raw"
podman save -q --format oci-dir -o "$OUT/alder-oci" localhost:5000/alder:$A
podman save -q --format docker-archive localhost:5000/alder:$A | docker load -q
truncate -s 30G "$OUT/alder-dev.raw"
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$OUT/vars.fd"
docker run --rm --privileged --pid=host --security-opt label=disable \
  -v /dev:/dev -v /var/lib/containers:/var/lib/containers -v "$OUT":/output \
  localhost:5000/alder:$A bootc install to-disk --via-loopback --generic-image --filesystem "$FILESYSTEM" ${KARGS} \
  --source-imgref oci:/output/alder-oci --target-imgref 10.0.2.2:5000/alder:dev \
  --skip-fetch-check /output/alder-dev.raw >"$OUT/install.log" 2>&1
if [[ "$FILESYSTEM" == btrfs ]]; then
  # bootc makes one plain btrfs filesystem. The layout the installer must produce has /var/home
  # in its own subvolume (#253), so the drill makes it here and checks it survives A -> B -> A.
  log "   giving /var/home its own btrfs subvolume"
  docker run --rm --privileged --pid=host --security-opt label=disable -v /dev:/dev -v "$OUT":/output     localhost:5000/alder:$A bash -euc '
      dev=$(losetup -fP --show /output/alder-dev.raw); trap "umount /run/mp 2>/dev/null; losetup -d $dev" EXIT
      part=; for _ in $(seq 1 30); do part=$(blkid -o device -t TYPE=btrfs ${dev}p* 2>/dev/null | head -1); [ -n "$part" ] && break; partprobe $dev 2>/dev/null; sleep 1; done; [ -n "$part" ] || { echo "no btrfs partition on $dev"; exit 1; }; mkdir -p /run/mp; mount -o compress=zstd:1 "$part" /run/mp
      var=$(echo /run/mp/ostree/deploy/*/var)
      mv "$var/home" "$var/home.old"; btrfs subvolume create "$var/home"
      cp -a --reflink=auto "$var/home.old/." "$var/home/"; rm -rf "$var/home.old"
      btrfs subvolume list /run/mp' | sed 's/^/   /'
fi
fi

log "2. boot A"
start_vm
wait_ssh
log "   running: $(build_marker)"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'
log "   layout:"
"${SSH[@]}" 'lsblk -f -o NAME,FSTYPE,MOUNTPOINTS' | sed 's/^/   /'
[[ "$FILESYSTEM" != btrfs ]] || vm_sudo btrfs subvolume list /sysroot | sed 's/^/   /'
"${SSH[@]}" 'findmnt -n -o TARGET,SOURCE,OPTIONS /sysroot /var /boot; cat /proc/cmdline' | sed 's/^/   /'
gpt_auto_evidence
check_boot "image A"
"${SSH[@]}" 'echo drill-home-survives > /var/home/alder/drill-marker; sync'
expect_build "$A" "image A"
apps_present "image A"
log "   alder-log reaches the journal (#605)"
"$VM_DIR/check-journal.sh" | sed 's/^/   /' || fail "alder-log: the journal path does not work"

log "3. publish B as :dev and upgrade"
if sabotage no-upgrade; then log "   SABOTAGE no-upgrade: B is not published"; else
podman tag localhost:5000/alder:$B localhost:5000/alder:dev
podman push -q --tls-verify=false localhost:5000/alder:dev
fi
vm_sudo bootc upgrade | tail -3 | sed 's/^/   /'
# The staged deployment is only applied at shutdown by this unit, which libostree starts when it
# stages: if it is not active now, the reboot would drop the update (#502).
staged=$("${SSH[@]}" 'systemctl is-active ostree-finalize-staged.service; ls /run/ostree 2>&1' | paste -sd' ')
log "   before the reboot: finalize unit, /run/ostree: $staged"
sabotage no-upgrade || [[ "$staged" == active\ * ]] || { boot_evidence; fail "the update is staged but ostree-finalize-staged is not active: the reboot would drop it ($staged)"; }
if sabotage lose-home; then log "   SABOTAGE lose-home"; "${SSH[@]}" 'rm -f /var/home/alder/drill-marker'; fi
if sabotage lose-apps; then log "   SABOTAGE lose-apps"; vm_sudo rm -f /var/lib/flatpak/exports/share/applications/com.google.Chrome.desktop; fi
if sabotage esp-over-boot; then
  log "   SABOTAGE esp-over-boot"; vm_sudo 'mount /dev/vda2 /boot'
  check_boot "before the restart"
fi
reboot_vm
log "   running: $(build_marker | head -1)"
check_boot "image B"
expect_build "$B" "after the upgrade"
apps_present "after the upgrade"   # still there: /var survives, and nothing re-installs
# The check that would have caught the /boot fault: the previous boot finalised the staged
# deployment (and it did not fail while remounting /boot).
fin=$(vm_sudo journalctl -b -1 -u ostree-finalize-staged --no-pager)
echo "$fin" | tail -3 | sed 's/^/   /'
msg=$(finalize_verdict <<<"$fin") || fail "$msg"

log "4. roll back to A"
if sabotage no-rollback; then log "   SABOTAGE no-rollback"; else
vm_sudo bootc rollback | tail -2 | sed 's/^/   /'
fi
reboot_vm
log "   running: $(build_marker | head -1)"
check_boot "image A again"
expect_build "$A" "after the rollback"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'
log "done; the VM is left running"
