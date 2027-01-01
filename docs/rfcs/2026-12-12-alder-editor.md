---
rfc: "2026-12-12-alder-editor"
title: "Alder Editor: the everyday editor, where no edit is lost"
status: superseded
implementation: partial
authors: [Claude]
created: 2026-12-12
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/296
milestone: "Apps: Editor"
supersedes: []
superseded_by: ["2027-01-01-settled-direction"]
blocked_on: []
---

# RFC: Alder Editor: the everyday editor, where no edit is lost

**Superseded on 1 January 2027** by [The settled direction](2027-01-01-settled-direction.md). Alder Editor is cut and GNOME Text Editor takes its place, with the style scheme Alder generates ([#1571](https://github.com/alderlinux/alder/issues/1571)). The code is parked, not deleted: it moves with its history, mockups and parity points to a separate repository, and is looked at again after the first native install. The text below is the design it is held to if it returns; `implementation` stays `partial` until that issue moves the code.

**Accepted.** The owner approved this RFC in advance on 2026-12-12 and asked for the work to start; each open question below was settled on the drafter's recommendation, as the [decision log](#decision-log) records. The scaffold is on `main` ([#379](https://github.com/alderlinux/alder/issues/379)) and the M1 issues are being built; nothing has run on a real desk yet.

## Summary and motivation

Editor (`dev.alderlinux.Editor`) is Alder's text editor: a GTK 4 and libadwaita app in Rust for notes, Markdown, configuration files and quick code edits. It takes GNOME Text Editor's place in the image ([#394](https://github.com/alderlinux/alder/issues/394)). **It is not an IDE**: VS Code attached to a grove is the IDE, and Editor hands a grove's folder to it in one click. Its text view is **GtkSourceView 5**. Tracking issue: [#296](https://github.com/alderlinux/alder/issues/296). The architecture is the [monorepo and app architecture RFC](https://github.com/alderlinux/alder/pull/299)'s; this RFC does not restate it.

The mockups (`design/mockups/17*`, sixteen images) and their parity points in [`design/milestones.md`](../../design/milestones.md) decide what every view shows. This RFC decides what they leave open:

1. **How a system file is saved** ([#392](https://github.com/alderlinux/alder/issues/392)): through a small privileged helper of Alder's own, not gvfs' `admin://`.
2. **Where drafts are kept**, their shape, and what an older image does with them ([#386](https://github.com/alderlinux/alder/issues/386)).
3. **Which index quick open searches** ([#391](https://github.com/alderlinux/alder/issues/391)): the one Files chooses, and none of its own.
4. **Where the line runs between GtkSourceView and Editor's model**, and what "not an IDE" excludes.
5. **The claims** Editor's model and the helper owe.
6. **What Editor owns**: its bus name, its configuration keys, its persisted shapes.
7. **The replacement test** Editor passes before it enters the release image in GNOME Text Editor's place.

An issue is not enough because 1 adds a program that runs as root to the image, 2 is a file format Alder persists, and 7 gates what is in the image ([registry](README.md)).

**Outside this RFC.** How the views look. The shared crates' existing contracts (`alder-fileops` and its save protocol, `alder-command`, `alder-apps`, the Groves port, the kit), which are used as they are on `main`. The search index itself, which is the Files RFC's ([#395](https://github.com/alderlinux/alder/issues/395)).

## Observable behaviour

The views are as drawn; this is what a person can rely on across them.

- **Nothing asks, and nothing is lost.** A file is written a moment after typing stops. A document with no file yet is kept until it is closed on purpose, across a restart, a crash and an update. A save that cannot happen (the drive is gone, the file changed underneath, the file is the system's) keeps the text in Editor and says so; it never drops it and never overwrites what is on disk.
- **A file that changed on disk is compared, not reloaded** (`17d`). Changes that do not overlap can be kept together; changes that do are resolved line by line.
- **A file keeps its bytes.** Its encoding, line endings, byte-order mark and final newline are as they were unless the person changes them (`17n`).
- **A system file** under `/etc` opens with a banner and a shield, before the first keystroke (`17e`). It is not written as you type. Saving shows Editor's own dialog with the exact change; then the system asks for an administrator's password; then that one file is written, and the version that was opened is kept so it can be brought back. Editor never runs as root.
- **A file under `/usr`** is part of Alder and opens read-only, with the way to change it properly: an override in `/etc` or in the home folder (`17k`).
- **A grove's file wears the grove's chip**, is written straight to `~/Groves/<name>`, and "Open folder in VS Code" opens that folder in VS Code attached to the grove (`17b`).
- **Quick open** (Ctrl+P) finds file names in the home folder and in every running grove; `@` finds symbols in the current file, `:` a line, `>` a command (`17c`).
- **Very large and binary files** open at once, read-only (`17l`, `17m`).

**Before and after.** Before: the image has no text editor (GNOME Text Editor was taken out on 12 December 2026 so that there is never a stand-in), and a text file has no app to open it. After: Editor is the default for text files and is pinned to the taskbar.

### What "not an IDE" excludes

No language server, completion, diagnostics, refactoring or go-to-definition across files. No debugger, build, run or test runner. No terminal pane. No git interface. No plugins or extensions. No project-wide search and replace. No remote editing. The outline comes from a parser for one file (tree-sitter), not from a model of a project. A person who wants any of these is one click from VS Code in the grove, and that button is the feature.

## Claims and acceptance tests

Claims come before the design. Strength words are those of [verification](../verification.md). Editor relies on **F9** (`save_is_atomic_and_never_stale`, `alder-fileops`) and **KB1 to KB3** (`alder-command`) as that page states them. It adds the claims of its own model (`alder-editor-model`, ring 1) and of the helper. None of the new ones is written; every row is "not run" today.

### ED: Editor's model (`alder-editor-model`)

| Claim | Statement | How |
| --- | --- | --- |
| ED1 `no_edit_closed_away` | A document with edits that are in no file is never removed from the state except by a command that keeps its text (a save or a draft) or by the event of the person discarding it. Exactly one document is current when any is open. | Property-tested over generated event sequences ([#380](https://github.com/alderlinux/alder/issues/380)) |
| ED2 `loss_is_bounded` | Whatever the moment Editor is killed, the text recovered at the next start is the text as it was no more than ten seconds before, on the logical clock. | Fault-tested on `MemFs`, cut after every effect ([#386](https://github.com/alderlinux/alder/issues/386)) |
| ED3 `drafts_read_anything` | `drafts::read` is total over arbitrary bytes and directory contents: it returns the drafts it understands and, for each it does not (a later version, a damaged file), a typed refusal. Nothing it returns causes a draft to be deleted or rewritten. | Property-tested and fuzzed |
| ED4 `draft_goes_only_when_safe` | A draft is removed only after its text is in its file with a stamp the save returned, or after the person discarded the document. | Property-tested |
| ED5 `merge_only_disjoint` | The three-way comparison merges by itself only when no change on disk overlaps a change in Editor; the merged text then contains every change of both sides. When any overlap, "Keep both" is not offered. | Property-tested ([#388](https://github.com/alderlinux/alder/issues/388)) |
| ED6 `route_is_total` | `write_route` gives every path exactly one route: `Direct`, `Administrator` or `ReadOnly` with its reason. Nothing at or below `/usr` is ever `Direct` or `Administrator`; `Administrator` is given only to a regular file strictly below `/etc`. | Property-tested |
| ED7 `confirmed_is_written` | The command to save as administrator is produced only with a permit made by the dialog's handler, and the permit names the path, the hash of the bytes that were opened and the hash of the bytes shown as the change. Any edit after the dialog was shown makes the permit useless: the hashes no longer match and no command is produced. | Property-tested; the permit is constructed only in the dialog's handler, as `OverwritePermit` is in #388 |
| ED8 `system_file_not_autosaved` | No event sequence without the dialog's permit produces a write to a path whose route is `Administrator`. | Property-tested |
| ED9 `bytes_round_trip` | Decoding a file and encoding it again with no edit gives the same bytes, for every encoding Editor offers, with either line ending, with and without a byte-order mark and a final newline. A file whose bytes cannot be reproduced opens read-only. | Property-tested for the pure codecs; tested through GtkSourceView's loader at the edge ([#382](https://github.com/alderlinux/alder/issues/382)) |
| ED10 `kind_is_total` | `classify(size, sample)` gives every file exactly one kind: text, large (over 512 MB) or binary; large and binary are never editable without the person's explicit choice. | Property-tested |
| ED11 `override_is_exact` | `override_place` maps a path under `/usr` to at most one override path, from a closed table, and never to a path under `/usr`. | Property-tested |

### AD: the privileged helper (`alder-admin`, `alder-admind`)

| Claim | Statement | How |
| --- | --- | --- |
| AD1 `only_below_etc` | `admit(path)` accepts only an absolute, normalised path strictly below `/etc`, with no empty, `.` or `..` component and no NUL, and is total. | Property-tested, with a mutant that admits `/etc/../usr` |
| AD2 `no_link_followed` | A write never passes through a symbolic link, in the folder path or at the file: it is refused. | Tested against a fixture root with planted links at every depth; rests on `openat2` with `RESOLVE_NO_SYMLINKS` and `RESOLVE_BENEATH` |
| AD3 `nothing_without_authority` | No file is opened for writing and no signal is sent before polkit has answered yes for this call. | By construction (the effects take a token only a positive answer makes), and tested with a fake authority that refuses |
| AD4 `stale_is_refused` | A write whose expected hash is not the hash of the bytes on disk is refused, and nothing changes. | Tested |
| AD5 `old_or_new` | Cut at any effect, the file holds the old bytes or the new bytes, with the owner, group and mode it had. | Fault-tested on an in-memory tree, cut after every effect |
| AD6 `one_process_only` | A signal goes only to the process whose PID and start time were named, never to PID 1, a kernel thread or the helper itself. | Tested with a reused PID, as PS2 is at the edge |
| AD7 `two_methods` | The service exposes `WriteFile`, `SignalProcess` and the `Version` property, and nothing else. | A test compares the served interface with the XML |

### Acceptance tests

In the development VM unless a reference machine is named.

1. Type in a new document, kill Editor with `SIGKILL` two seconds after the last key, start it again: the document is there with every character.
2. Open a file, edit it, and change it from a terminal before the save: Editor shows the comparison of `17d`; the disk's version is not overwritten and Editor's is not lost, whichever button is chosen.
3. Open `/etc/hosts`: the banner and shield appear before any key. Add a line and wait a minute: the file on disk is unchanged. Save: Editor's dialog shows exactly that line; cancel the password dialog and the file is unchanged; confirm it and the file has the line, with the owner, mode and SELinux label it had (`restorecon -n` reports nothing).
4. As a user who is not an administrator, the system asks for an administrator's password, not the user's own; without one, nothing changes.
5. Replace `/etc/hosts` with a symbolic link and save: refused, with the reason.
6. Open a unit under `/usr/lib/systemd/system`: read-only; "Make an override in /etc" produces a drop-in that `systemd-analyze verify` accepts.
7. Open a 1 MB file: typing-ready within the [polish programme](2026-12-10-polish-programme.md)'s budget on both reference machines. Open a 2 GB log: the first screen at once, read-only.
8. A → B → A ([#252](https://github.com/alderlinux/alder/issues/252)): leave an untitled document under B, boot A; Editor on the older image starts and either shows it or leaves it untouched; boot B and it is there.

## Design and boundaries

### Crates

| Crate | Ring: tier, layer | What it does for Editor |
| --- | --- | --- |
| `alder-editor-model` (`apps/editor/model`) | 1: core, model | Documents, tabs and their states; the autosave and draft machine; the draft and session shapes; the three-way comparison; `write_route`, `classify`, `override_place`; the outline's view; the configuration area. No toolkit, no buffer, no files. |
| `alder-editor` (`apps/editor/app`) | 4: edge, app | The window; the GtkSourceView buffers and views; the parser and preview workers; the wiring. Holds no decision. |
| `alder-fileops`, `alder-fileops-gio` | 1 and 2 | `Tree`, `Stamp`, the save protocol (F9), `Watch` for "changed on disk", `Recents`. Every byte Editor reads or writes in the user's own files goes through them. |
| `alder-admin` | 1: core, model | New. The helper's vocabulary as plain data: `admit`, the request and refusal types, the port `Admin` with `FakeAdmin`. |
| `alder-admin-client` | 2: edge, adapter | New. `Admin` over `dev.alderlinux.Admin1` on the system bus; also `alder_proc::Signals` for Monitor. |
| `alder-admind` | 4: edge, app | New. The helper: a service on the system bus, running as root, that does two things. |
| `groves-core`, `groves-client` | 1 and 2 | `Location` for the chip; the list of running groves for quick open. |
| `alder-apps`, `alder-apps-gio` | 1 and 2 | "Open folder in VS Code", "Show in Files", "Open with…", and the door ([#477](https://github.com/alderlinux/alder/issues/477)). Editor holds no launch code. |
| `alder-search` | 2 | Quick open's file names, when the Files RFC's index exists. |
| `alder-command`, `alder-config`, `alder-log`, `alder-view`, `alder-ui` | | The palette and keys, configuration, logging (`tracing` to the journal), the view vocabulary and the widgets. |

Editor starts no process: it is not under `[spawn]` in `rings.toml`. It never talks to Podman. A grove's file is an ordinary file on the host's disk.

### GtkSourceView 5, and where the model stops

GtkSourceView (through the `sourceview5` crate) is used for what it is good at and what would take years to own: the buffer and undo, syntax highlighting from its language definitions, the style scheme (generated from the tokens, [#383](https://github.com/alderlinux/alder/issues/383)), search with its match counts ([#389](https://github.com/alderlinux/alder/issues/389)), the gutter, bracket matching, the space drawer for indent guides, and through GTK the input methods, bidirectional text and accessibility.

| GtkSourceView's | Editor's model | Deliberately not used |
| --- | --- | --- |
| The text while it is being edited; undo; the caret and selection | Which documents exist, their state (`Saved`, `Edited`, `Saving`, `Conflicted`) and what may happen next | `GtkSourceFileSaver`: it writes around the save protocol, so F9 would not hold |
| Colouring and the scheme | Which language a file is, from its name | Completion, snippets, hover and the Vim mode: an IDE's |
| Finding matches | When to write, where, and by which route | |
| Guessing an encoding (`GtkSourceFileLoader`'s candidates) | The bytes: read and written through `alder-fileops`, checked by ED9 | |

**Text crosses the boundary as a value, at named moments**: when a file is loaded (bytes in, with their `Stamp`), when the idle timer fires (the buffer's text out, for a save or a draft), when a comparison is needed (three texts), when the outline is parsed. The model never holds a live buffer, so it is tested without GTK. The buffer is never the only copy of anything for longer than ED2 allows.

The outline and symbols are tree-sitter, off the main thread, for one file ([#384](https://github.com/alderlinux/alder/issues/384), [#387](https://github.com/alderlinux/alder/issues/387)). The Markdown preview is `pulldown-cmark` drawn with GTK widgets ([#385](https://github.com/alderlinux/alder/issues/385)); there is no web view in Editor.

### Saving as you type, and drafts

A document is in one of two situations, and the model decides which.

- **It can be written to its file**: it has a file, the route is `Direct`, the last stamp matches, and "Save as you type" is on. One second after the last change, and at least every ten seconds while typing goes on, the text is saved through the save protocol. No draft exists.
- **It cannot**: it has no file yet; or its save failed (`17p`); or it is `Conflicted` (`17d`); or its route is `Administrator`; or "Save as you type" is off. On the same timer the text is written as a **draft**, and the document's state says why it is not saved.

These intervals are a proposal: one second is "a moment after you stop", and ten seconds is the bound of ED2.

**Where.** `~/.local/state/alder/editor/`, mode `0700`. It is state, not configuration ([configuration RFC](2026-12-12-config-in-dotfiles.md)).

```
~/.local/state/alder/editor/
├─ session.toml            which windows and tabs were open, in order; which was in front
├─ drafts/<id>/
│  ├─ draft.toml           what this text is a draft of
│  ├─ text                 the buffer's text, UTF-8
│  └─ base                 the text as last loaded from the file (only for a document with a file)
└─ history/<id>/
   ├─ entry.toml           the path, and when it was replaced
   └─ text                 a system file as it was before Editor saved over it
```

- `<id>` is 128 random bits in hexadecimal, made when the document is created. It is not derived from the path.
- `draft.toml` has `version = 1`; `path` (absent for a document with no file); `untitled` (its number, so "Untitled 2" stays 2); `reason` (`untitled`, `save-failed`, `conflict`, `administrator`, `manual`); `encoding`, `line_ending`, `bom`, `final_newline`; `[loaded]` with the size, modification time and SHA-256 of the file when it was read; `changed`, a time.
- `base` is what makes the comparison of `17d` possible after a restart: "the text Editor last loaded" must outlive the process.
- Each file is written to a temporary name beside it, synced and renamed, through `alder-fileops`: a cut leaves the old draft or the new one, never half of one. One folder per document means a damaged file harms one document.
- A draft is removed when ED4 allows, and never by a reader. With "Keep documents that have no file" off, an untitled document is still drafted while Editor runs (ED2 holds) and its draft is removed when Editor quits normally.

**History of a system file.** After a save as administrator succeeds, the draft's `base` (the version that was opened) moves to `history/<id>/`. That is the dialog's "the version you opened stays in this file's history". Entries are kept for thirty days. The view that lists them and brings one back is not drawn; it is drawn before it is built, and until then the dialog's sentence is true of the files and has no button.

**An older image (R8).** `session.toml` and each `draft.toml` carry a version. An older Editor ignores a key it does not know. It does not open a draft or a session whose version is above its own, **and it does not delete or rewrite it** (ED3): the document is missing under the older image and back under the newer one. When any were left out, a banner says how many documents are kept for a newer Editor; that banner is the kit's `Banner` and is listed as not drawn. An unreadable `session.toml` is not an error: every readable draft is opened, in the order of their `changed` times.

**What is not drafted.** A read-only document has no edits. A large file opened with "Edit anyway" is saved as you type or not at all: no draft of 2 GB is written, and the "asks once" dialog says so.

### Saving a system file

**The route.** `write_route(location, facts)` in the model, a total function (ED6) of the file's place and what `stat` said:

| The file | Route | What the person sees |
| --- | --- | --- |
| The user's own, writable | `Direct` | The ordinary editor |
| A regular file strictly below `/etc`, readable, not writable by the user | `Administrator` | `17e`: banner, shield, and the dialog at save |
| A symbolic link below `/etc` | The route of what it points to; if that is the system's too, `ReadOnly` | The banner names the link's target |
| Anything at or below `/usr` | `ReadOnly` (part of Alder) | `17k`, with "Make an override…" where `override_place` knows one, and "Save a copy…" |
| Any other file the user cannot write (`/var`, `/boot`, another user's) | `ReadOnly` (not yours) | Read-only, with "Save a copy…" |
| A file the user cannot read | Not opened | A message saying it needs an administrator to read; see [question 3](#unresolved-questions) |

**The flow** (`17e`).

1. The document opens with its route; the banner and shield are shown from the route, before any edit.
2. Edits are drafted, never written (ED8).
3. Save opens Editor's dialog: the change as a diff between the bytes that were opened and the bytes to be written, that the opened version is kept, and that `/etc` stays through updates.
4. "Save as administrator…" makes the permit (ED7) and the model emits one command. The binary calls `Admin::write_file(path, expected, bytes)`.
5. The helper checks the path, asks polkit, and the system's own dialog asks for the password. Its message names the file.
6. The helper writes. Editor gets the new hash, the document is `Saved`, the opened version goes to history.

What can come back instead, and what Editor does: `NotAuthorized` (cancelled, or not an administrator): nothing changes, the document stays edited. `Changed`: the file is no longer what was opened; the comparison of `17d`, then the dialog again. `Refused` with its reason (a link, not a file, too large): the banner says why and offers "Save a copy…". The helper cannot be reached (Editor running somewhere that is not an Alder image): the same banner. In every case the text is still in Editor and in its draft.

**"Make an override" (`17k`).** `override_place` is a closed table: a system unit to `/etc/systemd/system/<unit>.d/override.conf`; a user unit to `~/.config/systemd/user/<unit>.d/override.conf`; a desktop entry to `~/.local/share/applications/`; a file under `/usr/share/alder/defaults/` to the same path under `~/.config/alder/`; files in `sysctl.d`, `modprobe.d`, `tmpfiles.d`, `udev/rules.d` and their like under `/usr/lib` to the same name in the matching folder of `/etc`. The override opens as a new document with the original as comments. One in the home folder is an ordinary file; one under `/etc` is saved by the flow above, with the helper creating it. A path the table does not know offers "Save a copy…" only.

### The helper: `dev.alderlinux.Admin1`

A small service on the **system** bus, started by D-Bus activation through systemd, running as root, exiting after thirty seconds idle. It is the only code of Alder's that runs as root on behalf of an app. It does two things, and adding a third is an amendment to this RFC.

```xml
<node>
  <interface name="dev.alderlinux.Admin1">
    <!-- The interface version: 1. -->
    <property name="Version" type="u" access="read"/>

    <!--
      Replace the bytes of one regular file strictly below /etc, or create it.

        path      absolute and normalised; no ".", ".." or empty component
        expected  the SHA-256, in lower-case hexadecimal, of the bytes the caller believes are
                  on disk; "" means the file must not exist, and it is created (root:root, 0644)
        content   a file descriptor open for reading, positioned at the start of the new bytes;
                  at most 8 MiB are read
        written   the SHA-256 of the bytes now on disk

      The write is: check the path; ask polkit (action dev.alderlinux.admin.write-file); open
      the folder without following any link; compare the hash; write a temporary file beside the
      target with the target's owner, group, mode and security label; sync; rename; sync the folder.

      Errors, all under dev.alderlinux.Admin1.Error: NotAuthorized; Changed (the hash on disk
      is not `expected`; nothing was written); Refused, whose message begins with one of
      outside-etc, bad-path, is-a-link, not-a-file, too-large; Failed (the file is as it was).
    -->
    <method name="WriteFile">
      <arg name="path" type="s" direction="in"/>
      <arg name="expected" type="s" direction="in"/>
      <arg name="content" type="h" direction="in"/>
      <arg name="written" type="s" direction="out"/>
    </method>

    <!--
      Send one signal to one process, for Monitor's End and Force quit.

        pid, start_time  the process, as alder-proc names it: the start time is field 22 of
                         /proc/<pid>/stat. A pid with another start time is another process.
        signal           "terminate" or "kill"
        sent             false when there is no such process any more; nothing was sent

      Asks polkit (action dev.alderlinux.admin.end-process), then opens the process, reads its
      start time again and signals it through that handle. Refused for pid 0, pid 1, a kernel
      thread and the helper itself (the Refused message then begins with protected-process; a
      signal other than the two begins with bad-signal).
    -->
    <method name="SignalProcess">
      <arg name="pid" type="u" direction="in"/>
      <arg name="start_time" type="t" direction="in"/>
      <arg name="signal" type="s" direction="in"/>
      <arg name="sent" type="b" direction="out"/>
    </method>
  </interface>
</node>
```

- **Authorisation.** Two polkit actions, both `auth_admin` for an active local session and refused otherwise. Not `auth_admin_keep`: each save and each End asks, because each is rare and each is one deliberate act. The helper passes polkit the message to show ("Save /etc/hosts", "End packagekitd"), which polkit accepts from a caller that is root. The password dialog is the session's polkit agent, Plasma's, which Alder keeps.
- **Any program in the session can call it**, as any program can call `pkexec`. The protection is polkit's: an administrator's password, in a dialog that names the file or the process. Editor's own dialog with the diff is Editor's promise to its user, not a security boundary, and the RFC does not pretend otherwise.
- **No list of forbidden files inside `/etc`.** Writing any file there with an administrator's password is already the power to become root; a list would promise a safety it cannot give.
- **No read, no delete, no rename, no folder creation beyond the override's own parent.** A file the user cannot read is not Editor's to show. An override is undone by emptying it.
- **Hardening of the unit**: no network, no access to home folders, `/etc` the only writable path, the capability set cut to what the two methods need. Every call is logged to the journal with the caller's user and process, the path and both hashes, or the process and signal.
- **In the image**, under `/usr` only: `/usr/libexec/alder-admind`; `/usr/lib/systemd/system/alder-admind.service`; `/usr/share/dbus-1/system-services/dev.alderlinux.Admin1.service`; `/usr/share/dbus-1/system.d/dev.alderlinux.Admin1.conf`; `/usr/share/polkit-1/actions/dev.alderlinux.admin.policy`. The name is entered in `rings.toml` under `[bus]` with `alder-admind` as its owner.
- **Layers.** `alder-admin` (ring 1) holds `admit` and the types, so the path rule is tested with no bus and no root (AD1). `alder-admind` runs its effects over a port with an in-memory tree, so AD4 and AD5 are fault-tested the way F9 is; the real tree is `openat2` and friends. It starts no process.

The helper is built by Alder's own agents ([#763](https://github.com/alderlinux/alder/issues/763)); #392 wires Editor to it.

### Quick open

Quick open is `alder-command`'s machinery with Editor's providers ([#391](https://github.com/alderlinux/alder/issues/391)): no prefix for files, `@` for symbols, `:` for a line, `>` for commands. Ranking is the one function (KB3), in Editor as in the launcher.

**File names come from `alder-search`**, the one adapter over the one index that Files' search and the launcher's files provider also use ([shared capabilities](../shared-capabilities.md)). Which index that is belongs to the Files RFC; Editor builds none and picks none. What Editor needs from it, stated so the Files RFC can hold it to this:

- a query for file names under roots given with the query: the home folder, and the home of each grove the Groves port lists as running;
- results as paths, unranked or with the index's own score ignored: Editor ranks;
- which of the roots it could not cover, so the view can say what was not searched instead of looking complete;
- the first results within 100 ms of a keystroke on the reference machines (a proposal, to be measured).

What is left out of results (`.git`, build output, caches) is the index's rule, the same in Files and in Editor.

The other groups need no index: "Recent" is the `Recents` port; open documents are the model's; `@` is the current file's outline; `>` is the command table. **Until `alder-search` is on `main`**, the files group holds the open documents and the recent files only. That is fewer results, never wrong ones, and the fixture `quick-open` is not affected.

### What Editor owns

| Interface | Shape |
| --- | --- |
| Application id and bus name | `dev.alderlinux.Editor`, session bus, already in `rings.toml`. Single instance, D-Bus activatable. GApplication's interface only: `open` with files, and the door ([#477](https://github.com/alderlinux/alder/issues/477)) for a file at a line. |
| Configuration | `~/.config/alder/apps/editor.toml`, declared in `alder-editor-model` with `alder-config` ([#601](https://github.com/alderlinux/alder/issues/601)). The keys are below. No GSettings schema. |
| State | `~/.local/state/alder/editor/`: `session.toml`, `drafts/`, `history/`, as above; and the window's size. |
| Commands | The generated table `/usr/share/alder/commands/dev.alderlinux.Editor.json`. |
| File types | Default handler for `text/plain` and the text types GNOME Text Editor's desktop entry lists, plus Markdown, TOML, YAML and JSON. A person's own choice in Settings wins, as always. |
| In the image | `/usr/bin/alder-editor`; the desktop entry, icon, service file and command table under `/usr/share`; the helper's files above. Nothing in `/etc` or `/var`. |

**Configuration keys.** One for each control `17j` draws. The names are a public contract from the first release that reads them.

| Key | Type and default | Control |
| --- | --- | --- |
| `text.font` | a font family; `"JetBrains Mono"` | Font |
| `text.size` | integer, 6 to 72; `13` | Size |
| `text.line_height` | one of the menu's entries; `"comfortable"` | Line height |
| `colours.scheme` | a scheme name; `"alder"` | Syntax colours |
| `colours.current_line` | boolean; `true` | Highlight the current line |
| `colours.guides` | boolean; `true` | Show indent guides and matching brackets |
| `editing.line_numbers` | boolean; `true` | Line numbers |
| `editing.wrap` | boolean; `false` | Wrap long lines |
| `editing.tab_width` | integer, 1 to 16; `4` | Tab width |
| `editing.spaces` | boolean; `true` | Insert spaces instead of tabs |
| `editing.right_margin` | boolean; `false` | Right margin |
| `files.save_as_you_type` | boolean; `true` | Save as you type |
| `files.keep_untitled` | boolean; `true` | Keep documents that have no file |
| `files.strip_trailing_spaces` | boolean; `false` | Strip trailing spaces when saving |
| `files.final_newline` | boolean; `true` | End files with a newline |
| `files.open_as` | `"ask"` or an encoding's name; `"ask"` | Open files as |

Key overrides sit under `[keys]`, in `alder-command`'s keymap shape. With `files.save_as_you_type = false`, Ctrl+S saves and drafts still protect the text; that is also the setting for someone whose files are watched by a program that acts on every write.

### Logging and errors

`alder_log::init("dev.alderlinux.Editor")` in the binary; the model returns typed values and does not log. Text is never logged: a path and a reason, never a document's contents.

## Compatibility and reversibility

- **An installed machine** gains an app, a default handler and the helper. Rolling back to an image without Editor leaves `~/.local/state/alder/editor/` and `apps/editor.toml` unread.
- **Drafts across images** are covered above (R8, ED3).
- **`/etc` and updates.** bootc merges `/etc` into each new deployment, so an edit made through Editor stays through an update, as the dialog says. A rollback boots the previous deployment with the `/etc` it had: an edit made after the update is not in it, and is in Editor's history. That behaviour is bootc's as the [base image RFC](2026-12-10-base-image-and-updates.md) describes it; it was not probed for this RFC, and acceptance test 8 is extended with a system file to check it.
- **Undoing Editor** removes it from the image's list and restores another default handler. **Undoing the helper** removes five files; it keeps no state. Its interface is versioned in its name.
- **The configuration keys and the draft shape** are public from the first release that writes them.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Keep GNOME Text Editor | Mature, and built on the same GtkSourceView. It cannot wear Alder's language, does not know a grove, and reloads rather than compares. Out of the image since 12 December 2026 with the other stand-ins. |
| A text view of Alder's own (a rope, Pango, `GtkSnapshot`) | Owning input methods, bidirectional text, accessibility and large files for a default editor: years, for a look GtkSourceView can be styled to (#296). |
| **gvfs' `admin://` for system files** | No code to write, and already in GNOME's stack. Not chosen: its polkit grant covers the whole backend, not one file, and is kept for a time, so "one file, after you saw the change" would be a sentence in a dialog and not what was authorised; the system's prompt cannot name the file; the write would go around the save protocol, so "never stale" would rest on gvfs; and it gives Editor privileged reads, listing and deletion that this design refuses on purpose. These are the drafter's recollection of gvfsd-admin, not read for this RFC; if a reading shows the grant is per file and per call, the choice is worth reopening, because the best helper is one Alder does not maintain. |
| `pkexec` with a small program | Editor may not start a process, and a D-Bus service gives the same polkit check with a typed interface. |
| Run a second Editor as root | Exactly what "Editor never runs as root" forbids: a toolkit, a parser and a file chooser as root. |
| One helper per app (Editor's writer, Monitor's signaller) | Two root services, two policies, two reviews. One, with two methods and two actions, is less to audit. |
| Drafts in one database (SQLite) or one file | One damaged file loses every document, and an older reader cannot step over what it does not know. A folder per document fails one at a time. |
| Autosave only to drafts, with an explicit Save | The usual design, and the owner's mockups decide against it: "nothing ever asks". It remains available as `files.save_as_you_type = false`. |
| An index of Editor's own for quick open | A second index of the same files beside Files' (principle 8), and "building an index" is out of #391's scope. |
| A web view for the Markdown preview | Heavy, and a second engine to theme. |

What would change these: a reading of gvfsd-admin as above; a second app that needs to read protected files (then a read method, by amendment); quick open proving too slow through the shared index.

## Evidence and rollout

**Read for this RFC, 12 December 2026, in this repository:** the tracking issue and the milestone's issues; the parity points of all sixteen Editor images, and the mockup sources for the system file, the menu and Preferences (`editor.js`); `alder-fileops`' contract and save protocol; `apps/editor` as scaffolded; `rings.toml`; the configuration and monorepo RFCs; `docs/shared-capabilities.md`; the image's app checks.

**Not verified, and where each is checked:**

- That `openat2`'s `RESOLVE_NO_SYMLINKS` behaves as AD2 needs on the image's kernel, that a temporary file can be given the target's SELinux label before the rename, and that the hardened unit can still write `/etc` under Fedora's policy: [#763](https://github.com/alderlinux/alder/issues/763), in the VM with SELinux enforcing. **Checked** (13 December 2026, [evidence](../evidence/apps/editor/admind-vm.md)): all three hold. One correction to the unit the RFC left open: `RestrictSUIDSGID=yes` must not be set, because its seccomp filter cannot read the mode inside `openat2`'s argument struct and so makes `openat2` fail with `ENOSYS`.
- That polkit shows a message supplied by a root caller, and that Plasma's agent presents it: the same issue.
- gvfsd-admin's grant, as said under Alternatives: not read.
- bootc's treatment of `/etc` on rollback: acceptance test 8.
- GNOME Text Editor's feature list, used for the replacement test: from the drafter's memory of its recent releases. The first step of running the test is to walk GNOME Text Editor in the VM and correct the list.
- The intervals (one second, ten seconds, 100 ms) and that GtkSourceView renders the mockups' details closely enough: #381 and #383 show the second; the first are proposals until measured.

Nothing in this RFC has been run.

**Steps.** Each is safe alone.

1. M1, in progress: [#380](https://github.com/alderlinux/alder/issues/380) to [#385](https://github.com/alderlinux/alder/issues/385).
2. M2 as queued: [#386](https://github.com/alderlinux/alder/issues/386) (drafts, to the shape above), [#387](https://github.com/alderlinux/alder/issues/387) and [#441](https://github.com/alderlinux/alder/issues/441), [#388](https://github.com/alderlinux/alder/issues/388), [#389](https://github.com/alderlinux/alder/issues/389), [#390](https://github.com/alderlinux/alder/issues/390), [#391](https://github.com/alderlinux/alder/issues/391), [#477](https://github.com/alderlinux/alder/issues/477), [#601](https://github.com/alderlinux/alder/issues/601).
3. [#763](https://github.com/alderlinux/alder/issues/763): the helper, with its claims. Then [#392](https://github.com/alderlinux/alder/issues/392): Editor's side of saving a system file.
4. Drawn in #393 and not yet queued: the Folder view, the read-only `/usr` file with its override, the large and binary files, the encoding chooser, split view, the failed save. And not drawn: the history view, the "kept for a newer Editor" banner, spell checking. Each becomes an issue in the milestone; they are not filed by this RFC.
5. [#394](https://github.com/alderlinux/alder/issues/394): the replacement test below, then the image.

**Finish line.** The acceptance tests pass in the VM and the replacement test is recorded.

### The replacement test

Editor enters the release image when every row passes, in the development VM and on both reference machines, with each row's result recorded under `docs/evidence/apps/editor/replacement.md`. Until then it ships in development images only. GNOME Text Editor is no longer in the image (owner, 12 December 2026: no stand-ins), so it is installed from Flathub beside Editor for the comparison and removed afterwards; the two are never both in a release image.

The rows are the things a person opens GNOME Text Editor to do. "As well" means the same result in no more steps.

| # | A person wants to | Passes when |
| --- | --- | --- |
| 1 | Open a text file from Files, or with `xdg-open` | Editor is the default for the types in [What Editor owns](#what-editor-owns); the file is on screen and takes typing within the polish programme's budget for a 1 MB file, and no later than GNOME Text Editor on the same machine. |
| 2 | Change it and have it saved | The file on disk has the change without any dialog. A file opened, edited and restored to its first text is byte for byte what it was (`cmp`), for LF and CRLF, with and without a final newline. |
| 3 | Jot something down without naming a file | An untitled document survives quit, crash (`SIGKILL`) and restart. GNOME Text Editor keeps such drafts; Editor must lose no more than it does. |
| 4 | Find and replace | Plain, case-sensitive, whole-word and regular-expression searches report the same number of matches as `grep -c` on the same file, and Replace all changes exactly those. |
| 5 | Work in several files | Tabs, a second window, and two files side by side. Reopening Editor brings back the tabs that were open. |
| 6 | Read code and configuration in colour | Every language GtkSourceView ships a definition for is coloured, in light and in warm charcoal, following the desk. A Rust, a TOML, a shell and a Markdown file are compared by eye with the mockups. |
| 7 | Open a file that is not UTF-8 | A Latin-1 and a UTF-16 file with a byte-order mark open readable, say which encoding was guessed, and save back in that encoding (`cmp` after an edit and its undo). |
| 8 | Open something big | A 100 MB log opens, scrolls and searches without the window freezing. A file over 512 MB opens read-only at once. |
| 9 | Not lose work to another program | A file changed on disk while edited is never overwritten and never silently reloaded. |
| 10 | Edit a system file | `/etc/hosts` is changed with one password prompt and no terminal. GNOME Text Editor needs an `admin://` address typed by hand for this; Editor must not need more than opening the file. |
| 11 | Write prose without spelling mistakes | Misspelt words are marked in Markdown and plain text, in the desk's language, with suggestions; never in code. GNOME Text Editor checks spelling by default, and notes are Editor's first use. |
| 12 | Type in any language | An input method (IBus) composes into the text; right-to-left text and emoji display and edit correctly. |
| 13 | Set it up once | Font, size, line numbers, wrapping, tab width, spaces, the right margin and the current-line highlight are in Preferences and take effect at once. |
| 14 | Use it without a mouse, and with a screen reader | Every action in rows 1 to 13 has a key and is in the palette; the text, the tabs and every banner are read by Orca. |
| 15 | Not wait for it | Cold start to a window that takes typing is no slower than GNOME Text Editor's on each reference machine; memory with one 1 MB file open is no more than 1.5 times its. |

Not in the test, on purpose: printing, which GNOME Text Editor has and Editor does not draw. See [question 9](#unresolved-questions).

## Unresolved questions

Each had a recommendation; each was accepted on 2026-12-12 (see the decision log). They are kept here as the record of what was open.

1. **A system file: Alder's own helper, or gvfs' `admin://`?** *Decided: Alder's own helper, `dev.alderlinux.Admin1`, one file per authorisation, the prompt naming the file.*
2. **What the helper may write.** *Decided: regular files strictly below `/etc`, at most 8 MiB, never through a link; create but not delete; nothing else on the disk. Both polkit actions ask every time.*
3. **A file the user cannot read** (`/etc/shadow`, a NetworkManager connection). *Decided: not opened, and the helper has no read method. Reading secrets into an unprivileged app is a larger grant than writing one change the person has seen; `sudoedit` in Terminal remains.*
4. **One helper for Editor and Monitor?** *Decided: yes, one service with two methods and two polkit actions; a third method is an amendment to this RFC.*
5. **Where drafts live and their shape.** *Decided: `~/.local/state/alder/editor/`, one folder per document, TOML and plain text, a version in each; an older Editor leaves what it does not understand untouched.*
6. **The intervals.** *Decided: written one second after the last change and at least every ten seconds; so at most ten seconds can be lost. A proposal until measured.*
7. **History of a system file.** The dialog promises the opened version is kept. *Decided: kept thirty days under `history/`; the view that restores one is drawn before it is built.*
8. **Which index quick open searches.** *Decided: the Files RFC's, through `alder-search`; none of Editor's own; open documents and recent files until it exists.*
9. **Printing.** GNOME Text Editor prints; no Editor mockup has a Print entry. *Decided: Editor does not print in its first release and printing is not in the replacement test. GtkSourceView has a print compositor, so adding it later is a menu entry, a portal dialog and a drawing.*
10. **Spell checking.** No mockup draws it. *Decided: it is in the replacement test (row 11), for prose only, through `libspelling` (GNOME's checker for GtkSourceView) as a reviewed dependency; the underline and the suggestions are drawn before they are built.*
11. **Which file types Editor is the default for.** *Decided: plain text and the types GNOME Text Editor's entry lists, plus Markdown, TOML, YAML and JSON; source code too, until the person installs and chooses something else.*
12. **The configuration keys' names.** *Decided: the table above.*

## Decision log

2026-12-11: Owner (direction, in the monorepo RFC's log): Alder owns Editor, "an everyday editor and not an IDE" ([#296](https://github.com/alderlinux/alder/issues/296)). The M1 skeleton does not wait for this RFC; shipping in the image does.

2026-12-12: Owner, recorded in `design/milestones.md` with the images of #393: "Make an override in /etc" is the primary action on a read-only `/usr` file; a file over 512 MB opens read-only and "Edit anyway" asks once; a file keeps its own encoding by default; overlapping changes are resolved per line with no "Keep both". And in [#444](https://github.com/alderlinux/alder/issues/444): an app's preferences stay in the app. And, the same day: one dark theme; no stand-in apps in the image; configuration is plain text; names are `dev.alderlinux.*`; logging is `tracing` to the journal; only `[spawn]` crates start a process; only Groves talks to Podman; the Groves port has no `OpenEditor`.

2026-12-12: Owner: approved this RFC in advance and asked for work on it to start, as relayed by the coordinating agent to the drafter. Status is `accepted` on that basis. The twelve questions above each carried the drafter's recommendation; the owner accepted each on 2026-12-12 on the coordinator's recommendation, without reading them one by one. Three reach beyond what the mockups and issues already said and are listed in the drafter's report to the owner so that they can be reversed: a program of Alder's own that runs as root (1, 2, 4), spell checking as a condition of replacing GNOME Text Editor (10), and no printing (9).

2026-12-12: The mechanism of [#392](https://github.com/alderlinux/alder/issues/392) is the one stated under [Saving a system file](#saving-a-system-file) and [The helper](#the-helper-devalderlinuxadmin1); the drafts of [#386](https://github.com/alderlinux/alder/issues/386) are as under [Saving as you type, and drafts](#saving-as-you-type-and-drafts); the index of [#391](https://github.com/alderlinux/alder/issues/391) is as under [Quick open](#quick-open).

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md).

2027-01-01: That RFC was withdrawn. This one is superseded by [The settled direction](2027-01-01-settled-direction.md) instead: alder Editor is cut and GNOME Text Editor takes its place, with the style scheme Alder generates.
