#!/usr/bin/env bash
# usage: image/negativo17/update.sh [fedora-release]
# Rewrites packages.lock with the newest version negativo17 offers of each package it already
# names, after checking every download's signature against the committed key. Needs podman and
# negativo17.org. Review the diff; the driver reaches an image only through it.
set -euo pipefail
here=$(dirname "$(readlink -f "$0")")
release=${1:-$(awk '$1 == "fedora" { print $2 }' "$here/packages.lock")}
podman run --rm -i -v "$here:/lock:z" -e release="$release" "quay.io/fedora/fedora:$release" bash -s <<'IN'
set -euo pipefail
base=https://negativo17.org/repos/nvidia/fedora-$release
rpmkeys --import /lock/RPM-GPG-KEY-slaanesh
dnf -y -q install dnf5-plugins >/dev/null
names() { awk -v d="$1" '$2 == d { n = $3; sub(/-[^-]+-[^-]+$/, "", n); print n }' /lock/packages.lock; }
mkdir -p /tmp/x86_64 /tmp/SRPMS
dnf -q --repofrompath="n17,$base/x86_64/" --repo=n17 download --destdir=/tmp/x86_64 --arch=x86_64 --arch=noarch $(names x86_64)
# A source repository: dnf takes no --arch=src, and needs none.
dnf -q --repofrompath="n17s,$base/SRPMS/" --repo=n17s download --destdir=/tmp/SRPMS $(names SRPMS)
for d in x86_64 SRPMS; do
  [ "$(ls /tmp/$d | wc -l)" = "$(names $d | wc -l)" ] || { echo "$d: not every package was found" >&2; exit 1; }
done
rpmkeys --define '_pkgverify_level all' --checksig /tmp/x86_64/*.rpm /tmp/SRPMS/*.rpm
{
  sed -n '/^#/p' /lock/packages.lock
  echo "fedora $release"
  for d in x86_64 SRPMS; do
    for f in /tmp/$d/*.rpm; do echo "$(sha256sum "$f" | cut -d' ' -f1) $d ${f##*/}"; done
  done
} > /tmp/packages.lock
cp /tmp/packages.lock /lock/packages.lock
IN
echo "wrote $here/packages.lock"
