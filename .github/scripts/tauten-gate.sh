#!/bin/sh
# The Tauten 2.1 gate: compiler-resolved MIR/TyCtxt Fact Graph extraction
# (`tauten-driver` on nightly-2026-09-17 in isolated `target/tauten-v2`) plus
# Lean-proved effect budget, structural health, persisted shape, and Sovel
# protocol/boundary checks against `tauten.v2.toml` (`TAU-E001..E002`,
# `TAU-C001..C004`, `TAU-U003..U004`, `TAU-R006`, `TAU-A020`, `TAU-A008`,
# `TAU-S050..S051`, `TAU-P001`, `TAU-M001..M003`).
#
# usage: tauten-gate.sh [CARGO_TAUTEN]
# Without an argument it reuses a preinstalled `cargo-tauten` 2.1.0 (+ `tauten-driver`) on PATH,
# or downloads and SHA-256-verifies the pinned v2.1.0 tarball into
# `${XDG_CACHE_HOME:-$HOME/.cache}/tauten/v2.1.0` and reuses it across runs (#1548, #1549).
set -eu
version=2.1.0
toolchain=nightly-2026-09-17
tarball="tauten-v${version}-x86_64-unknown-linux-gnu.tar.gz"
url="https://github.com/tauten-dev/tauten/releases/download/v${version}/${tarball}"
sha256="e463a5b8bbd74352d36c6d8ca580e165f66a43c16ce7b46a6f8e4f9d265cc1df"

root=$(cd "$(dirname "$0")/../.." && pwd)

matches_version() {
    case "$("$1" --version 2>/dev/null || true)" in
        "cargo-tauten $version"*) return 0 ;;
        *) return 1 ;;
    esac
}

if [ "$#" -ge 1 ]; then
    tauten=$1
elif path_tauten=$(command -v cargo-tauten 2>/dev/null) \
    && command -v tauten-driver >/dev/null 2>&1 \
    && matches_version "$path_tauten"; then
    tauten=$path_tauten
else
    cache_dir="${XDG_CACHE_HOME:-$HOME/.cache}/tauten/v${version}"
    mkdir -p "$cache_dir"
    if [ ! -x "$cache_dir/cargo-tauten" ] \
        || [ ! -x "$cache_dir/tauten-driver" ] \
        || ! matches_version "$cache_dir/cargo-tauten"; then
        tmp_dir=$(mktemp -d "$cache_dir/.extract.XXXXXX")
        trap 'rm -rf "$tmp_dir"' EXIT HUP INT TERM
        if [ ! -f "$cache_dir/$tarball" ] \
            || ! printf '%s  %s\n' "$sha256" "$cache_dir/$tarball" | sha256sum -c - >/dev/null 2>&1; then
            curl -fsSL -o "$tmp_dir/$tarball" "$url"
            printf '%s  %s\n' "$sha256" "$tmp_dir/$tarball" | sha256sum -c -
            mv -f "$tmp_dir/$tarball" "$cache_dir/$tarball"
        fi
        tar -xzf "$cache_dir/$tarball" -C "$tmp_dir"
        mv -f "$tmp_dir/cargo-tauten" "$cache_dir/cargo-tauten"
        mv -f "$tmp_dir/tauten-driver" "$cache_dir/tauten-driver"
        chmod +x "$cache_dir/cargo-tauten" "$cache_dir/tauten-driver"
        rm -rf "$tmp_dir"
        trap - EXIT HUP INT TERM
    fi
    tauten="$cache_dir/cargo-tauten"
fi

# Ensure `tauten-driver` adjacent to `cargo-tauten` is reachable on PATH.
tauten_dir=$(dirname "$tauten")
case ":$PATH:" in
    *":$tauten_dir:"*) ;;
    *) export PATH="$tauten_dir:$PATH" ;;
esac

# Ensure `tauten-driver` and `cargo-tauten` use the pinned nightly toolchain
# (overriding `rust-toolchain.toml`) and can locate `librustc_driver-*.so`.
if command -v rustc >/dev/null 2>&1; then
    if sysroot=$(rustc "+$toolchain" --print sysroot 2>/dev/null); then
        export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-$toolchain}"
        case ":${LD_LIBRARY_PATH:-}:" in
            *":$sysroot/lib:"*) ;;
            *) export LD_LIBRARY_PATH="$sysroot/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ;;
        esac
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
"$tauten" effects --no-extract --lock
