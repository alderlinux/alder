---
rfc: "2026-12-12-alder-terminal"
title: "Alder Terminal: VTE with Alder's skin, groves first"
status: accepted
implementation: in-progress
authors: [Claude]
created: 2026-12-12
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/297
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Alder Terminal: VTE with Alder's skin, groves first

**Accepted.** The owner approved this RFC in advance on 12 December 2026 and asked for the work to start; each open question below was settled on the drafter's recommendation, as the [decision log](#decision-log) records. Tracking issue: [#297](https://github.com/alderlinux/alder/issues/297); this RFC's own issue is [#361](https://github.com/alderlinux/alder/issues/361). The scaffold and the model are on `main` ([#362](https://github.com/alderlinux/alder/issues/362), [#364](https://github.com/alderlinux/alder/issues/364)); no terminal has run a shell yet, and nothing here has been seen in a session.

This RFC is written from the milestone's issues, the mockups `16` to `16g` and `design/v3.md`. It does not redesign them. Where it adds something an issue does not say, it names the issue that carries it.

## Summary and motivation

Alder Terminal (`dev.alderlinux.Terminal`) is the desk's terminal. [VTE](https://gitlab.gnome.org/GNOME/vte) (`vte4`, GTK 4) owns the cell grid, as the one backend: no libghostty and no renderer of Alder's own (owner, 12 December 2026). Alder owns everything around the grid: the window, tabs, splits, the new-tab menu, search, the palette, the quick terminal and the preferences page.

The reason to own it is groves. On an image-based system the host's shell can do little, so the prompt a person meets should belong to a grove. A terminal Alder does not own cannot know what a grove is; this one opens in the default grove, labels every tab and split with its grove, starts a stopped grove on the way in, and keeps the host one quiet entry away as "Alder (system)".

This RFC decides what an issue alone cannot:

1. How the shell's marks (the folder, a command's start, end and status) reach the app through VTE.
2. Terminal's claims, before its design.
3. The interfaces it owns: its bus name and command line, its configuration area, its state.
4. The **replacement test**. The image ships no terminal today (owner, 12 December 2026: no Ghostty, no stand-in), so there is nothing to replace: the test is the bar a first terminal must clear, and Terminal ships as soon as it clears it ([#377](https://github.com/alderlinux/alder/issues/377)).

**Outside this RFC:** the backend choice (decided), the default grove's rule ([#184](https://github.com/alderlinux/alder/issues/184), Groves'), the shell prompt itself ([#282](https://github.com/alderlinux/alder/issues/282), shipped), and anything VTE does not do (Kitty graphics, a GPU renderer).

## Observable behaviour

Each line names the mockup and the issue that builds it.

- **A new window or tab opens in the default grove** (`16-terminal`, [#367](https://github.com/alderlinux/alder/issues/367)). The tab shows the grove's monogram and name, then the title; the current tab is underlined in the grove's colour ([#366](https://github.com/alderlinux/alder/issues/366)). A stopped grove is started first, and the tab says so while it waits.
- **The host is "Alder (system)"**, with a lock and a hatched band, reached from the new-tab menu, last and set apart (`16c`, [#368](https://github.com/alderlinux/alder/issues/368)). It is where `bootc` and updates are run and little else.
- **With no grove, or with Groves not answering,** an untargeted tab opens on the host and nothing errors. The first time, the band offers once to make a grove in Groves (`16g`, [#375](https://github.com/alderlinux/alder/issues/375)).
- **Splits** carry a small label with their grove (`16b`, [#369](https://github.com/alderlinux/alder/issues/369)). **Search** runs over the scrollback with its matches marked on the scroll edge ([#370](https://github.com/alderlinux/alder/issues/370)).
- **Every command is a block** with a bar in the gutter: moss when it succeeded, brick with its exit status when it failed, and its time when it took over a second ([#372](https://github.com/alderlinux/alder/issues/372)). A command that ran ten seconds or longer and finishes in a hidden tab marks the tab and raises one notification. Where the shell sends no marks there is no gutter: absent, never wrong.
- **A path in the output opens in Editor at its line; a URL opens in the browser** ([#373](https://github.com/alderlinux/alder/issues/373)). A path printed inside a grove is that grove's file.
- **The palette** (Ctrl+Shift+P) lists every command; a grove's name gathers its actions, its tabs and the commands run in it this session (`16e`, [#374](https://github.com/alderlinux/alder/issues/374)).
- **The quick terminal** (F12) drops from the top edge in the default grove (`16f`, [#376](https://github.com/alderlinux/alder/issues/376)).
- **Preferences** are Terminal's own page (`16d`, [#760](https://github.com/alderlinux/alder/issues/760); owner, 12 December 2026 on [#444](https://github.com/alderlinux/alder/issues/444)) over a text file the person can also edit by hand.
- **Closing** a tab, pane or window while a command is running asks first ([#759](https://github.com/alderlinux/alder/issues/759)).
- **Other apps open a terminal through it**: "Open in Terminal" in Files, Groves and the launcher arrives at Terminal's door ([#479](https://github.com/alderlinux/alder/issues/479)), and a program that asks for the desk's terminal with a command gets a tab running it ([#758](https://github.com/alderlinux/alder/issues/758)).

Before: the image has no terminal, and Groves' "Open terminal" says "No terminal installed yet". After: one terminal, Alder's.

### What Terminal is not

One job, one app (`design/v3.md`, principle 8). Terminal runs shells. It does not create, stop or configure a grove (Groves does; "New grove" opens Groves), it does not edit files or browse folders (it hands a path to Editor or Files through `alder-apps`), it does not hold desk settings (Alder Settings does), and it never talks to Podman: a tab in a grove is `groves enter <name>` as the tab's child.

## Claims and acceptance tests

Claims come before the design. Terminal has no kernel crate: its decisions are a sans-IO machine in `alder-terminal-model` (ring 1), `step(state, event) -> (state, command)` with `view()`, and every claim is about that machine or a pure parser beside it. None is proved; the strengths are the targets, and `docs/verification.md` lists each as "Not written" until its test carries the ID.

| Claim | Statement | How |
| --- | --- | --- |
| TM1 `tree_is_valid` | Whenever a tab exists exactly one pane is focused. Closing any pane leaves a valid tree; closing the last pane closes its tab; closing the last tab asks the window to close. | Property-tested (#364; the tests exist and take the ID when this claim is recorded) |
| TM2 `grove_first` | A new tab that names no place opens in the default grove when Groves reports one. It opens on the host only when the person chose the host, when there is no grove, or when Groves does not answer. No sequence of port answers produces an error state or no tab. | Property-tested against the scripted `Groves` fake (#367) |
| TM3 `host_is_marked` | A session on the host is shown as "Alder (system)" with the lock, in every tab, pane label and menu row; a session in a grove never is. | Property-tested over `view()` |
| TM4 `targets_ordered` | The new-tab menu lists the default grove first, the other groves by name, and the host last, each once. | Property-tested (#368) |
| TM5 `blocks_are_what_was_marked` | For every sequence of marks, well formed or not, the blocks are a function of it: a block has a status only if an end mark carried one, a duration only if both its start and end were seen, and an end with no start makes no block. With no marks there are no blocks. | Property-tested (#372) |
| TM6 `one_notification` | A finished command raises at most one notification, and only when it ran at least the configured time in a pane that was not visible when it ended. | Property-tested over a logical clock |
| TM7 `path_is_total_and_confined` | The path recogniser returns for every input and never panics. A path recognised in a grove's session resolves under that grove's home or is refused; it never names another grove's file or a host path outside it. | Property-tested and fuzzed (#373); rests on P3b |
| TM8 `door_is_a_new_tab` | A door produces exactly the events a new tab in that place and folder produces; an argument the door's parser refuses changes nothing. | Tested per case (#479); rests on OP3 |
| TM9 `offer_once` | The first-run offer is shown at most once per account, and state that cannot be read is treated as "already shown". | Property-tested (#375) |
| TM10 `no_silent_kill` | No close command is produced for a session with a running command without the dialog's answer for that close. | Property-tested (#759) |

Claims Terminal relies on and does not restate: KB1 to KB3 (its command table and palette), OP1 to OP4 (handoff), P9 and P3b (`Location`), CF1 to CF4 (its configuration), Q7 (durations).

Assumed, not proved: that VTE interprets what programs print as a terminal should; that `groves enter` places the child in the grove named; that the shell sends the marks the profile is written to send.

### Acceptance tests

In the development VM, on an image built from `main`, with two groves (`work`, the default, and `rust`).

1. Open Terminal from the taskbar. The prompt is `[user@work …]$`; the tab shows `work`'s monogram and name.
2. Stop `work` in Groves and press Ctrl+Shift+T. The tab says the grove is starting, then shows its prompt. Nothing is typed into a shell that is not ready.
3. Stop Groves' service and open a tab. It opens as "Alder (system)" with the lock and the band, and no error is shown. Start Groves: the next tab opens in `work`, with no restart of Terminal.
4. Run `false`, then `sleep 2`. The first block is brick with `1`; the second is moss with `2.0 s`. Run `sleep 12` and switch tabs: when it ends the tab shows a check and one notification arrives.
5. Print `src/lib.rs:112:5` from a build in `rust` and Ctrl+click it. Editor opens `~/Groves/rust/…/src/lib.rs` at line 112.
6. From Files, in a folder of `rust`, choose "Open in Terminal". A tab opens in `rust`, in that folder, in the running Terminal.
7. Edit `~/.config/alder/apps/terminal.toml` by hand: change the size. Every open tab follows without a restart. Write a mistake: the tabs keep the last good values and Terminal says which line.
8. Boot the previous image (A → B → A, [#252](https://github.com/alderlinux/alder/issues/252)). Terminal on the older image starts with the newer image's file and state, and shows no error.

## Design and boundaries

### Crates

| Crate | Ring, tier, layer | Holds |
| --- | --- | --- |
| `alder-terminal-model` (`apps/terminal/model`) | 1, core, model | The state of windows, tabs and the pane tree; `Target` (a grove with its selected identity or the host, which the model does not interpret); blocks from marks; the path recogniser; the new-tab targets; the providers for the palette; the configuration area `apps/terminal` as an `alder_config::Schema`; the door as an event; fixtures. Depends on `alder-view`, `alder-command`, `alder-config`, `alder-apps`, `groves-core`, `alder-domain`. No toolkit, no clock, no filesystem. |
| `alder-terminal` (`apps/terminal/app`) | 4, edge, app | The `AdwApplication`, the window and its widgets from `alder-ui`, the `backend` module, and the wiring: `groves-client` behind the `Groves` port ([#439](https://github.com/alderlinux/alder/issues/439)), `alder-config-gio` behind `ConfigStore`, `alder-apps-gio` behind `Launcher`, `alder-log`. |

No shared crate is added. Nothing outside `apps/terminal/` depends on either crate (R5).

**The backend.** `backend` is a thin trait with two implementations: `backend::vte`, the only module that names a VTE type, and `backend::scripted`, which replays recorded output and events with no PTY and no display ([#365](https://github.com/alderlinux/alder/issues/365)). The trait exists for the tests, not to make the backend swappable. It covers what the chrome needs: spawn a command with an environment and a folder, a widget to place, title and folder changes, the marks, child exit with its status, copy and paste, font and colours, search, and whether something besides the shell is running.

**Starting processes.** `alder-terminal` starts its tabs' children, so it joins `[spawn]` in `rings.toml` ("Terminal's backend", which the table's comment already expects) in the pull request that adds `backend::vte`. It starts exactly three things: the person's shell on the host, `groves enter <name>` with the [entry arguments below](#what-terminal-owns), and, provisionally ([decision log, 2026-12-20](#decision-log)), the caller-provided host argv of `-- COMMAND…` or `-e`: verbatim, as given, parsed before the door; never a shell string, never combined with a place, a folder or a forwarded door; never logged, reconstructed or replayed, and never offered by the palette. Everything else it wants opened goes through the `Launcher` port.

**Colours and font.** The grid's colours come from `color.terminal` in `design/tokens.json`, light and warm charcoal, and the font is the tokens' mono family. The ordered sixteen colours and the cursor are not in `alder-tokens` yet ([#729](https://github.com/alderlinux/alder/issues/729)); Terminal takes that mapping from the tokens and does not invent one.

**Logging.** `alder_log::init` first in `main`. Terminal never logs what is typed, what is printed, a command line or the clipboard.

### How the shell's marks reach the app

This is the question [#361](https://github.com/alderlinux/alder/issues/361) asks the RFC to settle.

What was checked, by reading VTE `master` (0.85.0) from its GitHub mirror and the `vte4` crate 0.10.0 on 12 December 2026. Nothing was run, and the VTE version in the image's Fedora was not looked up.

- **The folder.** OSC 7 sets VTE's `vte.cwd` property (`current_directory_uri` in the crate). This works today.
- **OSC 133 does not carry what the gutter needs.** In `src/vteseq.cc`, `A`, `B` and `C` only mark the following cells as prompt, command or output, with no public signal; **`D` is ignored**, so the exit status in `OSC 133;D;<status>` never reaches an application.
- **VTE's own route is terminal properties**, set by the shell with OSC 666 (`src/vte.sh.in`, `src/termpropsregistry.cc`): `vte.shell.preexec` and `vte.shell.precmd` are signals with no value, and `vte.shell.postexec` is an unsigned integer, the exit status. The crate exposes `connect_termprop_changed` and `termprop_uint` behind its `v0_78` feature.
- **The image's bash profile does not send them.** Under VTE it sends no marks of its own and replaces `PS1`, which drops the marks `vte.sh` had added; in a grove `vte.sh` may not exist.

So:

1. **Terminal reads terminal properties, not OSC 133.** `backend::vte` turns `vte.shell.preexec`, `vte.shell.postexec` (with its status) and `vte.shell.precmd` into the model's mark events, and `vte.cwd` into a folder change. It needs VTE 0.78 or later; the pull request for [#365](https://github.com/alderlinux/alder/issues/365) states the version the image has.
2. **Alder's bash profile is the one sender**, on the host and in every grove: it keeps OSC 7 and OSC 133 for any terminal that reads them, and adds the three properties under VTE ([#757](https://github.com/alderlinux/alder/issues/757)). #372 is built against the trait and the scripted fake and does not wait for it; the real marks are checked in the VM, as real groves are in #439.
3. **Time is Terminal's.** The properties carry no time. Ring 4 stamps each mark as it arrives and passes the instant to the model as part of the event, so a duration is the gap between `preexec` and `postexec` as Terminal saw them. It can exceed the command's own time by the pipe's delay; the gutter shows it only above one second.
4. **Where a block sits.** The model knows a block's order, status and time. Its row is the backend's: the cursor's row when the mark arrived. If VTE cannot give a stable row once lines scroll out of the scrollback, the bar for that block is not drawn.
5. **Absent, not wrong.** A shell that sends nothing (zsh today, a remote host over `ssh`, a grove whose profile was replaced) has no gutter and no notification, and nothing else changes. The same holds for a duplicate or missing mark (TM5).

The command's text is not a property. The palette's "commands you ran in it" reads the command line from the grid when `preexec` arrives, keeps it in memory for the session and never writes it to disk; if the text cannot be read, that group is absent.

### What Terminal owns

| Thing | Shape |
| --- | --- |
| Bus name and application id | `dev.alderlinux.Terminal`, owned by `alder-terminal` in `rings.toml` `[bus]`. A single-instance, D-Bus activatable `GApplication`: a second launch reaches the running one. It exports no interface of its own beyond `GApplication`'s. |
| Command line | The door, `--place host` or `--place grove=NAME` (with `--expect GROVE_ID:CONTAINER_ID` or `--expect adopted:CONTAINER_ID` for a selected grove), then `--folder PATH`, parsed by `alder_apps::door` and nothing else (#479). `-- COMMAND…` and `-e` for a program that asks for a terminal with a command, on the host (#758). `--scheme`, and `--fixture` behind the `fixture` feature, which no image enables. |
| Desktop entry | `dev.alderlinux.Terminal.desktop`, with the keys `xdg-terminal-exec` reads, and the first place in the image's `xdg-terminals.list` (#377). |
| Command table | Generated to `/usr/share/alder/commands/dev.alderlinux.Terminal.json` (#374). |
| Configuration | The area `apps/terminal`: `~/.config/alder/apps/terminal.toml`, below. |
| State | `~/.local/state/alder/terminal/state.toml`, below. |
| Notifications | Sent through `GApplication`, the protocol every app uses. |

**[Grove handoff](2026-12-14-groves-authority.md#entry-and-folders)** ([#1008](https://github.com/alderlinux/alder/issues/1008), #479). Keep the same typed target through any `StartJob(target)`, cold or forwarded activation and the pending tab's watch. Use Groves' entry formatter to pass the same `--expect` and any `--folder PATH` to `groves enter NAME` as separate arguments. Groves verifies identity and sets the absolute in-grove directory, not the host child's working directory. Only a missing in-scope folder falls back to that grove's verified home with a visible notice. Refuse unsafe or unverifiable requests and unsupported handoffs; never downgrade a selection to a name or fall back to the host. TM2 still applies to untargeted tabs.

### Configuration

Where the issue template says "GSettings schema", the answer is this file. The area is declared in the model as an `alder_config::Schema` (a type, a default and a one-line description per key), read through `ConfigStore` and followed live; the commented default file is generated into `/usr/share/alder/defaults/apps/terminal.toml` and the reference page lists it ([configuration RFC](2026-12-12-config-in-dotfiles.md), #374). The keys are `16d`'s controls:

```toml
# ~/.config/alder/apps/terminal.toml

[tabs]
when-stopped = "start"        # "start" the grove, or "ask"
without-grove = "host"        # "host": open Alder (system) and offer to make a grove; "groves": open Groves
colour-by-grove = true        # the line under the current tab, and the split labels

[text]
font = ""                     # empty: Alder's mono family
size = 13.5                   # points; Ctrl + and Ctrl - change one window and are not saved
ligatures = true

[colours]
theme = "desk"                # "desk" follows the desk; "light" is Alder Light; "dark" is Alder Dark

[cursor]
shape = "block"               # "block", "bar" or "underline"
blink = false                 # when true, stops after 10 seconds without typing

[commands]
marks = true                  # the gutter: status, and the time when over a second
notify = true                 # a notification when a command finishes in a hidden tab
notify-after = 10             # seconds it must have run

[scrollback]
lines = 10000
```

Three things are not keys. **The default grove** is Groves' setting, read through the `Groves` port; Terminal keeps no copy, and `16d`'s "Open in" opens Groves to change it. **Shortcuts** that differ from the defaults live where the configuration RFC puts every app's, and are refused when ambiguous (KB1). **The palette of sixteen colours** is the tokens'; there are two themes because Alder has one light and one dark.

### State

`~/.local/state/alder/terminal/state.toml` holds what is not a choice: whether the first-run offer was shown, and the last window's size. It is a persisted shape, declared when `tauten-persisted.lock` exists. An older Terminal after a rollback ignores keys it does not know; a file that does not parse is treated as empty except that the offer counts as shown (TM9), and is rewritten on the next change. No command, output or scrollback is ever written to disk.

### The quick terminal

The same process and the same model, with a second kind of window: a layer surface from the top edge, toggled by a global shortcut that KWin owns ([#376](https://github.com/alderlinux/alder/issues/376), not `astra-ok`). It makes `alder-terminal` the one app that enables `alder-ui`'s `shell` feature (the issue calls it `layer`) and so links gtk4-layer-shell, which the architecture RFC says no app does. That exception is recorded here and in `rings.toml` (#376). As built: F12 is registered with KWin's `kglobalaccel` by the running Terminal, as the launcher does for Super (`docs/kwin-findings.md`); the same toggle is the app action `toggle-quick`. The quick window is a second `Window` over a second `State`, created on the first toggle and hidden, not destroyed, by F12 or by its last tab closing, so its tabs survive between uses and the process stays while it exists. Unverified: F12 pressed while no Terminal process runs does nothing, because KWin has no way to start the app for a key the app registered at run time ([#1201](https://github.com/alderlinux/alder/issues/1201)).

### In the image

Under `/usr` only: `/usr/bin/alder-terminal`, the desktop entry, icon, D-Bus service file, command table and the default configuration file. Nothing in `/etc` or `/var`. Remove `/usr/libexec/alder-terminal` when Terminal ships (#377), but [retain `groves default`, `groves default set NAME` and `groves default clear`](2026-12-14-groves-authority.md#the-default-and-rollback) as user commands. Terminal reads the live default through the `Groves` port, not the CLI.

## Compatibility and reversibility

- **An installed machine** gains a terminal where there was none. No other terminal's settings exist to migrate.
- **An existing grove** is entered as it is. A grove made before [#757](https://github.com/alderlinux/alder/issues/757) has the older profile and shows no gutter until its profile is refreshed; nothing else differs.
- **Rollback.** The older image reads the newer file and state tolerantly (CF4, and the rule under State); the drill carries Terminal's state (#377).
- **Undoing the decision.** Everything Terminal-specific is in `apps/terminal/`. Shipping another VTE terminal instead means changing the desktop entry the image registers and losing the grove integration. The backend trait is thin on purpose; replacing VTE would be a new RFC.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Ship Ptyxis or GNOME Console, themed | Works on day one, and VTE-based like Terminal. Neither knows a grove from Alder's port, both bring their own preferences and tab chrome, and the owner decided against stand-ins. |
| Ghostty, or libghostty with an Alder renderer | Decided against by the owner on 12 December 2026: a second text renderer on the desk and the largest single piece of work in the project. |
| Read OSC 133 by parsing the PTY stream beside VTE | Gives `D`'s status without touching the profile, and means a second escape-sequence parser that must agree with VTE's about every byte. The profile is Alder's file; adding three properties to it is smaller and exact. |
| Ask VTE upstream to publish OSC 133 `D` | The right long-term fix and worth an upstream report. Terminal cannot wait for a release that has it. If VTE publishes it, the profile's OSC 666 lines can go. |
| Terminal links `groves-engine` to enter a grove | Two writers on one grove. The architecture RFC's one-writer rule forbids it, and `groves enter` already exists. |
| The quick terminal as a second binary | Keeps layer-shell out of the app, and gives two processes, two sets of tabs and two readers of one file. One exception to a linking rule costs less. |

What would change the choice: VTE dropping a platform Alder needs, or a measured latency on reference hardware that the polish programme's budget rejects.

## Evidence and rollout

**Checked, on 12 December 2026.**

- Read: the milestone's issues (#362 to #377, #439, #479), #297, #184, #282, #433, #444; `design/v3.md`; the mockups `16` to `16g` (looked at `16d` for the keys); `apps/terminal/model` on `main`; `alder_apps::door`; `rings.toml`; `image/rootfs/etc/profile.d/zz-alder-prompt.sh`; `image/Containerfile`'s package comments.
- Fetched and read: VTE `master` at 0.85.0 from `github.com/GNOME/vte` (`src/vteseq.cc`, `src/vte.sh.in`, `src/termpropsregistry.cc`), and VTE's documentation page for `vte.shell.postexec`. Read locally: the `vte4` crate 0.10.0.
- Not run: any terminal, VTE, the VM. Run by #757, on a real interactive bash on a pty in the Fedora 45 container with `vte-profile` 0.84.1 (`vte.sh` read in full): the profile's exact bytes, with and without `vte.sh`; `vte.sh`'s hooks are removed, so each mark is sent once. Not verified: the VTE version in Fedora 45; that `VTE_VERSION` crosses `groves enter` (#757 passes it through `enter_spec`, as it does `TERM`; read, not run in a grove); that a block's row can be recovered from VTE after scrolling; which keys the image's `xdg-terminal-exec` reads; VTE's latency against the polish programme's budget.

**Rollout**, in the milestone's order. Each step is one issue and one pull request.

1. M1, the skeleton: the backend (#365, after #729), the window (#366), the default grove and the host (#367), real groves (#439).
2. What the replacement test also needs: the door (#479), a command from the command line (#758), the question before closing (#759), stored preferences (#374), the profile (#757).
3. **Ship** (#377) when the replacement test passes.
4. What ships as it lands afterwards, each absent until then and never half-shown: the new-tab menu (#368), splits (#369), search (#370), command blocks (#372), paths and links (#373), the first-run offer (#375), the preferences page (#760), the quick terminal (#376).

### The replacement test

There is no predecessor in the image, so this is the bar for shipping a first terminal. Terminal enters the release image when every row passes in the development VM on an image built from `main`, with the result of each row recorded in `docs/evidence/apps/terminal/replacement.md`. It ships as soon as they pass: the rows are what a person needs from a terminal every day, and nothing in step 4 above is among them. Where a comparison helps, Ptyxis is installed in the VM for the run and removed afterwards; it is never in an image.

| # | A person wants to | Passes when |
| --- | --- | --- |
| 1 | Get a shell | Terminal opens from the taskbar and the launcher in under a second in the VM, in the default grove, with the prompt of #282. |
| 2 | Reach the host | "Alder (system)" opens from the new-tab button, is marked with the lock and the band, and `sudo bootc status` runs there. |
| 3 | Work with no grove, and with Groves down | Both open the host with no error (acceptance tests 2 and 3). |
| 4 | Type, in their language | Text, dead keys and a compose sequence arrive; an input method commits text (say which was tried); pasted text with newlines is bracketed, so a shell does not run it line by line. |
| 5 | Copy and paste | Selection by drag, by word and by line; Ctrl+Shift+C and Ctrl+Shift+V; the primary selection with the middle button; copying from Terminal into a GTK app and a Chrome field and back. |
| 6 | Scroll back | 10,000 lines by default, by wheel, touchpad and Shift+Page Up; the view stays put while output arrives; `clear` and Ctrl+L behave as in any terminal. |
| 7 | Run full-screen programs | `vim`, `less`, `htop`, `tmux` and `nano` draw correctly, switch to and from the alternate screen, follow a window resize, and receive the mouse where they ask for it. |
| 8 | See text as it is | `vttest`'s cursor and character-set pages pass as they do in Ptyxis on the same VTE; wide characters, combining marks and emoji occupy the cells `wcwidth` says; 256 colours and true colour show; bold, italic, underline and strike show. |
| 9 | Read it | Alder Light and Alder Dark both meet the contrast claim (T1) for the sixteen colours on their ground; the theme follows the desk when it changes, with tabs open; the font is the tokens' mono family at the configured size, and Ctrl +, Ctrl − and Ctrl 0 work. |
| 10 | Keep several things open | Ctrl+Shift+T, Ctrl+Shift+W, Ctrl+Page Up and Page Down; each tab shows its grove; a tab's title follows the program. Twenty tabs open and close without a leak that `alder-proc` can see after five minutes. |
| 11 | Trust the keys | Ctrl+C, Ctrl+D, Ctrl+Z, Ctrl+R, Ctrl+T and Alt+letter reach the program in the tab; no Terminal shortcut takes a key a shell uses without Shift. Every Terminal command is in the palette's table (KB2), even before the palette is drawn. |
| 12 | Not lose work | Closing a tab, a pane or the window with a command running asks first (TM10); a tab whose shell exits closes, and one whose command was given on the command line stays to be read. |
| 13 | Open links | Ctrl+click on a URL opens the browser; an OSC 8 hyperlink shows its target before it is followed. |
| 14 | Work over `ssh` and in `sudo` | An `ssh` session to another machine, and `sudo -i` on the host, behave as in any terminal, with no gutter and no error where marks stop arriving. |
| 15 | Be opened by the rest of the desk | Groves' "Open terminal", Files' "Open in Terminal" and the launcher's offer open a tab in the right place and folder in the running instance (#479). |
| 16 | Be the desk's terminal | `xdg-terminal-exec` with no argument opens Terminal, and with a command opens a tab running it (#758); a desktop entry with `Terminal=true` starts through it. |
| 17 | Change a setting | Editing `apps/terminal.toml` changes open tabs; a mistake keeps the last good values (acceptance test 7). The preferences page is not required. |
| 18 | Take a heavy stream | `cat` of a 100 MB text file finishes, the window stays responsive, and Ctrl+C stops it within a second. Typing latency is measured on a reference machine and recorded against the polish programme's budget; a miss is an issue that blocks 1.0, not this test. |
| 19 | Use it without a mouse, and with a screen reader | Every action in rows 1 to 16 has a keyboard path; the tabs, buttons and menu have accessible names; the grid is exposed through VTE's accessibility support, switched on. |
| 20 | Survive an update and a rollback | A → B → A with Terminal's file and state written under B (acceptance test 8). |

Not in the test, on purpose: command blocks, splits, search, the palette's window, the first-run offer, the preferences page and the quick terminal. They are drawn, they are the milestone's, and each ships when it is done. Until then its parity points are listed as deferred in #377's pull request; the mockups stay the contract for what each must be when it arrives. Also not in the test because Terminal does not do them: Kitty graphics, ligature shaping beyond what VTE gives, a GPU renderer.

## Unresolved questions

None remain. Each had a recommendation, and each was accepted on 12 December 2026 (see the decision log). They are kept as the record of what was open.

1. **How do the marks reach the app?** *Decided: through VTE's terminal properties, with Alder's bash profile as the one sender (#757); OSC 7 for the folder; OSC 133 is still sent for other terminals but Terminal does not read it. Where a mark is missing the feature is absent.*
2. **What is the replacement test, with nothing to replace?** *Decided: the twenty rows above, the bar for a first terminal. Terminal ships when they pass. Command blocks (#372) are not among them, so #377 is blocked by #361, #366, #367, #439, #479, #374, #757, #758 and #759, and no longer by #372. The parity points of surfaces not yet built are deferred in #377's pull request.*
3. **The schema.** *Decided: the area `apps/terminal` with the keys above. The default grove is not a key. No GSettings.*
4. **Which key opens a tab?** `16d` draws "Ctrl T" for a new tab and Ctrl+Shift+T for "New tab in another grove"; #366 and #367 build Ctrl+Shift+T for a new tab in the default grove. Ctrl+T belongs to the shell (it transposes characters) and to programs in the tab. *Decided: the issues stand. Ctrl+Shift+T opens a tab in the default grove; another grove is chosen from the new-tab menu, where each grove shows its key (#368); no Terminal shortcut is a bare Ctrl+letter. The two rows of `16d` are differences for the design owner to redraw (#760).*
5. **Are the commands a person ran kept?** *Decided: in memory, for the session, for the palette. Never on disk and never in a log. The shell's own history file is the record.*
6. **Does closing end a running command silently?** *Decided: no; it asks (TM10, #759).*
7. **Is the quick terminal the same process?** *Decided: yes, with `alder-terminal` as the one app that enables `alder-ui`'s `shell` feature.*
8. **Where does a command given on the command line run?** *Decided: on the host, as "Alder (system)", since the caller is a host program (#758). A command in a grove is asked for through the door and `groves enter`.*
9. **What may Terminal start?** *Decided: the person's shell on the host and `groves enter`, under `[spawn]`; nothing else. Amended provisionally on 2026-12-20: also the caller's own host argv from `-- COMMAND…` or `-e` (#1024, #758); see the decision log.*
10. **When is a hidden command worth a notification?** *Decided: when it ran ten seconds or longer, as `16d` says, and the key `notify-after` changes it.*

## Decision log

2026-12-11: Owner (direction): Alder owns its terminal, "own the skin", so that it can have "grove integration, make the default profile open in one of the containers by default, so you don't even see the base image's Fedora shell at all". The M1 skeleton does not wait for this RFC; shipping in the image does.

2026-12-12: Owner: **VTE (`vte4`) is the one backend.** No libghostty and no renderer of Alder's own. Groves drops its built-in terminal (#433).

2026-12-12: Owner: Alder ships no Ghostty. Alder Terminal is the only terminal, and the image has none until it ships (#459).

2026-12-12: Owner, on #444: Terminal's own preferences page (`16d`) stays in the app; only system settings live in Alder Settings. And the same day: one dark theme, warm charcoal; configuration is plain text in `~/.config/alder` through `alder-config`; names are `dev.alderlinux.*`; logging is `tracing` to the journal; only the crates under `[spawn]` start a process; only Groves talks to Podman; one job, one app.

2026-12-12: Owner: approved this RFC in advance and asked for work on it to start, as relayed by the coordinating agent to the drafter. Status is `accepted` on that basis. The ten questions above each carried the drafter's recommendation; the owner accepted each on 2026-12-12 on the coordinator's recommendation, without reading them one by one. Three change what an issue or a mockup says and are listed in the drafter's report so that they can be reversed: 2 (Terminal ships without command blocks, and #377's blockers change), 4 (two key rows of `16d` are not built as drawn) and 7 (one app links gtk4-layer-shell).

2026-12-14: Owner accepted the [Groves RFC](2026-12-14-groves-authority.md) ([#956](https://github.com/alderlinux/alder/issues/956)). This amends only the default CLI retirement plan and the grove identity and folder handoff. It grants no new launch authority. Implementation of the amendment has not started.

2026-12-20: **Provisional** (owner review deferred, pre-alpha; the owner may reverse it, and only the owner accepts an amendment; #1024, independent review #1035 advises). Question 9 is amended narrowly: Terminal may start **caller-provided host argv**, exactly as given on the command line as `-- COMMAND…` or `-e`, parsed before the door. It is never a shell string (no interpolation, no `sh -c` built by Terminal), never combined with `--place`, `--folder` or a forwarded door (that combination is a usage error and starts nothing), and it adds no command logging, command reconstruction, playback, or new palette launches. A command in a grove is still asked for through the door and `groves enter`. Reason: `xdg-terminal-exec` requires it and replacement rows depend on it, and a terminal that runs the command its caller names adds no authority the caller did not have; deferring would mean rewriting those rows. Row 12 is unchanged: a tab whose command was given on the command line stays to be read after it exits, and closing it while it runs asks (TM10). The #759 half (unknown live jobs, including a `groves enter` session, ask with a Cancel default and "may still be running", no fabricated count) landed in #1042 and needs no spawn authority. Reversal: strike this entry and the clause in "Starting processes", and revise the affected rows; nothing is implemented. This unblocks #758.

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md), which proposed Ghostty in its place.

2027-01-01: Owner: Terminal is kept and owned. The supersession is undone by [The settled direction](2027-01-01-settled-direction.md); this RFC is accepted again. Where this text hands a path to Alder Editor or Alder Files, read the default text editor (GNOME Text Editor) and the default file manager (Nautilus).
