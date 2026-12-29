#!/usr/bin/env bash
# Inner-loop cargo in the same Fedora 45 environment the image builds in (GTK 4,
# gtk4-layer-shell, libadwaita, GtkSourceView 5, VTE, PipeWire, pinned Rust 1.98.0,
# nightly-2026-09-17, cargo-tauten 2.0.3, and cargo-about 0.9.3).
#
# Usage: dev-build.sh [cargo args...]   (default: build --release)
#
# Uses named Podman volumes (`alder-cargo-home` and per-checkout `alder-target-<id>`) so the host
# checkout stays clean and `cargo clean` never wipes downloaded crates (#1548).
# Set ALDER_HOST_TARGET=1 to write artifacts into `$REPO/target` (e.g. for `deploy-bin.sh`).
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

image="localhost/alder-buildenv:8"
podman image exists "$image" || podman build -t alder-buildenv:8 -f "$VM_DIR/Containerfile.buildenv" "$VM_DIR"
[[ $# -gt 0 ]] || set -- build --release

cache_id=${ALDER_CACHE_ID:-$(printf '%s' "$REPO" | sha256sum | cut -c1-12)}
mounts=(-v "$REPO":/src:Z -v "alder-cargo-home:/cargo-home")
envs=(-e CARGO_HOME=/cargo-home)
if [ "${ALDER_HOST_TARGET:-0}" = "1" ]; then
  envs+=(-e CARGO_TARGET_DIR=/src/target)
else
  mounts+=(-v "alder-target-${cache_id}:/target")
  envs+=(-e CARGO_TARGET_DIR=/target)
fi

# ALDER_BUILD_PODMAN_ARGS adds podman options, e.g. "--userns=keep-id" to run tests as a non-root user
# (root can write any file, which hides the tests of read-only files).
exec podman run --rm ${ALDER_BUILD_PODMAN_ARGS:-} "${mounts[@]}" -w /src "${envs[@]}" \
  "$image" cargo "$@"
