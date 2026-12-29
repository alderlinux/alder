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
# Secure Boot signing of the out-of-tree kernel modules (image/kmods/build.sh): when both files are
# named, the modules are signed with the project key; otherwise with a throwaway key.
secrets=()
if [ -n "${ALDER_KMOD_KEY_FILE:-}" ] && [ -n "${ALDER_KMOD_CERT_FILE:-}" ]; then
  secrets=(--secret "id=alder_kmod_key,src=$ALDER_KMOD_KEY_FILE" --secret "id=alder_kmod_cert,src=$ALDER_KMOD_CERT_FILE")
fi
# Scope cargo target caches per checkout so parallel worktree builds never collide or mix
# compiled sources (#1414). CI omits ALDER_CACHE_ID and shares the default cache.
cache_id=${ALDER_CACHE_ID:-$(printf '%s' "$REPO" | sha256sum | cut -c1-12)}
cargo_jobs=${CARGO_BUILD_JOBS:-$(nproc)}
# The release image has no package manager; the overlay installs packages, so it is built on the
# stage before the strip (target base), not on the release image.
podman build -f image/Containerfile "${secrets[@]}" --build-arg ALDER_BUILD="$tag" --build-arg ALDER_CACHE_ID="$cache_id" --build-arg CARGO_BUILD_JOBS="$cargo_jobs" -t "localhost/alder:$tag-release" .
podman build -f image/Containerfile --target base "${secrets[@]}" --build-arg ALDER_BUILD="$tag" --build-arg ALDER_CACHE_ID="$cache_id" --build-arg CARGO_BUILD_JOBS="$cargo_jobs" -t "localhost/alder:$tag-base" .
podman build -f image/dev/Containerfile --build-arg BASE="localhost/alder:$tag-base" \
  --build-arg DEV_SSH_PUBKEY="$(cat "$OUT/dev_key.pub")" -t "localhost:5000/alder:$tag" image/dev
