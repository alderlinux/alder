# Shared capabilities: one stack per job

Design principle 8, "One job, one app" ([design/v3.md](../design/v3.md)), says an app hands work to the app that owns it, and that logic two apps need lives in one shared crate. This page lists every capability that two or more parts of Alder need, and names the one stack that provides it: the model that decides, the port, the adapter that touches the world, the `alder-view` value, the kit widget and the command. Groves' "Open in VS Code" and Files' "Open in VS Code" are then the same value from the same function, carried out by the same adapter.

It is the result of an audit on 12 December 2026 of the mockup sources, the shell's crates, Groves as imported (#431, #443) and the apps queue (#311 onwards). The rings are those of the [monorepo and app architecture RFC](rfcs/2026-12-11-monorepo-and-app-architecture.md) (accepted by the owner on 12 December 2026), section 2, which this page extends and does not change. Each row names the issue that builds it; whether a row is built is that issue's state, open or closed, and the crate map in [engineering.md](engineering.md) marks in bold the crates that exist.

The rule for adding a row is the RFC's: a second real user, not a guess. What was checked and left out is listed at the end, so it is not re-proposed without a new user.

`G` Groves, `F` Files, `T` Terminal, `E` Editor, `M` Monitor, `S` Settings, `sh` the shell.

## The table

