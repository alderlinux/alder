# Engineering: tiers, layers and types

How Alder's Rust is organised and checked. The decision record is the [engineering discipline RFC](rfcs/2026-12-10-engineering-discipline.md); the rules an agent or contributor follows are in [AGENTS.md](../AGENTS.md) and the generated [AGENTS.tauten.md](../AGENTS.tauten.md). What is proved and what is only tested is in [verification.md](verification.md).

Alder follows the [Tauten](https://github.com/tauten-dev/tauten) profile, the same discipline as the owner's other Rust projects. Its premise: the compiler already stops memory errors; what gets through is `unwrap` on input, unchecked arithmetic, a `_ =>` arm that swallows a new variant, and library code that quietly reads the clock or the filesystem. Tauten turns those into checked rules, sorted by how much authority a crate holds.

## Three tiers

| Tier | Meaning in Alder | Rejected there |
| --- | --- | --- |
| `kernel` | Pure, `no_std`, dependency-free decisions over plain data. Eligible for Lean proofs over the code that ships. | Floats, `HashMap`, `Rc`/`RefCell`, any dependency, any exception to a rule |
| `core` | Libraries. State machines, parsers, generators, models. Effects arrive as parameters (a clock, a directory, an event). | Ambient filesystem, clock, environment, network and process access; `unwrap`, panicking indexing, unchecked arithmetic; globals; detached threads |
| `edge` | Startup and IO: binaries, D-Bus, Podman's API, bootc, KWin's interfaces, GTK and its event loop. The only tier that may create authority. | `unwrap`, ignored results, stubs |

The rule of thumb: **if it decides, it is kernel or core; if it talks to the world, it is edge.** An edge crate should be boring: read the world into typed events, hand them to a machine, carry out the commands that come back.

## Layers

Inside the tiers, the workspace declares an order of layers (`[workspace.metadata.tauten]` in the root `Cargo.toml`). A crate may depend on a workspace crate of its own or an earlier layer only (TAU-T004):

```
kernel → domain → model → adapter → ui → app → tools
```

## Crate map

Generated from the workspace manifests by `cargo xtask crate-map` (`cargo xtask crate-map --check` runs in CI). Shared libraries live flat under `crates/`, shell surfaces under `shell/`, system/user services under `services/`, the seven core apps under `apps/`, and developer tools under `tools/` (RFC [monorepo consolidation](rfcs/2026-12-27-monorepo-consolidation-and-ui-parity.md), #1531).

### `alderlinux/alder`

<!-- BEGIN GENERATED CRATE MAP -->
| Crate | Path | Tier | Layer | What it holds |
| --- | --- | --- | --- | --- |
| **`alder-fileops-kernel`** | `crates/alder-fileops-kernel` | kernel | kernel | The decisions of file operations as total functions over plain data: conflicts, plans and names. no_std, no dependencies. |
| **`alder-kernel`** | `crates/alder-kernel` | kernel | kernel | The shell's decisions: the window model and the taskbar's view of it, pure and toolkit-free |
| **`alder-update-kernel`** | `crates/alder-update-kernel` | kernel | kernel | The update machine: whether an update may be fetched, staged, announced or rolled back, as a pure step |
| **`groves-kernel`** | `crates/groves-kernel` | kernel | kernel | Groves kernel: nominal types and the grove lifecycle machine, pure and toolkit-free |
| **`alder-domain`** | `crates/alder-domain` | core | domain | Nominal types shared by every Alder crate: identifiers, image references, versions and units. Parsing and validation, no I/O. |
| **`alder-tokens`** | `crates/alder-tokens` | core | domain | Alder design tokens, parsed from design/tokens.json |
| **`alder-view`** | `crates/alder-view` | core | domain | The Alder kit's vocabulary as plain data: what an app's model says and alder-ui draws. No toolkit, no domain. |
| **`groves-core`** | `crates/groves-core` | core | domain | Groves core: Podman wire types, the container specification, reconciliation and view models, all sans-IO |
| **`alder-admin`** | `crates/alder-admin` | core | model | The privileged helper's contract and logic with no bus and no root: the answers and refusals, the ports Admin, Backend, AsyncBackend, Processes, Authority and AsyncAuthority with in-memory fakes, and the signal procedure. No I/O. |
| **`alder-appearance-core`** | `crates/alder-appearance-core` | core | model | The appearance decision as a pure function: which files and settings follow from the user's style, dark palette and accent |
| **`alder-apps`** | `crates/alder-apps` | core | model | Which apps are installed, who opens what, and how an app is handed work: the model and ports behind Open with, the launcher and Default apps. No I/O. |
| **`alder-backup`** | `crates/alder-backup` | core | model | Home backup, contract first: the types, what is left out, the manifest, the restore choice, the ports Backup and GroveSource and their fakes. No I/O. |
| **`alder-command`** | `crates/alder-command` | core | model | Commands, chords, contexts, the keymap and the one ranking function: the machinery behind the launcher and every app's command palette. No toolkit. |
| **`alder-config`** | `crates/alder-config` | core | model | Alder's configuration contract: typed schemas, layered resolution, comment-preserving edits, the reload machine, the write plan and the ConfigStore port with its fake. No I/O. |
| **`alder-fileops`** | `crates/alder-fileops` | core | model | File operations for Alder's apps: the nominal types, the ports (Tree, Trash, Volumes) and MemFs, the in-memory filesystem tests and fixtures build on. |
| **`alder-proc`** | `crates/alder-proc` | core | model | Process and cgroup snapshots, attribution to apps, groves and the system, rates, and the ports Procs and Cgroups with in-memory fakes. Pure; reading /proc is alder-procfs. |
| **`alder-shell-model`** | `crates/alder-shell-model` | core | model | Compositor-agnostic model of what the Alder shell shows: windows, taskbar, pager. No I/O, no Wayland, no GTK. |
| **`alder-theme-bridges`** | `crates/alder-theme-bridges` | core | model | Tokens in, text out: the Alder stylesheet and the colour files for other people's GTK apps. Pure generation, no I/O. |
| **`alder-update-core`** | `crates/alder-update-core` | core | model | The update driver: the machine of alder-update-kernel over the Deployments and Registry ports, the bootc status parser and the persisted record. No I/O of its own. |
| **`alder-admin-client`** | `crates/alder-admin-client` | edge | adapter | alder-admin's port Admin over dev.alderlinux.Admin1 on the system bus, alder-proc's Signals through SignalProcess, and serve, which exports any AsyncBackend at the object (the service's and the tests'). |
| **`alder-apps-gio`** | `crates/alder-apps-gio` | edge | adapter | The real side of the Apps and Launcher ports: reads desktop entries, defaults and autostart, and starts another app's process. |
| **`alder-backup-client`** | `crates/alder-backup-client` | edge | adapter | Home backup over the bus: the Backup port as a client of dev.alderlinux.Backup1, and the matching export for any implementation of the port (the service's and the conformance test's). |
| **`alder-config-gio`** | `crates/alder-config-gio` | edge | adapter | The real files behind alder-config's ConfigStore: three layers, watching through links, atomic writes that never replace a link |
| **`alder-fileops-gio`** | `crates/alder-fileops-gio` | edge | adapter | The real side of alder-fileops: local files, the Trash, volumes and the change monitor, through GIO |
| **`alder-kwin`** | `crates/alder-kwin` | edge | adapter | KWin's window list and virtual desktops (Plasma Wayland protocols) as alder-shell-model events |
| **`alder-log`** | `crates/alder-log` | edge | adapter | The one logging initialiser: tracing to the systemd journal, a filter from ALDER_LOG, standard error when there is no journal. |
| **`alder-procfs`** | `crates/alder-procfs` | edge | adapter | alder-proc's ports over /proc and cgroup v2: processes, cgroup accounting and signals that check the start time first |
| **`alder-system`** | `crates/alder-system` | edge | adapter | The machine, as the shell reads it: NetworkManager, BlueZ, power-profiles-daemon, UPower, PipeWire and logind |
| **`groves-client`** | `crates/groves-client` | edge | adapter | The client of dev.alderlinux.Groves1: how the shell and every app learn about groves |
| **`alder-ui`** | `crates/alder-ui` | edge | ui | Presentation shared by Alder's shell processes: the stylesheet generated from the tokens, and layer-shell set-up |
| **`alder-launcher`** | `shell/alder-launcher` | edge | app | Alder's launcher: the centred search panel and the full-screen app grid |
| **`alder-lockd`** | `shell/alder-lockd` | edge | app | Bridges logind's Lock signal (loginctl lock-session, lid, idle) to KWin's screen locker |
| **`alder-notifyd`** | `shell/alder-notifyd` | edge | app | Alder's notification service: owns org.freedesktop.Notifications and draws the toasts |
| **`alder-quick-settings`** | `shell/alder-quick-settings` | edge | app | Alder's quick settings panel: Wi-Fi, Bluetooth, power mode, volume, battery and the power menu |
| **`alder-screenshot`** | `shell/alder-screenshot` | edge | app | Alder's screenshots: Print and Alt+Print, taken through KWin, saved, copied and said |
| **`alder-taskbar`** | `shell/alder-taskbar` | edge | app | Alder's taskbar: a GTK 4 layer-shell bar fed by KWin's window list |
| **`alder-wallpaper`** | `shell/alder-wallpaper` | edge | app | Alder's wallpaper: a background layer surface, since KWin draws none without Plasma's shell |
| **`alder-updated`** | `services/alder-updated` | edge | adapter | The system update daemon and session notifier: owns dev.alderlinux.Update1 on the system bus, drives alder-update-core over bootc and skopeo, and keeps the desktop update notification in sync. |
| **`alder-vscode-sync`** | `services/alder-vscode-sync` | edge | adapter | Per-user installer and updater for native VS Code in ~/.local/share/vscode (#1520) |
| **`alder-admind`** | `services/alder-admind` | edge | app | The privileged helper: owns dev.alderlinux.Admin1 on the system bus, runs as root, and signals one process for a caller polkit has authorised. |
| **`alder-appearance`** | `services/alder-appearance` | edge | app | The appearance service: the one writer of Alder's generated theme files, GNOME interface settings and KDE colour scheme |
| **`alder-backupd`** | `services/alder-backupd` | edge | app | The one process that copies Home to a backup and back: owns dev.alderlinux.Backup1, follows the chosen drive, and notifies when a connected-drive run ends. |
| **`alder-config-cli`** | `services/alder-config-cli` | edge | app | alder-config: check, show, path and derived. For people who keep their settings in a repository, and for bug reports. |
| **`alder-editor-model`** | `apps/editor/model` | core | model | Alder Editor's model: what the editor holds and shows, as plain data. No GTK, no I/O. |
| **`alder-files-model`** | `apps/files/model` | core | model | Alder Files's model: what the browser holds and shows, as plain data. No GTK, no I/O. |
| **`alder-monitor-model`** | `apps/monitor/model` | core | model | Alder Monitor's state and view as plain data. No GTK, no I/O. |
| **`alder-settings-model`** | `apps/settings/model` | core | model | The model for Alder Settings: what the app holds and shows, as plain data. No GTK, no I/O. |
| **`alder-terminal-model`** | `apps/terminal/model` | core | model | Alder Terminal's model: what the terminal holds and shows, as plain data. No GTK, no I/O. |
| **`alder-welcome-model`** | `apps/welcome/model` | core | model | Alder Welcome's model: what the first-run window holds and shows, as plain data. No GTK, no I/O. |
| **`groves-model`** | `apps/groves/model` | core | model | Groves-private pure model: card views, diagnosis, history, limits, reconciliation and coordinator |
| **`groves-backend`** | `apps/groves/backend` | edge | adapter | Groves backend: Podman client, container engine, coordinator service and D-Bus host |
| **`groves-init`** | `apps/groves/init` | edge | adapter | Static Rust PID 1 container init for curated Alder groves |
| **`alder-editor`** | `apps/editor/app` | edge | app | Alder Editor: a tabbed GtkSourceView window |
| **`alder-files`** | `apps/files/app` | edge | app | Alder Files: the file browser on the desk |
| **`alder-monitor`** | `apps/monitor/app` | edge | app | Alder Monitor: the system monitor for apps and groves |
| **`alder-settings`** | `apps/settings/app` | edge | app | Alder Settings: the settings app on the desk |
| **`alder-terminal`** | `apps/terminal/app` | edge | app | Alder Terminal: the terminal on the desk |
| **`alder-welcome`** | `apps/welcome/app` | edge | app | Alder Welcome: the window that opens on the first sign-in |
| **`groves`** | `apps/groves/app` | edge | app | Groves: development environments on Podman, for GTK |
| **`fake-groves`** | `tools/fake-groves` | edge | tools | Dev-only: serves fixture groves over dev.alderlinux.Groves1, so a shot of the launcher (or Files, Monitor, Terminal) can show grove rows without Podman |
| **`gallery`** | `tools/gallery` | edge | tools | A window that shows what the kit draws: the palette, the type scale, and a page per kit widget |
| **`xtask`** | `tools/xtask` | edge | tools | Workspace maintenance commands: graph, crate-map, affected, claims, icons, taste, logging, spawn, config-docs, config-defaults, and shot |
<!-- END GENERATED CRATE MAP -->

Not Rust, and outside the profile: `kwin/` (effects, scripts, the overview) and `session/` (the lock and login themes, session units), in QML and JavaScript; and, from M2, the window decoration, a fork of Breeze's in C++, which is the only C++ Alder writes. They hold no logic of their own, and their constants are generated from the tokens.

### Groves

Imported from `alderlinux/groves` at `v0.1.1` (#341) and consolidated under #1531: shared crates (`groves-kernel`, slim `groves-core`, `groves-client`) sit flat in `crates/`, while Groves-private crates (`groves-model`, `groves-backend`, `groves`) live under `apps/groves/` alongside `data/` and `docs/`.

Rules that follow from the map:

- **A model never names a toolkit, a bus or a container engine.** `groves-core` emits `Command::Create { spec }`, and the adapter carries it out. `alder-shell-model` has never heard of GTK.
- **An adapter never decides.** If `alder-kwin` needs an `if` about what the taskbar should show, that `if` belongs in the model.
- **Presentation is thin.** A GTK component maps a view model to widgets and events to messages. It keeps no state it cannot rebuild and makes no decision. A component that grows logic gets it moved inward until it can be tested without a display.
- **Code moves inward to gain guarantees.** Proving something means moving the decision into a kernel crate (moved, not copied; production calls it), stating the theorem and adding a mutant that must break it.

## Nominal types

Identifiers and units are never bare integers or strings.

| Type | Wraps | Rule |
| --- | --- | --- |
| `AppId` | a desktop-file ID | The identity of an app. Parsed and validated once at the edge. |
| `WindowId` | a compositor handle | Valid only for the connection (`Epoch`) that issued it. A stale handle cannot be turned into a request: the type carries its epoch. |
| `DesktopId`, `OutputId` | compositor handles | As above. |
| `GroveId` | an identifier Groves assigns | Stable across reset. `GroveName` is the user-visible name and the container name, with its grammar checked. In `groves-core`. |
| `ImageDigest` | `sha256:` and 64 hex digits | The identity of an OS image or a grove's base image. A tag is never an identity. |
| `NotificationId` | the bus's `u32` | Never 0; allocation is a kernel function. |
| `Logical<T>`, `Physical<T>`, `Scale` | lengths and a fractional scale in 120ths | Mixing logical and physical pixels is a type error; conversion goes through `Scale` and its rounding is a proved function. |
| `Bytes`, `Millis` | quantities | No bare `u64` crosses a crate boundary. |

Use Tauten's refined types and `id!` family where they fit. In the kernel, types are plain and comparisons are explicit, in the shape the proof translation accepts.

## Machines and capabilities

A protocol is a machine: `step(state, event) -> (state, command)`, with a driver at the edge that carries out the commands and feeds back what happened. A recorded tape of events replays exactly, which is how a field bug becomes a test.

Core code that needs the world takes a capability as a parameter (`&dyn Clock`, a directory handle, a port trait). Only the edge constructs one. Ports are small traits defined beside the machine that needs them: `Deployments` and `Registry` in `alder-update-core`, `Windows` in `alder-shell-model`, `Engine` in `groves-core`.

## The checks

| Check | Where | What fails it |
| --- | --- | --- |
| `cargo fmt --check`, `cargo test --workspace` | CI `basics` | The usual. |
| `cargo tauten check` | CI `tauten`, [script](../.github/scripts/tauten-gate.sh) | Any tauten 2.1.0 MIR effect budget (`TAU-E001..E002`), structural health (`TAU-C001..C004`, `TAU-U004`), protocol (`TAU-R006`, `TAU-A008`, `TAU-A020`, `TAU-U003`, `TAU-S050`/`S051`), persisted shape (`TAU-P001`), or component boundary (`TAU-M002`) violation against `tauten.v2.toml`. |
| `cargo xtask graph` (and `--self-check`) | CI `basics`, `rings.toml` | Any ring finding R1 to R7 on the workspace's resolved dependencies, or a planted violation the detector misses. Blocking. |
| `cargo xtask spawn --deny` | CI `basics`, `rings.toml` `[spawn]` | `std::process::Command` in a crate the `[spawn]` table does not list with its reason (#636). Blocking. |
| `cargo xtask logging --deny` | CI `basics`, [`print-allowed.toml`](../tools/xtask/print-allowed.toml) | `println!`, `eprintln!` or `dbg!` outside the listed command-line entry points (#474). Blocking. |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | CI `clippy` | Any Clippy warning. Blocking. |
| `cargo xtask taste tokens` | CI `basics`, [`design/taste-allow.toml`](../design/taste-allow.toml) | A literal colour, radius, duration or font family in the Rust of `alder-ui` and the app crates, in CSS, or in the mockup sources, that the allowlist does not list; an allowlist entry that no longer matches. Generated files and test code are skipped. The list only shrinks. |
| `cargo xtask icons` | CI `basics`, `tools/xtask/icons-allow.toml` | An icon name in the Rust of `crates/` and `apps/`, in QML or in a desktop entry's `Icon=` that is neither in the generated `Alder` theme nor a shipped app icon; `Inherits` does not count. A name computed at run time is not seen. A listed name that is no longer asked for is a warning, so that branches checked before the list existed cannot turn `main` red. |
| `cargo xtask claims` | CI `basics`, [verification.md](verification.md) | A claim that says it is tested and has no test named with its ID, a claim marked "Not written" that has one, a test named with an ID the document does not list. |
| `cargo deny check` | CI `deny`, [`deny.toml`](../deny.toml) | A new advisory, a yanked crate, a licence outside the list, a git or registry source that is not listed. |
| Proof gate (`cargo tauten proofs`) | Local and nightly; added in Phase 0 | Drift between the kernel and its committed translation, a claim that no longer builds, an unexpected axiom, a mutant that survives. |
| Models (TLC) | Added with the first model | An invariant violated, or a calibrated negative that passes. |
| Design parity | Added in Phase 0 with the first GTK surface | A shell surface that drifts from its mockup ([design parity](design-parity.md)). |
| Budgets | Measured on reference hardware at each milestone | A latency, frame or idle budget missed ([polish programme](rfcs/2026-12-10-polish-programme.md)). |

### Tauten 2.1.0 effect budgets, structure, and protocol checks (`tauten.v2.toml`)

Alder runs **tauten 2.1.0** (`tauten-driver` MIR/`TyCtxt` Fact Graph extraction + Lean-proved `tauten-analyzer-kernel`, #1549). Today **27 workspace crates**—every kernel, every app/shell model, and every pure domain/core/client crate—are compiler-verified pure (`effects = []`) in `tauten.v2.toml` (with all 25 pure kernel/core/model crates also locked via selective `allowed_deps` under `TAU-M002`, and workspace effects locked in `tauten-effects.lock`). `[protocol] deny_join_handle_drop = true` (`TAU-A020`) is enforced with zero detached handle drops, `[structure]` budgets (`TAU-C001..C004`, `TAU-U004`) are locked shrink-only in `tauten-structure-ratchet.toml`, persisted ADTs are locked transitively in `tauten-persisted.lock` (`TAU-P001`), `alder_fileops::save::StagedTemp` enforces linear completion (`TAU-R006`), and daemon entrypoints enforce narrow startup boundaries (`TAU-S050`). `cargo tauten audit` reports zero `unsafe` in any kernel/model/core crate and zero `extern "C"` unwind hazards. Removing the remaining `panic!` in `alder-tokens::Palette::get` stays tracked in #76.

### What the profile does not cover

GTK, Relm4 and QML code cannot be proved and is only partly testable. It is checked three other ways: offscreen renders compared with the mockups, measurements on reference hardware, and the rule that it holds no decisions. The honest boundary is stated in [verification.md](verification.md).

## Logging

Every binary logs with `tracing` to the systemd journal, from day one (owner decision, 12 December 2026). The crate is `alder-log` (#473); a binary calls `alder_log::init(&AppId)` first in `main` and then uses `tracing::{error, warn, info, debug}`. Rings 0 and 1 do not log and do not depend on `tracing`: they return values and typed errors, and rings 2 and 4 log them. `println!`, `eprintln!` and `dbg!` belong only to command-line entry points whose output is their interface, listed in `tools/xtask/print-allowed.toml`; `cargo xtask logging` reports the rest.

- **Levels.** `error`: the user lost something, or a service Alder needs is gone. `warn`: degraded; carried on without something. `info`: lifecycle, one line per event. `debug`: per request or per frame; off unless asked for.
- **Fields, not formatted text.** `tracing::warn!(file = %path.display(), error = %e, "could not save the history")`. A field is a journal field, so it can be filtered on.
- **Never logged.** File contents, the clipboard, passwords and tokens, notification bodies, and the full command lines of other people's processes.
- **Reading a log.** `journalctl --user -t <app id> -f` follows one app; add `-o json` for the fields. Seen in the dev VM (#605): the identifier is the app id; `error` is priority 3, `warn` 4, `info` 5 (notice) and `debug` 6, so `journalctl -p warning` and `-p 4` mean what they say; a field `file` arrives as `F_FILE`, so `journalctl --user F_FILE=...` filters on it. `image/vm/check-journal.sh` checks this in a running VM, and the update drill runs it. `ALDER_LOG=debug` (or `warn,alder_notifyd=debug`) in the app's environment changes the filter; the default is `info`. With no journal (a test, a container) lines go to standard error.

## CI lanes

The `plan` job runs `cargo xtask affected --base origin/<base>`: changed paths map to workspace crates by directory, then to their reverse dependencies from `cargo metadata` (dev-dependencies included). A path outside every crate that some crates read is listed in `EXTRA` (`design/tokens.json`, `apps/groves/data/`); documents, the image and the mockups affect no Rust; any other path, and `Cargo.toml`, `Cargo.lock`, the toolchain file or `ci.yml`, affect everything. A push to `main` runs everything.

| Lane | Runs when | Does |
| --- | --- | --- |
| `basics` | Always | `cargo fmt --check`, `xtask graph` (and its self-check), `xtask logging --deny`, `xtask spawn --deny`, `xtask taste tokens`, `xtask icons` (and its self-check), `xtask claims`. Compiles only `xtask`. |
| `inner` | An affected crate is ring 0 or 1 (or a tool) and reaches no GUI toolkit | `cargo test -p` the affected ones, on a plain runner with no system libraries. |
| `outer` | Any other crate is affected | `cargo test -p` them in Fedora 45 with GTK; `--workspace` on `main`. |
| `tauten`, `gallery-shots` | Any Rust crate is affected; the kit, the tokens or the gallery is affected | As before. |
| `clippy` | Any Rust crate is affected | `cargo clippy --locked --workspace --all-targets -- -D warnings`, in Fedora 45 with GTK. |
| `deny`, `shell-profile`, `release-image-clean` | Always | As before. |
| `gate` | Always | Passes when every lane above passed or was skipped on purpose; fails on a failure or a cancellation. Branch protection (the owner's setting) should name only `gate`. |

The drill and Groves' end-to-end jobs have their own workflows and path filters.

## Parking an app

An app that is cut leaves this repository for [`alderlinux/alder-parked`](https://github.com/alderlinux/alder-parked) with its history, and can come back the same way. [Parking an app](parking.md) is the procedure: splitting the paths out of a fresh clone with `git filter-repo`, scanning their history, merging them into the parked repository, checking that the history was preserved, removing the paths in the pull request that takes the app out of the image, and the reverse.

## Supply chain

- Dependencies come from crates.io. No git source is allowed.
- rustls only. No OpenSSL in anything Alder writes.
- A `kernel` crate has no dependencies. A `core` crate lists the ones it may use (`allowed-deps`), so a new dependency in the middle of the system is a visible, reviewed change. Every ring 1 crate declares the list, empty or not; `cargo xtask graph` fails for a ring 0 or ring 1 crate that has a third-party dependency and no list (#745), and Tauten holds a crate to the list it declares (TAU-T003). The root manifest declares no ban list of its own: Tauten's built-in list of authority types (TAU-A001) covers files, processes and clocks in `kernel` and `core` crates, and `cargo xtask spawn` covers `std::process::Command` everywhere else.
- State that outlives a run (notification history, grove definitions, the update record) is declared as a persisted shape, so a change to its format is a decision with a migration, not an accident.
