#!/bin/sh
# The apps work queue (AGENTS.md): keep the `ready` label true.
# An open issue whose body has a line "Blocked by: #A, #B" (or "Blocked by: nothing")
# is ready when every issue it names is closed. Prints what it would change;
# with --apply it adds or removes the label. Needs `gh`, authenticated.
#
# usage: ready-sweep.sh [--apply]
set -eu
apply=${1:-}
repo=${GH_REPO:-alderlinux/alder}
closed=$(gh issue list -R "$repo" --state closed -L 2000 --json number --jq '.[].number')
gh issue list -R "$repo" --state open -L 2000 --json number,body,labels \
    --jq '.[] | select(.body | test("(^|\n)Blocked by: ")) | [.number, (.body | capture("(^|\n)Blocked by: (?<b>[^\n\r]*)").b), ([.labels[].name] | index("ready") != null)] | @tsv' |
while IFS="$(printf '\t')" read -r number blockers has; do
    ready=true
    for b in $(printf '%s' "$blockers" | grep -o '#[0-9]*' | tr -d '#'); do
        printf '%s\n' "$closed" | grep -qx "$b" || ready=false
    done
    if [ "$ready" = true ] && [ "$has" = false ]; then
        echo "#$number: ready (blockers closed: ${blockers})"
        [ "$apply" = --apply ] && gh issue edit "$number" -R "$repo" --add-label ready >/dev/null
    elif [ "$ready" = false ] && [ "$has" = true ]; then
        echo "#$number: not ready (open blocker in: ${blockers})"
        [ "$apply" = --apply ] && gh issue edit "$number" -R "$repo" --remove-label ready >/dev/null
    fi
done
