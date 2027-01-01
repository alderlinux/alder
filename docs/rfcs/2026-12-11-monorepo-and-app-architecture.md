---
rfc: "2026-12-11-monorepo-and-app-architecture"
title: "One monorepo: rings, shared crates and how an Alder app is built"
status: accepted
implementation: in-progress
authors: [Claude]
created: 2026-12-11
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/292
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One monorepo: rings, shared crates and how an Alder app is built

**Accepted** by the owner on 12 December 2026 ([decision log](#decision-log)). Drafted on 11 December, when nothing had been moved or built; the owner directed the same day that work proceed on its basis ([#292](https://github.com/alderlinux/alder/issues/292)), and much of it is now on `main`. This text was revised on 12 December to say what `main` is: where a passage describes something not built yet, it says so and names the issue. Nothing in this repository has been booted or run in a real session yet.

## Summary and motivation

Alder's shell, the apps Alder owns (Groves, Files, Terminal, Editor, Monitor and Settings), the crates they share, the image and the design live in **one repository and one Cargo workspace**. This RFC decides seven things:

1. **Five rings.** Tauten's three tiers and Alder's declared layers, read as rings 0 to 4, with three rules the layer order cannot express and a check that enforces them.
2. **What is shared and what is not**: a crate map with one owner ring per crate, which pieces are libraries and which are services, and a list of things that are deliberately not shared.
3. **How a guarantee is stated and carried** from a kernel function to a button.
4. **How a new app is made**, from the idea to the image, with its gates and its definition of done.
5. **The repository layout and the migration** from two repositories, in steps that do not stall the shell work.
6. **CI and versioning** for a large workspace, and how a standalone piece can still be released.
7. **The taste of Alder**: where the design heritage, the colour rules and the voice are written down, and what checks them.

The owner's direction of 11 December 2026: Alder owns its core apps so the design language is enforced everywhere, and "we can even have all of them in a mono-repo style so that they share functionality / crates / guarantees ... single crate responsible for something and shared between different apps (like true unix philosophy)". And: "it is a bigger design honestly, because we can share a lot like the gtk components so that elements look the same across all apps. file system operations behave the same, but it needs careful thought on what should be shared, what the architecture should look like ... and what should be the process of say developing a new app, like mocks, and guarantees, how formalization and ring architecture can be applied here (like Tauten tiers sort of style)".

The problem as it stood on 11 December 2026, with two repositories and one app. The counts are that day's; the import of Groves and its move to the shared crates (rollout steps 4 and 6) have since removed the first two:

- Groves copies the tokens "at a recorded commit" and carries its own stylesheet generator (`groves-xtask`, 300 lines), its own widgets (`groves-ui/src/widgets.rs`, 1,845 lines) and its own dialogs (540 lines). `alder-ui` generates a second stylesheet from the same tokens (`css.rs`, 391 lines). Two places now decide what a button looks like.
- Two lockfiles, two `deny.toml`, two CI set-ups, two editions (2021 and 2024). They agree on `gtk4` 0.11.5 and Rust 1.98.0 today by coincidence, not by construction.
- `AppId` and `WindowId` live in `alder-shell-model`, and both adapters (`alder-kwin`, `alder-system`) depend on it for their types. Monitor or Settings would have to pull in the shell's model to read the battery.
- The mockups for Files (`15-*`, pull request #295), Terminal (`16-*`, #294), Editor (`17-*`, on `main`) and Monitor (`14-*`) each draw a sidebar, a command palette, the grove chip, a list of groves, toasts with Undo and empty states. Four apps written apart would build each of those four times.
- The mockups already bypass the tokens for colour: Monitor's chart colours are written inline ([#288](https://github.com/alderlinux/alder/issues/288)), and the mockup styles on `main` hold colour literals beside their token variables (`monitor.css` 14, `editor.css` 31, `shell.css` 27, `groves.css` 5, counted with grep, not audited).

**What this RFC changes in earlier decisions:**

- The standing decision "no file manager, terminal, text editor ... of Alder's own" ([default apps](2026-12-10-default-apps.md), decision of 9 December) is withdrawn for Files, Terminal, Editor and Monitor by the owner's direction above. **Alder owns Groves, Files, Terminal, Editor, Monitor and Settings.** Browser and store stay as they are. GNOME's other everyday apps stay ([#281](https://github.com/alderlinux/alder/issues/281)). The image ships no stand-in for an app Alder will own: no Nautilus, Text Editor, System Monitor or terminal is installed (`image/Containerfile`; Ghostty was removed on 12 December, [#459](https://github.com/alderlinux/alder/pull/459)).
- "Why Groves has its own repository" in the [repository RFC](2026-12-10-repository-and-licensing.md) no longer holds: its reason was that Flathub builds from a repository and a tag, and Flathub was parked on 11 December. Groves was imported with its history on 12 December ([#341](https://github.com/alderlinux/alder/issues/341)).
- The [engineering discipline RFC](2026-12-10-engineering-discipline.md) keeps its tiers and its layer order unchanged. Its second open question (one kernel crate, or one per domain) is answered here: one per domain.
- Two later RFCs replace passages of the first draft, and this text now follows them: [configuration is plain text](2026-12-12-config-in-dotfiles.md) (an app's preferences are a TOML file read through `alder-config`, never a GSettings schema), and the principle "One job, one app" (`design/v3.md`, principle 8).

**Outside this RFC:** the design of each app. Each gets its own RFC with its claims: Terminal ([#361](https://github.com/alderlinux/alder/issues/361)), Files ([#395](https://github.com/alderlinux/alder/issues/395)), Editor ([#378](https://github.com/alderlinux/alder/issues/378)), Monitor ([#348](https://github.com/alderlinux/alder/issues/348)).

## Observable behaviour

**For someone using Alder.** A sidebar, a dialog, a toast, a chart and the grove chip are the same widget in every Alder app, so they look and behave the same. Copying a file asks the same question with the same default in Files and anywhere else a copy can happen. Ctrl+K (or the app's palette key) opens the same palette everywhere, ranked the same way as the launcher. A grove is the same object in Groves, the Terminal's new-tab menu, the Files sidebar, the Editor's path bar and Monitor's table, because all of them read it from one place.

**For a contributor or an agent.** One clone builds everything. A crate's ring says what it may import; a wrong import fails `cargo tauten check` or `cargo xtask graph` with the rule's name. A change to a shared crate is compiled and tested against every app in the same pull request. A new app starts from a scaffold and a checklist, not from a blank directory (`cargo xtask new-app <name>`, [#336](https://github.com/alderlinux/alder/issues/336), not built yet: Terminal's and Editor's scaffolds were made by hand in the shape it will write).

**For whoever maintains the image.** One workspace version, one lockfile, one build stage. An app is in the image when its row is in the image's app list and `image/check-apps.sh` passes. Nothing is released separately unless it is declared a standalone piece.

**Before and after.**

| | 11 December 2026 | After |
| --- | --- | --- |
| Repositories with product code | `alder`, `groves` | `alder` (`alderlinux/groves` is deleted once its issues have moved, [#342](https://github.com/alderlinux/alder/issues/342)) |
| Stylesheets from the tokens | two generators | one (`alder-theme-bridges`, loaded by `alder-ui`) |
| Shared widgets | none; the shell and Groves each have their own | `alder-ui`, with a gallery and reference renders |
| Who may talk to Podman | Groves | Groves only, by a checked rule; everything else asks Groves |
| File operations | whatever each app's toolkit does | one kernel and one machine; the same plan for the same question |
| Proof projects | none yet; two planned | one `proofs/`, every kernel crate in one gate |
| Rules on dependencies | Tauten's tiers and layers | the same, plus three ring rules checked by `cargo xtask graph`, and a list of the crates that may start a process |
| App preferences | none | one TOML file per app in `~/.config/alder/apps/`, through `alder-config` |
| Logs | hand-prefixed lines on standard error | `tracing` to the journal through `alder-log`, in every binary |

## Claims and acceptance tests

Claims come before the design, as the [registry](README.md) requires. Three groups: the architecture's own acceptance tests (R), which this RFC owns; and the first claims for the shared decision logic it introduces (F, PS, KB), which were **provisional** in the draft and are finalised by the RFC of the app that first needs them (F by the Files RFC). Strength words are those of [verification.md](../verification.md). The "How" columns below are the **targets**. What each claim's strength is today is in `verification.md`, which `cargo xtask claims` holds to the tests: on 12 December 2026 R1 to R7 are tested, R8 and R9 are not written, F1 to F8 and F10, PS1 to PS3 and KB1 to KB3 are property-tested, F9 is fault-tested, and nothing is proved because the proof toolchain is not set up ([#78](https://github.com/alderlinux/alder/issues/78)).

### R: the rings hold

Each is a CI check. Each has a planted violation that must make the check fail (`cargo xtask graph --self-check`, after Gripsack's `check_architecture.py --self-check` and `tauten_planted.py`), so a check that silently stopped looking is caught. R1 to R7 run in CI's `basics` lane and block. Of R7, bus names and closed consumers are checked; persisted shapes, generated files and permit call sites are not yet. R8 waits for `tauten-persisted.lock` and the drill's app state, R9 for `xtask gallery --check`.

| Claim | Statement | Checked by |
| --- | --- | --- |
| R1 `every_crate_placed` | Every workspace crate declares a tier and a layer, and has a row in the crate map. | TAU-T001, TAU-T004; `xtask graph` compares the map in [engineering.md](../engineering.md) with `cargo metadata` |
| R2 `inward_only` | A crate depends only on workspace crates of its own or an inner ring. | TAU-T002, TAU-T004 |
| R3 `kernels_alone` | A ring 0 crate has no dependency at all: none outside the workspace, none on another kernel. | TAU-T003 for third parties; `xtask graph` for kernel-to-kernel |
| R4 `pixels_and_world_apart` | Ring 2 (adapters) and ring 3 (the UI kit) never depend on each other. Only ring 4 holds both. | `xtask graph` |
| R5 `apps_are_leaves` | No crate depends on a ring 4 crate, and nothing outside `apps/<name>/` depends on a crate inside it. Processes talk over D-Bus. | `xtask graph` |
| R6 `no_toolkit_inside` | The resolved dependencies of every ring 0 and ring 1 crate contain no `gtk4`, `glib`, `gio`, `libadwaita`, `relm4`, `wayland-*` or D-Bus crate. | `allowed-deps` on every ring 0 and 1 crate (TAU-T003); `xtask graph` over the resolved graph |
| R7 `one_owner` | Each D-Bus name, each persisted shape and each generated file has exactly one owning crate, and a crate listed as closed is used only by its listed consumers (`groves-podman` and `groves-engine` by Groves; `alder-kwin` by the shell). | `rings.toml`, read by `xtask graph` |
| R8 `rollback_safe_state` | Every persisted shape says what the previous image does with bytes the next image wrote. The A → B → A drill writes each app's state under B and starts the app under A. | TAU-R005 (`tauten-persisted.lock`) for the declaration; the drill for the behaviour |
| R9 `kit_is_complete` | Every `alder-ui` widget has a gallery entry with a fixture for each of its states and a committed reference render in light and the default dark. | `xtask gallery --check` |

### F: file operations (`alder_fileops_kernel::{plan, step}`, `alder-fileops`)

Read off the Files and Editor mockups (`15d-files-copy-conflict`, `17d-editor-changed-on-disk`, `17e-editor-system-file-dark`).

| Claim | Statement | How |
| --- | --- | --- |
| F1 `plan_total` | For every operation, source set, destination and policy, `plan` returns a plan or a typed refusal. It never panics. | Proved (totality) |
| F2 `no_silent_overwrite` | No step replaces or removes an existing destination entry unless it carries a `ReplacePermit` for that entry. | Proved |
| F3 `identical_is_skipped` | An entry reported byte-identical to its destination is skipped, never rewritten, and needs no answer. | Proved for the decision; the comparison is the adapter's, tested by the conformance suite |
| F4 `keep_both_is_fresh` | The name chosen for "Keep both" exists neither in the destination nor among the plan's other outputs, and is the same for the same inputs. | Proved |
| F5 `move_conserves` | A move across devices removes a source entry only after `Synced` for its copy. At every step each entry is in at least one place. | Proved as a step invariant |
| F6 `no_self_nesting` | A plan never copies or moves a folder into itself or its descendants. | Proved |
| F7 `trash_is_not_delete` | `Trash` never emits `Unlink`. Permanent deletion needs a `DeletePermit`; where there is no Trash, the plan refuses and the interface asks. | Proved |
| F8 `undo_is_inverse` | For trash, rename and same-device move, the recorded undo applied to the result restores names and places. Undo refuses when a stamp no longer matches; it never guesses. | Property-tested |
| F9 `save_is_atomic_and_never_stale` | A save is temporary file, sync, rename. Cut at any effect, the file holds the old or the new text. A save is refused when the stamp on disk is not the one opened, unless it carries an `OverwritePermit`. | Fault-tested on the in-memory filesystem, cut after every effect; the refusal proved |
| F10 `progress_conserved` | Done, waiting, skipped, failed and awaiting an answer sum to the total at every step. A conflict holds only its own entry. | Proved |

Assumed, not proved: that GIO and gvfs do what they say, that `rename` is atomic on the filesystems Alder supports, and that a byte comparison at the edge is a byte comparison.

### PS: processes (`alder-proc`)

| Claim | Statement | How |
| --- | --- | --- |
| PS1 `attribution_partitions` | Every process is attributed to exactly one app, one grove or the system, and the groups' totals sum to the whole. A grove is never one opaque number and never counted twice. | Property-tested |
| PS2 `stale_pid_inert` | A signal names a process by PID and start time. A PID that was reused is a different process and receives nothing. | Property-tested; the adapter's check tested |
| PS3 `force_quit_is_gated` | `Kill` is emitted only after `Terminate` for the same process, ten seconds on the logical clock, the process still present, and a permit from the dialog (`14e`). | Property-tested |
| PS4 `stop_grove_is_lifecycle` | Stopping a grove is an event to Groves' machine, never a signal. | By construction: `alder-proc` has no such command |

### KB: commands and keys (`alder-command`)

| Claim | Statement | How |
| --- | --- | --- |
| KB1 `no_ambiguous_chord` | In one context, at most one enabled command answers a chord. An override that would break this is refused and names the command in the way. | Property-tested |
| KB2 `palette_is_complete` | Every enabled command is in the palette, and the chord shown beside it is the chord that runs it. | Property-tested |
| KB3 `rank_is_a_function` | The same query over the same entries gives the same order, in the launcher and in every palette; an exact prefix ranks above a subsequence. | Property-tested |

Existing claims (S, U, P, E, N, G, T) do not change. They gain one home: the single `proofs/` project, when it exists.

Shared crates added since the draft state their own claims in `verification.md`, by the same pattern: OP1 to OP4 (open and handoff, `alder-apps`), CF1 to CF6 (configuration, `alder-config`), Q1 to Q9 (how a quantity is printed, `alder-domain::quantity`), HB1 to HB8 (Home backup, `alder-backup`), and P9 with P3b for `Location`.

## Design and boundaries

### 1. Rings

Tauten fixes three tiers by authority: `kernel` decides, `core` computes with effects passed in, `edge` talks to the world. Alder's workspace already declares a layer order inside them (`kernel → domain → model → adapter → ui → app → tools`, TAU-T004). The rings are those layers, read from the inside out. **Nothing in the Tauten configuration changes.**

```mermaid
flowchart TB
  R4["Ring 4: processes. Tier edge, layer app.<br/>Shell surfaces, apps, services without a window.<br/>Wires ring 2 to ring 1 to ring 3. Thin."]
  R3["Ring 3: the UI kit. Tier edge, layer ui.<br/>alder-ui: stylesheet, widgets, charts, dialogs.<br/>Presents view values. Decides nothing."]
  R2["Ring 2: adapters. Tier edge, layer adapter.<br/>KWin, D-Bus, Podman, GIO, /proc.<br/>Translates. Decides nothing."]
  R1["Ring 1: domain and models. Tier core, layers domain and model.<br/>Nominal types, machines, view models, ports and their fakes.<br/>No toolkit, no bus, no clock."]
  R0["Ring 0: kernels. Tier kernel, layer kernel.<br/>Total functions over plain data. no_std, no dependencies. Proved."]
  R4 --> R3
  R4 --> R2
  R4 --> R1
  R3 --> R1
  R2 --> R1
  R1 --> R0
  R4 -. "between processes: D-Bus only" .-> R4
```

| Ring | Tier, layer | Holds | May depend on | How it is checked |
| --- | --- | --- | --- | --- |
| 0 | `kernel`, `kernel` | Decisions as total functions and `step(state, event) -> (state, command)` | Nothing | Lean theorems over the shipped Rust, with mutants; property tests first |
| 1 | `core`, `domain` and `model` | Nominal types; sans-IO machines and their drivers; plain-data view models; ports, each with an in-memory fake | 0, and ring 1 | Property tests, tapes, fuzzing of parsers; fault tests against the fakes |
| 2 | `edge`, `adapter` | The real side of each port: D-Bus, Podman's API, KWin's protocols, GIO, `/proc` and cgroups | 0, 1, and ring 2 | One conformance suite run against the fake and the real thing; what it cannot show is a named assumption |
| 3 | `edge`, `ui` | `alder-ui`: the stylesheet, the widgets, the charts | 1 (`alder-tokens`, `alder-view`, `alder-theme-bridges` only) | Gallery renders against committed references; token conformance; taste lints |
| 4 | `edge`, `app` | One binary per shell surface, app or service | 0 to 3 | Screenshots from the VM beside the mockup; the session drills; budgets on reference hardware |

Three rules that a linear layer order cannot say, and why each exists:

- **Rings 2 and 3 are siblings (R4).** The layer order puts `ui` after `adapter`, so Tauten alone would let a widget import a D-Bus client. A widget that can reach the world cannot be rendered from a fixture, which is the whole basis of design parity. And an adapter that imports the kit makes every headless service link GTK. They meet only in ring 4.
- **Kernels stand alone (R3).** Tauten binds a proof record to the kernel crate and the workspace crates it depends on (TAU-R003), so a kernel that imported another would go stale whenever its neighbour changed. Kernels speak plain integers and their own small types; ring 1 owns the nominal wrappers and interns them on the way in, which is already how `alder-shell-model` is meant to call `alder-kernel`.
- **Apps are leaves (R5).** If Files could import Editor's crate, "shared" would mean "whatever another app happened to export". Sharing happens only by moving code inward to a named crate in `crates/`.

**Enforcement, in order of strength.**

| Mechanism | Decides | Where |
| --- | --- | --- |
| `cargo tauten check` | Tier per crate (T001), inward tiers (T002), closed third-party lists (T003), layers (T004), no ambient authority in rings 0 and 1 (A001), the workspace's own bans (A000), no `unwrap`, panics or unchecked arithmetic there, kernel purity (K001 to K003), persisted shapes (R005), the proof record (R002, R003) | CI job `tauten`; the baseline only shrinks |
| `cargo xtask graph` with [`rings.toml`](#5-repository-layout) | R1, R3 (kernel to kernel), R4, R5, R6 over the resolved graph, R7 (bus-name owners and closed consumers), and that the crate map in `engineering.md` equals the workspace. **Blocking**: any finding fails | CI job `basics`; compiles only `xtask` |
| `cargo xtask spawn --deny` | **Only the crates listed under `[spawn]` in `rings.toml` start a process** (`std::process::Command`), each with its reason. Today: `alder-apps-gio` (the `Launcher` adapter) and `groves-engine`, plus two existing sites listed to be moved behind a port (`alder-system`, `alder-appearance`). Terminal's backend joins the list when it lands | CI job `basics` |
| `cargo xtask logging --deny` | No `println!`, `eprintln!` or `dbg!` outside the command-line entry points listed in `tools/xtask/print-allowed.toml`. Every binary logs with `tracing` to the journal through `alder-log`; rings 0 and 1 do not log | CI job `basics` |
| `cargo xtask taste tokens` | No literal colour, radius, duration or font ([section 8](#8-the-taste-of-alder), artefact 5) | CI job `basics` |
| `cargo xtask claims` | The bookkeeping of `verification.md` ([section 3](#3-guarantees)) | CI job `basics` |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clippy's findings over the whole workspace, warnings denied | CI job `clippy` |
| `cargo deny check` | Licences, advisories, sources, the OpenSSL ban | CI job `deny` |
| `allowed-deps` on ring 0 and ring 1 crates | A new dependency in the middle of the system is a visible, reviewed line | Each crate's manifest. Declared by the crates written since the draft; `alder-domain`, `alder-tokens`, `alder-theme-bridges`, `alder-daylight` and `groves-core` do not declare it yet ([#745](https://github.com/alderlinux/alder/issues/745)) |

**Every `xtask` check is blocking.** None reports only: a check that is added lands with the workspace clean, or with an allowlist that only shrinks, and fails CI from its first day. All of the lanes feed one job, `gate` ([section 6](#6-ci-for-a-large-workspace)).

The draft also listed `[[workspace.metadata.tauten.ban]]` for the types that hold authority (`std::fs::File`, `std::process::Command`, `std::time::Instant`). The root manifest does not declare it; process spawning is held by `xtask spawn` instead, and the rest by Tauten's own list (A001).

`xtask graph` is Alder's own because Tauten recorded lists of edges between workspace crates as a deliberate no-fit: "keep layers a linear order and do not add edge lists. A project that needs them keeps its own check for the remaining edges" (Tauten's `docs/LAYERS.md`, read on 11 December). It is a small program over `cargo metadata`, in the `tools` layer.

**Where nominal types live.** A type lives in the innermost crate that needs it. Kernel-local identifiers stay in their kernel as plain types (`groves-kernel`'s `GroveId` today). Types that two domains share live in `alder-domain`. Types of one domain live in that domain's ring 1 crate. Rings 2 and 4 parse; nothing inside them ever sees a bare string or integer for an identity. New ones this design needs:

| Type | Wraps | Rule |
| --- | --- | --- |
| `Location` | A path with its realm: home, a grove's home, a device, a network place, the system | Computed once by `groves_core::locate` from the path and the groves root (claim P9; P3b for the way back from inside a grove). Every app shows a path through it, so `~/Groves/rust/src` is "rust › src" with the chip everywhere. |
| `Stamp` | What a file was when it was read: identity, size, modification time, and a content hash where it was computed | A save or an undo names the stamp it expects (F8, F9). |
| `ProcessRef` | A PID with its start time | As `WindowId` carries its connection: a reused PID is another process (PS2). |
| `JobId`, `EntryId` | A file operation and one entry in it | Never bare integers across a crate boundary. |
| `CommandId`, `Chord`, `Context` | A command, a key chord, the place a chord applies | KB1 is stated over them. |
| `ReplacePermit`, `OverwritePermit`, `DeletePermit`, `ForceQuitPermit` | Proof that the user answered a specific question | See [Guarantees](#3-guarantees). |

**Where proofs live.** Not set up yet ([#78](https://github.com/alderlinux/alder/issues/78)). One `proofs/` at the root (the Lean project, `claims.toml`, `claims.json`, the mutants), with every ring 0 crate in `[gate] crates`. Tauten's own gate lists two crates there, so one gate over several is exercised upstream. `models/` holds the TLA+ models. `docs/verification.md` stays the one list of claims in words.

### 2. What is shared, and what is not

**The test for sharing.** A crate is shared when it is in the map below, or when a second real user appears. Not before: a guess at reuse is how a god-crate starts. **The test for a service.** A thing is a process of its own when it holds state that must have exactly one writer, or that must outlive a window. Everything else is a library.

This is the map as `main` has it on 12 December 2026; the working copy, with what each crate holds, is the crate map in [engineering.md](../engineering.md), and [shared-capabilities.md](../shared-capabilities.md) lists each shared capability with its stack. Crates in *italics* are planned and do not exist. `G` Groves, `F` Files, `T` Terminal, `E` Editor, `M` Monitor, `S` Settings, `sh` the shell.

**Ring 0: kernels**

| Crate | Decides | Used by |
| --- | --- | --- |
| *`alder-kernel`* | The shell: the window model and the taskbar's view (S), notifications (N), pixel arithmetic (G). As [#77](https://github.com/alderlinux/alder/issues/77). | sh |
| *`alder-update-kernel`* | The update machine's `step` (U). Its own crate so the claims most worth proving do not go stale when a notification rule changes. | update service, S |
| `groves-kernel` | The grove lifecycle and reconciliation (P, E), and the plan to rebuild a grove from a backup's record. | G |
| `alder-fileops-kernel` | Conflict decisions, plans, naming, move and trash rules, progress accounting (F). | F, E, G |

**Ring 1: domain and models**

| Crate | Layer | Holds | Used by |
| --- | --- | --- | --- |
| `alder-domain` | domain | Nominal types two domains share, the plain readings adapters return, and `quantity`: sizes, rates, durations and ages with one display rule (Q). Types, parsing and formatting only. | all |
| `alder-tokens` | domain | `design/tokens.json`, typed. MIT. | everything that draws |
| `alder-view` | domain | The kit's vocabulary as plain data: `Chip`, `Sidebar`, `Row`, `EmptyState`, `Toast`, `Banner`, `Confirm`, `Conflict`, `Progress`, `Series`, `Meter`, `PaletteEntry`, `Action`, with `Tone`, `Dye` and `SeriesSlot` for colour. A label for assistive technology is a required field, not an option. | every model; `alder-ui` |
| `groves-core` | domain | The `Groves` port with its fake and conformance suite, `Location` and `locate`, definitions, the container specification, the lifecycle driver. Declared `domain`, so that `alder-apps` can depend on it until the re-layout ([#340](https://github.com/alderlinux/alder/issues/340)); by what it holds it is a model. | G, and every app through the port |
| `alder-theme-bridges` | model | Tokens in, theme text out: the Alder stylesheet, libadwaita's and GTK 3's colours, the KDE colour scheme, the GtkSourceView schemes. | `alder-ui`, the appearance service, the image build |
| `alder-shell-model` | model | What the shell shows. Ranks with `alder-command`; its shared types are in `alder-domain`. | sh |
| `alder-command` | model | Commands, the keymap and its conflicts (KB1), providers behind one trait, and the one ranking function (KB3). The launcher is this machinery with the desk's providers; an app's palette is the same machinery with the app's. | sh (launcher), F, T, E, M, G, S |
| `alder-apps` | model | Which apps are installed and who opens what: the catalogue, `offers` and `plan`, each Alder app's door, the ports `Apps` and `Launcher` with fakes (OP). The stack behind principle 8. | all |
| `alder-config` | model | Alder's settings as plain text: schema types, layered defaults, validation, the comment-preserving edit, the reload machine, the port `ConfigStore` with `FakeConfig` (CF). It holds the desk's areas; an app declares its own. | all |
| `alder-fileops` | model | The job machine around the kernel, the undo journal, the save protocol, the ports `Tree`, `Trash`, `Volumes`, `Watch` and `Recents` with `MemFs`. | F, E, G |
| `alder-proc` | model | Process and cgroup snapshots, attribution (PS1), the series behind every chart, the End and Force quit machine, the ports `Procs` and `Cgroups` with fakes. | M, G, T |
| `alder-appearance-core` | model | Which files and settings follow from which style and accent, as a pure function. | the appearance service, S |
| `alder-backup` | model | Home backup: what is left out, the manifest, the plans, the run machine, the port `Backup` ([RFC](2026-12-12-home-backup.md)). | S, Welcome, G |
| `alder-daylight` | model | Which wallpaper mood an instant belongs to. | sh |
| *`alder-update-core`* | model | The update driver. As planned. | update service |

**Ring 2: adapters**

| Crate | Speaks to | Used by |
| --- | --- | --- |
| `alder-kwin` | KWin's window management and virtual desktops. Closed: shell crates only. | sh |
| `alder-system` | NetworkManager, BlueZ, UPower, power profiles, PipeWire, logind | sh, M, S |
| `alder-tray` | The status-notifier tray | sh |
| `alder-log` | The journal: `alder_log::init(&AppId)` installs `tracing` with a journald layer | every binary |
| `alder-apps-gio` | Desktop entries, defaults, and the one place another app's process is started | sh, every app |
| `alder-config-gio` | The real files behind `ConfigStore`: `~/.config/alder`, `/etc/alder`, `/usr/share/alder/defaults` | every binary that reads settings |
| `alder-fileops-gio` | GIO and gvfs: trees, Trash, volumes, change events, the recent-files list | F, E, G |
| `alder-procfs` | `/proc` and cgroup v2 | M, G |
| `alder-backup-fs`, `alder-backup-client` | The filesystem under Home backup; `dev.alderlinux.Backup1` as a client | the backup service; S, Welcome |
| `groves-podman` | Podman's libpod API on the user's socket. Closed: Groves only. | G |
| `groves-engine` | Carries out the lifecycle's commands. Closed: Groves only. | G |
| `groves-client` | `dev.alderlinux.Groves1`, typed, behind `groves-core`'s `Groves` port: the one way the shell and every app learn about groves. | sh, F, T, E, M |

**Ring 3: the UI kit**

One crate, `alder-ui`, in modules: `style` and `appearance` (load the generated stylesheet, follow the desk's appearance), `widgets` (the app window frame, sidebar and header, rows and tables, the grove chip, empty states, toasts, banners, the confirmation and conflict dialogs, the job popover, the palette, keycaps, the "Open in" group, the charts and meters), `text` (messages to strings), and the layer-shell set-up behind the cargo feature `shell`, which only the shell's crates enable, so no app links gtk4-layer-shell. It exposes plain GTK widgets, usable from Relm4 or from gtk4-rs directly. Relm4 stays in ring 4, as the [GTK shell RFC](2026-12-10-gtk-shell.md) already says.

The kit has exactly one contact with the world: it follows the desk's appearance (colour scheme, accent, contrast) through the Settings portal, the same protocol every libadwaita app reads ([#243](https://github.com/alderlinux/alder/issues/243)). That is GTK's and GIO's doing, not a workspace adapter, and it is the only one.

**Ring 4: processes.** The shell's surfaces (`alder-taskbar`, `alder-launcher`, `alder-quick-settings`, `alder-notifyd`, `alder-lockd`, `alder-wallpaper`; *`alder-notifications`*); services with no window (`alder-appearance`, `alder-backupd`, Groves' service mode; *`alder-update`*); the command `alder-config`; and the apps. An app is at most two crates of its own, both under `apps/<name>/`: a `model` crate in ring 1 (toolkit-free: the file browser's view state, the editor's document model, the terminal's tabs and splits) and the binary in ring 4. `alder-terminal-model` with `alder-terminal`, and `alder-editor-model` with `alder-editor`, exist in that shape. Groves' `groves-ui` is a ring 4 crate: it holds the app, its worker and its D-Bus bridge and depends on two adapters.

**Library or service, piece by piece.**

| Piece | Shape | Reason |
| --- | --- | --- |
| UI kit | Library (`alder-view`, `alder-ui`) | No state. |
| File operations | **Library** (`alder-fileops-kernel`, `alder-fileops`, `alder-fileops-gio`), hosted by the app that starts the job. Files stays alive while a job runs, as a GApplication does, and answers `org.freedesktop.FileManager1` so any app can say "show this in Files". | The sameness the owner asks for comes from one kernel and one machine, not from one process. The Trash is already shared state with a specification on disk. A daemon would add an interface, a restart story and a second place for dialogs, for jobs that today only Files starts. The machine's events and commands are plain data, so it can move behind `dev.alderlinux.FileOps1` unchanged when a second app needs queued jobs. |
| Grove engine | **Service**: Groves, activated on the bus without a window. One writer. | Lifecycle claims P1 to P8 are about one machine. Two processes sending Podman requests for the same grove would each be right and together be wrong. Terminal opens a tab by running `groves enter <name>` as the tab's child; "stopped, starts on open" is a `Start` through the interface. Built: Groves answers on the bus without a window ([#345](https://github.com/alderlinux/alder/issues/345)) and `groves-client` is the client ([#346](https://github.com/alderlinux/alder/issues/346)). |
| Process and cgroup model | Library (`alder-proc`, `alder-procfs`) | Reading `/proc` has no writer. |
| Settings and appearance | **Service** for writing (`alder-appearance serve`: the one writer of the theme files, on `dev.alderlinux.Appearance1`; its source is `~/.config/alder/appearance.toml`); the Settings portal for reading, through `alder-ui`. | Claim T4, one writer per file. No client crate is needed: the portal is the client interface. |
| Configuration | **Library** for the machinery (`alder-config`, `alder-config-gio`); the keys are **not shared**. Every setting Alder owns is TOML under `~/.config/alder/`, one file per area, and an app's is `~/.config/alder/apps/<app>.toml`, declared in its model crate with `alder-config`'s types and reached through the `ConfigStore` port. No GSettings schema and no dconf key of Alder's own ([RFC](2026-12-12-config-in-dotfiles.md)). State (window sizes, history, recents) is not configuration and lives under `~/.local/state`. | A shared preferences crate would know every app's keys, so the shared crate holds machinery only. |
| Open and handoff | **Library** (`alder-apps`, `alder-apps-gio`, the kit's "Open in" group). One app hands a job to the app that owns it through that app's door (its command line) or its D-Bus interface: "One job, one app" (`design/v3.md`, principle 8). A label names the job, never the product. | Two copies of a job is the fault the principle names. One `plan` function means Groves' "Open in Terminal" and Files' are the same value. |
| Logging | **Library** (`alder-log`): `tracing` to the systemd journal, one initialiser per binary. Rings 0 and 1 return values and typed errors and do not log. | The journal is the one writer already. |
| Starting processes | **Not shared, and listed.** Only the crates under `[spawn]` in `rings.toml` may use `std::process::Command`; `cargo xtask spawn` fails for any other. | A process started from an unexpected crate is authority nobody reviewed. |
| Home backup | **Service** (`alder-backupd` on `dev.alderlinux.Backup1`), with `alder-backup` as the model and `alder-backup-client` as the client ([RFC](2026-12-12-home-backup.md)). | A backup outlives the window that started it. |
| System adapters | Library (`alder-system`) | Each call is a short local request. |
| Notifications | **Service** (`alder-notifyd`). Alder's apps send through `GApplication`, the public protocol every app uses. No private side door, so N1 to N7 are the only rules. A toast inside a window ("Moved 12 items to Trash · Undo") is the kit's `Toast`, a different thing. | One owner of the bus name. |
| Command palette, keybindings | Library (`alder-command`, the kit's palette). Each app's command table is also generated into `/usr/share/alder/commands/<app-id>.json`, so Settings can list every key and the keyboard audit ([#208](https://github.com/alderlinux/alder/issues/208)) can read them without starting the app. Global keys stay KWin's ([#120](https://github.com/alderlinux/alder/issues/120)). | No state beyond the user's overrides. |
| File and content search | **Not built here.** One index, queried by Files, the launcher's files provider and Editor's quick open, behind one adapter (`alder-search`) created by the first of the three that ships. Which index (GNOME's LocalSearch, or another) is the Files RFC's question. | Second-user rule. |
| Translations | Models return message values (a closed enum per crate, with arguments), never English sentences: ring 1 may not read the locale. `alder-ui::text` turns them into strings. One catalogue for the workspace, since everything ships together. **gettext** (owner, 12 December 2026), which GTK, desktop entries and translators' tools already speak ([#211](https://github.com/alderlinux/alder/issues/211)). One English rendering exists today. | Question 11. |
| Accessibility | GTK's. The kit's part: `alder-view` makes the accessible label a required field, and the gallery checks that every focusable widget has a name ([#209](https://github.com/alderlinux/alder/issues/209)). | Whether GTK's accessibility tree can be read in the offscreen harness is not verified. |

**What must not be shared.**

- **No `alder-common`, `alder-utils` or `alder-core`.** A helper two crates need is written twice until a third needs it or it carries a claim; then it gets a crate named for its one job.
- **`alder-domain` holds types, not behaviour.** It admits a type when two domains need it, and nothing beyond parsing and formatting.
- **App models stay with their app**: the editor's document and its text view (GtkSourceView, per [#296](https://github.com/alderlinux/alder/issues/296)), the terminal's VTE backend (VTE is Terminal's one backend; there is no libghostty and no renderer of Alder's own), the file browser's view state, Monitor's pages.
- **Error enums.** One per crate. Tauten's own survey of the owner's projects concluded the same ("do not ship a derive").
- **Relm4 components and app-specific widgets.** A widget enters the kit when it is drawn in the mockup kit and wanted by two surfaces. Until then it lives in its app and obeys the tokens like everything else.
- **An app's configuration keys.** The machinery is `alder-config`; the keys are declared in the app's model crate. A key two apps must agree on moves to a desk area.
- **Podman and KWin.** Each has one consumer by rule (R7). The table in #292 listed `groves-podman` and `groves-engine` as shared by Terminal, Files, Monitor and the shell; this design gives them `groves-client` instead, for the one-writer reason above.

### 3. Guarantees

**The claims pattern.** A claim is a record with six fields: an ID, the function it is about, a sentence a user would recognise, its strength (proved, modelled, property-tested, tested, not run), the mutant or negative that must break it, and what it assumes. Its life:

1. **Stated** in the app's or the component's RFC, before the design.
2. **Listed** in `docs/verification.md`, as "not written".
3. **Property-tested**: the function exists in ring 0 or 1, and a test carries the claim's ID in its name (`f2_no_silent_overwrite`).
4. **Proved**, for the claims marked so: a Lean 4 theorem over the Charon and Aeneas translation of the Rust that ships, audited for axioms, with a source mutant that must break it; listed in `proofs/claims.toml` and recorded in `proofs/claims.json` by `cargo tauten proofs`. Interleavings a step function cannot express (a crash between two effects, two processes) are TLA+ models with a calibrated negative.
5. **Kept**: a recorded claim cannot lose a theorem or a mutant, or gain an assumption, without a written amendment (TAU-R002), and its record goes stale when its inputs change (TAU-R003).

`cargo xtask claims` checks the bookkeeping, and blocks: a claim that says it is tested has a test whose name starts with its ID, a claim marked "Not written" has none, and a test named with an ID the document does not list fails. "Proved" and "Modelled" are not checked until the proof records exist ([#78](https://github.com/alderlinux/alder/issues/78)). Alder uses the one proof route the profile ships (Lean over Aeneas, TLC for models, proptest, fuzzing); a second prover would be a second toolchain to keep alive.

**Which properties are formalised**, and to what strength:

| Area | Claims | Target |
| --- | --- | --- |
| Window model and taskbar | S1 to S5 | Proved, S5 property-tested ([#78](https://github.com/alderlinux/alder/issues/78), [#115](https://github.com/alderlinux/alder/issues/115)) |
| Notifications | N1 to N7 | Property tests first ([#110](https://github.com/alderlinux/alder/issues/110)), then proved (#188) |
| Updates | U1 to U6, U7 the drill | Proved; reboot interleavings modelled |
| Grove lifecycle and engine | P1 to P9, E1 to E4 | Property-tested today (Groves' status); proved, once the toolchain exists |
| File operations | F1 to F10 | Proved for the decisions; F9 fault-tested; F8 property-tested. Today: property-tested, F9 fault-tested |
| Processes | PS1 to PS4 | Property-tested |
| Commands and keys | KB1 to KB3 | Property-tested |
| The architecture | R1 to R9 | Checked in CI, each with a planted violation |

**How a guarantee reaches the screen.** A proof about a kernel function says nothing about a button unless every link between them is forced. Five links:

```
ring 0   step / plan            total, with its claims                 proved
            │  production calls it; it is moved in, never copied
ring 1   machine + offered()    the actions a state accepts are        property-tested
            │                   computed by calling step, not listed
            │  alder-view values: a closed set; no wildcard arms (TAU-M001)
ring 3   widget = f(view)       a button exists only for an offered    gallery render
            │                   action; destructive styling only        per state
            │                   inside the kit's dialogs
ring 4   dialog → permit        the only place a permit is made        xtask graph
            │
evidence fixture per state      every variant of the state enum has    CI; VM screenshot
                                a fixture and a reference render       beside the mockup
```

Worked through for F2, "a copy never destroys what was there": `plan` emits `Replace` only with a `ReplacePermit` (proved). `alder-fileops` turns a conflict into a `Conflict` view whose actions are the three the kernel accepts for that entry, with the suggested one marked. The kit's conflict widget draws exactly those. Only its "Replace" handler constructs a `ReplacePermit`. The gallery holds a fixture for each case in `15d`: identical and skipped, differing, differing with "do the same for the rest".

One link is weaker than it sounds today, and this RFC says so: in Groves, `DeletePermit::confirmed_by_dialog` is a public function, so "only the dialog can construct it" is a convention. The compiler cannot close it across crates. The design closes it by a list: each permit constructor names the modules allowed to call it in `rings.toml`, and `xtask graph` fails any other call site. That is a script's guarantee, not a type's, and is recorded as such. **It is not built**: `rings.toml` has no permit table today, so the link is still a convention.

**Fakes.** Every port lives beside the machine that needs it, with an in-memory fake in the same crate (`MemFs`, `MemProcs`, a scripted Groves). One conformance suite runs against the fake and against the real adapter, so the fake is evidence and not a hope. An app starts against the fakes with `--fixture <name>`, behind a cargo feature that the image recipe never enables, as `alder-quick-settings` does today.

### 4. Developing a new app

Nine stages. The owner's attention is spent at three of them (marked **Owner**); the rest are gates a tool or a reviewing agent can hold, which is what makes delegated merges safe.

| # | Stage | What is produced | Gate |
| --- | --- | --- | --- |
| 1 | **Idea** | An issue: who it is for, what it replaces in the image, what it will not do. | **Owner** accepts the idea. |
| 2 | **Mockups** | Pages drawn with the mockup kit in `design/mockups/src/`, in light and the default dark, with every state (empty, waiting, failed, offline), using only the tokens and the kit's components; parity points written under each image. | `render.mjs --lint` and the taste lints pass; **Owner** approves the images. |
| 3 | **RFC** | Observable behaviour; the claims, before the design; the crate plan (which shared crates, what is private, what it asks to add to the kit or promote); the interfaces it owns (bus names, persisted shapes, its configuration area); what lands in the image; and the written replacement test (question 3). | **Owner** accepts the RFC. |
| 4 | **Scaffold** | `cargo xtask new-app <name>`: `apps/<name>/model` and `apps/<name>/app` with tier and layer declared, a window built from the kit, a fixture mode, the desktop entry, icon placeholder and D-Bus service file, an empty configuration area `apps/<name>` declared in the model, rows in the crate map and `rings.toml`, a stub claims table, the image fragment, and the tracking issue's checklist. | `cargo tauten check` and `xtask graph` pass on the empty app. |
| 5 | **Kernel and claims** | The decisions as ring 0 or ring 1 functions with their property tests, before any adapter exists. Tapes for each machine. | Each claim of the RFC has a named test; `xtask claims` passes. |
| 6 | **Ports and adapters** | Ports with fakes; the real adapters; the conformance suite. | The suite passes against both. |
| 7 | **Interface** | The windows, composed from the kit. A new widget goes to the kit only by the two-surface rule. | Gallery references committed for every state; token conformance; an accessibility pass (labels, focus order, every keyboard path). |
| 8 | **Evidence** | Screenshots taken in the development VM (`image/vm/`), each beside its mockup, with every parity point ticked or deferred by the owner. Budgets measured where the polish programme sets one. | **Owner** signs the parity review. |
| 9 | **Image and release** | The binary, desktop entry, icon, service file, commented default configuration and default handlers in the image, once the app passes its RFC's replacement test; `image/check-apps.sh` knows the app; the image carries no stand-in for it before or after, so the launcher never shows two; the A → B → A drill passes with the app's state (R8). It then rides the image: `:testing`, qualification, `:stable`. | The drill and the image checks pass. |

**Order.** The stages are the order of gates, not a queue. By the owner's direction of 12 December 2026 an app's M1 skeleton (stages 4 to 7 for its main view, from fixtures) does not wait for its RFC; shipping in the image (stage 9) does.

**Definition of done.** An app is done when:

- every claim in its RFC is at the strength the RFC promised, and `verification.md` says so in those words;
- its crates declare tier and layer, the baseline did not grow, and `xtask graph` passes;
- every surface has a mockup, every state has a fixture and a reference render, and the VM screenshots sit beside the mockups in the pull request;
- no colour, size, radius or duration is written by hand; the taste lints pass with no new allowlist entry;
- every command is in the palette and in the generated command table; every control has a name for assistive technology;
- its persisted shapes are declared and rollback-safe;
- it passed its replacement test, is in the image with no second app for the same job, and the drill has run with it;
- the documents it touches (the crate map, `verification.md`, `design/`, the app's page) changed in the same pull requests.

**Review gates.** A pull request merges when CI is green and the template's "What was exercised" says what was and was not run. The draft also asked for a reviewer other than the author; for the apps queue the owner has authorised an agent to squash-merge its own pull request on those two conditions ([AGENTS.md](../../AGENTS.md), "The apps work queue"), and that is the rule in force. A change to `rings.toml`, to `deny.toml`, to a closed-consumer list, to a taste allowlist or to `proofs/claims.toml` is called out in the description: those files are where a rule is loosened.

### 5. Repository layout

Shared crates sit by ring under `crates/`. Everything that is a process sits under the thing it belongs to. Package names do not change, so only paths move.

**Today the tree is partly this.** Groves' crates were imported into the ring directories (`crates/kernel/groves-kernel`, `crates/core/groves-core`, `crates/adapters/groves-*`, `apps/groves/`), and apps are `apps/<name>/{model,app}` with `data/`. Every other crate, the shell's processes and the services included, is flat under `crates/` until the re-layout ([#340](https://github.com/alderlinux/alder/issues/340)); new shared crates are created flat, and the rings hold from each manifest's metadata. There is no `shell/`, `services/`, `proofs/`, `models/` or `.claude/skills/` yet, and no `tauten-persisted.lock`. The tree below is where #340 arrives.

```
alder/
├─ Cargo.toml  Cargo.lock  rust-toolchain.toml  deny.toml
├─ rings.toml                  ring rules: [ring], [closed] consumers, [bus] owners, [spawn]
├─ tauten-baseline.json  tauten-persisted.lock
├─ crates/
│  ├─ kernel/                  ring 0   alder-kernel  alder-update-kernel
│  │                                    alder-fileops-kernel  groves-kernel
│  ├─ core/                    ring 1   alder-domain  alder-tokens  alder-view
│  │                                    alder-theme-bridges  alder-shell-model
│  │                                    alder-update-core  alder-appearance
│  │                                    alder-fileops  alder-proc  alder-command
│  │                                    groves-core
│  ├─ adapters/                ring 2   alder-kwin  alder-system  alder-fileops-gio
│  │                                    alder-procfs  groves-podman  groves-engine
│  │                                    groves-client
│  └─ ui/                      ring 3   alder-ui
├─ shell/                      ring 4   taskbar/ launcher/ quick-settings/ notifyd/
│                                       notifications/ lockd/ wallpaper/
├─ services/                   ring 4   update/ appearance/
├─ apps/                       ring 4, each with its private ring 1 model
│  ├─ groves/                  app/ (today's groves and groves-ui)  data/  docs/
│  ├─ files/  terminal/  editor/  monitor/
│  └─ settings/  welcome/  installer/
├─ kwin/  session/             QML, JavaScript and the decoration; outside the profile
├─ image/                      the Containerfile, the checks, the VM and the drill
├─ design/                     tokens.json, the language, heritage, voice, mockups, assets
├─ proofs/  models/            one Lean project for every kernel; the TLA+ models
├─ tools/                      xtask/ (graph, spawn, logging, taste, claims, affected, shot,
│                              config-defaults, config-docs; new-app to come)
│                              gallery/ (every kit widget in every state)
│                              and the JavaScript design tooling, as today
├─ docs/                       architecture, engineering, verification, rfcs/
└─ .claude/skills/             thin agent skills that point at design/ and docs/
```

`crates/adapters/` is named for the ring, not for the tier: "edge", as #292 sketched it, is also the tier of the kit and of every binary, and a directory called `edge` beside `ui` and `apps` would say something false.

**In the image.** An app lands under `/usr` only: its binary in `/usr/bin`, its desktop entry, icon, D-Bus service file and command table under `/usr/share`. Defaults ship there too: each configuration area's commented default file is generated from its schema into `/usr/share/alder/defaults/`. Nothing is written into `/var` or `/etc` at build time; `/etc/alder` is the administrator's layer. What a user changes lives in their home: configuration as TOML under `~/.config/alder/`, state under `~/.local/state`, in shapes that are declared (R8).

### 6. CI for a large workspace

On 11 December every Rust job built the whole workspace and the KVM drill ran on any pull request that touched `crates/**`. That does not survive five apps. What follows is the workflow on `main` (`.github/workflows/ci.yml`, [#339](https://github.com/alderlinux/alder/issues/339)), then what is still to come.

- **One check to require.** The job `gate` needs every lane and passes when each lane passed or was skipped on purpose; it fails on a failure or a cancellation. Branch protection is the owner's setting and should name only `gate`.
- **A plan step.** `cargo xtask affected --base origin/<base>` maps the changed paths to crates and their reverse dependencies from `cargo metadata`, and prints which lanes run and with which `-p` list. A change to `alder-ui` runs every app; a change under `apps/terminal` runs Terminal. Documents, the image and the mockups affect no Rust. A push to `main` runs everything.

| Lane | Runs when | Does |
| --- | --- | --- |
| `basics` | Always | `cargo fmt --check`; `xtask graph` and its `--self-check`; `xtask logging --deny`; `xtask spawn --deny`; `xtask taste tokens`; `xtask claims`. All blocking. Compiles only `xtask`. |
| `inner` | An affected crate is ring 0 or 1 (or a tool) and reaches no toolkit | `cargo test -p` for them, on a plain runner with no system libraries: this is where most decision logic is tested. |
| `outer` | Any other crate is affected | `cargo test -p` for them in the image's Fedora with GTK, libadwaita, GtkSourceView and VTE; the whole workspace on `main`. |
| `tauten` | Any Rust crate is affected | `cargo tauten check` on the workspace. |
| `clippy` | Any Rust crate is affected | `cargo clippy --locked --workspace --all-targets -- -D warnings`. The whole workspace, because a lint in one crate can come from a change in another. |
| `gallery-shots` | The kit, the tokens or the gallery is affected | `cargo xtask shot` photographs the gallery in light and dark, as artefacts. It does not compare yet. |
| `deny`, `shell-profile`, `release-image-clean` | Always | `cargo deny check`; the bash profile in the image; nothing development-only in a release image, and generated token files match. |
| `gate` | Always | The one check. |

Two workflows of their own, with path filters:

- **`drill.yml`**, the A → B → A drill under KVM. In a pull request: `image/**` only. On `main`: after every push that changes anything shipped (`image/**`, `crates/**`, `apps/**`, `tools/**`, the tokens and assets, the manifests). That is question 9 as decided. Each app's state in the drill (R8) is not built.
- **`groves-e2e.yml`**, Groves' round trips on real Podman.

Still to come: the gallery's comparison with committed references (R9; [#102](https://github.com/alderlinux/alder/issues/102), [#199](https://github.com/alderlinux/alder/issues/199), waiting on the offscreen spike, [#49](https://github.com/alderlinux/alder/issues/49)); a `proofs` lane, nightly and before a release, with `--check-record` in every pull request ([#162](https://github.com/alderlinux/alder/issues/162)); an image-build lane with `bootc container lint`; and a local `cargo xtask check` that runs what CI would run for the current diff. Until then `-p <crate>` is the way to iterate, and `image/vm/dev-build.sh <cargo args>` runs cargo in the Fedora container CI uses.

### 7. Versioning, and releasing a piece on its own

**Everything versions with the image.** One `workspace.package.version`; every crate is `publish = false`; an app's About page shows the image's version. There is no per-app release and no matrix of app and OS versions to test.

Four things keep a version of their own because something outside the build can see them: a D-Bus interface (its name carries the major: `Groves1`), a persisted shape (`tauten-persisted.lock`, with a disposition for every change; not created yet), a configuration area, and a generated command table. For a configuration area the rule is the [configuration RFC](2026-12-12-config-in-dotfiles.md)'s: a key is never given a new meaning, a renamed key is still read under its earlier name, and a key the schema does not know is kept and reported once (CF4), so an older binary reads a newer file. The image's own property makes one of them sharper than usual: after a rollback, an **older** binary reads state a **newer** one wrote. So a persisted shape must be read tolerantly by its predecessor or carry a version the predecessor refuses cleanly, and the drill proves it (R8).

**A standalone piece** (the launcher, [#257](https://github.com/alderlinux/alder/issues/257); the tokens and the kit, [#232](https://github.com/alderlinux/alder/issues/232); Groves, if Flathub is taken up again) would be released out of the monorepo, not by leaving it:

1. It is declared in `rings.toml` as a named set of crates. `xtask graph` checks the set is closed: the launcher's set may not reach `alder-kwin` except through the adapter trait the GTK shell RFC already requires.
2. Only crates in a standalone set carry their own version. A release is a tag `<piece>-vX.Y.Z` on this repository.
3. `cargo xtask export <piece>` writes the set as a source tree with its own manifest and lockfile, for a tarball, a read-only mirror repository, or a crates.io publish. A Flatpak manifest can also build a workspace member from this repository at that tag; whether Flathub's reviewers accept that for a repository this size is not verified.

Nothing is exported until a release needs it, and none of this is built: `rings.toml` has no standalone sets and there is no `xtask export`. What is kept now is only the shape, which is the same rule the launcher already lives under.

### 8. The taste of Alder

The owner wants Alder's heritage and taste written into the repository, so that work by any agent or contributor looks and reads like Alder. This section says what to create. **Built so far** (12 December 2026): the tokens are 3.2 with `color.chart.*`, `color.terminal.*` and `color.syntax.*` ([#327](https://github.com/alderlinux/alder/issues/327), the first half of artefact 3), and the token-only lint, artefact 5, runs and blocks (`cargo xtask taste tokens` with `design/taste-allow.toml`, [#337](https://github.com/alderlinux/alder/issues/337)). **Not built:** heritage, voice, the combination tokens and written colour rules, the kit catalogue, the copy lint, the render lint's extensions, the skills, and parity in CI beyond the gallery's photographs.

What existed when this was drafted: `design/tokens.json` (3.1), `design/v3.md` with its principles and decisions, `design/README.md`'s six rules, the mockup kit, `render.mjs --lint` (clipped text, elements off the page) and the parity process. What is missing: the reasons behind the palette, any rule about which colours may sit together, any statement of the voice, and any check on either. The owner names Sanzo Wada's *A Dictionary of Color Combinations* (Seigensha) as the inspiration for the colour philosophy: few, muted, earthy colours that belong together, taken here from the Fen landscape (moss, fen, heather, ochre and copper, on paper-white or warm charcoal). That is written nowhere in the repository today. This draft has not consulted the book, and nothing here should copy its combinations: Alder's sets are its own, made in that manner.

Two findings from the tokens show why rules are needed, not only values. Two accents share a hex with a state colour: moss is `#3E7D5A`, which is also `ok`; clay is `#B5443A`, which is also `danger`. A chart series in clay reads as an error. And `v3.md` sets the clock at 12.5 px, a size `type.scale` does not contain.

| # | Artefact | What it contains | Where it lives | What enforces it |
| --- | --- | --- | --- | --- |
| 1 | **Heritage** | Why the alder and why Fen; the palette's source in that landscape; the lineage v1 → v2 → v3 and what each draft taught (today one paragraph and one table in `v3.md`, and one render of each earlier draft); the Wada inspiration in the owner's words; what Alder is not. | `design/heritage.md` | Nothing mechanical. The owner writes or approves it; every other artefact cites it. |
| 2 | **Voice** | How Alder writes, for interface strings, release notes, the website and the README: plain and confident; says what happened, what happens next and how to undo it; states a choice without defending it; concrete numbers ("3 photos are already in Lisbon"); buttons are verbs that name the outcome ("Keep both", "Stop grove"); no exclamation marks, no apology, no "simply". A glossary with the one spelling of each word (grove, Groves, the desk, Trash, "Alder (system)"). Good and bad examples drawn from the mockups. RFCs keep their Alternatives section; the voice governs how a verdict is worded, not whether it is given. | `design/voice.md` | Artefact 6. |
| 3 | **Colour rules and combination tokens** | A section of the language that states the philosophy, and tokens that make it checkable: `color.chart.*`, an ordered series palette so the same series has the same colour in every app (the decision #288 asks for); `color.terminal.*` and `color.syntax.*`, so the terminal's sixteen colours and the editor's scheme stop being literals; and `color.combination.*`, named sets in Wada's manner, each a ground (a paper or a charcoal) and the two to four colours that may share a surface with it, with the use it is for (chart, illustration, grove, syntax). Rules stated over them: copper appears as "here" and never as data, decoration or a grove; a grove dye appears only on a monogram, a chip or a grove's folder; a state colour appears only with a state; which meaning wins where an accent and a state colour share a value. Tokens version 3.2. | `design/tokens.json`; `design/colour.md` or a section of the language document | Artefacts 5 and 9; contrast for every declared pair joins claim T1. |
| 4 | **The kit catalogue** | One table: each component's name in the mockup kit, its `alder-view` type, its `alder-ui` widget and its gallery fixture. A component exists in both kits or in neither. | `design/kit.md`, generated from the gallery | `xtask gallery --check` (R9). |
| 5 | **Token-only lint** | No colour literal (hex, `rgb()`, a named colour) and no literal radius, duration or font in ring 3 and ring 4 Rust, in CSS, in QML, or in the mockup sources, outside generated files. An allowlist with a reason per entry, seeded from today's findings, that only shrinks, as the Tauten baseline does. Deterministic, so it blocks. | `cargo xtask taste tokens`; allowlist `design/taste-allow.toml` | CI lane `basics`. Built ([#337](https://github.com/alderlinux/alder/issues/337)). |
| 6 | **Copy lint** | Over the message catalogue, the mockups' text and the documents the voice governs: the banned words and marks, sentence case, one ellipsis character, straight or curly quotes, the glossary's spellings, a length limit per kind of control. Deterministic rules block. A reading by a model against `voice.md` is advice in review and never a gate, because it is not repeatable. | `cargo xtask taste copy`; rules in `design/voice.toml` | CI lane `basics`. |
| 7 | **Mockup render lint** | `render.mjs --lint`, extended: every computed colour resolves to a token or a declared mix; fonts are the three; radii, spacing and type sizes are token values; accent is used only on focus, selection and the primary action; each page declares the combination it uses and stays inside it; text meets contrast. And the existing promise, checked: every page re-renders byte for byte ([#103](https://github.com/alderlinux/alder/issues/103)). | `tools/render.mjs` | CI, on changes under `design/`. |
| 8 | **Agent skills** | Four thin skills, each a page that says when it applies, which documents to read, which command to run and what "done" means. `alder-design`: building or changing any surface. `alder-voice`: any string a user reads. `alder-mockup`: drawing with the kit, including the cast and the story the pages share, the states to draw and how parity points are written. `alder-new-app`: the nine stages above as a checklist. The canonical text stays in `design/` and `docs/`, linked from AGENTS.md, so an agent of any kind reads the same thing. | `.claude/skills/<name>/SKILL.md` | `cargo xtask taste skills`: every path a skill names exists. |
| 9 | **Design parity in CI, for apps** | The planned checks (renders on every push, token conformance read back from the widget tree, reference comparison, mockup comparison), extended from the shell to every app through the gallery. A later, heuristic addition: quantise a render's colours to the nearest token and report any hue outside the surface's declared combination. A heuristic reports and never blocks until planted violations show it is exact. | `tools/gallery`, CI lane `gallery` | The reference comparison blocks; the rest informs the parity review. |

**Order to build them**, each usable on its own:

1. Heritage and voice (1, 2). Words first: everything else cites them, and they cost only the owner's attention.
2. The colour rules and the new tokens (3). They unblock Monitor's charts and the Terminal and Editor palettes before any of those is built.
3. The token-only lint (5), on the mockup sources first, where the literals are today.
4. The skills (8), once there is something for them to point at.
5. The copy lint (6), on the mockups' text first, on the catalogue when translations land.
6. The mockup render lint's extensions (7).
7. The kit catalogue and parity in CI (4, 9), which wait on the gallery and the offscreen spike.

**How it ties into the new-app process.** Stage 2 does not pass without artefacts 5, 6 and 7 clean on the new pages. Stage 7 does not pass without 5 clean on the code and 4 in step. Stage 8 is artefact 9 plus the VM screenshots. The definition of done already says "no new allowlist entry"; growing `taste-allow.toml` is a design owner's decision, visible in the diff.

## Compatibility and reversibility

**An installed machine** observes nothing from the move. Groves keeps its bus name, its interface, its definition format and `~/Groves`. No binary is renamed.

**Existing links.** Transferred issues redirect. Groves' history is in this repository since the import; `alderlinux/groves` is deleted once its issues have moved ([#342](https://github.com/alderlinux/alder/issues/342), owner, 12 December 2026).

**Names.** Every Alder bus name, application id and desktop-entry id is under `dev.alderlinux.*` (owner, 12 December 2026; the shell's `org.alder.*` names moved in [#475](https://github.com/alderlinux/alder/issues/475)). Each served name has one owning crate in `rings.toml` `[bus]` (R7). Two `org.alder.*` strings stay on purpose, and neither is a bus name or an application id: the Plasma shell package `org.alder.shell` and the image label `org.alder.image.variant`.

**Settings.** An app's preferences are a file the user can read, edit, copy and keep in version control. There is nothing in dconf to migrate, since no Alder app shipped a schema.

**Undoing it.** A directory splits out again with its history (`git filter-repo`) into a new repository, so the merge is the reversible direction, as the repository RFC already argued. The rings are metadata and one small tool: dropping them deletes `rings.toml` and a CI step. The expensive things to undo are the ones worth having regardless: one kit, one file-operations kernel, one writer for groves.

**What becomes harder.** A standalone release now needs the export step of section 7. A contributor who wants only Groves clones everything. Both are accepted costs of "Alder-only".

**Rollback.** Section 7's rule (R8) is new behaviour the image must hold: state written by the newer image must not break the older one.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Leave two repositories | The reason for the split is gone, and every shared piece above would need copying or publishing. The duplication has already started with one app. |
| A repository per app, shared crates published or pinned by git | `deny.toml` forbids git sources, and publishing internal crates means versioning what is never released apart. A change to the kit would be five pull requests. |
| Groves as a submodule or subtree | Two histories and two CI set-ups pretending to be one. |
| One kernel crate for everything | Fewer crates, but every proof record goes stale on any kernel change, and a standalone piece would drag the whole kernel with it. One per domain costs four small crates. |
| File operations as a D-Bus service from the start | Right if several apps queued long jobs. Today one does. The library keeps the semantics identical and can be hosted by a service later without changing them. |
| Every app links `groves-engine`, as #292's table sketched | Simple, and it puts several writers on one grove. The lifecycle claims are about one machine. |
| The kit depends on the domain crates directly, with no `alder-view` | One crate fewer, and the kit then knows every domain: the god-crate the owner asked to avoid, and no way to render a widget from a fixture without the domain. |
| Ask Tauten for edge lists instead of writing `xtask graph` | Tauten considered and declined them; it names a project's own check as the route. |
| Flat `crates/` with rings only in metadata | Works, and costs no moves. The directories are a view; the metadata is the rule. It is the fallback if the re-layout proves too disruptive (question 10). |
| A second build system (Bazel, Buck) | Cargo's workspace, a path-aware plan step and per-lane caches are enough at this size. |

What would change the choice: a second app that needs queued file jobs (service); a community around Groves that is not Alder's (export, then perhaps its own home again); compile times that `-p` and the lanes cannot contain.

## Evidence and rollout

**Checked for the draft, on 11 December 2026.**

- Read: both repositories' manifests, `AGENTS.md`, CI workflows and documents; the open issues named above; Groves' kernel, D-Bus bridge and status; Tauten's README, rule reference, `LAYERS.md`, `PATTERNS.md` and its own `proofs/claims.toml`; Gripsack's architecture specification (its rings, its closed dependency lists, its architecture script) and Strop's workspace metadata, as examples of the profile applied.
- Counted with grep or `wc`: the line counts and colour literals quoted above; `gtk4` 0.11.5 and `glib` 0.22.11 in both lockfiles.
- Read off the manifests, not run through a tool: today's dependency graph breaks one of the proposed rules, and only as declared, not in substance: `groves-ui` (layer `ui`) depends on `groves-engine` and `groves-podman` (layer `adapter`). It is an app crate and becomes ring 4.
- Looked at: the mockups `15d`, `16c` and `17e`, for what file operations, the new-tab menu and a privileged save must do.
- Not run: any build, any move, `git filter-repo`, the proof toolchain. Not verified: that GTK's accessibility tree is readable offscreen; that Flathub would build from a monorepo tag; GitHub's behaviour for skipped required checks; anything about the Wada book beyond its title and publisher as the owner gave them.
- State of #292's preconditions: alderlinux/groves#66 is merged; `alderlinux/groves` has no `v0.1.0` tag yet; "Groves in the image" ([#150](https://github.com/alderlinux/alder/issues/150)) is open.

**State on 12 December 2026**, read from `main` at `c8c4e6e`, its manifests (`cargo metadata`), `rings.toml`, the workflows, `docs/engineering.md`, `docs/verification.md` and the issues' state. Nothing was built or run for this revision.

| Step | State |
| --- | --- |
| 1 Record the decisions | Partly. GOVERNANCE.md, the default-apps RFC's decision log and the image recipe say what was decided. AGENTS.md's standing decisions still read as they did before the apps were Alder's ([#739](https://github.com/alderlinux/alder/issues/739)). The registry row lands with this revision. |
| 2 Rules before moves | Done: `rings.toml`, `cargo xtask graph` (blocking, [#313](https://github.com/alderlinux/alder/issues/313)), `alder-domain` ([#50](https://github.com/alderlinux/alder/issues/50)). |
| 3 Clear the baseline | Open ([#76](https://github.com/alderlinux/alder/issues/76)). |
| 4 Import Groves | Done at `v0.1.1` ([#341](https://github.com/alderlinux/alder/issues/341)). |
| 5 One tracker | Open ([#342](https://github.com/alderlinux/alder/issues/342)). |
| 6 Converge Groves | Done: tokens, stylesheet and kit, the service mode, `groves-client`, series and stats ([#343](https://github.com/alderlinux/alder/issues/343) to [#347](https://github.com/alderlinux/alder/issues/347)). Each grove's cgroup in the interface is open ([#349](https://github.com/alderlinux/alder/issues/349)). |
| 7 One proof project | Not started ([#78](https://github.com/alderlinux/alder/issues/78)). |
| 8 Re-layout | Open ([#340](https://github.com/alderlinux/alder/issues/340)); question 10 is answered. |
| 9 Scaffolding and gallery | `tools/gallery` and `cargo xtask shot` exist; `xtask new-app` is open ([#336](https://github.com/alderlinux/alder/issues/336)); `xtask gallery --check` (R9) follows the kit catalogue ([#744](https://github.com/alderlinux/alder/issues/744)). |
| 10 The first new app | In progress: Terminal and Editor are scaffolded with their models; Files, Monitor and Settings are queued. |

Where this RFC and `main` still differ, each with its issue: the standing decisions in AGENTS.md and the documents that still call this RFC a draft ([#739](https://github.com/alderlinux/alder/issues/739)); permit call sites, persisted shapes and generated files in R7 ([#740](https://github.com/alderlinux/alder/issues/740)); bus names served but not listed in `rings.toml` ([#741](https://github.com/alderlinux/alder/issues/741)); five ring 1 crates without `allowed-deps` ([#745](https://github.com/alderlinux/alder/issues/745)); and the taste artefacts with no issue of their own ([#744](https://github.com/alderlinux/alder/issues/744)).

**Rollout.** Each step is safe alone and leaves `main` working. None of this blocks M1's shell work.

1. **Record the decisions.** AGENTS.md's standing decisions, the repository and default-apps RFCs' decision logs, GOVERNANCE.md's Groves section, the registry row for this RFC. Documents only.
2. **Rules before moves.** Add `rings.toml` and `cargo xtask graph` against today's flat layout, reporting only. Create `alder-domain` (#50) and move the shared types and readings out of `alder-shell-model`, so the adapters stop depending on the shell's model. Then make the check blocking.
3. **Clear the baseline** in `alder-tokens` ([#76](https://github.com/alderlinux/alder/issues/76)) before anything is moved: the baseline names files by path, and it may only shrink.
4. **Import Groves with its history**, once `v0.1.0` is tagged and #150 has landed: `git filter-repo` with path renames that put each crate at its final place, then one merge. The import commit changes manifests only: Groves' crates state `edition = "2021"` explicitly, its workflows arrive as the `groves-e2e` lane, the two `deny.toml` merge (Alder's licence list already contains Groves'). Behaviour is identical; the round trip passes.
5. **One tracker.** Transfer Groves' open issues with `area/groves`, carry its milestones over, delete the repository.
6. **Converge Groves on the shared crates**, one pull request each, each with before and after screenshots and no intended visual change: the copied tokens give way to `alder-tokens`; the stylesheet generator to `alder-theme-bridges` and `alder-ui`; the series and stats move to `alder-proc`; the D-Bus bridge gains a windowless service mode and `groves-client` is written against it; widgets move to the kit as their second user arrives.
7. **One proof project** at the root when the toolchain is set up (#78), with both kernels in its gate.
8. **Re-layout Alder's own crates** into the ring directories: one mechanical pull request (moves, path edits, workflow filters), announced on #292 and done when few open pull requests touch `crates/` (one of six does today). It is last because it is the most disruptive and the least valuable step.
9. **The scaffolding and the gallery**: `xtask new-app`, `tools/gallery`, the CI lanes.
10. **The first new app through the nine stages**, and a note afterwards on what the process got wrong.

The taste artefacts of section 8 are built beside these, in their own order. Only the last two (the kit catalogue and parity in CI) wait on a step here, the gallery.

**Finish line.** One clone builds the shell and Groves; `cargo xtask graph --self-check` fails each planted violation; Groves draws with `alder-ui` and looks as it did; `alderlinux/groves` is deleted; and one new app has reached the image through the process as written. The first three hold on `main` as far as CI shows; the last two do not yet.

## Unresolved questions

None remain. The draft put twelve questions to the owner, each with a recommendation. Some the owner answered in person between 11 and 12 December. For the rest, the owner accepted this RFC on 12 December 2026 and directed that the recommendation be taken as the decision; those are marked "on the coordinator's recommendation".

| # | Question | Decision | Decided |
| --- | --- | --- | --- |
| 1 | Which earlier decisions does this replace? | The standing decision against an Alder file manager, terminal and editor is withdrawn, and so is the reason for Groves' separate repository. Alder owns Groves, Files, Terminal, Editor, Monitor and Settings. | Owner, 11 and 12 December |
| 2 | When are the four apps built? | Now, from the apps queue, by several agents at once. An app's M1 skeleton does not wait for its RFC; shipping in the image does. The draft's recommendation (after M2, Monitor first, Files last) was not taken. | Owner, 11 and 12 December |
| 3 | What must an Alder app pass before it replaces the app it succeeds? | Each app's RFC carries a written replacement test: the tasks its predecessor is actually used for. An app enters the release image when it passes, and not before. Never two apps for one job in the launcher. The image carries no stand-in meanwhile (owner, 12 December), so for an app with nothing to replace, as Terminal has since Ghostty was removed, the test is the bar for shipping a first one. "Open" and "Save" dialogs in other people's apps remain the portal's file chooser, not Files. | 12 December, on the coordinator's recommendation, with the owner's decision on stand-ins |
| 4 | File operations: a library, or a service from the start? | A library, hosted by the app that starts the job, with the machine kept as plain data so it can move behind a service when a second app needs queued jobs. Built so. | 12 December, on the coordinator's recommendation |
| 5 | One writer for groves? | Yes. Only Groves talks to Podman; everything else uses `groves-client`, and Terminal runs `groves enter`. Built so, and held by `rings.toml` `[closed]`. | 12 December, on the coordinator's recommendation |
| 6 | One kernel crate per domain? | Yes, four: shell, update, groves, file operations. Two exist (`groves-kernel`, `alder-fileops-kernel`). | 12 December, on the coordinator's recommendation |
| 7 | Does Groves keep its embedded terminal? | No, and it did not wait for Terminal: Groves dropped it ([#433](https://github.com/alderlinux/alder/issues/433)). One job, one app. | Owner, 12 December |
| 8 | Licences | No change: GPL-3.0-only, the tokens MIT. `alder-view` and `alder-ui` are decided when [#232](https://github.com/alderlinux/alder/issues/232) is taken up, the launcher's set when [#257](https://github.com/alderlinux/alder/issues/257) is. | 12 December, on the coordinator's recommendation |
| 9 | When does the A → B → A drill run? | In a pull request only for the image recipe and the update path; on `main` after every merge that changes anything shipped, blocking promotion; always before a release. `drill.yml` runs so today, except that the update service does not exist yet to filter on. | 12 December, on the coordinator's recommendation |
| 10 | Move the existing crates into ring directories at all? | Yes, once, at a quiet moment ([#340](https://github.com/alderlinux/alder/issues/340)). Until then shared crates are flat in `crates/`, apps are `apps/<name>/{model,app}`, and the rings hold from metadata. | 12 December, on the coordinator's recommendation; the interim layout is the owner's, 12 December |
| 11 | Translations: gettext or Fluent? | gettext, one catalogue for the workspace. | Owner, 12 December |
| 12 | The taste artefacts | An agent drafts `design/heritage.md` and `design/voice.md` from `v3.md`, the mockups and the owner's words, and the owner rewrites freely. The design owner curates the combination sets. A series in a chart takes its colour from the chart palette (`SeriesSlot`), never a grove's dye; the dye stays on the grove's chip and monogram, as `alder-view` has it. `.claude/skills/` holds thin wrappers and the substance stays in `design/` and `docs/`. | 12 December, on the coordinator's recommendation |

Two questions the draft left to other RFCs: whether Terminal writes a libghostty binding no longer exists, since the owner chose VTE as Terminal's one backend (12 December); and whether a privileged save goes through Alder's own polkit helper or gvfs' `admin://` backend is the Editor RFC's ([#378](https://github.com/alderlinux/alder/issues/378), [#392](https://github.com/alderlinux/alder/issues/392)).

## Decision log

2026-12-11: Owner (direction): Alder owns its core apps so the design language is enforced everywhere: Groves, Files, Terminal on a libghostty core, Editor as an everyday editor and not an IDE, Monitor. Calendar, Calculator and the like stay GNOME. They may live "in a mono-repo style so that they share functionality / crates / guarantees", with a "single crate responsible for something and shared between different apps"; what is shared, the architecture, the process for a new app and how formalisation and rings apply "needs careful thought".

2026-12-11: Owner, in [#292](https://github.com/alderlinux/alder/issues/292): the shape (one Cargo workspace beside the image, crates by tier, `apps/` and `shell/`) and a five-step migration. This draft keeps both and changes two details, each argued above: `groves-podman` and `groves-engine` are not shared, and the re-layout moves from step 4 to last.

2026-12-11: Owner (relayed to the drafter while drafting): "the taste of Alder" is to be captured in the repository: the visual language, a colour philosophy inspired by Sanzo Wada's *A Dictionary of Color Combinations* with a palette from the Fen landscape, the voice, and the heritage. Section 8 recommends how; it creates nothing.

2026-12-11: This text drafted. Not yet accepted.

2026-12-11: Owner ([#292](https://github.com/alderlinux/alder/issues/292)): work proceeds on the basis of this draft, which stays unmerged. For the apps queue that direction takes the place of the `accepted` label.

2026-12-12: Owner, recorded on the pull request: app M1 skeletons do not wait for per-app RFCs; shared crates go flat in `crates/` and apps in `apps/<name>/{model,app}` until the re-layout (#340); the Groves port lives in `groves-core`; Groves moves into this repository and the standalone repository is deleted (#342); `Groves1` gains per-grove cgroups and limits (#349); translations are gettext (question 11).

2026-12-12: Owner: **Terminal uses VTE (`vte4`) as its one backend. libghostty is dropped, and Alder writes no renderer.** Groves drops its built-in terminal now (#433). Later the same day: Alder ships no Ghostty at all, and the image has no terminal until Alder Terminal ships (#459).

2026-12-12: Owner: Alder owns Groves, Files, Terminal, Editor, Monitor and Settings; "One job, one app" is principle 8 of the design language; a label names the job, never the product; `alder-apps` owns launching for every app ([shared capabilities](../shared-capabilities.md)).

2026-12-12: Owner: every bus name, application id and desktop-entry id is `dev.alderlinux.*` (#475). Every binary logs with `tracing` to the journal through `alder-log` (#473). The foundation is built by Alder's own agents and outside agents build apps only, contract first.

2026-12-12: Owner: configuration is plain text. Every setting Alder owns is TOML under `~/.config/alder/` through `alder-config`, with no GSettings schema and no dconf key of Alder's own ([RFC](2026-12-12-config-in-dotfiles.md), accepted). It replaces this RFC's "App preferences" row and the schema in sections 4, 5 and 7.

2026-12-12: Built and made blocking since the draft, and now part of this text: `cargo xtask graph` (#313), the one `gate` check with the affected-crates plan (#339), `cargo xtask claims` (#338), `cargo xtask taste tokens` (#337), `cargo xtask logging --deny` (#474), `cargo xtask spawn --deny` with the `[spawn]` list in `rings.toml` (#636), and Clippy with `-D warnings`.

2026-12-12: **Owner: accepted.** The owner approved this RFC and the app RFCs in advance and said to start working on them. Where a question was still open (3, 4, 5, 6, 8, 9, 10 and 12), the owner accepted the recommendation as the decision, on the coordinator's recommendation. The text was revised the same day to describe `main` as it is; the P3 that the draft cited for `locate` is P9 in `verification.md`. Differences between this RFC and `main` are listed under "Evidence and rollout" with their issues.

2026-12-27: Post-audit consolidation (69 → ~46 crates, flat `crates/` + `shell/` + `services/` superseding `#340`, `[workspace.dependencies]`, single-stage `Containerfile`, `alder-ui` parity, and migrating Groves off Relm4) is proposed in draft [Monorepo consolidation and alder-ui parity](2026-12-27-monorepo-consolidation-and-ui-parity.md).

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md).

2027-01-01: The supersession is undone by [The settled direction](2027-01-01-settled-direction.md); this RFC is accepted again. The architecture stands: one workspace, the rings, the shared crates and how an app is built. The list of apps it is applied to changes: Groves, Terminal, Settings and Welcome are Alder's; Files is frozen; Editor and Monitor are cut.
