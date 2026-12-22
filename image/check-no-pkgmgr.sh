#!/usr/bin/env bash
# usage: check-no-pkgmgr.sh <release-image>
# The release image has no package manager (issue 263): none of these commands exist, and rpm and
# bootc are still there. Run against the image built from image/Containerfile (target: release).
set -euo pipefail
img=${1:?usage: check-no-pkgmgr.sh <image>}
found=$(podman run --rm "$img" sh -c 'command -v dnf dnf5 dnf-3 dnf4 yum rpm-ostree pkcon packagekitd plasma-discover discover; ls /usr/libexec/packagekitd /usr/lib/libdnf5.so* /usr/lib64/libdnf5.so* 2>/dev/null; rpm -qa | grep -E "^(PackageKit-[0-9]|PackageKit-glib|plasma-discover|libdnf)"' 2>/dev/null || true)
if [ -n "$found" ]; then echo "package manager, PackageKit, Discover or libdnf present:"; echo "$found"; exit 1; fi
podman run --rm "$img" sh -c 'test ! -e /etc/dnf/libdnf5.conf.d/90-alder-build.conf' \
  || { echo "the build-only dnf setting (image/dnf-build.conf) is in the image"; exit 1; }
podman run --rm "$img" sh -c 'rpm -q rpm >/dev/null && command -v bootc >/dev/null' \
  || { echo "rpm or bootc is missing"; exit 1; }
echo "ok: no dnf, yum, rpm-ostree, PackageKit, Discover or libdnf; rpm and bootc present"
