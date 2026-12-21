#!/usr/bin/env bash
# usage: check-runtime-sigpolicy.sh <runtime-image>
# The installer runtime makes bootc record an enforcing update origin (#1154): the install
# configuration bootc reads when Anaconda runs `bootc install to-filesystem --source-imgref=...`
# says enforce-container-sigpolicy = true. Reads the built image; boots nothing and installs nothing.
set -euo pipefail
img=${1:?usage: check-runtime-sigpolicy.sh <runtime-image>}
f=/usr/lib/bootc/install/50-alder-sigpolicy.toml
podman run --rm --network=none "$img" cat "$f" | grep -qx 'enforce-container-sigpolicy = true' \
  || { echo "sigpolicy: $f does not enable enforce-container-sigpolicy" >&2; exit 1; }
cfg=$(podman run --rm --network=none "$img" bootc install print-configuration)
printf '%s\n' "$cfg" | jq -e '."enforce-container-sigpolicy" == true' >/dev/null \
  || { echo "sigpolicy: bootc's merged install configuration does not enforce: $cfg" >&2; exit 1; }
echo "ok: the runtime's bootc install configuration enforces the container signature policy"
