# Parking an app, and bringing one back

An Alder app is in one of three states: in the image, frozen (in this workspace and CI, not in the image) or parked. A parked app is out of this repository and in [`alderlinux/alder-parked`](https://github.com/alderlinux/alder-parked), at the same paths and with its git history. Why, and what parking means for an app, is in the [settled direction RFC](rfcs/2027-01-01-settled-direction.md#parked-not-deleted). This page is how it is done (#1581). Alder Editor (#1571), Alder Monitor (#1573) and the Home Backup engine (#1574) follow it.

The order matters, because both repositories are public and a push cannot be taken back: list the paths, split, scan, merge, check, push, and only then remove the app here.

**What has been exercised** (1 January 2027). The path listing, the scan, the merge and the history check were run on throwaway copies for all three apps, and the import back for the backup engine. `git filter-repo` was not installed on that machine, so the split itself was made with `git fast-export` limited to the same paths; the `git filter-repo` command below is written from [its manual](https://github.com/newren/git-filter-repo/blob/main/Documentation/git-filter-repo.txt) and has not been run. The first app to be parked is its rehearsal: nothing is pushed until the check passes.

## 1. Set up

Work in a new, empty directory outside every checkout. **Never run `git filter-repo` in a working checkout or a linked worktree**: it rewrites every commit and removes the `origin` remote. It refuses to run on anything but a fresh clone; do not override that with `--force`.

```sh
git filter-repo --version     # Fedora, Debian and Ubuntu: the package git-filter-repo
git clone --single-branch --no-tags https://github.com/alderlinux/alder.git before
git clone --no-local --single-branch --no-tags before split     # the one that is rewritten
git clone https://github.com/alderlinux/alder-parked.git parked
X=$(git -C before rev-parse HEAD)
```

`before` is never changed: it is what the result is compared with. `X` is the commit the app is split at.

Find the commit at which the app last built and passed CI, which `PARKED.md` records. A push to `main` runs every lane, so it is the newest successful run there:

```sh
gh run list --repo alderlinux/alder --workflow ci.yml --branch main --status success --limit 1 --json headSha,url
```

It is normally `X`. If it is older, the app must not have changed since: `git -C before diff --stat <that commit> "$X" -- <the app's paths>` prints nothing.

## 2. List the paths, old names included

Write `paths.txt`, one path per line, no blank lines and no trailing slash: the directories and files the issue names, each mockup (`design/mockups/<n>-*.png`) and its source (`design/mockups/src/<n>-*.html`), and the evidence folder.

**`git filter-repo` does not follow renames.** A directory that was moved here needs its old name in the list too, or its history starts at the move. This prints every file that was renamed into the listed paths from outside them:

```sh
git -C before log --full-history --no-merges -M --diff-filter=R --name-status --format='commit %h' "$X" |
  awk -F'\t' 'NR==FNR { set[$1]; next }
    function inset(p, q) { for (q in set) if (p == q || index(p, q "/") == 1) return 1; return 0 }
    /^commit/ { c = substr($1, 8); next }
    $1 ~ /^R/ && inset($3) && !inset($2) { print c, $1, $2, "->", $3 }' paths.txt -
```

Add the old directory, or the one old file if only that file moved, and run it again **until it prints nothing**: a directory can have moved more than once. The history check in step 5 cannot see a name that is missing here. On 1 January 2027 the old names were:

| App | Old names to add |
| --- | --- |
| Editor | none |
| Monitor | `crates/alder-admind` |
| Backup engine | `crates/alder-backupd`, `crates/alder-backup-fs`, `crates/adapters/groves-client/tests/backup.rs` |

Files that the app shares with the rest of Alder do not move and are not listed: `rings.toml`, the Tauten files, `design/milestones.md`, `design/parity.md`, and the mockups' shared sources (`kit.js`, `base.css`, `icons.js` and the like). What the app had in them is copied as text in step 4. The shared mockup sources stay reachable at the recorded commit.

## 3. Split and scan

```sh
git -C split filter-repo --paths-from-file ../paths.txt --preserve-commit-hashes
```

`split` now holds only the commits that touched those paths, at the same paths, with the same authors, dates and messages. Commit ids change; `split/.git/filter-repo/commit-map` maps each old id to its new one. `--preserve-commit-hashes` leaves ids quoted in commit messages alone, so that they still name commits of this repository.

**Scan the whole history, not only the last state, before anything is merged or pushed.** The patterns are home and mount paths, the names of the people and machines involved, and the shapes of common tokens:

```sh
names=$( { git -C before log --format='%an%n%cn'; whoami; hostname; } | grep -vx GitHub | sort -u | paste -sd'|')
for pattern in \
  '(/home/|/Users/|/mnt/[a-z]/)[A-Za-z0-9._-]+' \
  "$names" \
  'gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{20,}|(AKIA|ASIA)[0-9A-Z]{16}|xox[abprs]-[A-Za-z0-9-]{10,}|sk-[A-Za-z0-9_-]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY|eyJ[A-Za-z0-9_-]{20,}\.eyJ'
do
  echo "== next pattern"
  git -C split log -p --text --full-history --no-merges --format='%B' | grep -aoiE -- "$pattern" | sort | uniq -c
done
```

Read every line it prints. Invented names in fixtures (`/home/rowan`, `/home/example`) are expected; anything real is not. Do not paste a real hit into an issue or a pull request. `grep` cannot read a picture, so open the screenshots in the evidence folder as well. The author and committer of each commit stay as they are: they are already public here.

If something must go, start again from a new `split` and add `--replace-text` with a file of replacements kept outside both repositories. The content comparison in step 5 then fails for the files that changed: say which in `PARKED.md`. A live token is revoked first, since it has been public here.

## 4. Merge into the parked repository

```sh
git -C parked fetch ../split main
git -C parked merge --no-ff --allow-unrelated-histories -m "Park <app> from alderlinux/alder at $X" FETCH_HEAD
```

There is nothing to conflict, because each app has its own paths. Do not merge a second split of the same app on top of the first: its commits would be there twice, and the check fails.

Then, in a commit of its own, add the app to `PARKED.md`:

- its row in the table: why it was parked, the commit at which it last built and passed CI, what moved with it, and a link to its section below the table;
- a section named after the app with the contents of `paths.txt`, the rows taken out of `rings.toml`, `tauten.v2.toml`, `tauten-structure-ratchet.toml`, the crate map, `docs/verification.md` and the tools' fixtures, its parity points from `design/milestones.md` and `design/parity.md`, and its lines from `image/Containerfile`, each as it was at `X`; and the steps to bring it back, which are [below](#bringing-an-app-back) plus whatever is particular to the app.

The parked repository's licence files cover GPL-3.0-only code, CC BY-SA 4.0 artwork and the Lucide icons drawn in the mockups. If the paths carry anything else, add its licence text in the same commit.

## 5. Check that the history was preserved

Three things must hold:

1. For each listed path, **the number of commits touching it is the same** in `alderlinux/alder` at `X` and in the parked repository, and is not zero.
2. Each listed path has **the same content** in both: the same git object id.
3. For each moved file, **`git log --follow` reaches the commit that first added it**: the last commit it shows under the listed paths is, through `commit-map`, the same commit in both.

Save this as `check-history.sh` beside `paths.txt`:

```bash
#!/usr/bin/env bash
# check-history.sh BEFORE-REPO COMMIT AFTER-REPO COMMIT COMMIT-MAP
before=$1 x=$2 after=$3 rev=$4 map=$5 bad=0 files=0
mapfile -t paths < paths.txt

# The commit that first put a file under the listed paths, following renames between them.
first() {
  git -C "$1" log --follow --name-status --format='commit %H' "$2" -- "$3" |
    awk -F'\t' 'NR==FNR { set[$1]; next }
      function inset(p, q) { for (q in set) if (p == q || index(p, q "/") == 1) return 1; return 0 }
      /^commit/ { c = substr($1, 8); next }
      NF > 1 && inset($NF) { last = c }
      END { print last }' paths.txt -
}

for p in "${paths[@]}"; do
  a=$(git -C "$before" rev-list --count --no-merges --full-history "$x" -- "$p")
  b=$(git -C "$after" rev-list --count --no-merges --full-history "$rev" -- "$p")
  ta=$(git -C "$before" rev-parse -q --verify "$x:$p")
  tb=$(git -C "$after" rev-parse -q --verify "$rev:$p")
  if [ "$a" -gt 0 ] && [ "$a" = "$b" ] && [ "$ta" = "$tb" ]; then
    echo "ok    $p: $a commits"
  else
    echo "FAIL  $p: $a commits before, $b after; content ${ta:-absent} / ${tb:-absent}"; bad=1
  fi
done

while IFS= read -r -d '' f; do
  files=$((files + 1))
  a=$(first "$before" "$x" "$f")
  b=$(first "$after" "$rev" "$f")
  want=$(awk -v old="$a" '$1 == old { print $2 }' "$map")
  [ -n "$b" ] && [ "$want" = "$b" ] && continue
  echo "FAIL  $f: first added in ${a:-none}, mapped to ${want:-nothing}; found ${b:-none}"; bad=1
done < <(git -C "$before" ls-tree -r -z --name-only "$x" -- "${paths[@]}")

echo "$files files checked"
if [ "$files" -gt 0 ] && [ "$bad" = 0 ]; then echo PASS; else echo FAILED; exit 1; fi
```

```sh
bash check-history.sh before "$X" parked HEAD split/.git/filter-repo/commit-map
```

Merge commits are left out of the count on purpose: a merge that no longer joins two lines of work is dropped by the split, and the content comparison covers what a merge changed. `content absent / absent` is right for an old name, which has history and no files today. `git log --follow` also guesses at copies, and for a small file such as a `Cargo.toml` it can carry on into another app's file that merely looks like it; that is why the check stops at the listed paths.

If it does not say `PASS`, do not push. Put its output in the pull request of step 6. Then push the merge as it is, never squashed or rebased, and run the check once more against a fresh clone of what was pushed:

```sh
git -C parked push origin main
git clone https://github.com/alderlinux/alder-parked.git pushed
bash check-history.sh before "$X" pushed HEAD split/.git/filter-repo/commit-map
```

## 6. Remove the app here

The paths leave `alderlinux/alder` **in the same pull request that takes the app out of the image**, so that `main` never carries an app that is neither shipped nor parked. That pull request:

- removes every path in `paths.txt` that still exists (`git rm -r`), and the app's rows in the shared files listed in step 4;
- takes its build and install lines out of `image/Containerfile`, puts the replacement in, and makes `image/check-apps.sh` check the new state;
- updates what names the app: the crate map (`cargo xtask crate-map`), `README.md`, `AGENTS.md`, `docs/architecture.md`;
- names `X` and the merge commit in `alder-parked`, and carries the check's output.

Just before it is merged, confirm that nobody changed the app after the split:

```sh
git fetch origin && xargs -d '\n' git log --oneline "$X"..origin/main -- < paths.txt
```

This must print nothing. If it prints a commit, the parked copy is out of date: take the app's merge and its `PARKED.md` commit off the parked repository's `main`, and repeat from step 1 at the new commit. That is the one time its `main` may be rewritten, and only while the app is still here. The pull request itself may be squashed as usual, since it only deletes.

When the third app is in, the parked repository is archived on GitHub.

## Bringing an app back

The owner decides that an app returns; the RFC says [what it takes](rfcs/2027-01-01-settled-direction.md#parked-not-deleted). The import is done as Groves' was.

**How Groves was imported, on 12 December 2026** (#341, pull request #431). A fresh clone of `alderlinux/groves` at `v0.1.1` was rewritten so that its files sat at the paths they were to have here. (That used `git filter-branch`, because `git filter-repo` was not installed; the result is the same.) Its 17 commits were merged into a branch of this repository as an unrelated history, in `0d11c95b`; that merge commit also carried the changes to manifests and include paths without which the workspace would not load, and nothing else. Separate commits on the branch then dropped what was not wanted, built Groves from this tree in the image, and added its rows to `rings.toml`. The pull request was merged **with a merge commit, `a767c843`, not a squash**, which would have thrown the imported history away. `git log --follow` still reaches Groves' first commit.

For a parked app the paths are already right, so nothing is renamed:

1. Unarchive `alderlinux/alder-parked` in its settings.
2. In a new, empty directory, clone it twice, as `before` and `split`, as in step 1, and set `X` to its `HEAD`. Take `paths.txt` from the app's section in `PARKED.md`.
3. Split the app out of it with the command in step 3, and run the scan if anything was committed there since it was parked.
4. On a branch of this repository, made from the current `main`:

   ```sh
   git fetch <directory>/split main
   git merge --no-ff --no-commit --allow-unrelated-histories FETCH_HEAD
   # only what the workspace needs to load: members, dependency versions, include paths
   git commit -m "Import <app> from alderlinux/alder-parked with its history"
   ```

5. Check it from the directory with `paths.txt`, where `<merge>^2` is the imported side of that merge commit: `bash check-history.sh before "$X" <checkout> <merge>^2 split/.git/filter-repo/commit-map`. Compare the imported side and not the branch: this repository still has the app's original commits from before it was parked, so a count on the branch is about twice as high.
6. In further commits, restore the rows, parity points and image lines kept in `PARKED.md`, and port the app to the shared crates as they are by then. The commit `PARKED.md` names shows it working.
7. Merge the pull request with a merge commit. Then remove the app's row from `PARKED.md` and archive the parked repository again.

**A shorter way, if nothing was committed to the app while it was parked** (provisional, for the owner to choose when an app returns). Parking does not rewrite this repository, so the original commits stay in its history. Restoring the files from the last commit that had them (`git restore --source=<commit> --staged --worktree -- <paths>`) gives the same files with their original history, without a second copy of every commit.
