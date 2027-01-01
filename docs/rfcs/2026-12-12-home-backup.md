---
rfc: "2026-12-12-home-backup"
title: "Home backup: a plain copy of Home on a drive you choose, and your groves rebuilt on restore"
status: superseded
implementation: partial
authors: [Claude]
created: 2026-12-12
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/305
milestone: null
supersedes: ["2026-12-11-grove-backup"]
superseded_by: ["2027-01-01-settled-direction"]
blocked_on: []
---

# RFC: Home backup: a plain copy of Home on a drive you choose, and your groves rebuilt on restore

**Superseded on 1 January 2027** by [The settled direction](2027-01-01-settled-direction.md). The copying engine is cut and rustic takes its place. The Backup page in Settings and the restore steps in Welcome stay Alder's, and the owner's direction of 12 December stands: backup targets Home, and groves are rebuilt on restore ([#1574](https://github.com/alderlinux/alder/issues/1574)). The code is parked, not deleted: it moves with its history, mockups and parity points to a separate repository, and is looked at again after the first native install. The text below is the design it is held to if it returns; `implementation` stays `partial` until that issue moves the code.

**Accepted.** The owner set the direction on 2026-12-12 (see the decision log): backup targets Home, it is set up in Alder Settings, and it replaces the per-grove design of the [grove-backup RFC](2026-12-11-grove-backup.md). The details below are the drafter's, within that direction; the questions left for the owner are under [Unresolved questions](#unresolved-questions) and block nothing. Nothing is built.

## Summary and motivation

If you lose your Alder install, you reinstall, point Alder at your backup, and you are back: your Home returns and every grove is rebuilt from its image.

1. **What is backed up: Home.** A grove's home is a folder in Home (`~/Groves/<name>`), so it is included without Groves doing anything. Containers and installed packages are not: they come back from their images.
2. **What a backup is:** an ordinary, browsable copy of Home on a drive or folder you choose, plus one small file, the manifest, that lists the groves. No archive format.
3. **How it is kept up to date:** each run copies only the files that changed. There is one backup, not a history.
4. **Where it is set up:** one page in Alder Settings. Restore is offered there and in Welcome.
5. **Who does what:** a shared engine plans and copies; Settings shows and sets; Welcome restores; Groves lists its groves and rebuilds them. Groves does not own backup.

The grove-backup RFC, accepted the day before, made one archive per grove from inside Groves. It answered "move a grove" and left the question people actually have, "what if this computer dies", to a later issue ([#448](https://github.com/alderlinux/alder/issues/448)). This RFC answers that one, and the first falls out of it. An issue is not enough because the manifest is a format Alder persists, restore is new decision logic, and Groves gains two bus methods ([registry](README.md)).

**Outside this RFC:** local snapshots of Home ([#255](https://github.com/alderlinux/alder/issues/255), [#550](https://github.com/alderlinux/alder/issues/550)), which protect against a bad reset or update on the same disk and stay a separate feature; and everything under [Cut from v1](#cut-from-v1).

## Observable behaviour

Mockups: not drawn; [#309](https://github.com/alderlinux/alder/issues/309) draws them (`13c` to `13f`, `m2-2b`), and the words here follow the pictures once they exist.

**The Backup page in Settings**, top to bottom:

- **Location.** Choose a drive or a folder with the system's chooser. The page shows its name and free space, and always this sentence: "This copy is not encrypted. Anyone with the drive can read it, unless the drive itself is encrypted." An encrypted (LUKS) drive is unlocked by the desktop as usual and needs nothing from backup.
- **Back up now**, with the status beside it: "Last backup: Today, 08:02. 48,210 files, 31.4 GB." While a run is going: progress in files and bytes, and Cancel.
- **Back up when this drive is connected.** A switch. With it on, plugging the drive in starts a run, and one notification says when the drive can be removed.
- **Left out of the backup.** A list with Add a folder… and a remove button on each row. It starts with: caches (`.cache`, in Home and in each grove's home), the Trash, folders that mark themselves as caches (a `CACHEDIR.TAG` file, which Cargo's `target/` has), `node_modules`, your Flatpak apps' own files (not their data), and Groves' containers and images. The last cannot be removed from the list: they are rebuilt, not restored.
- **Restore from a backup…**

**Restore**, the same dialog in Settings and in Welcome ("Restore from a backup", one more row under "Start here"):

1. Choose the backup: the drive's backups are listed by computer name, date and size.
2. See what will happen before anything is written: how many files will be added, how many are already here, how many are different on this computer, and which groves will be rebuilt. If any file differs, you choose once, for all of them: **Keep the files on this computer**, or **Use the backup's files**, in which case the files here are moved to the Trash first. Neither is preselected and Restore is disabled until you choose.
3. Progress: the files, then each grove (Creating, then Running), with Cancel.
4. The result: what was restored, what was kept, and each grove as running, skipped because a grove of that name already exists, or failed with Groves' own words.

**What is refused, and what failure leaves.**

- A location that cannot hold a faithful copy is refused when it is chosen, with the reason: it cannot keep symbolic links, permissions, or two names that differ only by case (exFAT, NTFS, FAT); it is read-only; it is inside Home. Not enough free space refuses the run before it copies.
- A backup that fails or is cancelled (the drive was removed, it filled up) leaves the previous backup exactly as it was, and the page says so.
- A file that cannot be read is skipped, counted and named in the result; the run goes on.
- Files that change while a run is copying them may be saved mid-change. Home is copied as it is; nothing is stopped.
- A restore never removes a file and never writes over one without the choice above. A grove whose name is taken is skipped, never replaced. A restore that fails or is cancelled leaves what it had already added, and says how far it got; running it again adds the rest.

### Cut from v1

| Cut | Why |
| --- | --- |
| A schedule by time | Needs rules for a drive that is not there and for missed runs. "When the drive is connected" covers the external-drive case, which is the one v1 serves. |
| Older versions and history | One copy of Home as of the last backup. The layout leaves room (see the design); a history needs retention rules and a way to browse it. |
| More than one location | One drive is one sentence to explain. |
| Network and cloud locations as a feature | Any mounted folder that passes the check works; nothing is done about a share that goes away beyond failing cleanly. |
| Encryption by Alder | The drive's encryption is the system's job and already works. The page says plainly that the copy is not encrypted. |
| `btrfs send` | Restores only onto btrfs, and Home is not yet its own subvolume ([#253](https://github.com/alderlinux/alder/issues/253), #255). The natural second engine once it is. |
| Patterns in the left-out list | Folders chosen with the chooser, and a fixed set of named rules. A pattern nobody can read is how files silently go missing from a backup. |
| Leaving out `target/`, `build/` or `dist/` by name | A folder that happens to be called `build` may be someone's work. Cargo's `target/` is left out anyway, by its cache tag. |
| A choice for each file on restore | One choice for all differing files; the files replaced are in the Trash. |
| Installed packages inside a grove (`podman commit`) | Gigabytes per grove; they come back from the image, as after Reset. |
| Reinstalling Flatpak apps | Their data is in Home and is restored; the apps are reinstalled from the store. See question 3. |
| System settings outside Home (Wi-Fi passwords, printers) | They are in `/etc`, which a reinstall replaces; a different feature. |
| Formatting a drive for backups | Disks does it. See question 1. |
| A restore step in first-run setup, before the desk (`m3-2`, [#251](https://github.com/alderlinux/alder/issues/251)) | 1.0. Welcome is where M2 meets a fresh install. |
| Backing up from, or restoring into, anything but your own Home | One user, their Home. |
| Back up… and Restore… in Groves | Moving one grove to another computer is copying its folder and creating a grove of that name; no second mechanism. |

## Claims and acceptance tests

Strength words are those of [verification](../verification.md). Nothing is written; every row is "not run" today.

| Claim | Statement | How |
| --- | --- | --- |
| HB1 `excluded_never_copied` | No step of a backup plan has a source at or under a left-out path; if a folder is left out, so is everything under it; no edit of the list makes container storage included. | Property-tested, with mutants |
| HB2 `restore_never_overwrites_unasked` | A restore plan writes to a path that exists in Home only when it was built with `Choice::UseBackup`, and that step is immediately preceded by moving the same path to the Trash. No restore plan has a removal. `Choice` can only be made from the dialog's answer. | Property-tested, with a mutant; the constructor is compiler-enforced |
| HB3 `last_good_survives` | Cut after any effect of a backup run, the location holds a complete backup whose manifest and tree agree: the earlier one or the new one. | Fault-tested at every effect over an in-memory store; tested on real ext4 and btrfs with the process killed |
| HB4 `round_trip` | Back up, then restore into an empty Home: the same paths, contents, permission bits, link targets and modification times, less what was left out. | Property-tested over generated trees |
| HB5 `each_side_is_read_only_in_its_turn` | A backup run writes nothing under Home. A restore run writes nothing outside Home and the Trash, and nothing to the backup; an entry that would land outside Home refuses the whole plan. | By construction of the command types; property-tested |
| HB6 `unchanged_is_not_copied` | A second run over an unchanged Home copies no file. | Property-tested |
| HB7 `groves_rebuilt_never_replaced` | Rebuild is requested only for a record whose name no grove has; Groves' rebuild plan names no existing grove or `GroveId` and contains no removal and no write into a home (GB1). Groves' P1 to P8 and seven states are unchanged. | Property-tested on both sides |
| HB8 `manifest_round_trips` | Reading what was written gives the same manifest; reading arbitrary bytes never panics; an unknown `format` is refused by number. | Property-tested |

Acceptance, by hand in the dev VM and then on a reference machine: install the image; put files in Home and create a grove with a file in its home; back up to a second disk; change one file and back up again (one file is copied); remove the disk mid-run (the earlier backup is intact); reinstall the image; open Welcome and restore. The files are back, the grove is Running with its file, the files that differed were handled as chosen, and nothing was replaced without being asked.

Assumed, not proved: that `renameat2` with `RENAME_EXCHANGE` is atomic on the location's filesystem, that `fsync` does what it says, and that Podman recreates a container from an image as Groves' Create asks.

## Design and boundaries

```
<location>/Alder Backup/<computer name>/
├─ Home            a link to current/Home: the stable name a person browses
├─ current/        the last complete backup
│  ├─ backup.json  {"format": 1, "created": …, "computer": …, "home": …, "groves": [{name, image, settings}], "exclusions": …, "outcome": …}
│  └─ Home/        Home as it was: ordinary files and folders, opened with any file manager
└─ .incoming/      a run in progress, then the replaced tree; removed at the start of the next run
```

**Layout decision (12 December 2026, accepted by the coordinator on the engine's evidence).** The first sketch had `backup.json` and `Home/` side by side under the computer's folder. Two files cannot change in one step, so a cut between the manifest and the swap left a manifest that did not describe the tree (HB3). The unit that swaps is therefore the whole folder: `current/` holds `backup.json` and `Home/`, `.incoming/` is built beside it and the two are exchanged. What a person opens is `Alder Backup/<computer>/Home`, a link that never moves (`current/Home` is where it points); Settings' copy says "your files are in Alder Backup / <computer> / Home on the drive". `format` 1 is unchanged.


**Incremental, and never half-updated.** A run builds a new tree in `.incoming/`. A file whose size and modification time match the last backup's becomes a hard link to it and costs nothing; anything else is copied (temporary name, sync, rename). When the tree is complete, the new manifest is written into it and `.incoming/` and `current/` change places in one step (`renameat2` with `RENAME_EXCHANGE`); then the old tree is removed. Updating `Home/` in place would be simpler and cannot give HB3: a failed run would leave a mix of two days. The hard links are why the location must be a filesystem that keeps links and permissions, which a faithful copy of a developer's Home needs anyway. The manifest is written last, so its presence means the copy beside it is whole.

**The manifest** lists each grove as Groves reports it: name, image, and Groves' own versioned settings record, which backup carries and never interprets. It is the only invented format, and it is one small JSON file with a `format` number.

| Piece | Ring, tier | What it holds |
| --- | --- | --- |
| `alder-backup` | 1: core, model | The contract ([#568](https://github.com/alderlinux/alder/issues/568)): types, the left-out rules and `excluded`, the manifest, `Choice`, the ports `Backup` and `GroveSource` with their fakes. Then ([#569](https://github.com/alderlinux/alder/issues/569)) the backup and restore plans and the run machine, pure. |
| `alder-backup-client` | 2: edge, adapter | The `Backup` port over the bus (#569). |
| `alder-backupd` | 4: edge, app | The one process that copies; owns `dev.alderlinux.Backup1` and its settings file (#569). Started by the bus on first use, and with the session only while the switch is on. |
| Groves (`groves-kernel`, `groves-core`, `groves-engine`, `groves-client`) | as today | `Groves1.Definitions`, `LeaveOut` and `Rebuild`; `GroveSource` implemented in `groves-client` ([#570](https://github.com/alderlinux/alder/issues/570)). Rebuild is the existing Create with its inputs filled in. |
| `apps/settings` | 1 and 4 | The page and the restore dialog, against `FakeBackup` ([#572](https://github.com/alderlinux/alder/issues/572), `astra-ok`); live in [#574](https://github.com/alderlinux/alder/issues/574). |
| `alder-welcome` | 4 | The row, and the same dialog ([#573](https://github.com/alderlinux/alder/issues/573)). |

**Why a service.** A first backup of Home takes as long as copying Home. It must not die with the Settings window, Settings and Welcome must not both be writing, and "when this drive is connected" needs something listening. One small process answers all three; it is idle or absent otherwise. Only it writes to a backup and only it writes a restore into Home (one writer per job, ring rule R7). Only Groves creates a grove.

**One job, one app** ([principle 8](../../design/v3.md#principles)). Backup knows nothing about containers or where Groves keeps its list: it asks Groves for the records and for the paths to leave out, and asks Groves to rebuild. Groves knows nothing about drives or copying, and has no backup entry in its menus. Settings and Welcome decide nothing; they show the port's values. This adds a row to [shared capabilities](../shared-capabilities.md).

Reused: the filesystem (a backup is files), hard links, the system's folder chooser, the desktop's handling of encrypted drives, the Trash, `alder-fileops`' `Volumes` for "the drive is connected", Groves' Create. Written: one model crate, one small service and its client, a page and a dialog. In the image: `alder-backupd`, its bus service file and user unit under `/usr`; nothing in `/etc` or `/var`.

## Compatibility and reversibility

Nothing shipped is changed: no grove backup was ever built. Existing groves and `groves.json` are unchanged; Groves gains three read-or-create methods. `format: 1` and the folder layout are promises once shipped: later versions read them, and a change of shape is a new number. Because a backup is ordinary files, removing the feature strands nobody: the copy opens in any file manager and is restored by copying it back. Keeping older versions later is a matter of not removing the old tree, so the layout does not have to change for it.

## Alternatives

| Alternative | Why not |
| --- | --- |
| The accepted per-grove archive (`.grove.tar.zst` from Groves) | Superseded by the owner: it backs up a part, by hand, in a second place, and still needs a Home backup beside it. |
| Update `Home/` in place, as `rsync` does by default | Cannot leave the last good backup intact when a run fails (HB3). |
| Run `rsync` | It is not in the plan for the image, its output would have to be parsed for progress and failures, and the claims would be about a program Alder does not test. The copying is a few hundred lines over `std::fs`. |
| An archive or a deduplicating store (tar, restic, borg) | Not browsable, and a format to keep reading forever. Worth it for versions and encryption, both cut. |
| Accept exFAT and NTFS, with links and permissions in a side file | An invented format after all, and a copy that looks whole in a file manager and is not. Refusing with a clear reason is honest; see question 1. |
| `btrfs send` | See the cuts. |
| No service: Settings copies | A backup that stops when a window closes, and no way to run when the drive is connected. |
| Groves' definitions restored as a file, no manifest | Backup would have to know where Groves keeps its state, and Groves would wake up to a list of containers that do not exist. |

## Evidence and rollout

Read in this repository on 2026-12-12: the `Groves` port (`crates/core/groves-core/src/port.rs`) has `list`, `start`, `stop`, `open_terminal` and `watch`, and no way to create a grove, so the two hooks are new; `alder-fileops` has the `Volumes` and `Trash` ports, with the GIO adapter in progress ([#326](https://github.com/alderlinux/alder/issues/326)); Welcome is drawn as a window with a "Start here" list (`m2-2`) and first-run setup as a five-step panel (`m3-2`); Settings' sidebar has no Backup row (`13`). From the superseded RFC's reading of Groves: definitions are in `groves.json`, a grove's home is `~/Groves/<name>`, and Create keeps a home that exists.

Not verified: that Cargo still writes `CACHEDIR.TAG` into `target/` on the toolchain Alder pins; where rootless Podman and user-installed Flatpak apps keep their files on the image as built (the left-out rules name them, the engine issue checks them); `RENAME_EXCHANGE` on every filesystem the check accepts; how long a first backup of a real Home takes, and the cost of a tree of hard links for a million files. The engine issue measures the last two before the page promises anything about time.

Steps, each one pull request:

1. [#309](https://github.com/alderlinux/alder/issues/309): the mockups. Not blocked.
2. [#568](https://github.com/alderlinux/alder/issues/568): the contract and `FakeBackup`. Not blocked.
3. [#569](https://github.com/alderlinux/alder/issues/569): the engine and the service. After #568 and #326.
4. [#570](https://github.com/alderlinux/alder/issues/570): Groves' hooks. After #568 and #345.
5. [#572](https://github.com/alderlinux/alder/issues/572): the Settings page, from fixtures (`astra-ok`). After #309, #568 and #413.
6. [#574](https://github.com/alderlinux/alder/issues/574): the service in the image and the page live. After #572, #569, #570.
7. [#573](https://github.com/alderlinux/alder/issues/573): Welcome's restore. After #190 and the rest.

Done is the acceptance paragraph above, by hand, on an Alder image.

## Unresolved questions

None blocks the work; each has a default that the issues build.

1. **Drives formatted as exFAT or NTFS**, which is how most are sold. Default: refused with the reason, and "format it in Disks". Should Settings offer "Prepare this drive for backups" itself? It is the most likely first-minute dead end, and it erases a drive, so it is the owner's call.
2. **`node_modules` left out by default.** Default: yes, as a visible, removable row; it is rebuilt by one command and is often most of a project's size. Name-only rules for `target/`, `build/` and `dist/` are refused (see the cuts).
3. **Flatpak apps after a restore.** Default: not reinstalled; their data comes back. Should the manifest list them so Welcome can offer to reinstall them?
4. **A restore that meets differing files on a fresh install.** Default: the one question, every time. Should a Home that has never been used (only the files a new account is given) skip the question and take the backup's?
5. **Which milestone.** The engine and the hooks are queued in `Apps: Foundation` and `Apps: Groves`, the page in `Apps: Settings`, Welcome's step in M2. Whether Home backup is owed for M2's exit or may slip to 1.0 is not decided.
6. **One previous copy.** Keeping the tree a run replaces until the next run would cost only the changed files and would protect against backing up a mistake. Default: not kept; it is the first step towards "versions", which is cut.

## Decision log

2026-12-12: The owner replaced the grove-backup design. Decided by the owner: backup targets Home, not individual groves; a grove's home is a folder in Home; after losing an install you reinstall, point Alder at the backup, and Home comes back and every grove is rebuilt from its image; it is configured in Alder Settings, kept simple, with folders that can be left out; the engine is a shared crate, the page is Settings', restore is also in Welcome, and Groves provides the list and the rebuild without owning backup. The owner invited pushback on anything that adds complexity for little value. Status is `accepted` on that direction, and this RFC supersedes [2026-12-11-grove-backup](2026-12-11-grove-backup.md).

2026-12-12: The drafter's choices within it, open to the owner's correction: a plain copy with a manifest rather than an archive; a new tree of hard links swapped in, rather than updating in place, so a failed run cannot damage the last backup; locations that cannot keep links and permissions are refused rather than papered over; "when the drive is connected" is in, a schedule by time is out; a small service does the copying; one choice for all differing files on restore, with the replaced files in the Trash; no backup entry in Groves; no patterns and no name-only rules except `node_modules`.

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md).

2027-01-01: That RFC was withdrawn. This one is superseded by [The settled direction](2027-01-01-settled-direction.md) instead: the copying engine is cut and rustic takes its place. The Backup page in Settings and the restore steps in Welcome stay Alder's, and the owner's direction of 12 December stands: backup targets Home, and groves are rebuilt on restore.