| Capability | Ring 0 kernel | Ring 1 model, port and fake | Ring 2 adapter | Ring 3 `alder-view` and kit | Used by | Issues |
| --- | --- | --- | --- | --- | --- | --- |
| [Open and handoff](#open-and-handoff) | | `alder-apps::open`, `door`; port `Launcher`, `FakeLauncher` | `alder-apps-gio` | `OpenIn`, `OpenWith`; `open_in`, `open_with` | G F T E M S sh | #462, #466, #464, #465; movers #467, #476; doors #477 to #481 |
| [Installed apps](#installed-apps) | | `alder-apps::catalog`; port `Apps`, `FakeApps` | `alder-apps-gio` | `Row` | sh F M S G | #461, #464, #467 |
| [Where a path lives](#where-a-path-lives) | | `groves-core::location` | | grove chip, path bar | F T E M sh | #436, #471 |
| [Groves: the list, state, start and stop](#groves) | `groves-kernel` | `groves-core::port`; `FakeGroves` | `groves-client` | chip, monogram, status pill | F T E M sh | #436, #346, #345, #349 |
| [File operations, Trash and volumes](#file-operations-trash-and-volumes) | `alder-fileops-kernel` | `alder-fileops`; ports `Tree`, `Trash`, `Volumes`; `MemFs` | `alder-fileops-gio` | `Conflict`, `Progress`; dialogs, job popover, progress ring | F E G M | #435, #321 to #326, #334, #453 |
| [Change events](#change-events) | | `alder-fileops`; port `Watch` | `alder-fileops-gio` | `Banner` | F E, configuration | #468, #326 |
| [Recent files](#recent-files) | | `alder-fileops`; port `Recents` | `alder-fileops-gio` | `Row` | F E sh | #469, #470 |
| [Sizes, rates, durations, ages and "now"](#quantities-and-now) | | `alder-domain::quantity` | | text only | M F G T E sh | #463, #472 |
| [Commands, keys and ranking](#commands-keys-and-ranking) | | `alder-command` | | `PaletteEntry`; palette, keycaps | all | #315, #316, #333, #466 |
| [File and content search](#file-and-content-search) | | `alder-fileops`; port `Search`, `MemSearch` | `alder-search` | palette | F sh E | #768, #407, #395 |
| [Toasts in a window](#toasts-and-notifications) | | | | `Toast`; `toast` | F G T E | #314, #330 |
| [Processes, series and End](#processes) | | `alder-proc`; ports `Procs`, `Cgroups` | `alder-procfs` | `Series`, `Meter`; charts | M G T | #317 to #319, #347 |
| [Configuration](#configuration) | | `alder-config`; port `ConfigStore`, `FakeConfig` | `alder-config-gio` | `Banner` | all | #592, #593 to #600 |
| [Appearance](#appearance) | | `alder-appearance` | the Settings portal | `alder-ui::style` | all | #123, #243, #335, #451 |
| [Logging](#logging) | | none: rings 0 and 1 do not log | `alder-log` | | every binary | #473, #474 |
| [Home backup](#home-backup) | | `alder-backup`; ports `Backup`, `GroveSource`; `FakeBackup` | `alder-backup-client`; the service `alder-backupd` | the restore dialog | S, Welcome, G | #305, #568 to #570, #572 to #574 |
| [Authorisation](#authorisation) | | `alder-admin`; port `Admin`, `FakeAdmin` | `alder-admin-client`; the service `alder-admind` | `Confirm` | E M | #763, #392 |
| [Bus names](#bus-names) | | | one owner per name in `rings.toml` | | every process | #475, #312 |

## The contracts

### Open and handoff

*What opens where, with which app.* New crate `alder-apps` (ring 1, model), modules `open` and `door` (#462). Types: `Target` (a path as a `Location` with file or folder and an optional line and column, a URL, an app, a grove, a Settings page); `Role` (`Terminal`, `Editor`, `Code`, `Files`, `Browser`, `Groves`, `Monitor`, `Settings`), resolved to an app through the catalogue, never a product name in code; `Place` (the host, shown as "Alder (system)", or a grove); `Offer`, with a label from a closed enum. Two pure, total functions: `offers(target, apps, groves) -> Vec<Offer>` and `plan(offer, apps, groves) -> Result<Vec<Step>, Refused>`, where `Step` is `StartGrove(name)` or `Launch(..)` and `Launch` is a closed set (activate an app by its door, spawn an argument vector, show items in the file manager, open a URL). Port `Launcher`, with a recording `FakeLauncher`. `door` holds each Alder app's way in (Editor: files at a line; Terminal: a place and a folder; Files: show items or open a folder; Monitor: a grove or an app; Settings: a page; Groves: a grove) as one typed value that the caller formats and the receiving app parses. Provisional claims, property-tested: OP1 `plan_total`, OP2 `grove_stays_grove`, OP3 `door_round_trips`, OP4 `one_label`. Open with (#1089): `choices(path, snapshot, groves) -> Choices` (default, other handlers, running groves' apps, Other application, and where Always is allowed), `Choice::offer` and `plan_many` for several files of one type; claim OP5 `choice_stays_put`. Commands: `OpenProvider` (#466) turns offers into `alder-command` palette entries with the shared chords. Adapter: `alder-apps-gio` (#464) is the one place that starts another app's process. Kit: `open_in` and `open_with` (#465).

Decisions (owner, 12 December 2026). **A label names the job, never the product**: "Open in Terminal", "Open in Editor", "Open in VS Code", "Show in Files", "Open in Monitor", "Open in Groves", "Open in Settings". **`alder-apps` owns launching VS Code and a terminal in a grove for every app**; the Groves port has no `OpenEditor`, and Groves' own buttons run the same plan (#476). `alder-apps` may depend on `groves-core` for `Location` and the grove types for now; revisit at the re-layout (#340).

### Installed apps

`alder-apps::catalog` (#461): `AppEntry` (`AppId`, names, keywords, icon name, categories, MIME types, actions, and `Origin`: host, Flatpak or the grove that exported it), `MimeType`, and the port `Apps` (the list, handlers and the default for a MIME type, setting a default, the default terminal, startup apps, changes) with `FakeApps`. It is the launcher's list, Files' Open with, Monitor's app names and Settings' Default apps and startup apps (#420), and how the launcher learns that an app came from a grove (#467).

### Where a path lives

`Location` and `locate(path, &Roots)` in `groves-core` (#436): the realms are a grove's home, home, a device, a network place and the system. #471 adds the other direction and the text: `inside`, `from_inside` and `path_text(location, seen_from)`, for Terminal's Ctrl+click on a path printed inside a grove (#373) and for "Copy path". #1074 adds `groves_core::inside_paths` (`resolve_inside`, `present_inside`): with Projects shared, the grove's `Projects` is the host's `~/Projects`, not the shadow directory the host sees at the same path, so a path named inside a grove maps to the host only through the grove's definition, and `from_inside` is not for that case (the caller moves to it in #373). Every app shows a path through `Location`, with the kit's chip and path bar (#329, #330).

### Groves

The `Groves` port in `groves-core` (#436): `list`, `default_grove`, `start`, `stop`, `open_terminal`, `watch`; `GroveInfo`, `GroveState`, `Change`, `PortError`; `FakeGroves`. `groves-client` (#346) is the real side. Only Groves talks to Podman (RFC, R7).

### File operations, Trash and volumes

Compress and extract (#738) are the job machine's move behind a staging (`archive::Staging`; the codecs are `alder-archive`'s), and an archive opens as a read-only folder through `Archives` (#825), so conflicts, progress and cancel are the ones a copy has. As the RFC has it: the kernel's `plan` and `step` (claims F1 to F10), `alder-fileops`' job machine, save protocol and undo journal (which can rename a batch as one undoable step, #824, and undo what an extract or compress made, F13), and the ports `Tree`, `Trash` and `Volumes` with `MemFs` (#435). Monitor's Storage page and Groves' storage line read `Volumes`; they do not eject ("Eject in Files" is a handoff).

`Trash` holds everything the Trash page draws (#780): `restore` (`NotFound` when the original folder is gone, which is the app's cue to ask), `restore_to` a folder the person names, `purge` and `empty` (each needs the kernel's `DeletePermit`, so only a dialog's handler reaches them), each item's `TrashPlace` (this computer, a drive, or a grove, for the grove's chip), and the 30-day rule: `trash::expires` (days left) and `trash::expired` (the ids past 30 days). Files clears expired items at start and once a day while it runs, with an `ExpiryPermit` that exists only for an expired item and cannot stand in for a delete; nothing runs when Files is closed. F14 `trash_is_not_lost_by_accident` is the claim.

`Properties` (#781) is what Properties and drag and drop read: `details(path)` (type as a `MimeType`, size, items directly inside a folder, times modified, created and last opened, each optional, owner and group by name, whether the person owns it, and `Permissions`), `set_permissions` (only what differs; `PermissionDenied` when the person is not the owner; never the owner or the group, never recursive), `can_write(folder)` (false for a phone, an archive, a read-only mount) and `measure(folder, cancel, progress)` for a folder's total size, a call of its own so `details` never walks. `Permissions` is three `Access` words (`ReadWrite`, `ReadOnly`, `None`, and `Other` for what no word says, which round-trips) and `runs_as_program`; octal stays in the adapter, and the mode rules are pure functions in the crate, so the fake and the real adapter agree. F15 `permissions_round_trip` is the claim.

`Devices` (#782) is the sidebar's Devices list and the phone pages: a `Device` has an id, a label, a `DeviceKind` (`Drive`, `Disc`, `Phone`, `Camera`), a `DeviceState` (`NotMounted`, `Mounting`, `Mounted { mount, total, free }`, `Locked`, `Unmounting`, `SafeToRemove`), whether it can be ejected and its `DeviceAccess` (`ReadWrite`, `ReadOnly`, or `CopyOnly` for a phone over MTP, so the app can say nothing is written back). `mount` says why not (`DeviceLocked`, `NeedsPassword` answered with `mount_with`, `WrongPassword`, `NotSupportedHere` for an encrypted drive, which is stated as not supported here), `eject` leaves the device `SafeToRemove` (F16) or says `DeviceBusy`, and `subscribe` gives `DeviceEvent`s (`Added`, `Changed`, `Removed { was_mounted }`) on a `Feed`: a phone that is unlocked mounts by itself as an event, nothing polls. `Volumes` is unchanged and lists the mounted subset. A job writing to a device that is pulled out fails entry by entry with `NotFound` and loses nothing (F5).

`Servers` (#783) is Network (`15n` to `15p`) and has one port: `ServerAddress::parse` accepts exactly the five forms of the Connect dialog (`smb://`, `sftp://`, `https://` for WebDAV, `nfs://`, `ftp://`) and says which part is wrong; a password in the address is refused. `connect(address, remember)` returns a `ConnectId` and reports by event: `NeedsTrust { question }` first when the server cannot prove who it is (an SSH host key seen for the first time or changed, a TLS certificate the system does not trust; the question carries the host, fingerprint, signer, expiry and whether the identity changed), answered with `trust(id, Once | Always | No)` while the 20 seconds do not run; with nobody subscribed a first-seen host key is accepted and anything else is declined as `NotTrusted`; then `NeedsCredentials` (answered with `answer(id, Credentials, Keep::{Never, Session, Forever})`; wrong credentials ask again and after three tries are `WrongCredentials`, never shown as unreachable; the password is a `Secret`, goes to the keyring through the adapter and never into a file or a log), `Connected { place }` (a `Path` that `Tree` lists), or `Failed(ConnectError)` with `Unreachable { tried, after }` always within 20 seconds, `Refused`, `NotSupported`, `NotTrusted` (the person said `No` to a server's identity, or nobody was there to ask) or `Cancelled`. `servers()` lists connected, found and bookmarked servers with reachability; `bookmark`, `forget`, `disconnect`, `recent` (newest first, at most eight). A dropped connection is `Lost { place, at }`, after which every call below the place answers `FsError::Disconnected` so the app can keep the listing dimmed; `reconnect` is `connect` with what is remembered. The job machine has no pause yet: a write to a lost place fails entry by entry and loses nothing. F17 `a_connection_ends` is the claim.

### Change events

Port `Watch` in `alder-fileops` (#468): a subscription delivering `Change` values (appeared, changed with its new `Stamp`, renamed, went away, the place went away), scripted in `MemFs`. The GIO monitor of #326 implements it. Files' live folders (#399) and Editor's "changed on disk" (#388) are the first two users; the configuration files are the third (#595).

### Recent files

Port `Recents` in `alder-fileops` (#469): `list`, `note_opened`, `forget`, `clear`, changes; the adapter is the desktop's recent-files list (#470), so a file opened in any app is in Files' Continue row, the launcher's "Pick up where you left off" and Editor's quick open. How long entries are kept and what is never recorded are the Files RFC's (#395).

### Quantities and "now"

`alder-domain::quantity` (#463; [the rule is written in the module's documentation](../crates/alder-domain/src/quantity/mod.rs)): `Timestamp`, `Rate`, `Percent` beside `Bytes` and `Millis`, and pure functions `size`, `size_of`, `rate`, `duration`, `remaining`, `age`, `day_and_time`, each with a `Form` (`Prose` or `Compact`) and one English `Display`. Decisions (owner, 12 December 2026): one English rendering now and gettext later; "Today, 08:02" with the comma; spelled out in prose ("40 minutes ago"), short in compact meters and columns ("40 min ago"); sizes are decimal. There is no clock port: "now" is a parameter of every model's events, and ring 4 reads the clock. #472 removes the three existing copies.

### Commands, keys and ranking

`alder-command` (#315): `CommandId`, `Chord`, `Context`, `CommandTable`, `Keymap`, `Provider`, and the one ranking function (KB1 to KB3). The launcher (#316) and every palette (#333) use it. How a match is marked in a result is the kit palette's, once, not each app's.

### File and content search

One port, `Search` in `alder-fileops` (#768): a `Query` in, a `SearchRun` out (hits, then one `End` that lists the places not covered and why, FL8), with `MemSearch` as the fake and one walk (`search_walk::walk`) that both sides run. One adapter, `alder-search` (#768): LocalSearch for the folders it indexes, a walk for the rest. Ranking stays `alder-command`'s. Files' search (#407), the launcher's files provider and Editor's quick open use it.

### Toasts and notifications

A toast inside a window is `alder-view`'s `Toast` and the kit's `toast` (#330). A desktop notification is sent through `GApplication`, the protocol every app uses (RFC: no private side door); there is no shared crate for it.

### Processes

`alder-proc` and `alder-procfs` (#317 to #319), claims PS1 to PS4. Unchanged from the RFC.

### Configuration

Decision (owner, 12 December 2026; [RFC](rfcs/2026-12-12-config-in-dotfiles.md)): every setting Alder owns is a TOML file under `~/.config/alder/`, one per area, and there is no GSettings schema or dconf key of Alder's own. `alder-config` (#593) holds the machinery: `Schema` and `Key`, `resolve` over the user's, the administrator's and the image's layers, `Diagnostic`, the comment-preserving `edit`, the reload machine and the port `ConfigStore` with `FakeConfig` (claims CF1 to CF5). The desk's areas live in it (#594). **An app's keys are not shared**: each app declares its own area in its model crate with the same types (`apps/<app>.toml`), so the shared crate never learns them. `alder-config-gio` (#595) is the real files, watched through the `Watch` port. This replaces the monorepo RFC's "each app owns a GSettings schema".

### Appearance

Written by the appearance service (#123), read through the Settings portal by `alder-ui::style` (#243, #335). The service's source is `~/.config/alder/appearance.toml` (#597), and what KDE, KWin and GTK read is derived from Alder's files (#598).

### Logging

Decision (owner, 12 December 2026): `tracing`, to the systemd journal, in every binary from day one. `alder-log` (#473) is one initialiser, `alder_log::init(app_id)`, with a filter from the environment, and a check that forbids `println!` and `eprintln!` outside command-line entry points. Ring 0 and ring 1 crates do not log: they return values and typed errors. #474 replaces today's hand-prefixed `eprintln!` sites and wires the scaffold (#336).

### Home backup

Planned by the [Home backup RFC](rfcs/2026-12-12-home-backup.md) (#305). `alder-backup` (#568, built) holds what is left out, the manifest, the restore choice and the port `Backup` with `FakeBackup`; #569 adds the plans, the run machine, the client and `alder-backupd`, the one process that copies, on `dev.alderlinux.Backup1`. Settings' Backup page (#572) and Welcome's restore (#573) are the two users and show the same dialog. Groves does not own backup: through `GroveSource` it lists its groves for the manifest and rebuilds one from its record (#570), and nothing else creates a grove. "The drive is connected" is `alder-fileops`' `Volumes`; files replaced by a restore go to its `Trash`.

### Authorisation

*The two things an app needs an administrator for.* Decided in the [Editor RFC](rfcs/2026-12-12-alder-editor.md#the-helper-devalderlinuxadmin1) (accepted 12 December 2026): one service on the system bus, `dev.alderlinux.Admin1` (`alder-admind`, #763), with two methods and a polkit action for each: `WriteFile`, which replaces one regular file strictly below `/etc` (Editor's system-file save, #392), and `SignalProcess`, which signals one process named by PID and start time (Monitor ending a process the user does not own). `alder-admin` (ring 1) holds the path rule, the types and the port `Admin` with `FakeAdmin`; `alder-admin-client` (ring 2) is the real side, and also implements `alder_proc::Signals`. No app runs as root or starts `pkexec`. This was "checked, and not a stack" until Monitor became the second user. A third method is an amendment to the RFC.

### Bus names

Decision (owner, 12 December 2026): every Alder bus name, application id and desktop-entry id is under `dev.alderlinux.*`. The shell's `org.alder.*` names moved (#475): `Launcher`, `QuickSettings`, `Notifyd`, `Appearance1`, `Taskbar` and `Wallpaper`, with their object paths (`/dev/alderlinux/...`), interfaces, D-Bus service files, desktop entries and `BusName=` lines. Two `org.alder.*` strings stay, on purpose: the Plasma shell package id `org.alder.shell` (the locker loads it by that name through `PLASMA_DEFAULT_SHELL`, and the lock drill has not been run against a renamed package) and the OCI image label `org.alder.image.variant`, which is neither a bus name nor an application id. The names KWin and Plasma own (`org.kde.*`, `org.freedesktop.Notifications`, which `alder-notifyd` serves) are not Alder's to rename. Each name has one owning crate (R7, `rings.toml`).

## Checked, and not a stack

| Candidate | Why not | What would change it |
| --- | --- | --- |
| Spawning and supervising subprocesses | After the handoff stack there are three spawn sites, each with one owner: the `Launcher` adapter, Terminal's backend, Groves' engine. | A second crate that supervises long-lived children. |
| Thumbnails | Only Files draws them (#403); the port stays in its model. | The launcher or a kit dialog drawing a thumbnail. |
| File-type icons | An icon name per entry kind, chosen by each app from the tokens' icon set. | A third list that must agree with Files' and Editor's. |
| Git status | Files only (#404). Editor's folder view is in scope but has no git dimming for now (owner, #444). | Editor dimming ignored files: the port then moves to a shared crate. |
| Clipboard and drag-and-drop | GTK's. The one shared piece, "Copy path", is `path_text` (#471). | A file drag between two Alder apps with rules of its own. |
| System readings (battery, network, sound) | Already one adapter, `alder-system`, with the readings in `alder-domain`. | System information (Settings' About, Monitor's sidebar) is the next second user. |
| App preference keys | The machinery is a stack ([Configuration](#configuration)); the keys stay each app's own, declared in its model crate. | A key two apps must agree on: it then moves to a desk area. |
