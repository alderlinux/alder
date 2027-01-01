---
rfc: "2027-01-01-settled-direction"
title: "The settled direction: KWin and the GTK shell stay, three apps are borrowed and their own versions parked, Files is frozen, five ideas are adopted"
status: accepted
implementation: not-started
authors: [Claude]
created: 2027-01-01
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/1570
milestone: null
supersedes:
  - "2026-12-31-world-model-and-desktop-completeness-basis"
  - "2026-12-31-niri-compositor-and-desk-control-plane"
  - "2026-12-31-ownership-ladder-and-app-decommissioning"
  - "2026-12-12-alder-editor"
  - "2026-12-12-alder-monitor"
  - "2026-12-12-home-backup"
superseded_by: []
blocked_on: []
---

# RFC: The settled direction: KWin and the GTK shell stay, three apps are borrowed and their own versions parked, Files is frozen, five ideas are adopted

**Accepted** by the owner on 1 January 2027 ([decision log](#decision-log)). The section [Provisional](#provisional-the-owner-reviews-later) lists what the owner has not ruled on; those items are in effect and the owner may reverse them.

## Summary and motivation

On 31 December 2026 three RFCs were written and marked accepted in one day. Together they proposed to replace headless KWin with the niri compositor, to replace Alder's shell with a new control plane called `alder-desk` and a 38 px bar, to delete six of Alder's apps in favour of borrowed ones, and to gate the work on a list of 28 tasks. Seven earlier RFCs were marked superseded, five milestones were created and about 140 issues were closed the same day.

Two independent reviews of that proposal followed. Both found that it joined two unrelated things. One was a real and urgent saving: Alder was rebuilding ordinary apps that already exist, at great cost. The other was a change of compositor, argued from facts about the current code that do not hold. The owner agreed on 1 January 2027 and settled the direction this RFC records:

1. **The compositor stays.** Headless KWin with Alder's GTK 4 shell: floating windows, the v3 and v4 design language, the 52 px taskbar. niri is declined.
2. **Alder keeps and owns** the tokens, the theme bridges, the `alder-ui` kit, the icons and wallpapers; the shell (taskbar, launcher, quick settings, notifications, the lock screen's look); Settings; Groves, app and backend; Terminal; updates and boot health; Welcome.
3. **Three things are cut now, and parked, not deleted.** Alder Editor gives way to GNOME Text Editor, Alder Monitor to a borrowed system monitor, and the Home Backup copying engine to rustic under Alder's own backup pages. Alder's own versions leave the image and the main workspace and move, with their history, mockups and parity points, to a separate repository where they stay recoverable. They are looked at again after the first native install.
4. **Files is frozen.** Nautilus, themed, ships for the first native install. Alder Files stays in the tree, leaves the image and is looked at again after M1.
5. **Five ideas from the 31 December proposal are adopted, on KWin:** a palette grown from the launcher, a shortcut guide, grove provenance from the process and not the title, a 15-second revert for display changes, and clipboard history that never stores a secret.
6. **Dropped:** the niri cutover, `alder-desk` as a replacement for the shell, the 38 px bar and the 28-task gate.
7. **No one-way doors.** Which app fills a role (file manager, text editor, system monitor, backup engine) should be a small change that can be undone. The principles are under [Keeping doors two-way](#keeping-doors-two-way); the repository structure that delivers them is a separate RFC ([#1582](https://github.com/alderlinux/alder/issues/1582)).

[One machine first](2026-12-22-one-machine-first.md) is unchanged: the goal is the owner's native install on their own hardware, and then living in it.

An issue alone is not enough because this reverses three accepted RFCs, restores four, supersedes three more, changes what the image carries and moves code out of the repository.

Outside this decision: formal modelling in Alloy, which is a separate piece of work the owner will start later ([#1578](https://github.com/alderlinux/alder/issues/1578)); and the design of the five adopted ideas beyond what is written here, which lives in their issues.

## The evidence

Everything in this section was checked by reading `main` at `3d41e168` on 1 January 2027. Line counts are lines of Rust including tests and comments, counted with `wc -l` over each directory.

**Where the code is.** The workspace holds 248,692 lines of Rust. The apps under `apps/` are 119,204 of them. The code that exists only because the compositor is KWin is `crates/alder-kwin` (1,174 lines), `shell/alder-lockd` (165) and the lock screen's QML under `image/rootfs/usr/share/plasma/shells/org.alder.shell` (511 lines): 1,850 lines, under one per cent of the tree. There is no `kwin/` or `session/` directory; no window decoration and no KWin effect has been written. Changing the compositor would therefore have removed almost nothing of Alder's, while the proposal planned to rewrite the shell's model and surfaces (`alder-shell-model` and `shell/*`, about 17,800 lines) as `alder-desk`.

**KWin already reports each window's process.** The 31 December proposal said that KWin gives the shell no way to know which process owns a window, and that this forces the taskbar to guess a window's grove from its title. The guessing is real: `grove_name_from_title` in `shell/alder-taskbar/src/grove_pill.rs` (line 50) splits a title on punctuation. The cause is not. `crates/alder-kwin/src/lib.rs` keeps a `pids` map (line 205), fills it from KWin's `PidChanged` event (lines 362 and 363) and uses it in `windows_of` (lines 643 to 645). The PID is simply not carried into the shell's model. That is a small change in Alder's own code, and it is adopted below.

**KWin's locker already fails closed.** The proposal argued for a different lock protocol so that a crashed lock screen never reveals the desk. `docs/kwin-findings.md` records what KWin's own locker does when its greeter is killed twice: KWin concludes the locker is broken, keeps the session locked and says "unlocking is not possible anymore" until `loginctl unlock-session` is run from a console (line 242). The same file records that the locker works in Alder's session (line 141) and one real defect: the key that wakes a dark screen is consumed and does not reach the password field (line 245). That defect is a bug to report and work around, not a reason to change compositor. Not checked by anyone yet: plugging in a display while locked, on real hardware. It is part of the M1 gate.

**The cost was in the apps.** Three of them, with the crates only they use, come to about 53,000 lines (the table under [What each cut means](#what-each-cut-means)). Alder Files is another 22,458 lines in `apps/files` and still has no menu on a file or folder: in `apps/files/app/src/browser.rs` only the background has a secondary-click menu (line 1180 onward), and the second ISO's receipt says the same (`docs/evidence/first-boot/second-iso-gate.md`, line 108).

**niri's own gaps.** `docs/landscape.md` records that niri 26.04, the version Fedora 45 packages, has no colour management or HDR, and that its scrolling layout "is a product decision in itself" (line 65); the 31 December RFC accepted the first as a trade. Nothing about niri was run for that proposal: its own evidence section says the VM rehearsal was not done.

**How the apps look on each.** After the proposal's scenes were redrawn for both desks, the owner compared them and judged that Alder's apps are designed as floating windows of ordinary proportions. On niri every window is a column as tall as the screen, and an app such as the file manager stretched to full height shows an empty lower half and looks unnatural; the KWin scenes look natural. This is the owner's judgement from mockups, not a measurement. Its consequence is recorded under [The condition that reopens this](#the-condition-that-reopens-this).

## Observable behaviour

**The desk.** Windows float, overlap and cast shadows. The taskbar is 52 px with one icon for each app. The launcher, quick settings, notifications and the lock screen are Alder's, as design v3 and v4 draw them. The scenes are `22-settled-desk.png` and `22b-settled-desk-coding-dark.png` in `design/mockups/`.

**The apps a person meets.** Terminal, Groves, Settings and Welcome are Alder's. The file manager is Nautilus, the text editor is GNOME Text Editor and the system monitor is a borrowed one, each in Alder's colours, type and icons, each keeping its own layout (`26-borrowed-apps.png`, `26b-borrowed-apps-dark.png`). Backup is set up in Alder's Settings and restored from Welcome, as before; what copies the files underneath is rustic.

**The palette** (`23-palette.png` to `23d-palette-states-dark.png`). Super opens one list over windows, apps, notices, the clipboard and sound outputs. It is the launcher grown, not a second program. Browser tabs are drawn as a filter and are deferred.

**The shortcut guide** (`24-shortcut-guide.png`, `24b-shortcut-guide-dark.png`). This is the owner's idea. Press a leader key and a panel lists the command groups with their keys; press a group's key and it lists that group's commands; press a command's key and it runs. It works in the manner of the space menu in a modal editor. Someone who knows the keys types them quickly and never sees the panel.

**Grove provenance.** A window that runs in a grove says so, and the shell knows it from the window's process and control group. A browser tab whose title happens to begin with a grove's name shows no chip.

**Display revert** (`25-display-confirm.png`). After any change to a display's mode, scale, rotation or arrangement the shell asks whether to keep it. Unless Keep is chosen within 15 seconds, the last confirmed arrangement returns.

**Clipboard history.** The palette shows what was copied recently. Anything an app marks as a password is never kept; the palette says that something was not kept and shows none of it.

## Claims and acceptance tests

The cuts change no decision logic of Alder's. Three of the adopted ideas add some, and each states its claims in its issue before it is wired in, as [AGENTS.md](../../AGENTS.md) requires. In words:

- **Provenance** ([#183](https://github.com/alderlinux/alder/issues/183)). The grove of a window is a function of its process, that process's start time, its control group and its app id. Changing only the title never changes the answer. A process id that has been reused is unknown. A window that cannot be matched carries no chip.
- **Display revert** ([#1553](https://github.com/alderlinux/alder/issues/1553)). After any sequence of changes that does not end in Keep, the displays return to the last confirmed arrangement within 15 seconds of the last change. Only Keep changes what "last confirmed" means, and a second change during the countdown does not lose it.
- **Clipboard history** ([#1557](https://github.com/alderlinux/alder/issues/1557)). Nothing marked as a secret is ever in the history, on disk or in a log. The history never exceeds its bound. It is gone at sign-out.

These are property tests at the least. Whether any of them earns a proof or a model is decided in its issue and recorded in [verification](../verification.md).

The acceptance tests of the whole direction are the exits of the milestones:

- **Cut and consolidate.** The image builds without Alder Editor, Alder Monitor, the backup service, the admin helper and Alder Files; the three cut apps are in the parked repository with their history; a text file, a folder and the process list open in the borrowed apps under Alder's theme; a backup is made and restored from Alder's pages; `cargo xtask gate --full` passes.
- **M1.** An ISO built after the cuts installs on the owner's machine, and suspend, several monitors and the lock screen pass there ([#1576](https://github.com/alderlinux/alder/issues/1576)).
- **Palette, shortcut guide and the adopted ideas.** Each surface matches its scenes point by point, and each claim above is tested.
- **Living in it.** Two weeks as the owner's only desktop, with a list of every time they wanted to leave ([#175](https://github.com/alderlinux/alder/issues/175)).

## Design and boundaries

### What is kept and owned

| Part | Where |
| --- | --- |
| Tokens, theme bridges, the appearance service | `design/tokens.json`, `crates/alder-tokens`, `crates/alder-theme-bridges`, `services/alder-appearance` |
| The kit, icons, wallpapers | `crates/alder-ui`, `design/icons.toml`, `design/assets/` |
| The shell | `shell/*`, `crates/alder-shell-model`, `crates/alder-kwin`, `crates/alder-system` |
| Settings and Welcome | `apps/settings`, `apps/welcome` |
| Groves, app and backend | `apps/groves`, `crates/groves-*` |
| Terminal | `apps/terminal` |
| Updates and boot health | `crates/alder-update-*`, `services/alder-updated` |
| The image and the installer | `image/`, `tools/first-boot`, `tools/iso-*` |

The RFCs for [KWin as the platform](2026-12-10-kwin-platform.md), the [monorepo and app architecture](2026-12-11-monorepo-and-app-architecture.md), [Terminal](2026-12-12-alder-terminal.md) and [Files](2026-12-12-alder-files.md) return to the status they had on 30 December. The Files RFC is accepted and frozen by this one.

### What each cut means

| Cut | Crates and image contents that leave the workspace and the image | Lines | What replaces it | Issue |
| --- | --- | ---: | --- | --- |
| Editor | `apps/editor`; its binary, desktop file, service file and icon in the image | 14,859 | GNOME Text Editor from Fedora's repositories | [#1571](https://github.com/alderlinux/alder/issues/1571) |
| Monitor | `apps/monitor`, `crates/alder-procfs`, and the helper that signals a process for it: `crates/alder-admin`, `crates/alder-admin-client`, `services/alder-admind` with its unit, bus name and polkit action | 27,867 | A borrowed libadwaita system monitor; provisionally GNOME System Monitor | [#1573](https://github.com/alderlinux/alder/issues/1573) |
| Backup engine | `crates/alder-backup`, `crates/alder-backup-client`, `services/alder-backupd` with its unit and bus name | 10,586 | rustic, under the Backup page in Settings and the restore steps in Welcome | [#1574](https://github.com/alderlinux/alder/issues/1574) |

Together that is 53,312 lines. Two corrections to the 31 December count, both read from the manifests:

- The admin helper is Monitor's, not Editor's. `dev.alderlinux.Admin1` signals one process for a caller polkit has authorised, and the only crate that depends on `alder-admin-client` besides the service itself is `apps/monitor/app`. It is not dead code: it is how Monitor ends a process it does not own. It is parked with Monitor, so that Monitor can come back whole.
- `crates/alder-proc` (2,985 lines) stays for now. `apps/groves/backend` and `apps/groves/app` depend on it; the backend uses its series types for a grove's readings. The Monitor issue decides whether those types move into Groves so that the crate can go too, which would bring the total to about 56,000.

The cut code is parked, not deleted; the next section says what that means. Its RFCs stay in the registry as superseded: they are the design each app is held to if it returns.

**What the theme bridge must cover for each borrowed app.** Alder's promise for other people's apps does not change: colours, fonts, icons and cursors, and nothing structural.

- **GNOME Text Editor.** The libadwaita bridge for the window. For the text, the GtkSourceView schemes that `alder-theme-bridges` already generates from the tokens (`alder-light` and `alder-dark`, shipped under `/usr/share/gtksourceview-5/styles`), selected by default and following the desk's light and dark. JetBrains Mono for text.
- **The system monitor.** The libadwaita bridge. Its graphs keep the app's own colours.
- **Nautilus.** The libadwaita bridge, Alder's icon theme including the folder icons, and a bookmark for `~/Groves`. Alder adds no grove chip, git state or selection rail to it.
- **rustic** has no window. What a person sees is Alder's own pages.

All three windows take their buttons in Alder's order and Inter for the interface.

### Parked, not deleted

The owner's decision of 1 January 2027: the cut is not a judgement that the borrowed apps are better. Some of Alder's own look far better than what replaces them, and the owner rates Alder's Monitor well above GNOME System Monitor in particular. The cut is about order: get something installed and lived in first, then see. So the implementations are kept where they can be recovered, and the cut apps are revisited after the first native install.

**What "parked" means in practice.**

- The app's directories move out of this repository into a separate one, with their git history, in the same change that takes the app out of the image. For Editor that is `apps/editor`; for Monitor `apps/monitor`, `crates/alder-procfs`, `crates/alder-admin`, `crates/alder-admin-client` and `services/alder-admind`; for the backup engine `crates/alder-backup`, `crates/alder-backup-client` and `services/alder-backupd`.
- Its mockups, their sources and its parity points move with it, so that `design/` stays the contract for what is built and the app keeps the contract it was built to.
- It is not a member of Alder's workspace, is not built or tested by Alder's CI, is not in the image, and no issue for it is worked. Its closed issues stay closed.
- The parked repository records, for each app, the commit of this repository at which it last built and passed CI. Checking out that commit here rebuilds the app exactly as it was.

**What it takes to bring one back.** The owner decides, and the decision is recorded in this RFC's log or in a short RFC of its own. Then: the app's directories are imported back into this workspace with their history, the way Groves was imported on 12 December 2026; the app is ported to the shared crates as they are by then, which is the real cost and grows with every change to the kit; its rows return to `rings.toml`, the Tauten files and the crate map, and its mockups and points to `design/`; it passes the replacement test in its own RFC; and the image names it for its role in place of the borrowed app.

**Which comes back first** is not decided. Monitor is the likeliest candidate, given how the owner rates it. That is the coordinating agent's inference, not the owner's words.

**The repository: provisional, owner reviews later.** One repository for all parked apps, `alderlinux/alder-parked`, and not one per app. It keeps the paths the code had here (`apps/monitor`, `crates/alder-procfs`, `design/mockups/...`), so that an import back is a merge and not a rename, with a `PARKED.md` at its root that lists each app, why it was parked, the commit it last built at and the steps above. It is public, as the code already is, and is archived on GitHub (read-only) once the moves are done; unarchiving it is part of bringing an app back. One repository is proposed because the apps share nothing with each other and a second and third repository would add only administration. Creating it and moving the code is implementation work, in the cut issues and [#1581](https://github.com/alderlinux/alder/issues/1581).

### Keeping doors two-way

The 31 December proposal would have deleted six apps in one change. The lesson the owner draws is wider than that proposal: a decision about which app fills a role should not be a one-way door. This section states the principles. It does not restructure anything; the structure is a separate RFC ([#1582](https://github.com/alderlinux/alder/issues/1582)).

The question: what has to be true so that swapping a role between a borrowed app and an owned one is a small, reversible change?

1. **One place names the app for each role.** File manager, text editor, system monitor, backup engine, terminal, settings, store, browser. Today the answer is spread over `image/Containerfile`'s build and install lines, files under `image/rootfs`, the default handlers, `image/check-apps.sh` and the hand-offs in `crates/alder-apps`. It should be one table from which the packages, the default handlers, the launcher's entries and the image's checks follow, so that a swap is one line and a build.
2. **Alder's code asks for a role, never for an app by name.** "Show in the file manager" and "open in the text editor" go through the default handler or one door per role. A hand-off that names `dev.alderlinux.Files` is a door that only opens one way.
3. **An owned app reaches shared code through a stable boundary.** Apps depend on the kit and the shared crates (`alder-ui`, `alder-view`, `alder-command`, `alder-tokens`, `alder-config`, the domain clients) and never the other way; the ring rules already enforce the direction. Two additions make parking cheap: a crate that serves one app only belongs to that app and moves with it, and a breaking change to what apps build against is written down, so that porting a parked app is a list to work through and not an excavation.
4. **The theme bridge works from the same list of roles.** Whether the app in a role is Alder's or borrowed, the bridge owes it the same things (colours, type, icons, the order of the window buttons, and for an editor its scheme), and the same screenshots beside the mockups check them.
5. **An app is in one of three named states, and moving between them deletes nothing.** In the image; frozen (in the workspace and CI, not in the image; Alder Files today); parked (out of the workspace, in the parked repository with its history). Each move is a recorded decision and a small change.

**How this sits with the monorepo RFCs.** The [monorepo and app architecture RFC](2026-12-11-monorepo-and-app-architecture.md) put everything Alder builds in one workspace and rejected a repository per app, because a shared crate pinned by git is forbidden by `deny.toml` and a change to the kit would become several pull requests. That stands. A parked app is not built, so it pins nothing and slows no change to the kit, and the parked repository is an archive with history, not a second place where Alder is developed. Parking is the undo that RFC itself names ("a directory splits out again with its history"), and coming back is the import it describes as the reversible direction. The [consolidation RFC](2026-12-27-monorepo-consolidation-and-ui-parity.md) stands too: fewer crates, one kit, and its "fixed core app suite" is now four apps and not seven. What this RFC does reverse is the assumption in both that every app Alder has written stays in the workspace.

### Files

`apps/files` stays in the workspace and in CI and is not built into the image ([#1575](https://github.com/alderlinux/alder/issues/1575)). The three `alder-fileops` crates are not part of the freeze: Settings, Welcome, the updater, the taskbar, the launcher and `alder-config` depend on them. Whether Alder Files returns is decided after M1, when the owner has lived with Nautilus ([#298](https://github.com/alderlinux/alder/issues/298)). The bar it has to clear is what Nautilus already does. Files is frozen and not parked because that is what the owner decided first; frozen keeps it compiling against the kit at the price of every kit change having to carry it.

### Adopted

All five are built on KWin, in the existing crates, and each has one issue.

| Idea | Where it is built | Issue |
| --- | --- | --- |
| The palette | New kinds and filters in the launcher's model (`crates/alder-shell-model/src/launcher.rs`) and the existing `shell/alder-launcher` surface | [#1556](https://github.com/alderlinux/alder/issues/1556) |
| The shortcut guide | A two-level machine in `alder-shell-model`, a layer-shell panel in `shell/`, commands from `alder-command` and KWin's actions | [#1577](https://github.com/alderlinux/alder/issues/1577) |
| Grove provenance | The PID that `alder-kwin` already records, carried into the shell's `Window`; a pure classifier; `grove_name_from_title` deleted | [#183](https://github.com/alderlinux/alder/issues/183) |
| Display revert | A pure trial machine; KScreen at the edge; the shell asks the question | [#1553](https://github.com/alderlinux/alder/issues/1553) |
| Clipboard history | A pure admission function; a watcher over `ext_data_control_v1`, which KWin offers and `alder-kwin` already uses for screenshots | [#1557](https://github.com/alderlinux/alder/issues/1557) |

The browser tab bridge is deferred as an optional later item ([#1558](https://github.com/alderlinux/alder/issues/1558)).

The leader key of the guide (Super and Space), the rule that Super alone opens the palette, and the guide's two levels are proposals drawn in the mockups. They are provisional.

### Dropped

The niri cutover and everything that existed for it: `alder-desk` and its kernel, the `desk` command line and its record formats, the 38 px bar, `greetd` and a new greeter, the 28-task completeness basis as a gate, and the removal of KWin and Plasma's services from the image.

### The condition that reopens this

One thing reopens the compositor question: **KWin failing suspend, several monitors or the lock screen on the owner's own hardware at M1**, in a way Alder cannot fix or get fixed upstream. The M1 gate ([#1576](https://github.com/alderlinux/alder/issues/1576)) is where that is tested and answered.

If it is reopened, the new proposal has to count a cost the 31 December one did not: on a compositor where every window fills the height of the screen, Alder's apps would each need their layout redesigned for that shape. That is the owner's judgement from the redrawn scenes, and it stands beside the hardware condition as part of any later comparison.

### Provisional: the owner reviews later

Both reviews recommended these. The owner has not ruled on them one by one.

- **The window decoration and KWin effects leave the near-term scope.** The C++ fork of Breeze's decoration and the QML effects (window motion, the overview) are parked, not cancelled. KDE and X11 windows keep Breeze's frame in Alder's colours.
- **gripsack, collet, strop and haft are not baked into the image.** No decision to bake them has been made ([#1550](https://github.com/alderlinux/alder/issues/1550)).
- **A declarative grove specification (`grove.toml`)** is a candidate that needs its own RFC ([#1561](https://github.com/alderlinux/alder/issues/1561)).
- **The system monitor is GNOME System Monitor**, subject to the packaging check in its issue.
- **The parked repository's name and shape** (`alderlinux/alder-parked`, one repository, archived once filled), as described under [Parked, not deleted](#parked-not-deleted).
- **The five principles under [Keeping doors two-way](#keeping-doors-two-way)** are the drafter's reading of the owner's instruction, and the shape that delivers them is not designed here.
- **The [KWin platform RFC](2026-12-10-kwin-platform.md) stays a draft.** That was its status before 31 December. The choice of KWin is accepted here; the rest of that text, which includes the decoration fork, is not accepted by this RFC.

## Compatibility and reversibility

Nothing has been installed on real hardware, and the two public ISOs are pre-alpha, so no installed machine is owed a migration. An image built after the cuts differs from the second ISO in these ways: text files, folders and the process list open in GNOME's apps; `dev.alderlinux.Editor`, `dev.alderlinux.Monitor`, `dev.alderlinux.Admin1` and the backup service's bus name are gone; a backup drive written by the old engine stays readable as plain folders and the new repository sits beside it.

Undoing a cut means importing the app back from the parked repository, porting it to the shared crates as they then are, and naming it for its role in the image ([Parked, not deleted](#parked-not-deleted)). That cost grows with every change to the shared crates, which is why the cuts were chosen among apps whose replacements exist today and why the principles for keeping it small are written down. Undoing the Files freeze is one change to the image. Undoing the compositor decision is the reopening described above.

## Alternatives

- **The 31 December proposal as written.** Declined for the reasons under [The evidence](#the-evidence).
- **Keep all six apps.** This was the plan of 12 December. It spends most of the project on apps that exist elsewhere while the shell, which nobody else can supply, waits.
- **Cut Terminal and Groves' app as well**, as the 31 December proposal did. The owner keeps both. Terminal carries the grove on every tab, which a borrowed terminal would not. The 31 December count for Groves' window (27,000 lines) was the whole of `apps/groves`; the window itself is `apps/groves/app`, 10,388 lines, and the rest is the backend, the model and the init.
- **Delete the cut apps.** Simplest, and git history would keep them. The owner declined: history that nobody can find is as good as gone, and the apps are meant to be judged again.
- **Keep the cut apps in this repository, outside the workspace.** One repository, and history stays put. It leaves 53,000 unbuilt lines in every checkout and search, and a directory that looks alive. The owner asked for a separate repository; the structure RFC may revisit it.
- **Freeze the cut apps as Files is frozen.** They would keep compiling. Every change to the kit would then have to carry about 75,000 lines that ship nowhere.
- **Park Alder Files now as well.** It is the largest single saving. The owner prefers to decide after living with Nautilus; a freeze costs CI time and slower kit changes, and nothing else.
- **Keep Alder Files in the image.** A file manager without a menu on a file is not one the owner can live in.

What would change the choice: the M1 gate failing on the three conditions; or a borrowed app turning out not to take Alder's colours and type well enough to sit beside Alder's own, which the cut issues check with screenshots.

## Evidence and rollout

Checked, by reading the tree at `3d41e168`: the line counts; the dependency edges named above, from each crate's `Cargo.toml`; the lines cited in `alder-kwin`, `grove_pill.rs`, `browser.rs`, `docs/kwin-findings.md`, `docs/landscape.md` and the second ISO's receipt; that `image/Containerfile` builds and installs Editor, Monitor, Files, the backup service and the admin helper today; that KWin's `ext_data_control_v1` is already used by `crates/alder-kwin/src/clipboard.rs`; that the GtkSourceView schemes are already generated and shipped.

Not checked: whether Fedora packages rustic; which system monitor is best packaged; how Nautilus and GNOME Text Editor look under the bridge on a running system (scenes `26` and `26b` are drawn from knowledge of the apps, not from screenshots); anything at all on real hardware. Each is the first step of its issue.

The order of work is the order of the milestones: the cuts, the native install, the new surfaces, living in it. The start-here issue ([#1579](https://github.com/alderlinux/alder/issues/1579)) names what to pick up first. The milestones as they stood before 1 January are recorded in [#1569](https://github.com/alderlinux/alder/issues/1569).

## Unresolved questions

None blocks acceptance. Open, and the owner's to answer when they come up:

1. The five items under [Provisional](#provisional-the-owner-reviews-later).
2. After M1: does Alder Files return, and on what terms?
3. Do the palette and the shortcut guide need RFCs of their own once built? Their issues carry the claims; this RFC assumes that is enough.

## Decision log

2026-12-31: Three RFCs were drafted and marked accepted: the [world model](2026-12-31-world-model-and-desktop-completeness-basis.md), [niri and `alder-desk`](2026-12-31-niri-compositor-and-desk-control-plane.md) and the [ownership ladder](2026-12-31-ownership-ladder-and-app-decommissioning.md).

2027-01-01: Two independent reviews reported that the compositor change rested on errors of fact and that the saving was in the apps.

2027-01-01: **Owner: accepted the direction recorded here**, in conversation with the coordinating agent, who relayed it to the drafter: KWin and the GTK 4 shell stay; niri is declined, to be reopened only if KWin fails suspend, several monitors or the lock screen on the owner's hardware at M1; Editor, Monitor and the backup engine are cut; Nautilus ships and Alder Files is frozen until after M1; the palette, the shortcut guide (the owner's own idea), PID provenance, the display revert and clipboard history are adopted on KWin; the tab bridge is deferred. Status is `accepted` on that basis.

2027-01-01: Owner, after comparing the redrawn scenes on both desks: Alder's apps are drawn as floating windows and look unnatural stretched to a full-height column; adopting niri later would mean redesigning every app's layout. Recorded as a reason for declining and as a cost of any reopening.

2027-01-01: **Owner: the cut apps are parked, not deleted.** Some of them look far better than the borrowed apps, Monitor above all. The cut is not reversed: get something out first and see from there. The implementations go to a separate repository for now, and the repository structure is to be rethought so that Alder does not end up with one-way-door decisions. Recorded as [Parked, not deleted](#parked-not-deleted) and [Keeping doors two-way](#keeping-doors-two-way). The repository's name and shape and the five principles are the drafter's and provisional.

2027-01-01: The three RFCs of 31 December are superseded by this one. Of the seven they superseded, four return to their earlier status and three (Editor, Monitor, Home backup) are superseded by this one. The items under Provisional are the drafter's, on the reviews' recommendation, and await the owner.
