#!/usr/bin/env bash
# Fails if anything development-only could reach a release image. Run in CI.
#  1. the release Containerfile does not name the dev overlay or its secrets
#  2. the release rootfs holds no dev file (anything named *dev*, keys, uinput tools)
#  3. .containerignore keeps image/dev out of the release build context
set -euo pipefail
cd "$(dirname "$0")"
fail=0
bad() { echo "release check: $*" >&2; fail=1; }

# Comments may explain the overlay; instructions may not use it.
# The one allowed mention of sshd is turning it off (#1248).
grep -vE '^\s*#' Containerfile | grep -vE '^\s*(RUN|&&)?\s*&?&?\s*systemctl disable sshd\.service\s*$' \
  | grep -nE 'image/dev|alder-dev|10\.0\.2\.2|chpasswd|useradd|authorized_keys|alder-dev-keys|uinput|sshd|COPY \. ' \
  && bad "Containerfile mentions development material (lines above)"
# `dev.alderlinux.*` is Alder's D-Bus name prefix (#475), not development material: the name is
# matched only as that exact reverse-DNS prefix, so `alder-dev`, `*-dev*` and `dev-*` still fail.
# `devices` is the icon theme's directory for device glyphs (#1301): that one directory, not what is in it.
# `dev-zram0.device.d` (#1497) and `udev` (#1477) are standard systemd/udev directories, not dev material.
find rootfs \( -iname '*dev*' -o -iname '*uinput*' -o -iname 'authorized_keys*' -o -name 'id_*' -o -name '*.pem' \) \
  ! -name 'dev.alderlinux.*' \
  ! -path 'rootfs/usr/share/icons/Alder/symbolic/devices' \
  ! -path 'rootfs/usr/lib/systemd/user/plasma-powerdevil.service.d*' \
  ! -path 'rootfs/usr/lib/systemd/system/dev-zram0.device.d' \
  ! -path 'rootfs/usr/lib/udev' \
  | grep . && bad "rootfs holds files that look development-only (above)"
grep -rnE '10\.0\.2\.2|alder:alder|ssh-(ed25519|rsa)|PRIVATE KEY' rootfs \
  && bad "rootfs holds registry, password or key material (lines above)"
# The release image runs no SSH server by default (#1248): the recipe disables it, and a preset that
# outranks Fedora's 90-default.preset says so. image/check-services.sh checks the built image.
grep -vE '^\s*#' Containerfile | grep -qE 'systemctl disable sshd\.service' \
  || bad "Containerfile must disable sshd.service in the release image"
grep -qx 'disable sshd.service' rootfs/usr/lib/systemd/system-preset/00-alder.preset \
  || bad "00-alder.preset must disable sshd.service"
# Demo-data features of the shell's binaries are cargo features that are off by default; the recipe
# must never turn one on (`--features`, `--all-features`).
grep -vE '^\s*#' Containerfile | grep -nE -- '--features|--all-features|ALDER_QS_FIXTURE' \
  && bad "Containerfile enables a cargo feature or a fixture switch (lines above)"
grep -rn ALDER_QS_FIXTURE rootfs && bad "rootfs sets a fixture switch (lines above)"
grep -qx 'image/dev' ../.containerignore || bad ".containerignore must list image/dev"
[ -L ../.dockerignore ] || [ -f ../.dockerignore ] || bad ".dockerignore missing (docker build must ignore image/dev too)"
exit "$fail"
