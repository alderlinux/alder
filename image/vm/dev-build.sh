#!/usr/bin/env bash
# Inner-loop cargo in the same Fedora 45 environment the image builds in (GTK 4,
# gtk4-layer-shell, libadwaita, GtkSourceView 5 and VTE from Fedora). Usage: dev-build.sh [cargo args...]   (default: build --release)
# Output: target/ (git-ignored). cargo-tauten (if installed on the host) is mounted for `tauten check`.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
podman image exists localhost/alder-buildenv:7 || podman build -t alder-buildenv:7 -f "$VM_DIR/Containerfile.buildenv" "$VM_DIR"
[[ $# -gt 0 ]] || set -- build --release
extra=()
[[ -x $HOME/.cargo/bin/cargo-tauten ]] && extra+=(-v "$HOME/.cargo/bin/cargo-tauten:/usr/local/bin/cargo-tauten:ro")
# ALDER_BUILD_PODMAN_ARGS adds podman options, e.g. "--userns=keep-id" to run tests as a non-root user
# (root can write any file, which hides the tests of read-only files).
exec podman run --rm ${ALDER_BUILD_PODMAN_ARGS:-} -v "$REPO":/src:Z -w /src -e CARGO_HOME=/src/target/cargo-home "${extra[@]}" \
  localhost/alder-buildenv:7 cargo "$@"
