#!/usr/bin/env bash
# usage: image/notices/generate.sh [--check]
# Writes image/notices/THIRD-PARTY-NOTICES.txt from Cargo.lock with cargo-about (pinned below), or
# with --check fails if the committed file is stale. Install: cargo install cargo-about --locked
# --features cli --version 0.9.3. The image installs the committed file (stage `groves` of the
# Containerfile), so a dependency change must regenerate it in the same pull request.
set -euo pipefail
cd "$(dirname "$0")/../.."
want=0.9.3
have=$(cargo about --version | awk '{print $2}')
[ "$have" = "$want" ] || { echo "notices: need cargo-about $want, found $have" >&2; exit 2; }
out=image/notices/THIRD-PARTY-NOTICES.txt
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
cargo about generate --locked --workspace --all-features -c image/notices/about.toml image/notices/about.hbs -o "$tmp"
if [ "${1:-}" = --check ]; then
  diff -u "$out" "$tmp" >&2 || { echo "notices: $out is stale; run image/notices/generate.sh" >&2; exit 1; }
  echo "ok: $out is current"
else
  cp "$tmp" "$out"
fi
