#!/bin/sh
# The Tauten 2.0 gate: compiler-resolved MIR/TyCtxt Fact Graph extraction
# (`tauten-driver` on nightly-2026-09-17 in isolated `target/tauten-v2`) plus
# Lean-proved effect budget and Sovel protocol/boundary checks against
# `tauten.v2.toml` (`TAU-E001`, `TAU-R006`, `TAU-A020`, `TAU-A008`, `TAU-U003`,
# `TAU-S050`, `TAU-S051`, `TAU-P001`, `TAU-M001..M003`).
#
# usage: tauten-gate.sh [CARGO_TAUTEN]
# Without an argument it downloads and SHA-256-verifies the pinned release
# tarball for tag v2.0.3 (`cargo-tauten` + `tauten-driver`) into a temp dir.
set -eu
version=2.0.3
toolchain=nightly-2026-09-17
tarball="tauten-v${version}-x86_64-unknown-linux-gnu.tar.gz"
url="https://github.com/tauten-dev/tauten/releases/download/v${version}/${tarball}"
sha256="faada2a8f54c38ae881e1088c406b9b74a811e6976a775c7aaf8a28fff5af397"

root=$(cd "$(dirname "$0")/../.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT HUP INT TERM

if [ "$#" -ge 1 ]; then
    tauten=$1
else
    curl -fsSL -o "$scratch/$tarball" "$url"
    printf '%s  %s\n' "$sha256" "$scratch/$tarball" | sha256sum -c -
    tar -xzf "$scratch/$tarball" -C "$scratch"
    tauten="$scratch/cargo-tauten"
fi

# Ensure `tauten-driver` can locate `librustc_driver-*.so` from the pinned
# nightly sysroot when invoked via rustup (if LD_LIBRARY_PATH was not pre-set).
if [ -z "${LD_LIBRARY_PATH:-}" ] && command -v rustc >/dev/null 2>&1; then
    if sysroot=$(rustc "+$toolchain" --print sysroot 2>/dev/null); then
        export LD_LIBRARY_PATH="$sysroot/lib"
    fi
fi

installed=$("$tauten" --version)
printf '%s\n' "$installed"
case "$installed" in
    "cargo-tauten $version"*) ;;
    *) echo "expected cargo-tauten $version, got: $installed" >&2; exit 1 ;;
esac

cd "$root"
"$tauten" check
"$tauten" audit --no-extract
