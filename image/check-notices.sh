#!/usr/bin/env bash
# usage: check-notices.sh <image>
# The licence notices that Alder's binaries need (MIT, Apache-2.0, BSD, ISC and the rest ask that the
# copyright notice and licence text travel with every copy) are in the image and not empty (#1193).
set -euo pipefail
img=${1:?usage: check-notices.sh <image>}
podman run --rm "$img" bash -euc '
  for f in LICENSE LICENSE-Lucide.txt Fraunces-OFL.txt THIRD-PARTY-NOTICES.txt; do
    test -s /usr/share/licenses/alder/$f || { echo "notices check: /usr/share/licenses/alder/$f is missing or empty" >&2; exit 1; }
  done
  grep -q "^MIT License" /usr/share/licenses/alder/THIRD-PARTY-NOTICES.txt || { echo "notices check: no crate licences in THIRD-PARTY-NOTICES.txt" >&2; exit 1; }
'
echo "ok: Alder's licence and third-party notices are installed under /usr/share/licenses/alder"
