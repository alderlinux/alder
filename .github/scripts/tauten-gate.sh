#!/bin/sh
# The Tauten gate: the full `cargo tauten check` (structure plus the Clippy
# pass) against tauten-baseline.json. Any error-level finding the baseline
# does not accept fails, so the count can only fall. A crate Tauten reports
# unchecked fails the run (a silently partial run is not a pass).
#
# usage: tauten-gate.sh [CARGO_TAUTEN]
# Without an argument it builds the pinned release commit (tag v0.12.0) with
# `cargo install --locked` into a temporary root.
set -eu
version=0.12.0
# Commit of tag v0.12.0 on tauten-dev/tauten. Switch back to the static
# x86_64-unknown-linux-musl release tarball + SHA-256 once v0.12.0 publishes.
rev=c2c08a861e7776fc9554cc2871c6d3fcbf634842
root=$(cd "$(dirname "$0")/../.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT HUP INT TERM

if [ "$#" -ge 1 ]; then
    tauten=$1
else
    cargo install --locked --root "$scratch/cargo" \
        --git https://github.com/tauten-dev/tauten --rev "$rev" cargo-tauten
    tauten="$scratch/cargo/bin/cargo-tauten"
fi
installed=$("$tauten" tauten --version)
printf '%s\n' "$installed"
case "$installed" in
    "cargo-tauten $version"*) ;;
    *) echo "expected cargo-tauten $version, got: $installed" >&2; exit 1 ;;
esac

status=0
(cd "$root" && "$tauten" tauten check) >"$scratch/out" 2>&1 || status=$?
tail -n 25 "$scratch/out"

failed=0
# Growth fails. A stale entry (TAU-R001: the baseline accepts more than
# exists, because a change removed sites) is reported, not failed, so that
# parallel pull requests do not all rewrite the same file. The baseline is
# tightened on main with `cargo tauten baseline`.
if [ "$status" -ne 0 ]; then
    if grep -E '^error\[' "$scratch/out" | grep -qv '^error\[TAU-R001\]'; then
        grep -E '^error\[' "$scratch/out" | grep -v '^error\[TAU-R001\]' >&2
        echo "tauten check failed (exit $status): a finding the baseline does not accept" >&2
        failed=1
    elif [ "$status" -gt 1 ]; then
        echo "tauten could not run (exit $status)" >&2
        failed=1
    else
        echo "note: the baseline has stale entries (TAU-R001); tighten it with cargo tauten baseline" >&2
    fi
fi
if grep -qi "unchecked" "$scratch/out"; then
    echo "tauten left a crate unchecked" >&2
    failed=1
fi
exit "$failed"
