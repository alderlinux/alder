---
rfc: "2026-12-12-alder-files"
title: "Alder Files: calm, and it knows what a developer's folders are"
status: accepted
implementation: partial
authors: [Claude]
created: 2026-12-12
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/298
milestone: "Parked"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Alder Files: calm, and it knows what a developer's folders are

**Frozen on 1 January 2027** by [The settled direction](2027-01-01-settled-direction.md). Alder Files stays in the tree and is not in the image; Nautilus under Alder's theme is the file manager for the first native install ([#1575](https://github.com/alderlinux/alder/issues/1575)). This RFC stays accepted as the design Files is held to if it returns, which the owner decides after M1 ([#298](https://github.com/alderlinux/alder/issues/298)). No work on it is scheduled.

**Accepted.** The owner approved this RFC in advance on 12 December 2026 and asked for the work to start; each open question below was settled on the drafter's recommendation, as the [decision log](#decision-log) records. Tracking issue: [#298](https://github.com/alderlinux/alder/issues/298); this RFC's own issue is [#395](https://github.com/alderlinux/alder/issues/395). The scaffold is on `main` ([#396](https://github.com/alderlinux/alder/issues/396)) and the file-operations crates under it are built; Files itself does not browse a folder yet, and nothing here has been seen in a session.

This RFC is written from the milestone's issues, the mockups `15` to `15z` and `18` to `18h`, and `design/v3.md`. It does not redesign them. Where it adds something an issue does not say, it names the issue that carries it.

## Summary and motivation

Alder Files (`dev.alderlinux.Files`) is the desk's file manager, in GTK 4 and libadwaita. It is as quiet as GNOME Files: one sidebar, a path bar, grid or list, a details pane only when asked for. What makes it Alder's:

- **Groves are places.** Each grove's home is a real folder, `~/Groves/<name>`, in the sidebar with its monogram and state.
- **A git checkout says so**: branch, changes per file, ignored output greyed, and one row to open it in Terminal, VS Code or a grove.
- **Copying never stops to ask.** A conflict is asked in the popover while the rest of the copy goes on, and identical files are recognised by content and skipped.

This RFC decides what an issue alone cannot:

1. The index type-to-search queries, how git status is read, and how thumbnails are made, which [#395](https://github.com/alderlinux/alder/issues/395) asks it to settle.
2. The claims: F1 to F10 as final, three more for archives, and Files' own.
3. The interfaces Files owns: bus names, its configuration area, its state, what it may start.
4. The **replacement test** against GNOME Files, including Compress and Extract ([#453](https://github.com/alderlinux/alder/issues/453)) and Share this folder ([#584](https://github.com/alderlinux/alder/issues/584)).

**Outside this RFC:** the file-operations kernel and machine, which exist and are the architecture RFC's; the file chooser in other people's apps, which stays the portal's and is not Files; rendering Markdown, which is Editor's (owner, 12 December 2026 on [#444](https://github.com/alderlinux/alder/issues/444)).

## Observable behaviour

Each line names the mockup and the issue that builds it. A line with no issue is drawn, approved and not yet filed ([#769](https://github.com/alderlinux/alder/issues/769)).

- **Browsing** (`15-files-home`, `15b`; [#397](https://github.com/alderlinux/alder/issues/397) to [#400](https://github.com/alderlinux/alder/issues/400)): the sidebar of places, back and forward, the path field, grid or list, tabs ([#405](https://github.com/alderlinux/alder/issues/405)), a folder that updates as it changes, files that open in their default app.
- **Groves** (`15-files-home`, `15c`; [#401](https://github.com/alderlinux/alder/issues/401), [#406](https://github.com/alderlinux/alder/issues/406), [#440](https://github.com/alderlinux/alder/issues/440)): the sidebar's Groves section follows Groves; a path inside one carries its chip ("rust › src"); a grove's home shows its state and its doors. With Groves not answering the section is absent and nothing errors.
- **Copy, move, rename, Trash** (`15d`; [#402](https://github.com/alderlinux/alder/issues/402)): progress in the header ring; a conflict asked in the popover with Skip, Replace or Keep both, and "do the same for the rest"; identical files skipped; Undo from a toast, which refuses rather than guesses when the world changed.
- **Compress and Extract** (`18` to `18h`; [#453](https://github.com/alderlinux/alder/issues/453) on [#738](https://github.com/alderlinux/alder/issues/738)): from the menu, as jobs in the same ring, with the same conflict question. A cancelled job leaves nothing half-written; an entry that would land outside the destination is refused; a damaged archive and one that needs a password say so.
- **Share this folder** (`15v` to `15z`; [#584](https://github.com/alderlinux/alder/issues/584)): one sheet, a name, who may open it, the address in both forms; Stop sharing; "Shared by you" under Network. A folder inside a grove cannot be shared, and the sheet says why.
- **A git checkout** (`15b`; [#404](https://github.com/alderlinux/alder/issues/404)): the project row, a badge per changed file, ignored output greyed. Files reads; it never stages, commits or runs anything the repository names.
- **Thumbnails and Continue** (`15-files-home`; [#403](https://github.com/alderlinux/alder/issues/403)).
- **Search and the palette** (`15e`, `15f`; [#407](https://github.com/alderlinux/alder/issues/407) on [#768](https://github.com/alderlinux/alder/issues/768), [#408](https://github.com/alderlinux/alder/issues/408)): names and contents under the current folder as you type, and a line that says what was not searched.
- **The details pane** ([#405](https://github.com/alderlinux/alder/issues/405)): details and a plain preview, with "Open in Editor". `15b` draws a rendered README; it is not built, by the owner's decision.
- **Handing off**: "Open in Terminal", "Open in VS Code", "Open in Editor", "Open in Groves" are `alder-apps`' offers. Other apps reach Files through its door and `org.freedesktop.FileManager1` ([#478](https://github.com/alderlinux/alder/issues/478)).
- **Drawn, with no issue yet**: the Trash (`15k`), Properties (`15g`), Open with (`15u`), drag and drop between apps (`15i`), the empty folder and New folder (`15q`), the network (`15n` to `15p`), a phone (`15r`, `15s`), batch rename (`15h`), an archive as a folder (`15j`), Recents (`15l`), Starred (`15m`), the narrow layout (`15t`).

Before: the image has no file manager (owner, 12 December 2026: no stand-ins), and a person reaches files through an app's Open dialog. After: Files, pinned first in the taskbar.

### What Files is not

One job, one app (`design/v3.md`, principle 8). Files browses and moves files. It does not edit or render a document (Editor), run a shell (Terminal), start, stop or change a grove beyond `Start` through the port (Groves), write to a git repository, or hold a desk setting: the computer's name on the Share sheet is shown, and changed in Settings.

## Claims and acceptance tests

Claims come before the design. Three groups.

### F: file operations (final)

F1 to F10 were provisional in the [architecture RFC](2026-12-11-monorepo-and-app-architecture.md), to be finalised by the first app that needs them. **They are final as `docs/verification.md` records them today**, with the two refinements made while they were built: F2 also says no new name lands on a taken one, and F8 says a refused undo changes nothing. The kernel is `alder_fileops_kernel::{plan, step}`; F8 and F9 are `alder-fileops`' journal and save protocol. F9 is Editor's to use; Files does not save documents.

Their strength today is property-tested (F9 fault-tested). The target stays "proved" for F1 to F7 and F10, when the proof toolchain exists ([#78](https://github.com/alderlinux/alder/issues/78)). Files does not ship on a promise of proof: the replacement test below is run against the property-tested kernel.

Archives add three, owned by the job kinds of [#738](https://github.com/alderlinux/alder/issues/738):

| Claim | Statement | How |
| --- | --- | --- |
| F11 `extract_is_confined` | No step of an extract plan writes outside the destination folder: an entry whose path is absolute, contains `..`, or passes through a link that leaves the destination is refused with a typed reason, and the rest of the archive is still extracted. | Property-tested over generated archive listings; the adapter tested with crafted archives |
| F12 `archive_is_whole_or_absent` | Cut or cancelled after any effect, a compress job leaves no file under the archive's final name unless it is complete, and an extract job leaves no entry half-written under its final name. | Fault-tested on `MemFs`, cut after every effect |
| F13 `archive_undo_is_only_its_own` | Undoing a compress removes the archive it made and nothing else. Undoing an extract removes only entries that job created, and only while their stamp is the one it wrote; an entry it replaced under a `ReplacePermit` is not brought back and the toast says so. | Property-tested |

F2 holds for archives unchanged: an entry that already exists is a conflict, asked in the same dialog.

### FL: Files' own model (`alder-files-model`)

A sans-IO machine, `step(state, event) -> (state, command)` with `view()`. None is proved; `docs/verification.md` lists each as "Not written" until its test carries the ID.

| Claim | Statement | How |
| --- | --- | --- |
| FL1 `history_round_trips` | In every tab, Back then Forward returns to the same place, and a tab's history is its own. | Property-tested (#397, #405) |
| FL2 `selection_is_listed` | The selection names only entries of the current listing; when a listing changes, entries that went away leave the selection and nothing else enters it. No command is built from an entry that is not listed. | Property-tested (#397) |
| FL3 `sort_is_total` | For each sort the order is total and a function of the listing: the same entries give the same order however they arrived. The default is name, folders first, case-insensitive. | Property-tested (#397) |
| FL4 `places_follow_groves` | The sidebar's Groves section is exactly the port's list, in its order; with Groves unavailable it is absent and every other place is unchanged. | Property-tested against the scripted fake (#401) |
| FL5 `destroying_needs_the_dialog` | A job request carries a `ReplacePermit` or a `DeletePermit` only as the answer to the dialog's question for that entry. Delete goes to the Trash; where there is none the model asks. | Property-tested on the model; that only the dialogs' handlers construct a permit is the script's guarantee of [#740](https://github.com/alderlinux/alder/issues/740), not a type's |
| FL6 `git_is_read_only` | Reading a checkout's status runs no program the repository names (no hook, filter, `fsmonitor` or external diff) and writes nothing under it. | Tested with a repository whose configuration names each; assumed of the library beyond what the test plants |
| FL7 `share_is_what_was_asked` | A share command is produced only for a valid, unused name and a folder that is not inside a grove; the access level maps to exactly one ACL, given as a SID; a folder's permissions are changed only after the sheet's question was answered yes. | Property-tested against the `Sharing` fake (#584) |
| FL8 `search_says_what_it_missed` | The hits together with the places reported as not covered account for every folder under the query's root. | Property-tested on the fake (#768) |
| FL9 `recents_leave_out` | Nothing in the Trash, under a hidden folder or in a temporary folder is noted as recent or shown in Continue or Recents, and nothing older than the configured days is shown. | Property-tested |

Relied on and not restated: KB1 to KB3, OP1 to OP4, P9 and P3b, CF1 to CF4, Q1 to Q9.

Assumed, not proved: that GIO and gvfs do what they say; that `rename` is atomic on the filesystems Alder supports; that the index returns what it indexed; that `net usershare` writes what it reports.

### Acceptance tests

In the development VM, on an image built from `main`, with a second disk as a USB stick and two groves.

1. Copy a folder of 200 photos from the stick to Pictures where three names exist, two identical. The ring shows progress; the two are skipped with no question; one question is asked in the popover while the rest copies; Keep both gives a new name. Undo removes what was copied and nothing else.
2. Pull the stick during a copy. The job fails with a sentence, the destination holds only whole files, and no source file was removed.
3. Move a folder into itself by drag: refused, with the reason (F6).
4. Extract an archive holding `../outside` and an absolute path into a folder. Both entries are refused by name, the rest is extracted, and nothing exists outside the folder (F11). Cancel a compress half-way: no archive under its name (F12).
5. Share Pictures, read it back with `smbclient -N -L //localhost`, stop sharing, and see `smb.service` stop. Try to share a folder in `~/Groves/rust`: refused, with the sentence of `15z`.
6. Open a checkout whose `.git/config` names an `fsmonitor` program that creates a file. Files shows the branch and the badges; the file is never created (FL6).
7. Stop Groves' service: the Groves section goes, everything else stays, no error. Start it: the section returns with no restart of Files.
8. Search a word that is in a file in Documents and in a file in `~/Groves/rust`. Both are found, the second with its chip, and the line under the results says the grove was searched by walking.
9. Boot the previous image (A → B → A, [#252](https://github.com/alderlinux/alder/issues/252)). Files on the older image starts with the newer image's file and state, and shows no error.

## Design and boundaries

### Crates

| Crate | Ring, tier, layer | Holds |
| --- | --- | --- |
| `alder-files-model` (`apps/files/model`) | 1, core, model | The browser's state per tab; sorting; selection; the sidebar; the status line; job requests and their answers; the Share sheet's machine; ports of Files' own with fakes: `Thumbnails`, `GitStatus`, `Sharing`; the configuration area `apps/files`; the door as an event; fixtures. Depends on `alder-view`, `alder-command`, `alder-config`, `alder-apps`, `alder-fileops`, `groves-core`, `alder-domain`. |
| `alder-files` (`apps/files/app`) | 4, edge, app | The `AdwApplication`, the window from `alder-ui`, `GtkGridView` and `GtkColumnView` over the model's listing, and the wiring: `alder-fileops-gio`, `alder-search`, `groves-client` ([#440](https://github.com/alderlinux/alder/issues/440)), `alder-config-gio`, `alder-apps-gio`, `alder-log`; the real sides of the three ports. |

Shared crates Files leans on, all the architecture RFC's: `alder-fileops-kernel`, `alder-fileops` (the job machine, the journal, `Tree`, `Trash`, `Volumes`, `Watch`, `Recents`, and `Search` with [#768](https://github.com/alderlinux/alder/issues/768)), `alder-fileops-gio`. One shared crate is new, `alder-search` (ring 2), created by #768. The archive job kinds and their adapter are #738's. Files hosts the job machine: file operations are a library, and Files stays alive while a job runs after its last window closes.

The three ports stay in Files' model because Files is their only user ([shared capabilities](../shared-capabilities.md), "Checked, and not a stack"). A second user moves the port to a shared crate.

### Search: the index

**LocalSearch** (GNOME's indexer, with TinySPARQL) for the places it indexes, and **a walk** for the places it does not. Both packages are in the image already, for the GNOME apps that need them.

- The index is asked over the session bus. Files never starts, stops or configures it, and never keeps an index of its own.
- LocalSearch does not cover everything. **Corrected by #768** (evidence: `docs/evidence/apps/files/search-localsearch.md`): the image's default is `index-recursive-directories = ['$HOME']`, so all of Home, `~/Groves` included, is indexed unless the person changed it; removable drives, network places, phones and any folder holding a `.git` or `.nomedia` are not. The adapter never trusts the index inside a grove's home and walks it. For a folder it does not cover, the adapter walks: names first, then the contents of text files under a size bound, honouring `.gitignore`, off the main thread, cancelled by the next keystroke.
- Every answer ends with the places not covered and why, and the view shows that line (`15e`, FL8). With the indexer absent, everything is walked and the line says so.
- Ranking is `alder-command`'s one function, in the model. The adapter returns candidates.

Checked by #768, in the image's own LocalSearch 3.12 on a private bus (not on the dev VM): the bus name is `org.freedesktop.LocalSearch3`, names and full text are `CONSTRUCT` queries answered as JSON-LD through `Serialize`, and the folders it indexes are read from the miner's settings. Not seen: content hits (the extractor was not running in the container).

### Git: the library

**`gix`**, the pure-Rust implementation, behind `GitStatus`, in `alder-files` only, with no network feature enabled.

- libgit2 (the `git2` crate) is a C library built or linked into the image, with an optional OpenSSL path that `deny.toml` bans; `gix` is Rust, which is the project's preference for what it writes, and brings no C.
- Files needs to read only: the branch, ahead and behind, a state per path, and which paths are ignored. It asks for nothing else, so the library's write side is unused.
- Status is computed off the main thread and refreshed from the folder's `Watch` events, as #404 says. A checkout too large to finish within a bound shows the branch and no badges: absent, not wrong.
- There is no fallback to the `git` command. The host has none, and Files may not start it (below).
- FL6 is the security rule: a folder a person merely looks at must not get to run code. The pull request for #404 states which of `gix`'s options make that so and shows the test.

Not verified here: that `gix`'s status covers every state `15b` draws, and its licence and advisories; the `deny.toml` review in #404 is that check. From memory, `gix` is MIT or Apache-2.0.

### Thumbnails

The freedesktop thumbnail specification, as the [tracking issue](https://github.com/alderlinux/alder/issues/298) proposed, and the same cache every other app uses (`~/.cache/thumbnails`), so a thumbnail made by Files is there for an Open dialog and the reverse.

- Files reads the cache first. A missing thumbnail is made by the **installed thumbnailer** for that type (the `.thumbnailer` entries under `/usr/share/thumbnailers`), so Files writes no decoder and adds no image library.
- A thumbnailer runs **in a sandbox**: no network, the one file read-only, a private temporary folder, a time limit. A file that crashes a decoder costs one thumbnail.
- A bounded pool, cancelled when its tile scrolls away; a failure is recorded in the cache's `fail` folder as the specification says, so it is not retried on every visit.
- By default only for files on this computer and its drives, under 50 MB. Not on a network place or a phone unless the person turns it on.

Not verified: which thumbnailers the image carries (PDF and video in particular) and that `bwrap` is present; #403 states what it found.

### What Files may start

`alder-files` joins `[spawn]` in `rings.toml`, in the pull requests that first need it, for exactly two things: **thumbnailers, in the sandbox** (#403), and **`net usershare`** (#584), with fixed argument vectors and never a shell string. Everything else it wants run goes through the `Launcher` port (`alder-apps-gio`).

### What Files owns

| Thing | Shape |
| --- | --- |
| Bus names | `dev.alderlinux.Files` (application id; single-instance, D-Bus activatable) and `org.freedesktop.FileManager1`, both owned by `alder-files` in `rings.toml` `[bus]` (#478, [#741](https://github.com/alderlinux/alder/issues/741)). |
| Command line | The door: `--show PATH…` or `--folder PATH`, parsed by `alder_apps::door` and nothing else; a bare path opens that folder (#478). `--scheme`, and `--fixture` behind the `fixture` feature. |
| Default handler | `inode/directory`, set in the image (#410). |
| Command table | Generated to `/usr/share/alder/commands/dev.alderlinux.Files.json` (#408). |
| Configuration | The area `apps/files`: `~/.config/alder/apps/files.toml`, below. |
| State | `~/.local/state/alder/files/state.toml`, below. |
| Other people's stores it reads and writes | The freedesktop Trash; the thumbnail cache; the desktop's recent-files list, through `Recents`; GTK's bookmarks file, so the sidebar's bookmarks are the ones an Open dialog shows; Samba's usershares, through `net`. |

Files does **not** own the file chooser. "Open" and "Save" in other people's apps are the portal's.

### Configuration

Where the issue template says "GSettings schema", the answer is this file: an `alder_config::Schema` declared in the model, read through `ConfigStore`, followed live, with its commented default generated into `/usr/share/alder/defaults/apps/files.toml` ([configuration RFC](2026-12-12-config-in-dotfiles.md)). The issue that first stores a preference declares the area.

```toml
# ~/.config/alder/apps/files.toml

[view]
mode = "grid"                 # "grid" or "list", for a folder with no remembered view
sort = "name"                 # "name", "modified", "size" or "type"
folders-first = true
hidden = false                # show files whose name starts with a dot

[open]
click = "double"              # "double" or "single"

[thumbnails]
show = "local"                # "local": this computer and its drives; "always"; "never"
max-size = 50                 # megabytes

[search]
contents = true               # search inside files as well as names

[git]
show = true                   # the project row, badges and greyed ignored files

[recents]
keep = 30                     # days shown in Continue and Recents; 0 turns them off

[starred]
items = []                    # paths; a star outlives its file
```

Not keys: whether Delete asks before deleting for good (it always does, F7); the default app for a type (the desktop's `mimeapps.list`, through `alder-apps`); the computer's name; anything about a grove.

### State

`~/.local/state/alder/files/state.toml`: the last window's size, whether the sidebar and the details pane are shown, and the view remembered for a folder, bounded to the most recent few hundred folders. A persisted shape, declared when `tauten-persisted.lock` exists. An older Files after a rollback ignores keys it does not know, and a file that does not parse is treated as empty. The undo journal is memory only: Undo is offered while Files runs and never after a restart, because the world it would have to check has had longer to change.

### Recents

`docs/shared-capabilities.md` leaves two rules to this RFC. **How long:** thirty days, as `15l` draws, from the key `recents.keep`. **What is never recorded:** anything in the Trash, anything under a hidden folder (`~/.ssh`, `~/.config`), and anything in a temporary folder. The list itself is the desktop's, which other apps also write, so the rule has two halves (FL9): Alder's apps never note such a file, and Files never shows one whoever noted it. "Clear recents" clears the desktop's list.

### Sharing

As #584 has it. The RFC adds only the rule that makes it safe to state as a claim (FL7): a folder inside a grove is never shared, because a grove's files belong to a container's user mapping and a guest share would expose them under the wrong owner; and Files changes a folder's permissions only when the sheet asked and the person said yes.

### In the image

Under `/usr` only: `/usr/bin/alder-files`, the desktop entry, icon, D-Bus service file, command table and default configuration. Nothing in `/etc` or `/var`. The Samba server, `wsdd` and `alder-sharing.path` are the image's already.

### Logging

`alder_log::init` first in `main`. Files logs a job's kind, counts and failure, and never a file's contents; paths are logged only at `debug`.

## Compatibility and reversibility

- **An installed machine** gains a file manager where there was none. Bookmarks, recents, the Trash and thumbnails are the desktop's shared stores, so anything already there appears, and anything Files adds is seen by other apps.
- **A person coming from GNOME Files** keeps their bookmarks and Trash. Their starred files do not carry over: GNOME Files keeps stars in the indexer's database, and Alder keeps them in a text file.
- **An existing grove** is a folder like any other.
- **Rollback.** The older image reads the newer file and state tolerantly (CF4 and the rule under State); the drill carries Files' state (#410).
- **Undoing the decision.** Everything Files-specific is in `apps/files/`; the file-operations crates are shared and stay. Shipping GNOME Files instead is one package and one handler in the image, and loses groves as places, the conflict popover and the shared claims.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Keep GNOME Files, themed | Mature, and it cannot know a grove, cannot use Alder's kernel for conflicts, and structural theming of other people's apps is something Alder does not do. The owner decided on 11 December 2026. |
| An index of Files' own | A second indexer on the desk reading the same folders, with its own battery cost. LocalSearch is there and maintained; where it does not reach, a walk is honest about it. |
| Only walk, no index | Simple and always current, and too slow for contents across Documents. Kept as the fallback. |
| libgit2 | Complete and battle-tested, and a C dependency with a banned TLS path to keep switched off. Chosen against on the project's stated preference; if `gix` cannot show what `15b` draws, this is the alternative and the port does not change. |
| Run `git status` | No `git` on the host, and it would run the repository's configuration. |
| Decode thumbnails in process | Faster for images, and a hostile file then runs in the file manager. |
| File operations as a service | The architecture RFC's question 4, decided: a library, until a second app needs queued jobs. |
| Ship as soon as M1 browses | A file manager that cannot be trusted to copy is worse than none. The test below is the bar. |

What would change the choice: a second app that queues file jobs; LocalSearch leaving the image; a measured thumbnail cost the sandbox makes unacceptable on reference hardware.

## Evidence and rollout

**Checked, on 12 December 2026.**

- Read: the milestone's issues (#396 to #410, #440, #453, #478, #584, #737, #738), #298, #444; `design/v3.md` and `design/parity.md`'s rows for `15` to `18h`; `docs/verification.md` (F1 to F10 as recorded); `docs/shared-capabilities.md`; `alder_apps::door`; `rings.toml`; `image/Containerfile`'s package comments, `image/README.md` ("Sharing a folder from Files") and `image/check-apps.sh`, which fails an image that contains Nautilus.
- Not run: Files, any search, any thumbnailer, `net usershare`, the VM. Not verified: everything marked so above (LocalSearch's interface and coverage, `gix`'s status and licence, the thumbnailers and `bwrap` in the image), and GNOME Files' behaviour in the test's rows, which is from use and is observed when the test is run.

**Rollout**, in the milestone's order, each step one issue and one pull request.

1. M1: the model (#397, after the answer to #737 below), the window (#398), real folders (#399), the list (#400), groves (#401, #440).
2. M2: file operations (#402), thumbnails (#403), git (#404), tabs and details (#405), a grove's home (#406), search (#768, then #407), the palette (#408), the door (#478).
3. Archives (#738, then #453) and sharing (#584).
4. The surfaces with no issue (#769).
5. **Ship** (#410) when the replacement test passes.

### The replacement test

Files succeeds GNOME Files. GNOME Files is not in the image (owner, 12 December 2026: no stand-ins, and `image/check-apps.sh` fails an image that has it), so there is no moment when one leaves and the other arrives: Files enters the release image when every row passes, and until then the image has no file manager. For the comparison, GNOME Files is installed in the development VM for the run and removed afterwards.

Every row is run in the development VM on an image built from `main`; rows 9 to 11 and 15 are also run on a reference machine with real hardware, because a VM has no phone and no second computer. Results are recorded in `docs/evidence/apps/files/replacement.md`. "As well" means the same result in no more steps than GNOME Files.

| # | A person wants to | Passes when |
| --- | --- | --- |
| 1 | Find a file by looking | Home, a folder of 10,000 entries and a folder of 1,000 photos open and scroll without a stall a person would notice (measured, and recorded against the polish programme's budget); grid and list; sort by name, date, size and type; hidden files on request. |
| 2 | Find a file by typing | Typing in a folder finds a file by name at once, and by a word inside it where the index or the walk reaches; the line under the results says what was not searched (acceptance test 8). |
| 3 | Open a file | Double-click and Enter open it in its default app; a file with no app says so and offers Open with. |
| 4 | Open it with something else | Open with lists the apps for the type, the default marked, and "always use this" changes the default for every app on the desk. |
| 5 | Make, rename and remove things | New folder; rename with F2, refusing a taken or illegal name in words; Delete to the Trash with Undo; Shift+Delete asks first. |
| 6 | Copy and move | Copy, cut and paste, and drag, within a window, between two windows, and to and from another app (a file dropped into a Chrome upload and into an Alder Editor window; a picture dragged out of a browser). Conflicts as acceptance test 1; a failure as acceptance test 2. Copying 5 GB to a USB stick finishes in a time within 10% of GNOME Files' on the same stick, and the time left does not jump. |
| 7 | Get something back | The Trash lists what was removed and from where; Restore puts it back, asking if the place is taken; Empty Trash asks, then empties. A drive's own Trash is found when the drive is in. |
| 8 | See pictures before opening them | Thumbnails for images, PDFs and videos, as many types as GNOME Files shows on the same image; a file that breaks a thumbnailer costs one thumbnail and nothing else. |
| 9 | Use a USB stick or disk | It appears in the sidebar when plugged in, with its free space; Eject says when it is safe to remove and refuses, in words, while a copy is writing to it; a FAT stick refuses a file over 4 GB and a name it cannot hold before the copy starts. |
| 10 | Reach another computer | Connect to server opens an SMB and an SFTP place by address, asks for a password once and offers to remember it; a server that does not answer says what was tried (`15o`); a connection lost keeps the listing, dimmed (`15p`). |
| 11 | Get photos off a phone | An Android phone over MTP and an iPhone: locked, Files says what to do on the phone and opens it by itself once unlocked; Copy to Pictures copies; nothing is written to the phone. |
| 12 | See and change what a file is | Properties shows type, size, place and dates, and the three permission rows; changing a permission a person may change works, and one they may not says why. |
| 13 | Compress and extract | Compress a selection to zip, tar.gz and tar.zst; Extract here and Extract to… for the same three. Each archive made by Files opens in GNOME's archive tool and with `unzip` or `tar`, and each made by those extracts in Files. Progress, Cancel and Undo as #453; acceptance test 4; an archive that needs a password and one that is damaged say so (`18g`, `18h`). |
| 14 | Share a folder | Share… from a folder's menu; another computer on the network opens the address and sees the files; "Can view and change" lets it write after Files asked about the folder's permissions; Stop sharing ends it and nothing is left listening (acceptance test 5). GNOME Files has no such sheet: this row is Alder's own bar. |
| 15 | Be the desk's file manager | Folders open in Files from the launcher, from "Show in Files" in Alder's apps, and from other people's apps through `org.freedesktop.FileManager1` (a browser's "Show in folder" selects the download). A second launch uses the running Files. |
| 16 | Keep their places | Bookmarks added in Files appear in an app's Open dialog and the reverse; the well-known folders are in the sidebar; a removed bookmark stays removed. |
| 17 | See their groves | The thing GNOME Files cannot do: each grove is a place with its state, a path inside one shows its chip, and "Open in Terminal" from a folder in a grove opens a tab in that grove (acceptance test 7). |
| 18 | Leave it running | A copy goes on after the window is closed and its result arrives as a notification; Files uses no processor while idle, and its memory after an hour of use is no more than GNOME Files' doing the same things. |
| 19 | Use it without a mouse, and with a screen reader | Every action in rows 1 to 17 has a keyboard path and is in the palette's table (KB2); every tile, row and button has an accessible name; a conflict's question is announced. |
| 20 | Survive an update and a rollback | A → B → A with Files' file and state written under B (acceptance test 9). |

Not in the test, on purpose. Beyond what GNOME Files does, and each ships when done: the git row and badges (#404), the Continue row, tabs' details pane, the palette's window (#408). In GNOME Files and left out, because they are not what people open a file manager for every week, though each is drawn and owed: batch rename (`15h`), Starred (`15m`), the Recents page (`15l`), an archive opened as a folder (`15j`), the narrow layout (`15t`). And not Files' at all: the Open and Save dialogs, burning discs, scripts and extensions.

Rows 4, 5 (New folder), 6 (between apps), 7, 9, 10, 11 and 12 need surfaces that have no issue yet; #769 files them, and #410 is blocked by each.

## Unresolved questions

None remain. Each had a recommendation, and each was accepted on 12 December 2026 (see the decision log). They are kept as the record of what was open.

1. **Which index does type-to-search query?** *Decided: LocalSearch for what it indexes and a walk for the rest, behind one `Search` port in `alder-fileops` and one adapter, `alder-search` (#768); every answer says what it did not cover. #407 becomes the view.*
2. **How is git status read?** *Decided: `gix`, read-only, no network feature, behind Files' own port; no call to `git`; FL6 is a condition of merging #404. If `gix` cannot show what `15b` draws, the fallback is libgit2 behind the same port, and that is a change to this RFC.*
3. **How are thumbnails made?** *Decided: the freedesktop cache and the installed thumbnailers, each run in a sandbox, in a bounded pool; local files under 50 MB by default.*
4. **Are F1 to F10 final?** *Decided: yes, as `docs/verification.md` records them; property-tested is the strength Files ships on, and proof stays the target. F11 to F13 are added for archives and are #738's.*
5. **The schema.** *Decided: the area `apps/files` with the keys above. Bookmarks stay GTK's file so Open dialogs agree; stars are a key; views per folder are state.*
6. **The order of Home in `15-files-home`** ([#737](https://github.com/alderlinux/alder/issues/737)). The image draws Documents first and says "Name, folders first". *Decided: the sort the image names is the rule (FL3). The fixture `home` is in that order, the comparison with the mockup lists the difference, and the design owner redraws the grid in sorted order. No fixture-only exception.*
7. **What does the replacement test contain, and does Files ship before it passes?** *Decided: the twenty rows above; no. Rows 13 and 14 make Compress, Extract and Share part of the bar. #410 is blocked by every issue a row needs.*
8. **How long are recents kept, and what is never recorded?** *Decided: thirty days; nothing in the Trash, under a hidden folder or in a temporary folder.*
9. **Is Undo kept across a restart?** *Decided: no. The journal is memory only.*
10. **May a folder in a grove be shared?** *Decided: no, as `15z` already draws.*
11. **What may Files start?** *Decided: thumbnailers in a sandbox and `net usershare`, under `[spawn]`; nothing else.*
12. **Do a person's GNOME Files stars carry over?** *Decided: no. Nobody has an Alder machine with stars to lose, and reading the indexer's database for them is work with no user.*

## Decision log

2026-12-11: Owner (direction): Alder owns its file manager, so the design language is enforced everywhere; "file system operations behave the same" across apps, from one shared crate. The M1 skeleton does not wait for this RFC; shipping in the image does.

2026-12-12: Owner: no stand-in apps in the image, so GNOME Files is not shipped while Files is built. Files compresses and extracts, for convenience (#453). Files shares a folder through Samba usershares, with the designs of #583 approved (#584). Files does not render Markdown: a plain preview and "Open in Editor" (#444). A label names the job, never the product: "Open in Terminal", not a product's name.

2026-12-12: Owner: one dark theme, warm charcoal; configuration is plain text in `~/.config/alder` through `alder-config`; names are `dev.alderlinux.*`; logging is `tracing` to the journal; only the crates under `[spawn]` start a process; only Groves talks to Podman; shared crates are built by Alder's own agents, contract first.

2026-12-12: Owner, in the [architecture RFC](2026-12-11-monorepo-and-app-architecture.md) as accepted: file operations are a library hosted by the app that starts the job; each app's RFC carries a written replacement test.

2026-12-12: Owner: approved this RFC in advance and asked for work on it to start, as relayed by the coordinating agent to the drafter. Status is `accepted` on that basis. The twelve questions above each carried the drafter's recommendation; the owner accepted each on 2026-12-12 on the coordinator's recommendation, without reading them one by one. Four are listed in the drafter's report so that they can be reversed: 2 (`gix`), 6 (the mockup of Home is redrawn, not the sort changed), 7 (Files does not ship until twenty rows pass, eight of which need issues that are not filed yet) and 9 (Undo does not survive a restart).

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md), which proposed deleting Files.

2027-01-01: Owner: Files is frozen, not deleted. The supersession is undone by [The settled direction](2027-01-01-settled-direction.md); this RFC is accepted again and its implementation stops where it is. The replacement test in this text is not being pursued; it is revisited after M1.
