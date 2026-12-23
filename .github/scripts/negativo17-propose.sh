#!/usr/bin/env bash
# usage: negativo17-propose.sh   (from .github/workflows/negativo17-updates.yml, after update.sh)
# If update.sh changed image/negativo17/packages.lock, put the change on the branch
# negativo17-update, open a pull request for it (or, if the repository does not let workflows
# open one, an issue that links the branch) and start ci and the drill on it. Merges nothing.
#   env: GH_TOKEN, GITHUB_REPOSITORY
set -euo pipefail

lock=image/negativo17/packages.lock
branch=negativo17-update
issue_title="negativo17: a driver update is ready"

open_issue() { gh issue list --state open --search "in:title \"$issue_title\"" --json number --jq '.[0].number // empty'; }

if git diff --quiet -- "$lock"; then
  echo "negativo17 has nothing newer than the lock"
  n=$(open_issue)
  [ -z "$n" ] || gh issue close "$n" --comment "The lock on main is current."
  exit 0
fi
# Already proposed, and not changed since: leave the branch and its checks alone.
if git fetch -q origin "$branch" 2>/dev/null && git show FETCH_HEAD:"$lock" 2>/dev/null | cmp -s - "$lock"; then
  echo "this lock is already on $branch"
  exit 0
fi

# "name version-release" for every file of a lock read from stdin.
versions() { awk 'NF == 3 && $1 != "#" { f = $3; src = sub(/\.src\.rpm$/, "", f); sub(/\.[^.]+\.rpm$/, "", f)
  match(f, /-[^-]+-[^-]+$/); print substr(f, 1, RSTART - 1) (src ? " (source)" : "") "\t" substr(f, RSTART + 1) }' | LC_ALL=C sort; }
table=$(LC_ALL=C join -t "$(printf '\t')" -a1 -a2 -e none -o 0,1.2,2.2 \
  <(git show HEAD:"$lock" | versions) <(versions < "$lock") \
  | awk -F '\t' '$2 != $3 { print "| " $1 " | " $2 " | " $3 " |" }')
body="negativo17.org has other packages than the lock. Every file was checked against negativo17's key.

| Package | Locked | Offered |
| --- | --- | --- |
${table}

Merge only when the drill on this branch has passed: it builds the modules against the base image's kernel. After the merge the \`negativo17 copy\` workflow keeps a copy of the new files."

git checkout -q -B "$branch"
git -c user.name='github-actions[bot]' -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
  commit -q -m "image: a newer driver from negativo17" -- "$lock"
git push -q --force origin "$branch"

pr=$(gh pr list --head "$branch" --state open --json number --jq '.[0].number // empty')
if [ -n "$pr" ]; then
  gh pr edit "$pr" --body "$body"
elif ! gh pr create --head "$branch" --base main --title "image: a newer driver from negativo17" --body "$body"; then
  note="$body

This repository does not let workflows open pull requests. Open one: https://github.com/${GITHUB_REPOSITORY}/compare/main...${branch}?expand=1"
  n=$(open_issue)
  if [ -n "$n" ]; then gh issue edit "$n" --body "$note"; else gh issue create --title "$issue_title" --label area/image --body "$note"; fi
fi
# A push made with the workflow's token starts no workflow, so ask for the checks.
gh workflow run ci.yml --ref "$branch"
gh workflow run drill.yml --ref "$branch"
