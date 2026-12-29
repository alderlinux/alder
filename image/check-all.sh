#!/usr/bin/env bash
# Run all independent read-only release-image checks in parallel with bounded concurrency (#1548).
#
# Usage: image/check-all.sh <image> [build-tag]
# Env:   ALDER_CHECK_JOBS  max concurrent checks (default: 6)
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  echo "usage: $0 <image> [build-tag]" >&2
  exit 2
fi

img=$1
tag=${2:-}
jobs=${ALDER_CHECK_JOBS:-6}
if ! [[ "$jobs" =~ ^[1-9][0-9]*$ ]]; then
  echo "check-all: ALDER_CHECK_JOBS must be a positive integer (got '$jobs')" >&2
  exit 2
fi

dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
checks=(
  check-no-pkgmgr.sh
  check-services.sh
  check-access.sh
  check-apps.sh
  check-groves.sh
  check-settings.sh
  check-finalize-order.sh
  check-backup.sh
  check-media.sh
  check-notices.sh
  check-icons.sh
  check-sigpolicy.sh
  check-update-stage.sh
  check-session-default.sh
  check-first-boot.sh
  check-machine-report.sh
  check-branding.sh
)

logdir=$(mktemp -d)
trap 'rm -rf "$logdir"' EXIT

start_all=$SECONDS

for name in "${checks[@]}"; do
  while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do
    wait -n 2>/dev/null || sleep 0.1
  done

  (
    t0=$SECONDS
    rc=0
    if [ "$name" = "check-branding.sh" ] && [ -n "$tag" ]; then
      "$dir/$name" "$img" "$tag" >"$logdir/$name.log" 2>&1 || rc=$?
    else
      "$dir/$name" "$img" >"$logdir/$name.log" 2>&1 || rc=$?
    fi
    printf '%d\n' "$rc" >"$logdir/$name.rc"
    printf '%d\n' "$((SECONDS - t0))" >"$logdir/$name.secs"
    exit "$rc"
  ) &
done

wait || true

total_secs=$((SECONDS - start_all))
passed=0
failed=()

printf 'check-all: %s (jobs=%d, wall=%ds)\n' "$img" "$jobs" "$total_secs"
for name in "${checks[@]}"; do
  rc=$(cat "$logdir/$name.rc" 2>/dev/null || echo 1)
  secs=$(cat "$logdir/$name.secs" 2>/dev/null || echo 0)
  if [ "$rc" -eq 0 ]; then
    printf '  PASS  %3ds  %s\n' "$secs" "$name"
    passed=$((passed + 1))
  else
    printf '  FAIL  %3ds  %s (exit %d)\n' "$secs" "$name" "$rc"
    failed+=("$name")
  fi
done

printf 'check-all: %d/%d passed\n' "$passed" "${#checks[@]}"

if [ "${#failed[@]}" -gt 0 ]; then
  for name in "${failed[@]}"; do
    rc=$(cat "$logdir/$name.rc" 2>/dev/null || echo 1)
    printf '\n=== FAIL: %s (exit %d) ===\n' "$name" "$rc" >&2
    cat "$logdir/$name.log" >&2 || true
  done
  exit 1
fi
