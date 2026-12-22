---
rfc: "2026-12-11-grove-backup"
title: "Back up and restore a grove: one file in a folder you choose"
status: superseded
implementation: n/a
authors: [Claude]
created: 2026-12-11
updated: 2026-12-12
issue: https://github.com/alderlinux/alder/issues/305
milestone: "Later"
supersedes: []
superseded_by: ["2026-12-12-home-backup"]
blocked_on: []
---

# RFC: Back up and restore a grove: one file in a folder you choose

**Superseded** on 2026-12-12 by [Home backup](2026-12-12-home-backup.md): the owner replaced the per-grove design with a backup of Home, set up in Alder Settings. Nothing here was built and nothing will be; issues #553 to #556 are closed as not planned. The text below is kept as the record of what was accepted earlier the same day.

## Summary and motivation

A grove can be copied to a folder the user picks, such as an external drive, and brought back from it on this computer or another one. This RFC decides four things:

1. **What a backup is:** one file, a zstd-compressed tar holding the grove's definition and its own home. Not the container.
2. **How it comes back:** as a new grove, made by the Create that already exists, with the saved home in place. Restore never replaces anything.
3. **Where it lives:** in Groves, as two actions. No service, no Settings page, no shared crate.
4. **When it runs:** when the user asks. There is no schedule.

Today a grove's home is one folder on one disk, and the only way to move a grove to another computer is to know which files to copy. [#305](https://github.com/alderlinux/alder/issues/305) asked for much more (automatic backups of the whole home, btrfs snapshots as the source, waiting for a drive to return, restoring the container's installed tools separately); this is the smallest part of it that is useful alone. An issue is not enough because the file is a format Alder persists and Restore is a new action in Groves ([registry](README.md)).

