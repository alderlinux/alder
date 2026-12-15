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

Crates in **bold** exist today. The rest are planned; each is created by the issue that first needs it and declares its tier and layer in the same change. Groves was imported with its history on 12 December 2026 (#341) and is part of this workspace; its crates are listed second.

### `alderlinux/alder`

| Crate | Tier | Layer | What it holds |
| --- | --- | --- | --- |
| `alder-kernel` | kernel | kernel | The decisions, as total functions: the window model's reducer and the taskbar's view of it, notification grouping and expiry, pixel and scale arithmetic. Works over interned integers and fixed-size data. Proved ([verification](verification.md)). |
| `alder-update-kernel` | kernel | kernel | The update machine's `step`: whether an update may be staged, applied or rolled back. One kernel crate per domain ([monorepo RFC](rfcs/2026-12-11-monorepo-and-app-architecture.md), question 6, accepted 12 December 2026), so an app that never updates anything does not link it. |
| **`alder-domain`** | core | domain | Nominal types shared by everything: `AppId`, `WindowId`, `DesktopId`, `OutputId`, `NotificationId`, `ImageDigest`, `ImageRef`, `Version`, `Logical<T>`, `Physical<T>`, `Scale`, `Bytes`, `Millis`, and the `quantity` module (`Timestamp`, `UtcOffset`, `Rate`, `Percent` and the printing functions `size`, `size_of`, `rate`, `duration`, `remaining`, `age`, `day_and_time`). Parsing and validation, no IO. A window, desktop or output handle carries the `Epoch` of the connection that issued it; `alder-shell-model` re-exports the ids. |
| **`alder-fileops-kernel`** | kernel | kernel | The decisions of file operations as total functions over plain data: `plan` (conflicts and the three answers of `15d`, merge, "keep both" names, self-nesting) and `step`, the running job: one effect in flight, a cross-device move that removes the source only after the sync of its copy, Trash that is not delete, and progress that adds up. Property-tested now (F1 to F7, F10); Lean proofs follow with the proof toolchain. |
| **`alder-tokens`** | core | domain | `design/tokens.json` as typed values. MIT. |
| **`alder-view`** | core | domain | The kit's vocabulary as plain data: `Chip`, `Sidebar`, `Row`, `EmptyState`, `Toast`, `Banner`, `Confirm`, `Conflict`, `Progress`, `Series`, `Meter`, `PaletteEntry`, `Action`, with `Tone`, `Dye` and `SeriesSlot` for colour. Every focusable thing carries a required `Label`. No dependency, no toolkit. |
| **`alder-command`** | core | model | Commands, chords and contexts, the keymap with the user's overrides (an ambiguous chord is refused, naming the command in the way), providers behind one trait, and the one ranking function. The launcher is this machinery with the desk's providers; an app's palette is the same machinery with the app's. Each app's table is also generated into `/usr/share/alder/commands/<app-id>.json`. Depends on `alder-view` and `serde_json`. |
| **`alder-theme-bridges`** | core | model | Tokens in, text out: the Alder stylesheet (loaded by `alder-ui`) and libadwaita's named colours for `~/.config/gtk-4.0/gtk.css`, for light, more contrast and warm charcoal, with the chosen accent; the same for GTK 3 (adw-gtk3) and a KDE colour scheme for KWin's decorations and Plasma's dialogs. Contrast checks over every palette. GtkSourceView schemes `alder-light` and `alder-dark` for the Editor (`image/rootfs/usr/share/gtksourceview-5/styles`). Still to come: decoration metrics and QML constants, the VS Code colour theme, motion constants (the terminal themes and the lock screen's QML constants are generated by `tools/*.mjs` today). Pure generation; the committed copies under `image/rootfs/usr/share/alder/theme` are checked by `cargo test`. |
| **`alder-appearance-core`** | core | model | The appearance decision as a pure function: from the user's style (light or warm charcoal) and accent, which files (GTK 4 and GTK 3 colours, the KDE colour scheme), GNOME interface settings and portal values follow. The saved state's format. Property-tested. |
| **`alder-appearance`** | edge | app | The appearance service and the one writer of those files and settings (claim T4): `alder-appearance serve` applies the choice in `~/.config/alder/appearance.toml` (#597) at sign-in and again whenever the file changes (a mistake changes nothing and raises one notification), and, from the `appearance`, `desk` and `input` areas, writes the fonts, icon theme, cursor, window behaviour and keyboard into GTK's `settings.ini` and named keys of KDE's `kdeglobals`, `kwinrc`, `kcminputrc` and `kxkbrc` (#598; the table is `alder-appearance-core::derived()`, printed by `alder-config derived`; probe in `docs/evidence/config/`), and answers `dev.alderlinux.Appearance1` (`SetStyle` and `SetAccent` edit the file; `Changed`). A file of the user's own is backed up, never overwritten. Settings and quick settings (#248) call it. |
| **`alder-apps`** | core | model | Which apps are installed and who opens what. `catalog` (#461): `AppEntry`, `MimeType`, `Origin`, the `Apps` port, `FakeApps` and its conformance suite, `parse_entry` for desktop entries. `open` and `door` (#462): `Target`, `offers`, `plan`, the `Launcher` port with `FakeLauncher`, and each Alder app's `Door`. Depends on `alder-domain`, `alder-view` and `groves-core`. |
| **`alder-config`** | core | model | Alder's settings as plain text ([RFC](rfcs/2026-12-12-config-in-dotfiles.md), #593, #594): typed schemas with defaults, `resolve` over the user's, administrator's and image's layers, diagnostics with a line, the comment-preserving `edit`, the reload machine that keeps the last good configuration, and the port `ConfigStore` with `FakeConfig`. Holds the desk's areas; an app declares its own. Sans-IO; property-tested (CF1 to CF5). `cargo xtask config-defaults` writes each area's commented default file to `image/rootfs/usr/share/alder/defaults/` from the schemas (`--check`, and a test, fail when the committed files differ). `cargo xtask config-docs` writes `docs/reference/configuration.md`, the reference page, the same way. |
| **`alder-shell-model`** | core | model | What the shell shows, with no toolkit and no compositor: the window list, the taskbar, the pager, launcher results, notification presentation, quick settings. Interns domain values and calls the kernel. Produces plain-data view models. `desk` takes the pins and quick settings tiles from `alder-config`'s `desk` area (#599): the shell keeps what the last good file said, and "pin" and "unpin" are functions of the list. |
| `alder-update-core` | core | model | The update protocol as a sans-IO machine: events from bootc and the registry in, commands out. Release metadata. |
| **`alder-log`** | edge | adapter | The one logging initialiser (#473): `alder_log::init(&AppId)` installs `tracing` with a journald layer (identifier is the app id) and a filter from `ALDER_LOG`, or standard error with a one-time warning if there is no journal. Rings 0 and 1 do not log. |
| **`alder-config-gio`** | edge | adapter | The real files behind `ConfigStore` (#595): `~/.config/alder`, `/etc/alder` and `/usr/share/alder/defaults`, watched through `alder-fileops`' `Watch` port, including through links; atomic writes that never replace a link. |
| **`alder-config-cli`** | edge | app | The `alder-config` command (#596): `check`, `show`, `path` and `derived` over the real files, never a write. Golden tests per subcommand over a fixture folder. Installed in the image as `/usr/bin/alder-config`. |
| **`alder-apps-gio`** | edge | adapter | The real `Apps` and `Launcher` (#464): desktop entries, `mimeapps.list`, `xdg-terminals.list` and autostart read from injected directories, file-monitor watching, and the one place another app's process is started (`GioLauncher`). Passes the `alder-apps` conformance suite. |
| **`alder-kwin`** | edge | adapter | The only code that speaks to KWin: the window list and virtual desktops in, model events out; shell actions in, requests out. A thin internal boundary, not a swappable backend. |
| **`alder-screencast`** | edge | adapter | A live picture of one window for the taskbar's hover cards: KWin's `zkde_screencast_unstable_v1` on its own Wayland connection, a PipeWire stream read on a thread, frames shrunk and handed over as updates. The only code that links libpipewire. A stream that fails says so; the fallback to a still is the model's (`alder_shell_model::live`). |
| **`alder-procfs`** | edge | adapter | `/proc`, `/sys` and cgroup v2 behind `alder-proc`'s ports `Procs`, `Cgroups`, `Signals` and `Machine` (processor, memory, pressure, storage, network, temperatures, graphics from DRM `fdinfo` and amdgpu or Intel files, power; each source that is missing is absent, never zero): parsers that never panic, and a signal that is sent only after the pid's start time is read again (PS2). Passes the conformance suite the fakes pass. |
| **`alder-system`** | edge | adapter | D-Bus clients behind ports: NetworkManager, BlueZ, UPower, PipeWire/WirePlumber, logind, the notification bus name, the settings portal, Groves' interface. |
| **`alder-tray`** | edge | adapter | The status-notifier tray on GIO: `org.kde.StatusNotifierWatcher`, the host, item properties and `com.canonical.dbusmenu`. The rules (which items show, menu clean-up) are in `alder-shell-model::tray`. |
| **`alder-ui`** | edge | ui | Presentation shared by the shell and the apps: loading the generated stylesheet, Alder's widgets, icons, layer-shell setup. No decisions. The widgets (`alder_ui::widgets`) are built from `alder-view` values: the app window frame, sidebar and header so far. An app styles itself with one call, `alder_ui::install_app_stylesheet(AppScheme::System)` (or `Light`/`Dark` for a `--scheme` flag): libadwaita's named colours and the kit's CSS, light or warm charcoal, following the appearance service when asked to. |
| **`alder-taskbar`**, **`alder-launcher`**, **`alder-quick-settings`**, **`alder-notifyd`**, `alder-notifications` | edge | app | The shell's processes. Each wires adapters to a model and presents it. |
| `alder-update` | edge | app | The update service and its interface: bootc and Flatpak behind ports, driving `alder-update-core`. |
| **`alder-proc`** | core | model | Processes and cgroups for Monitor and the shell: snapshots, attribution of every process to one app, one grove or the system (PS1), rates from two snapshots, and the ports `Procs`, `Cgroups` and `Machine` (whole-machine readings: processor, memory, storage, network, temperatures, graphics, power) with scripted fakes. The bounded series behind the charts and the End and Force quit machine (PS3, PS4). |
| **`alder-fileops`** | core | model | File operations, contract first: the nominal types (`Path`, `Name`, `Stamp`, `EntryId`, `JobId`, `Entry`, `FsError`), the ports `Tree`, `Trash` (with `restore_to`, `purge`, `empty` and `purge_expired`, each item saying whose Trash it is in, and the 30-day rule `trash::{expires, expired}`, F14) and `Volumes`, `Properties` (an entry's `details`, `set_permissions`, `can_write`, a cancellable `measure`; the mode rules are pure, F15), `Devices` (drives, discs, phones and cameras, mounted or not: `devices`, `mount`, `mount_with`, `eject` to `SafeToRemove`, `subscribe`; F16) with `Feed` events, and `Servers` (network places: `ServerAddress::parse` at the edge, `connect` by event, `answer`, `cancel`, `servers`, `bookmark`, `forget`, `disconnect`, `reconnect`, `recent`; a lost connection is `Lost` then `Disconnected`; F17), with a scripted network in `MemFs`, and `MemFs`, the in-memory filesystem with failure injection that app fixtures and the save protocol's fault tests build on. Also the save protocol (F9), the `Watch` and `Recents` ports, the shared conformance suites the adapters pass, and the job machine (`job`): the kernel's `plan` and `step` over the ports, the conflict dialog and progress ring as `alder-view` data, and tapes of a run, and the undo journal (`journal`, F8; `rename_many` renames a batch as one undoable action, #824; `record_created` undoes what an archive job made, F13). Archives (`archive`, #738): `Staging` (an extract or compress job's first half, one effect per `step`, into a hidden folder in the destination, after which the job machine's own move asks the conflicts and renames into place), `confine` (F11), `Codec` and `MemCodec`, and reading an archive as a read-only folder (`Archives::open` gives an `Opened`: `info`, `list`, `open_entry`, `space_needed`; F18, #825). Search (`search`, #768): the port `Search` (`Query` in, `SearchRun` out: `Hit`s and one `End` that says which places were not covered and why, FL8), `Latest` (a new query cancels the one before), the walk both sides run (`search_walk`: matching, `.gitignore`, hidden files, network places left alone) and `MemSearch`, the fake. | |
| **`alder-fileops-gio`** | edge | adapter | The real side of `alder-fileops` for local files, through GIO: `GioFs` implements `Tree`, `Trash` (with `purge`, `empty`, `restore_to` and each item's place), `Properties`, `Volumes` and `Watch`; `GioDevices` implements `Devices` over the volume monitor and `GioServers` implements `Servers` over gvfs, passes the same conformance suite as `MemFs` on a temporary directory, and lists its named assumptions (atomic `rename`, `fsync`, the freedesktop Trash, inotify's coalescing). No `alder-ui` or `gtk4`; the change monitor runs on its own thread and main context. |
| **`alder-archive`** | edge | adapter | The real side of `Codec` (#738): zip, tar.gz and tar.zst read and written in memory (`zip`, `tar`, `flate2`, `zstd`), stopping a bomb at `BOUND` as it decompresses, returning member paths as written for `confine` to judge, links and encrypted members marked. Passes `conformance::archive`; crafted hostile archives are tested through the whole extract. |
| **`alder-search`** | edge | adapter | The real side of `Search` (#768): `LocalSearch` asks LocalSearch over the session bus (`Index`, `BusIndex`) for the folders it indexes, checks each candidate on disk by the walk's own rule, walks everything else (`Disk`) off the main thread, and ends with the places not covered; with the index absent everything is walked and the end says so. Never starts or configures the indexer. Passes `conformance::search` on a temporary directory. |
| **`alder-admin`** | core | model | The privileged helper's contract and logic with no bus and no root (#763): `admit` and `EtcPath` (AD1), the answers and refusals, `Hash`, the token `Granted` that only a polkit yes makes (AD3), the ports `Tree` (with `MemTree`, cut after any call: AD2, AD4, AD5), `Processes` (AD6), `Authority`, the service side `Backend` and its logic `Service`, the client's port `Admin` and `FakeAdmin`, and `conformance::admin`. Depends on `sha2`. |
| **`alder-admin-client`** | edge | adapter | `Admin` over `dev.alderlinux.Admin1` on the system bus (#763): `Client` (the content goes as a memory-file descriptor), `BusSignals` (`alder_proc::Signals` through `SignalProcess`, for Monitor), and `serve`, which exports any `Backend` at the object, finds out who called and reads at most 8 MiB from the descriptor. Passes `alder_admin::conformance` through a private `dbus-daemon`; a test compares the served interface and the client's calls with the XML (AD7). |
| **`alder-admind`** | edge | app | The privileged helper (#763): owns `dev.alderlinux.Admin1` on the system bus and runs as root. `RealTree` (a directory opened once, everything through `openat2` with no links and nothing outside), `RealProcs` (a `pidfd`), `Polkit` (`CheckAuthorization` with the message naming the file or process) and the journal; exits thirty seconds after the last call. Its `data/` holds the interface XML, the systemd unit (no network, no home folders, `/etc` the only writable path, four capabilities), the D-Bus service and policy files and the polkit policy. Starts no process. Not yet in the image: that goes with the first app that ships with it. |
| **`alder-backup`** | core | model | Home backup, contract first (#568): the types (`Location`, `Settings`, `Status`, `Progress`, `Outcome`, `Found`), `exclude` (the closed set of left-out rules and the total `excluded`; container storage can never be taken off the list), `manifest` (`backup.json`, `format` 1, `render` and `parse`), `restore` (`RestorePreview` and `Choice`, made only by `choose`), the ports `Backup` and `GroveSource` and their fakes. Property-tested now (HB1 for the rules, HB8). Depends on `alder-fileops` and `serde_json`. `listing` and `plan` (#569): `plan::backup` (steps `MakeFolder`, `Link`, `Copy`, `StoreLink`; HB1, HB6) and `plan::restore` (HB2) over two listings. `run` (the pure run machine: one effect in flight, cancel between effects, typed commands per side), `store` (the `Store` port and `drive`) and `memstore` (Home, the location and the Trash in memory, with faults): HB3 to HB5, HB7. The real store, the service `alder-backupd` and the client follow in #569. |
| **`alder-backup-fs`** | edge | adapter | The real filesystem under Home backup (#569): `FsStore` implements `alder-backup`'s `Store` and `Walk` over Home and one computer's folder on the location (hard links, copies that are synced and renamed, the folder exchange that commits a run, the freedesktop Trash), `probe` (links, permission bits, case, folder swap, read-only, inside Home, by trying them), `free_space` and `find`. Kill-tested on real files (HB3). |
| **`alder-backup-client`** | edge | adapter | `Backup` over `dev.alderlinux.Backup1` (#569): `Client` implements the port as a bus client, and `serve` exports any implementation of the port at `/dev/alderlinux/Backup1` (the service's and the conformance test's). Values cross as JSON text from `alder_backup::wire`. Passes `alder_backup::conformance` through a private `dbus-daemon`. |
| **`alder-backupd`** | edge | app | The one process that copies Home (#569): `Engine` is the real `Backup` (runs in a thread so a backup outlives the window; settings through `alder-config`'s `backup` area (`backup.toml`, read on each call, followed live, a file kept by another tool refused with `SettingsManaged`); `check` by probing; refuses a run that does not fit), exported as `dev.alderlinux.Backup1`. It starts a run when the chosen drive is mounted, at most once per connection, and sends one `GApplication` notification when that run ends; it exits when idle and the switch is off. It asks Groves through `groves::SessionGroves` (one `GroveClient` per question, since a run is on a worker thread): the manifest lists the groves, a restore rebuilds those whose name is free and skips the rest, and the files Groves keeps its definitions in are left out; the bus starts Groves if it is not running and a question waits for it (up to 45 s), and when Groves still cannot be reached the files are still backed up and a warning is logged. `NoGroves` remains for tests. Shipped in the image: `image/rootfs/usr/{share/dbus-1/services,lib/systemd/user}` (#574), checked by `image/check-backup.sh`. |
| **`alder-daylight`** | core | model | Which wallpaper mood (day, dusk, night) an instant belongs to: offline sunrise and sunset from the timezone's coordinates, fixed hours as the fallback, polar day and night. The schedule a later automatic dark mode can share. Sans-IO; property-tested. |
| **`alder-wallpaper`**, **`alder-lockd`** | edge | app | The wallpaper's background layer surface; the bridge from logind's `Lock` to KWin's screen locker. |
| **`xtask`** | edge | tools | Workspace maintenance commands. `cargo xtask graph` fails on R1–R7 findings using Cargo's resolved dependencies and `rings.toml`; `--self-check` verifies the detector with planted edges and omissions. `cargo xtask spawn [--deny]` fails for a crate not in `rings.toml` `[spawn]` that uses `std::process::Command` (#636). `cargo xtask logging [--deny]` lists `println!`, `eprintln!` and `dbg!` outside the entry points in `tools/xtask/print-allowed.toml` (blocking in CI since #474; it also scans `apps/`). `cargo xtask taste tokens` is the token-only lint. `cargo xtask shot` photographs a program's first window in a headless Wayland session (docs/design-parity.md). `cargo xtask claims` checks the claim bookkeeping of verification.md. `cargo xtask affected --base <ref>` (or `--all`, `--github`) prints which CI lanes a change needs. |
| **`gallery`** | edge | tools | A window that shows what the kit draws: the palette and the type scale, then one page per kit widget, light or dark. A kit issue adds its page to the registry in `tools/gallery/src/pages.rs`. |
| **`fake-groves`** | edge | tools | Dev-only, in no image: owns `dev.alderlinux.Groves` on a session bus and serves fixture groves over `dev.alderlinux.Groves1`, for `cargo xtask shot --with`. |
| **`alder-welcome-model`** | core | model | Welcome's state, `step` and `view` as plain data: the apps Alder brings and how each stands, the rows of "Start here", the switch; its `apps/welcome` configuration area and the `fixtures` module. No GTK. |
| **`alder-welcome`** | edge | app | The Welcome window (`dev.alderlinux.Welcome`, #190): the dusk panel, "Your apps", "Start here", the switch and Done. `--autostart` opens it only while the switch is on; `--scheme`, and with the `fixture` feature `--fixture installing|ready|offline`. The session starts it from `/etc/xdg/autostart`. Starts nothing itself: rows open through `alder-apps-gio`'s launcher. Data in `image/rootfs`. |
| `alder-installer` | edge | app | The installer's front end. |
| **`alder-settings-model`** | core | model | Settings state, reducer and empty fixture, with its view expressed as `alder-view` data. |
| **`alder-settings`** | edge | app | The Settings window (`dev.alderlinux.Settings`), styled by `alder-ui`; accepts `--scheme` and, with the `fixture` feature, `--fixture empty`. Data in `apps/settings/data/`. |
| **`groves-kernel`** | kernel | kernel | The lifecycle's `step` and the reconciliation function, over plain data, and `rebuild::plan`, the decision to create a grove from a backup's record. Proved. |
| **`groves-core`** | core | domain | The `Groves` port with its plain types, a scripted fake and one conformance suite; `Location` and `locate` (claim P9), and the `record` of a grove for Home backup with the `GroveRecords` port (claims GB1, GB2). `GroveId`, `GroveName`, grove definitions, the curated catalogue, the container specification as a pure function, the lifecycle driver, plans, the VS Code launch command. |
| **`groves-podman`** | edge | adapter | A typed client for the part of Podman's API Groves uses, over the user's socket. |
| **`groves-client`** | edge | adapter | The client of `dev.alderlinux.Groves1` behind `groves-core`'s `Groves` port (and, for Home backup, `GroveRecords` and `alder_backup::GroveSource`, and for Monitor, `GroveResources`: each grove's cgroup and limits, `Resources` and `ResourcesChanged`, interface version 3): the one way the shell and every app learn about groves. Open to the shell and the apps (`rings.toml`). |
| **`groves-engine`** | edge | adapter | Carries out the lifecycle's commands against Podman, the filesystem and the host's launchers. |
| **`groves-ui`** | edge | app | The GTK 4, libadwaita and Relm4 interface, its worker and its D-Bus bridge. Layer `app`: it is a ring 4 process that depends on two adapters. |
| **`groves`** | edge | app | The GTK 4 and libadwaita app, the D-Bus interface the shell reads, the command-line entry points. |
| `groves-init` | edge | app | Later: the init program for curated images. Runs inside a grove. |
| **`alder-editor-model`** | core | model | Alder Editor's state, `step` and `view`, as plain data, with the `fixtures` module (scaffold: the empty editor). No GTK. |
| **`alder-editor`** | edge | app | The Editor app: an `AdwApplication` (`dev.alderlinux.Editor`) with one window in Alder's colours; `--scheme`, and with the `fixture` feature `--fixture`. Data in `apps/editor/data/`. |
| **`alder-files-model`** | core | model | The file browser's state, reducer and empty fixture, with its view expressed as `alder-view` data. |
| **`alder-files`** | edge | app | The Files window (`dev.alderlinux.Files`), styled by `alder-ui`; accepts `--scheme` and, with the `fixture` feature, `--fixture empty`. Data in `apps/files/data/`. |
| **`alder-monitor-model`** | core | model | Monitor's state, `step` and `empty` fixture. `view` returns an `alder-view` empty state without sampling the machine. |
| **`alder-monitor`** | edge | app | The Monitor window (`dev.alderlinux.Monitor`), styled by `alder-ui`; accepts `--scheme` and, with the `fixture` feature, `--fixture empty`. Data in `apps/monitor/data/`. |
| **`alder-terminal-model`** | core | model | Terminal's state, reducer and empty fixture. Its view is plain `alder-view` data. |
| **`alder-terminal`** | edge | app | The Terminal window (`dev.alderlinux.Terminal`), styled by `alder-ui`; accepts `--scheme` and, with the `fixture` feature, `--fixture empty`. Data in `apps/terminal/data/`. |

Not Rust, and outside the profile: `kwin/` (effects, scripts, the overview) and `session/` (the lock and login themes, session units), in QML and JavaScript; and, from M2, the window decoration, a fork of Breeze's in C++, which is the only C++ Alder writes. They hold no logic of their own, and their constants are generated from the tokens.

### Groves

Imported from `alderlinux/groves` at `v0.1.1`. The directories are where the architecture RFC puts them: `crates/kernel/groves-kernel`, `crates/core/groves-core`, `crates/adapters/groves-podman` and `groves-engine`, and `apps/groves/` (`app/groves`, `app/groves-ui`, `xtask`, `data`, `docs`). The rest of `crates/` is flat until #340.

Rules that follow from the map:

- **A model never names a toolkit, a bus or a container engine.** `groves-core` emits `Command::Create { spec }`, and the adapter carries it out. `alder-shell-model` has never heard of GTK.
- **An adapter never decides.** If `alder-kwin` needs an `if` about what the taskbar should show, that `if` belongs in the model.
- **Presentation is thin.** A GTK component maps a view model to widgets and events to messages. It keeps no state it cannot rebuild and makes no decision. A component that grows logic gets it moved inward until it can be tested without a display.
- **Code moves inward to gain guarantees.** Proving something means moving the decision into a kernel crate (moved, not copied; production calls it), stating the theorem and adding a mutant that must break it.

## The app scaffold

`cargo xtask new-app <name>` (#336) writes an app's two crates and wires them in, so every app starts the same. The name is lower-case letters and digits (`cargo xtask new-app notes`); it refuses an app that exists and writes nothing then. It creates:

- `apps/<name>/model` (`alder-<name>-model`; core, model): `State`, `Event`, `Command`, `step`, `view()` returning `alder-view` data, a `fixtures` module (`NAMES`, `named`), and `tests.rs` with a property-test skeleton. The skeleton's `kind()` is an exhaustive `match` on `Event`, so a new event is a compile error until it is listed and drawn by the strategy: draw every event, with valid, stale and unknown ids.
- `apps/<name>/app` (`alder-<name>`; edge, app): an `AdwApplication` `dev.alderlinux.<Name>` with one window in Alder's colours, `--scheme system|light|dark`, and, behind the off-by-default cargo feature `fixture`, `--fixture <name>`. The binary matches the model's `Command` with no wildcard and logs and exits 1 if `view()` fails: a window never opens blank, and a fixture the window cannot draw is not a fixture (a test runs every name in `NAMES`).
- `apps/<name>/data/`: the desktop entry, the D-Bus service file and a placeholder icon. No GSettings schema; preferences are an `alder-config` area (#593) the app's own issue adds.
- `docs/evidence/apps/<name>/README.md`: where the app's evidence goes, beside the mockups it answers to.
- The two members in the workspace `Cargo.toml` (listed by name, as `apps/*/*` would also match Groves' `app` folder), the bus name in `rings.toml` `[bus]`, and the two rows in the crate map above.

The templates are in `tools/xtask/templates/app/`. A test generates `demo` in a copy of the repository and runs its tests, builds it and runs `cargo xtask graph` (`ALDER_NEW_APP_E2E=1`, in CI's GTK job); `cargo tauten check` passes on a generated app with the baseline unchanged.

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
| `cargo tauten check` | CI `tauten`, [script](../.github/scripts/tauten-gate.sh) | A finding `tauten-baseline.json` does not accept; a crate left unchecked. The baseline only shrinks. |
| `cargo xtask graph` (and `--self-check`) | CI `basics`, `rings.toml` | Any ring finding R1 to R7 on the workspace's resolved dependencies, or a planted violation the detector misses. Blocking. |
| `cargo xtask spawn --deny` | CI `basics`, `rings.toml` `[spawn]` | `std::process::Command` in a crate the `[spawn]` table does not list with its reason (#636). Blocking. |
| `cargo xtask logging --deny` | CI `basics`, [`print-allowed.toml`](../tools/xtask/print-allowed.toml) | `println!`, `eprintln!` or `dbg!` outside the listed command-line entry points (#474). Blocking. |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | CI `clippy` | Any Clippy warning. Blocking. |
| `cargo xtask taste tokens` | CI `basics`, [`design/taste-allow.toml`](../design/taste-allow.toml) | A literal colour, radius, duration or font family in the Rust of `alder-ui` and the app crates, in CSS, or in the mockup sources, that the allowlist does not list; an allowlist entry that no longer matches. Generated files and test code are skipped. The list only shrinks. |
| `cargo xtask fixtures [--deny]` | CI `basics`, [`fixture-mockups.toml`](../tools/xtask/fixture-mockups.toml) | A string in an app's `fixtures.rs` (or a text it `include_str!`s) that its named mockup source does not contain, or a fixtures file with named fixtures and no entry. Warning only until the tree is clean (#336); `--deny` fails. |
| `cargo xtask claims` | CI `basics`, [verification.md](verification.md) | A claim that says it is tested and has no test named with its ID, a claim marked "Not written" that has one, a test named with an ID the document does not list. |
| `cargo deny check` | CI `deny`, [`deny.toml`](../deny.toml) | A new advisory, a yanked crate, a licence outside the list, a git or registry source that is not listed. |
| Proof gate (`cargo tauten proofs`) | Local and nightly; added in Phase 0 | Drift between the kernel and its committed translation, a claim that no longer builds, an unexpected axiom, a mutant that survives. |
| Models (TLC) | Added with the first model | An invariant violated, or a calibrated negative that passes. |
| Design parity | Added in Phase 0 with the first GTK surface | A shell surface that drifts from its mockup ([design parity](design-parity.md)). |
| Budgets | Measured on reference hardware at each milestone | A latency, frame or idle budget missed ([polish programme](rfcs/2026-12-10-polish-programme.md)). |

### The baseline today

The two seeded crates were written before the profile was adopted. `tauten-baseline.json` accepts 14 findings (lossy casts, indexing, arithmetic and one panic in `alder-tokens`). It was 16 when the profile was adopted; reading the v3.1 tokens removed one, and the Phase 0 window model (which has no unchecked arithmetic) removed the one in `alder-shell-model`. Clearing them, and moving the window model's decisions into `alder-kernel`, are Phase 0 issues.

### What the profile does not cover

GTK, Relm4 and QML code cannot be proved and is only partly testable. It is checked three other ways: offscreen renders compared with the mockups, measurements on reference hardware, and the rule that it holds no decisions. The honest boundary is stated in [verification.md](verification.md).

## Logging

Every binary logs with `tracing` to the systemd journal, from day one (owner decision, 12 December 2026). The crate is `alder-log` (#473); a binary calls `alder_log::init(&AppId)` first in `main` and then uses `tracing::{error, warn, info, debug}`. Rings 0 and 1 do not log and do not depend on `tracing`: they return values and typed errors, and rings 2 and 4 log them. `println!`, `eprintln!` and `dbg!` belong only to command-line entry points whose output is their interface, listed in `tools/xtask/print-allowed.toml`; `cargo xtask logging` reports the rest.

- **Levels.** `error`: the user lost something, or a service Alder needs is gone. `warn`: degraded; carried on without something. `info`: lifecycle, one line per event. `debug`: per request or per frame; off unless asked for.
- **Fields, not formatted text.** `tracing::warn!(file = %path.display(), error = %e, "could not save the history")`. A field is a journal field, so it can be filtered on.
- **Never logged.** File contents, the clipboard, passwords and tokens, notification bodies, and the full command lines of other people's processes.
- **Reading a log.** `journalctl --user -t <app id> -f` follows one app; add `-o json` for the fields. `ALDER_LOG=debug` (or `warn,alder_notifyd=debug`) in the app's environment changes the filter; the default is `info`. With no journal (a test, a container) lines go to standard error.

## CI lanes

The `plan` job runs `cargo xtask affected --base origin/<base>`: changed paths map to workspace crates by directory, then to their reverse dependencies from `cargo metadata` (dev-dependencies included). A path outside every crate that some crates read is listed in `EXTRA` (`design/tokens.json`, `apps/groves/data/`); documents, the image and the mockups affect no Rust; any other path, and `Cargo.toml`, `Cargo.lock`, the toolchain file or `ci.yml`, affect everything. A push to `main` runs everything.

| Lane | Runs when | Does |
| --- | --- | --- |
| `basics` | Always | `cargo fmt --check`, `xtask graph` (and its self-check), `xtask logging --deny`, `xtask spawn --deny`, `xtask taste tokens`, `xtask claims`. Compiles only `xtask`. |
| `inner` | An affected crate is ring 0 or 1 (or a tool) and reaches no GUI toolkit | `cargo test -p` the affected ones, on a plain runner with no system libraries. |
| `outer` | Any other crate is affected | `cargo test -p` them in Fedora 45 with GTK; `--workspace` on `main`. |
| `tauten`, `gallery-shots` | Any Rust crate is affected; the kit, the tokens or the gallery is affected | As before. |
| `clippy` | Any Rust crate is affected | `cargo clippy --locked --workspace --all-targets -- -D warnings`, in Fedora 45 with GTK. |
| `deny`, `shell-profile`, `release-image-clean` | Always | As before. |
| `gate` | Always | Passes when every lane above passed or was skipped on purpose; fails on a failure or a cancellation. Branch protection (the owner's setting) should name only `gate`. |

The drill and Groves' end-to-end jobs have their own workflows and path filters.

## Supply chain

- Dependencies come from crates.io. No git source is allowed.
- rustls only. No OpenSSL in anything Alder writes.
- A `kernel` crate has no dependencies. A `core` crate lists the ones it may use (`allowed-deps`), so a new dependency in the middle of the system is a visible, reviewed change. Every ring 1 crate declares the list, empty or not; `cargo xtask graph` fails for a ring 0 or ring 1 crate that has a third-party dependency and no list (#745), and Tauten holds a crate to the list it declares (TAU-T003). The root manifest declares no ban list of its own: Tauten's built-in list of authority types (TAU-A001) covers files, processes and clocks in `kernel` and `core` crates, and `cargo xtask spawn` covers `std::process::Command` everywhere else.
- State that outlives a run (notification history, grove definitions, the update record) is declared as a persisted shape, so a change to its format is a decision with a migration, not an accident.
