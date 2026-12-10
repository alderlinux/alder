#!/usr/bin/env bash
# Build the release image and the development overlay on top of it.
#   build.sh [tag]      -> localhost:5000/alder:<tag>  (the dev image, what the VM runs)
#                          localhost/alder:<tag>-release  (the release image, no package manager)
#                          localhost/alder:<tag>-base     (the stage the dev overlay is built on)
# Needs rootless podman. The VM never runs the release image directly: it needs a login and ssh.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
tag=${1:-dev}
ensure_key
cd "$REPO"
# The release image has no package manager; the overlay installs packages, so it is built on the
# stage before the strip (target base), not on the release image.
podman build -f image/Containerfile --build-arg ALDER_BUILD="$tag" -t "localhost/alder:$tag-release" .
podman build -f image/Containerfile --target base --build-arg ALDER_BUILD="$tag" -t "localhost/alder:$tag-base" .
podman build -f image/dev/Containerfile --build-arg BASE="localhost/alder:$tag-base" \
  --build-arg DEV_SSH_PUBKEY="$(cat "$OUT/dev_key.pub")" -t "localhost:5000/alder:$tag" image/dev