**Outside this RFC:** backing up the whole home, local snapshots ([#255](https://github.com/alderlinux/alder/issues/255), [#550](https://github.com/alderlinux/alder/issues/550)), and everything under "Not in v1" below.

## Observable behaviour

**Back up.** A grove's More menu has **Back up…**. The dialog says what goes in the file (this grove's home and its settings), what does not (Projects; installed packages, which come back from the image), and that the file is not encrypted. The user picks a folder in the system's folder chooser. The card shows progress and Cancel. At the end a toast names the file, with Show in Files. The grove keeps running throughout; for a running grove the dialog says that files changing now may be saved mid-change.

The file is `<name>-<date>-<time>.grove.tar.zst`, for example `rust-2026-12-11-1432.grove.tar.zst`. An archive tool opens it, which is how one file is taken out of a backup. Deleting a backup is deleting the file.

**Restore.** The window's menu has **Restore a grove…**. The user picks a file. A dialog shows the grove's name, its image, and the backup's date and size. If the name is taken, it offers `<name>-2` and says why; the name can be edited. Restore unpacks the home to `~/Groves/<name>` and then creates the grove as New grove would: the card goes through Creating to Running. Packages installed with the grove's package manager are not there; tools kept in the home (rustup, nvm, pipx, dotfiles, shell history) are.

**What is refused, and what failure leaves.** Back up is not offered for a grove that shares the host's home or for an adopted Distrobox box: their home is the user's whole home. Restore is refused when the file is not a grove backup, is from a newer format, or holds an entry that would land outside the new home. A backup that fails or is cancelled (the drive was removed, it is full, the filesystem cannot hold a file that large) leaves no file under the final name. A restore that fails or is cancelled leaves no new home and no new grove. Neither ever changes an existing grove, an existing home, or Projects.

Mockups: not drawn; [#309](https://github.com/alderlinux/alder/issues/309) draws `08j-grove-backup.png` and `08k-grove-restore.png`.

### Not in v1

| Cut | Why |
| --- | --- |
| Backing up the whole home | A different product (what to leave out, how often, how much to keep); a grove backup already carries the grove's home. |
| Schedules, and waiting for a drive to come back | Needs a background service, a mount watcher and rules for missed runs. |
| The container's installed packages (`podman commit` and `save`) | Gigabytes for each backup, and Reset already treats packages as rebuildable from the image. |
| btrfs snapshots and `btrfs send` | A grove's home is not its own subvolume yet (#255), and a send stream restores only onto btrfs. |
| Incremental backups, retention, a list of past backups | Each backup is one whole file; the folder is the list. |
| Encryption | The file is as private as the drive it is on; the dialog says so. |
| Restoring over an existing grove, or merging | Restore only adds, so it can never cost today's work. |
| Projects | A shared host folder that belongs to no grove; Groves never touches it. |
| Network shares as a named feature | Any folder the chooser offers works; nothing is done for a share that disappears beyond failing cleanly. |
| File ownership | Every restored file belongs to the person restoring, which is also what a new computer needs. |

## Claims and acceptance tests

Strength words are those of [verification](../verification.md). Nothing is written; every row is "not run" today.

| Claim | Statement | How |
| --- | --- | --- |
| BK1 `restore_never_replaces` | `restore::plan` returns a plan whose name, home and `GroveId` are all unused, or a typed refusal. No plan contains a removal. | Property-tested, with a mutant |
| BK2 `entries_are_confined` | `restore::confine` accepts an archive entry only as a file, folder or symbolic link at a relative path with no `..`; every accepted entry is under the new home. Links are stored, never followed while unpacking. | Property-tested, with a mutant; the reader fuzzed |
| BK3 `no_partial_result` | Cut after any effect, the folder holds no file under the final name or a complete one, and `~/Groves` holds no new home or a complete one. | Fault-tested at the edge |
| BK4 `round_trip` | Back up then restore gives the same definition (but for the id, the name if changed, and "default for new tabs", which is off) and the same tree: paths, contents, modes, link targets, times. | Property-tested over generated trees; tested once on real Podman and once onto exFAT |
| BK5 `backup_changes_nothing` | Backup is not an event of the lifecycle machine and emits no command that writes to the grove, its home or its definition. P1 to P8 and the seven states are unchanged. | By construction; property-tested |

Acceptance: create a grove, put a file and a link in its home, back it up to an external drive, delete the grove with its home, restore it; the grove runs and both are as they were. Restore the same file again; a second grove appears and the first is unchanged. Pull the drive during a backup; no backup file is left and the grove is as it was.

Assumed, not proved: that `rename` within one folder is atomic on the destination, and that the `tar` and `zstd` crates do what they say.

## Design and boundaries

```
rust-2026-12-11-1432.grove.tar.zst
├─ grove.json     {"format": 1, "groves": "<version>", "created": "<UTC time>", "definition": { … }}
└─ home/          the grove's own home, without .cache
```

`definition` is the grove's entry as `groves.json` holds it, which is already a promised format. `grove.json` is the first entry, so the Restore dialog reads it without reading the archive. A reader refuses a `format` it does not know. Sockets, pipes and devices are left out. A file the user cannot read (written by the container's root) is left out and counted; the toast gives the number and the grove's history the names.

| Crate | Tier | What it gains |
| --- | --- | --- |
| `groves-kernel` | kernel | `restore::plan`, `restore::confine`, `backup::offered`. No new state, event or permit. |
| `groves-core` | core | The `grove.json` type and the file's name. |
| `groves-engine` | edge | Writing and reading the archive; `backup` and `restore` operations. Restore ends in the existing Create, which keeps a home that already exists. |
| `groves-ui`, `groves` | edge | The two dialogs; `groves backup <grove> <folder>` and `groves restore <file> [--name <name>]`. |

Write: `<file>.partial`, sync, rename; never over an existing file (a second backup in the same minute gets `-2`). Read: unpack into `~/Groves/.<name>.restoring`, rename into place, then Create.

It lives in Groves because only Groves knows what a grove is and only Groves may create one (the one-writer rule of the [monorepo RFC](2026-12-11-monorepo-and-app-architecture.md), accepted 12 December 2026). Nothing is configured, so Alder Settings ([#283](https://github.com/alderlinux/alder/issues/283)) gains nothing. There is no shared crate: nothing else writes archives, and under the monorepo these stay the same four Groves crates at their new paths. Nothing is added to the image; nothing lands in `/usr`, `/etc` or `/var` beyond Groves itself.

Reused: tar and zstd (formats), the system's file chooser, Groves' Create. Written: about one module in each crate.

## Compatibility and reversibility

Existing groves and `groves.json` are unchanged. A Groves without this feature ignores the files. `format: 1` is a promise once shipped: later versions read it, and a change of shape is a new number. Removing the feature leaves ordinary tar files that any tool opens, so the decision costs little to undo.

## Alternatives

| Alternative | Why not |
| --- | --- |
| A plain copy of the folder | External drives are usually exFAT or NTFS, which lose symbolic links, modes and names that differ only by case. |
| `btrfs send` of a snapshot | See "Not in v1". It would give an exact copy of a running grove, and is the natural second step once #255 makes each home a subvolume. |
| `podman commit` and `save` beside the home | Keeps installed packages; see "Not in v1". The format has room for it: one more entry. |
| Run the host's `tar` | Works on the image, but Groves' rule is typed requests and no parsed command output; the crates keep progress, cancel and confinement in one place. |
| A page in Alder Settings | Nothing to set without a schedule. |
| Stop the grove for the backup | An exact copy, at the cost of interrupting work and a new lifecycle state. Question 2. |
| Leave it as it is | Moving a grove stays a matter of knowing which files to copy. |

## Evidence and rollout

Read in the Groves repository at `d8422f7`: definitions are `~/.config/groves/groves.json`; a grove's home is `~/Groves/<name>`; `Engine::create` makes the home if absent and never touches one that exists; the lifecycle has seven states. Read in Groves' design: Projects is a link in each home to the host's `~/Projects`.

Not verified: that `tar` and `zstd` (which builds libzstd from C) pass Groves' `deny.toml`; how often a grove's home holds files the user cannot read; behaviour on a network share; time and size for a real home. The engine issue checks the first two.

Steps, each one pull request, in order:

1. [#309](https://github.com/alderlinux/alder/issues/309): the two mockups. Not blocked.
2. [#553](https://github.com/alderlinux/alder/issues/553): the kernel functions with BK1, BK2, BK5.
3. [#554](https://github.com/alderlinux/alder/issues/554): the archive, with BK3, BK4.
4. [#555](https://github.com/alderlinux/alder/issues/555): the engine operations and the two commands; the round trip on real Podman.
5. [#556](https://github.com/alderlinux/alder/issues/556): the dialogs.

Steps 2 to 5 are unblocked by the owner's acceptance. Done is the acceptance paragraph above, by hand, on an Alder image.

## Questions and the owner's answers

Answered on 2026-12-12 as proposed, except question 5, which is still open.

1. **Is "a grove" the right scope for v1?** #305 was titled for Home and Groves. *Answer: groves only. A whole-Home backup is its own Later issue, [#448](https://github.com/alderlinux/alder/issues/448).*
2. **Copy a running grove as it is, or stop it first?** *Answer: as it is, with a warning in the dialog.*
3. **Leave out installed packages?** *Answer: yes, left out; they come back from the image.*
4. **Should Projects be offered too?** *Answer: no, Projects are left out.*
5. **Which milestone?** *Open.* Everything is in Later. Groves 1.0 already holds Reset and Recreate ([#538](https://github.com/alderlinux/alder/issues/538)), which this does not depend on.

## Decision log

2026-12-11: Owner asked for grove backup and restore to a mounted folder, kept minimal. This draft is the drafter's proposal for what minimal means; none of the four decisions in the summary is the owner's yet.

2026-12-12: The owner accepted the proposals: grove-only v1, with a whole-Home backup as its own Later issue ([#448](https://github.com/alderlinux/alder/issues/448)); a running grove is copied as it is, with a warning; installed packages are left out and come back from the image; Projects are left out; unreadable files are skipped and counted. Status is `accepted`. The milestone (question 5) was not decided and stays Later.

2026-12-12, later: The owner replaced this design. Backup targets Home, a grove's home being a folder in it, and is configured in Alder Settings; groves are rebuilt from their images on restore. Status is `superseded`; the replacement is [Home backup](2026-12-12-home-backup.md).
