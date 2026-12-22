#!/usr/bin/env bash
# Is this run of the update drill a duplicate of an earlier one (#1387)? Prints `run=true` or
# `run=false`. A run is a duplicate when an older drill of the same commit, with the default inputs,
# passed or is still going: typically a drill dispatched by hand beside the automatic one.
#
#   env: GH_TOKEN, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_REF, GITHUB_EVENT_NAME, SHA (the commit
#   under test), CONTROL and FILESYSTEM (dispatch inputs, empty otherwise).
#
# On any doubt it says run=true: a second drill costs time, a missing one hides a fault.
set -euo pipefail

answer() { echo "run=$1"; exit 0; }
# A negative control or another filesystem is a different test.
[[ ${CONTROL:-none} =~ ^(none)?$ && ${FILESYSTEM:-btrfs} =~ ^(btrfs)?$ ]] || answer true

runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/drill.yml/runs?head_sha=$SHA&per_page=100") || answer true
# Older runs only, so that of two runs started together exactly one goes ahead. Dispatched runs count
# only when their run-name says they used the default inputs. On main only a run of main counts: a
# pull request's drill makes no release image. An automatic pull-request run has already cancelled
# any older one still going (the workflow's concurrency group), so that one does not count.
older=$(jq -r --argjson me "$GITHUB_RUN_ID" --arg ref "$GITHUB_REF" --arg event "$GITHUB_EVENT_NAME" '
  .workflow_runs[]
  | select(.id < $me)
  | select(.event != "workflow_dispatch" or .display_title == "update drill (control=none fs=btrfs)")
  | select($ref != "refs/heads/main" or (.head_branch == "main" and .event != "pull_request"))
  | select(.status == "completed" or $event != "pull_request" or .event != "pull_request")
  | select(.status != "completed" or .conclusion == "success")
  | "\(.id) \(.status)"' <<< "$runs") || answer true

while read -r id status; do
  [ -n "$id" ] || continue
  if [ "$status" = completed ]; then
    # A run that was itself skipped as a duplicate also ends in success: only a `drill` job that
    # passed counts.
    passed=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$id/jobs" \
      --jq '[.jobs[] | select(.name == "drill" and .conclusion == "success")] | length') || answer true
    [ "$passed" -gt 0 ] || continue
  fi
  echo "drill run $id ($status) covers commit $SHA" >&2
  answer false
done <<< "$older"
answer true
