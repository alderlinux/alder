# Groves: design specification

Groves is the Alder project's app for development environments. A **grove** is one environment: a container on rootless Podman, set up for development the way a Distrobox box is, with its own distribution, its own packages and, by default, its own home. Groves shows each one as a card with the two things people do most: open a terminal in it, and open VS Code attached to it.

The name comes from the tree: alders grow in groves. One grove is one environment, and several stand side by side on the same ground without touching it.

Groves is written in Rust with GTK 4 and libadwaita. It talks to Podman through its socket; it does not run the `distrobox` command and does not need it installed. It can be built from source on other desktops, but ships only with Alder, installed natively and unsandboxed by the [image recipe](../../../image/Containerfile). The owner parked Flathub distribution on 11 December 2026 ([#514](https://github.com/alderlinux/alder/issues/514)).

**One job, one app (owner, 12 December 2026).** Groves manages groves, not terminals ([#433](https://github.com/alderlinux/alder/issues/433)). [Alder Terminal](../../../docs/rfcs/2026-12-12-alder-terminal.md) is the only terminal Alder will ship, with VTE as its only backend. Until it ships the image has no terminal ([#459](https://github.com/alderlinux/alder/pull/459)). The [first vertical slice](status.md) is historical: its terminal tests and untested launch paths predate these decisions.

**Where this text comes from.** It is the Groves specification approved with Alder's [design language v3](https://github.com/alderlinux/alder/blob/main/design/v3.md) on 10 December 2026, whose original is [`design/groves.md`](https://github.com/alderlinux/alder/blob/main/design/groves.md) in Alder's repository. This copy is the one the app is built to. It adds what Groves does on desktops other than Alder, which the original leaves out: the command line and the diagnosis screens ([On any desktop](#on-any-desktop)). A change to the words, the states or the flows is made in both.

**The mockups are the contract**: what they show is what gets built. They are in [`design/`](design), copied from Alder's repository, where their sources are. They show Groves on Alder's desk, with Alder's taskbar under it; in this repository only the Groves window is the contract, except in [In the shell](#in-the-shell). Where an element depends on something not yet proven, the [Depends on](#depends-on) table says so and names the fallback.

The decisions behind the engine are in the [Groves](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves.md) and [Groves engine](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves-engine.md) RFCs.

## What 0.1 is

**The cards.** The owner decided on 10 December 2026 that the first release, 0.1, ships the cards of the full design in this document, which the first code already draws. Open VS Code is on every card in 0.1 as **best effort**: it works where VS Code and its Dev Containers extension are on the host, and the app says why where it cannot. The supported VS Code mechanism is 1.0.

The approved design also draws 0.1 in a smaller form, as a plain list. That form is not built:

![Groves 0.1 as the design first drew it: a list](design/m1-4-groves-early.png)

Its seven points still apply, read on cards: a row is a card, and delete is in the card's More menu and still asks first. The terminal point follows the [12 December 2026 redraw](https://github.com/alderlinux/alder/pull/492); a missing-terminal toast does not meet it.

The points, from [milestones in pictures](https://github.com/alderlinux/alder/blob/main/design/milestones.md), all structure:

1. `DP-M1-4-1` The window lists every grove with its monogram, name, distribution and state in a word.
2. `DP-M1-4-2` Each row has Open terminal and Open VS Code, in that order, and a delete button that asks first.
3. `DP-M1-4-3` Open terminal opens a tab in Alder Terminal inside that grove; the tab title begins with the grove's name. A stopped grove is started first, and its row then reads Running.
4. `DP-M1-4-4` New grove creates one from a short list of distributions and a name.
5. `DP-M1-4-5` A box that was made with Distrobox appears in the list and can be opened the same way.
6. `DP-M1-4-6` The state changes when the container is started or stopped from a terminal, without a refresh button.
7. `DP-M1-4-7` In the terminal, `/etc/os-release` is the grove's distribution and `~/Projects` is the same folder as on the host.

What else is in 0.1, and what waits for 1.0, is in the issue tracker's milestones.

## What is structure and what is style

The mockups use Alder's [v3](https://github.com/alderlinux/alder/blob/main/design/v3.md) design language. They were first drawn in the v1 style and redrawn without changing a word, a state or an action, which is what this separation is for.

**Carries over whatever the style:** the words; the information architecture; what a card contains and in what order; the two fixed Open actions; the seven states, their names and what each allows; the state model; the flows; the keyboard paths; how Groves meets the launcher, the terminal, VS Code, Files and Settings; and the rule that a number is shown only when it can be measured honestly.

**Belongs to the style and may change:** colours, radii, type, shadows, the monogram tiles' look, pill shapes, icons, exact pixel sizes, and whether cards sit in a grid or a list.

**Native window references (owner, 15 December 2026).** [08j–08m in both schemes](../../../design/milestones.md#native-groves-windows) take precedence for the overview, first run, detail and New grove. They show the app without the desktop. Use the older scenes below for the other states and flows. Keep the short Open labels and the grove name initial. The distribution picker uses distribution initials.

![All groves: work is Default and rust-dev has focus](../../../design/mockups/08j-groves-overview.png)

| Image | Shows |
| --- | --- |
| [`08-groves.png`](design/08-groves.png) | Overview: four groves, two running, one with updates, the focused card |
| [`08b-grove-detail.png`](design/08b-grove-detail.png) | One grove: stats, exported apps, details, history, reset and delete |
| [`08c-grove-create.png`](design/08c-grove-create.png) | New grove: distribution, name, options |
| [`08d-grove-update.png`](design/08d-grove-update.png) | Update all in progress, the toast when one grove finishes, and the progress on the taskbar icon |
| [`08e-groves-launcher.png`](design/08e-groves-launcher.png) | A grove as a launcher result, with its actions, and the grove chip on an exported app and a window |
| [`08f-groves-terminal-code.png`](../../../design/mockups/08f-groves-terminal-code.png) | Alder Terminal with a tab in a grove, VS Code attached to the same grove, and the taskbar preview naming the grove of each window. Redrawn on 12 December 2026 ([#492](https://github.com/alderlinux/alder/pull/492)); the [older copy](design/08f-groves-terminal-code.png) is historical. |
| [`08g-groves-first-run.png`](design/08g-groves-first-run.png) | No groves yet |
| [`08h-groves-states.png`](design/08h-groves-states.png) | Card anatomy, the menu, and the states |
| [`08i-groves-in-the-shell.png`](design/08i-groves-in-the-shell.png) | Every place the shell names a grove, and what each needs |

## Words

- **Grove**: one environment. Lower case in running text ("open the rust grove"). The app is **Groves**.
- A grove has a **name** the user chose (`work`, `rust`). The name is what appears on the card, in the terminal tab, in the launcher and in VS Code. Names are lower-case letters, digits and hyphens, because they are also container names and host names.
- The word is new to people, so the interface explains it once, in one sentence, where it first appears: "A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools." After that it is used without explanation. It does not collide with **workspace**, which keeps its meaning of a virtual desktop in the taskbar's pager.
- Phrases, for consistency: "New grove", "Create grove", "All groves", "3 groves · 1 running", "Open rust in VS Code", "Update rust", "Delete this grove". A grove is referred to by its name alone wherever the context is clear.
- "Box", "container" and "Distrobox" appear only where a developer needs them: the base image line, the footer (`Podman 6.2.1 · rootless`), the first-run hint and error details.
- Distribution logos are trademarks. A grove is marked by a **monogram**: one letter on a tile coloured from Alder's accent family (ochre, fen blue, slate, clay, moss, heather). Never copper, which stays reserved for focus and the primary action. VS Code, Chrome and Bazaar are drawn with labelled placeholder icons in the mockups; the real apps bring their own.

## Information architecture

One window, the same structure as Files and Settings: a tinted sidebar and a main pane.

```
Groves
├── All groves            the overview: one card per grove (08)
├── <each grove>          the detail view of that grove (08b)
└── Library
    ├── Exported apps     every app and command exported from any grove, with its grove
    └── Images            base images on this computer, their size, which groves use them
```

- The sidebar lists every grove with its monogram and a state dot, so the detail view is one click or one arrow key away. At the bottom: how much disk all groves use.
- The header of the overview has search, **Update all** and **New grove**. The footer states the totals and what runs underneath.
- **New grove** (08c) is a dialog inside the window, not a wizard. It has three parts: a curated list of six distributions and "Use another image…", the name, and four options. Defaults: its own home on, Projects shared on, no resource limit, not the default for new tabs.
- The first run (08g) replaces the grid with one sentence about what a grove is, one button, and three one-click starting points.

## Card anatomy

![Card anatomy, the menu and the states](design/08h-groves-states.png)

A card is 16 px of padding around three rows, 14 px apart: identity (44 px), stats (64 px), actions (32 px). Card radius 12, inner strip radius 9.

1. **Mark**: the grove name initial in the distribution colour, 44 px.
2. **Name**, 16 px semibold, with a **Default** chip when new terminal tabs open in this grove.
3. **Distribution and image**: the release in words, then the short image name in the monospace face.
4. **State**: a pill with a word and a dot. Colour is the second cue, never the only one.
5. **Stats**: four cells.
   - **Disk**: the grove's size on disk, with the size of its base image below. Always shown.
   - **CPU**: share of the cores it may use, with "of 12 cores" or, with a limit, "of 6 cores". Only while running; a dash when stopped.
   - **Memory**: resident memory, with "no limit" or "of 8 GB". Only while running.
   - **Updates**: "Up to date" or "14 available" as of the last check, with when the grove was last updated. A stopped grove is not checked, so it reads "as of 9 Nov" in a quieter weight.
6. **Open terminal** and **Open VS Code**: on every card, in this order, in this place. They are enabled whenever the grove can be entered (Stopped, Running, Updating, Error), disabled while Creating and Deleting, and replaced by Recreate when the image is missing. On the focused card the first is copper and `Enter` runs it. Either one starts a stopped grove first.
7. **Update**: only when there is something to update, with the count.
8. **More**: Update packages, Stop or Start, Make default for new tabs, Export an app…, Open home in Files, Reset…, Delete….

The stats strip gives way to a block of the same height when something is happening or wrong (progress, an error, a missing image), so cards never change size and the grid never jumps.

## States

Groves has seven states. Each has one word on its pill, one dot colour in the sidebar and one card layout, all drawn in [`08h-groves-states.png`](design/08h-groves-states.png) (Running is the anatomy card).

| State | Pill | The card shows | Actions |
| --- | --- | --- | --- |
| **Creating** | Creating (copper) | Progress in place of the stats: "Downloading debian-toolbox:13, 212 of 388 MB", then the remaining steps | Open actions disabled; Cancel |
| **Stopped** | Stopped (grey) | Disk and updates; CPU and memory are dashes | Open terminal, Open VS Code (both start it), More |
| **Running** | Running (green) | All four stats, live | Open terminal, Open VS Code, Update if any, More |
| **Updating** | Updating (copper) | Progress: "Updating 14 packages, 9 of 14", the package being upgraded | Open terminal, Open VS Code, Show log, More |
| **Error** | Needs attention (red) | What failed and what was left as it was | Open terminal, Open VS Code, Try again, More |
| **Image missing** | Image missing (ochre) | That the container is not on this computer, that home and Projects are intact, and what Recreate will download | Recreate, Open home, More |
| **Deleting** | Deleting (grey) | Progress; the card is dimmed | None |

"Updates available" and "Default" are not states. They are attributes of a grove and combine with Stopped and Running.

### State model

For engineering, following the kernel/core/edge tiers: the grove lifecycle is a pure state machine in a core crate, with nominal types (`GroveId` for the validated name, `ImageRef` and `ImageDigest` for the base image). Podman, D-Bus and the UI are edges that feed it events and carry out its effects. The states are exactly the seven above, so each state in the model has a drawn card to compare against, and the model can be verified without a container runtime.

The diagram shows the main path. The table is the complete set of transitions.

```
            create                    ok
(absent) ───────────▶ Creating ───────────────▶ Running ◀──────────┐
                        │  │                     │   ▲              │
                 cancel │  │ failed         stop │   │ start        │ ok (was running)
                        ▼  ▼                     ▼   │              │
                  (absent) Error               Stopped ──update──▶ Updating
                                                 ▲                  │   │
                                                 └── ok (was stopped)   │ failed
                                                                        ▼
                                                                      Error
```

| From | Event | To | Notes |
| --- | --- | --- | --- |
| absent | create(name, image, options) | Creating | The card appears at once. |
| Creating | created | Running | Creation ends with the first start. |
| Creating | cancelled | absent | Partial container and image layers are removed. A home that already existed is kept. |
| Creating | failed(cause) | Error | Try again re-enters Creating. There is no container yet, so the Open actions are disabled in this one case. |
| Stopped | start (or either Open action) | Running | |
| Running | stop, or observed stopped | Stopped | Also when the container was stopped from a terminal. |
| Stopped, Running | update | Updating | Updating remembers which of the two it came from and returns there. A stopped grove is started for the update and stopped again. |
| Updating | finished | the state it came from | Sends the completion notification. |
| Updating | failed(cause) | Error | There is no cancel: interrupting a package manager is worse than waiting. |
| Error | try again | the operation that failed (Creating, Updating, Running) | |
| Error | dismiss | Stopped or Running, as observed | The grove was usable all along unless creation failed. |
| Stopped, Running, Error | reset | Creating | Same `GroveId`, same home and Projects, container rebuilt from the image. Asks first. |
| any except Creating, Updating, Deleting | observed: no container for this definition | Image missing | Found when Groves reconciles its definitions with Podman at start and on refresh. |
| Image missing | recreate | Creating | |
| Stopped, Running, Error, Image missing | delete (confirmed) | Deleting | A running grove is stopped first. |
| Deleting | deleted | absent | |
| Deleting | failed(cause) | Error | |

Every other pair is rejected by the model, and the UI does not offer it: the menu disables Reset and Delete while Creating, Updating or Deleting.

Error carries what failed (creating, starting, updating or deleting) and the cause, because "Try again" and the sentence on the card both depend on it. Two attributes sit beside the state and are not part of it: whether updates are available (a count and when it was checked), and whether the grove is the default for new tabs.

## What each action does

- **Open terminal**: Groves starts a stopped grove first, then asks for the shared "Open in Terminal" offer for that grove ([#476](https://github.com/alderlinux/alder/issues/476)). For Alder Terminal the plan is a typed `Door::Terminal`, equivalent to `alder-terminal --place grove=NAME --folder PATH`. The [parser](../../../crates/alder-apps/src/door.rs) needs `--place`; `--folder` is optional. [Groves](../app/groves-ui/src/open.rs) chooses the grove's `Projects` folder if present, otherwise its home. With no terminal installed the button shows the toast "No terminal is installed". There is no embedded fallback.
- **Open VS Code**: VS Code attached to the grove, opening the folder last used there, otherwise `~/Projects`.
- **Update**: runs the distribution's own upgrade (`apt`, `dnf`, `pacman`, `zypper`) inside the grove. Open terminals keep running. Progress on the card; a toast when done ("rust is up to date. 14 packages updated in 52 s."); an error stays on the card and in the notification centre. **Update all** does every grove that has updates or has not been checked, one after another.
- **Stop / Start**: stops or starts the container. Nothing is lost.
- **Make default for new tabs**: Groves saves the choice (one grove or none), even while the image has no terminal. It launches nothing. Under the [Terminal RFC](../../../docs/rfcs/2026-12-12-alder-terminal.md), Alder Terminal asks Groves for the default when opening a tab or window without an explicit place. It keeps no copy. With no default or no answer it opens "Alder (system)", also available from the new-tab menu. An explicit request from a card always names that grove.
- **Export an app…**: lists the graphical apps and commands installed in the grove; an exported app appears among the desktop's apps, marked with its grove (on Alder, with the grove chip), an exported command is on the host's `PATH`.
- **Open home in Files**: opens `~/Groves/<name>`, or the user's home if the grove shares it.
- **Reset…**: rebuilds the grove from its base image. The dialog says what goes (installed packages, system changes) and what stays (its home, Projects, its name, its options).
- **Delete…**: removes the container. The dialog says Projects are never touched and asks what to do with the grove's own home: keep it (default) or move it to Trash.

A grove's own home gets a `Projects` link, so `~/Projects` means the same folder in every grove and on the host.

## Flows

Each flow is short enough to hold in the head. These carry over whatever the visual style.

**Create.** New grove (`Ctrl`+`N`, the header button or the first-run button) → choose a distribution → type a name → Create grove. The dialog closes at once and the card appears in the state Creating with progress. When it finishes the card is Running and a toast says so. Cancel is available until then. Three decisions at most; the options have defaults.

**Get in.** On Alder, from anywhere: `Super`, the grove's name, `Enter`. In any terminal: `groves enter <name>`. From Groves: Open terminal or Open VS Code on the card. A stopped grove starts first, and its state becomes Running.

**Update.** Update on a card, or Update all in the header → the card shows progress and stays usable → a toast on success, or the card turns to Needs attention with the cause and Try again. Updates run without questions; "Show log" shows the package manager's output.

**Export.** More → Export an app… → a list of what is installed in the grove, apps first, then commands → tick → Export. The app is in the launcher at once, marked with its grove.

**Reset.** More → Reset… → a dialog stating what goes and what stays → Reset. The card goes through Creating and returns to Running with the same name, home and options.

**Delete.** More → Delete… (or `Delete`) → a dialog stating that Projects are kept and asking about the grove's own home (keep, the default, or move to Trash) → Delete. The card dims, shows Deleting, and leaves.

**Recover.** A grove whose container is gone (a restored home, a cleaned Podman store) shows Image missing with one action, Recreate, and says how much it will download. Home and Projects are untouched throughout.

**First run.** With no groves: one sentence, one button, three starting points. Choosing a starting point opens New grove with the distribution already chosen. Under them, one hint, in these words: "Groves runs on Podman. Boxes you already made with Distrobox show up here too."

## Keyboard

| Where | Keys | Does |
| --- | --- | --- |
| Anywhere | `Super`, type a grove's name, `Enter` | Open a terminal in it |
| Launcher, on a grove | `Ctrl`+`Enter` | Open it in VS Code |
| Launcher, on a grove | `Ctrl`+`U` | Update it |
| Groves | Arrow keys | Move focus between cards (copper ring) |
| Groves, on a card | `Enter` | Open terminal |
| | `Ctrl`+`Enter` | Open VS Code |
| | `Space` | Open the detail view; `Alt`+`Left` or `Backspace` goes back |
| | `Ctrl`+`U` | Update |
| | `Ctrl`+`E` | Export an app |
| | `Menu` or `Shift`+`F10` | Open More |
| | `Delete` | Delete… (always asks) |
| Groves | `Ctrl`+`N` | New grove |
| | `Ctrl`+`Shift`+`U` | Update all |
| | `/` or `Ctrl`+`F` | Search groves |
| New grove | Arrow keys in the grid, `Tab` between parts, `Enter` | Create; `Esc` cancels |

`Tab` order in a card is: Open terminal, Open VS Code, Update, More. The sidebar and the grid are two tab stops.

## On any desktop

Groves is an ordinary libadwaita app and follows the desktop it runs on: the user's light or dark style and accent, the desktop's file manager for "Open home", the desktop's notifications for a finished update. Nothing in the app's own design depends on Alder's shell.

**Podman.** Groves needs Podman, and when Podman is missing, too old, without its socket or without the rootless prerequisites, Groves shows a screen that says which and what to do, per distribution. Docker is not supported, and the app says so plainly. On Alder all of it is preset and none of these screens appears.

**Terminal on another desktop.** If the [shared plan](../../../crates/alder-apps/src/open/plan.rs) resolves the terminal role to another installed terminal, it asks that terminal to run `groves enter NAME`. This is not a second terminal in the Alder image.

**Existing Distrobox boxes.** A box made with `distrobox create` shows up as a card, with a note that it shares the host's home. Groves enters, starts, stops, updates and deletes it like its own and never changes its definition. A grove that Groves made is a real Distrobox box while Distrobox's scripts are in use, so `distrobox enter rust` works on it too.

**The command line.** `groves enter <name>` opens a shell in a grove from any terminal. Exported apps start through `groves run`. `groves list`, `show` and `doctor` read without changing anything; the [command reference](cli.md) has them all.

## How Groves relates to the rest, on Alder

**Launcher.** A grove is a kind of result, next to apps, files, settings and windows, with its own filter chip ([`08e-groves-launcher.png`](design/08e-groves-launcher.png)). Typing its name puts it first. `Enter` opens a terminal, and the other actions are listed under it with their keys. Exported apps are ordinary app results that carry the grove chip. For daily use the launcher is the way into a grove; the Groves window is for looking after them. The launcher reads Groves' D-Bus interface (`dev.alderlinux.Groves1`); it never talks to Podman.

**Terminal.** In the [12 December 2026 design](../../../docs/rfcs/2026-12-12-alder-terminal.md), Alder Terminal opens a tab in the requested place and folder, running `groves enter NAME` for a grove. Terminal owns the tab, its title and its colour: the grove's monogram and name precede the program's title, and the current tab is underlined in the grove's colour ([`08f`](../../../design/mockups/08f-groves-terminal-code.png)). The shell owns the grove chip on the window preview.

**In development.** The image's [`/usr/libexec/alder-terminal`](../../../image/rootfs/usr/libexec/alder-terminal) is a shell helper, not the terminal app. Groves uses the shared offer. Verify the [Terminal client](../../terminal/app/src/groves.rs) against the real service ([#439](https://github.com/alderlinux/alder/issues/439)), including a stopped grove. Accepting the place and folder ([#479](https://github.com/alderlinux/alder/issues/479)) and shipping Terminal in the image ([#377](https://github.com/alderlinux/alder/issues/377)) are separate checks. Starting a host process in a folder does not by itself set the working directory inside a grove.

**VS Code.** Also unmodified: its own title bar, activity bar and status bar, with a generated Alder colour theme and Alder's fonts. It attaches through the Dev Containers extension with Podman, so its remote indicator at the bottom left reads "Container fedora-toolbox:45 (rust)". That text is the extension's, not Alder's. The mechanism is supported on Alder, where the image configures it, and best effort elsewhere.

**Files.** "Open home in Files" from a grove. Files does not list groves.

**Settings.** Groves has no page in Settings. Settings → Apps → Default apps decides which terminal and editor the two buttons open. Settings → System Updates is about Alder itself; groves update separately and only when asked, because a grove is the user's own system and an update can change the tools a project depends on.

**Backup.** Backup is Alder Settings' (Settings → Backup, [Home backup RFC](../../../docs/rfcs/2026-12-12-home-backup.md)): it copies Home, and a grove's home is a folder in Home, so Groves does not back anything up and has no button, menu entry or dialog for it. Groves contributes two things only it can do, over `dev.alderlinux.Groves1` and with no window open: `Definitions()` says which groves there are (a name, an image and the settings, as a record; an adopted Distrobox box is not listed) so the manifest can list them, and `Rebuild(record)` creates a grove from such a record over the home that a restore has put back, under a name no grove has (it never replaces one). `LeaveOut()` names what Groves rebuilds itself and asks a backup to skip: its definitions file and the file naming the default grove, never a grove's home. A rebuilt grove goes through creating to running like any new one. Containers and installed packages are not backed up; they come back from the image. "Backups" stays in what Groves itself leaves out.

**Jobs and one snapshot (#958).** Version 4 of `dev.alderlinux.Groves1` adds what the command line and the cards read instead of polling `List`: `Snapshot()` (one revision with readiness, rows, active jobs and recent outcomes), the signal `Changed(revision)`, and `StartJob`, `StopJob`, `CreateCurated` (a catalogue key, never an image), `Cancel` and `SetDefault`. Readiness tells a cold service (`starting`) from one that could not reach Podman (`failed`) and from a read one with no groves (`ready`, no rows); only a ready snapshot says a name is missing. A job's end is observed: a start succeeds when a fresh reading of Podman, begun after the effect ended, finds that container running, and an acknowledgement alone is never success. A job is named by the owner's epoch and its serial, so another owner's serial, or a record that expired, is unknown and never success. Cancelling is a request, honoured only for a creation, before it is committed. All earlier methods keep their meaning, `Rebuild` included. Since #960 the one live service serves version 4: `groves-host`'s host, in the window's process (or with no toolkit when there is no display), under the runtime lock. A caller that finds the new methods absent (an older service) reads "unavailable", never a legacy write. Update as a job is #961.

**One writer (#960).** `groves enter`, `groves run` and `groves default set|clear` are clients of that service and write nothing themselves. They read a ready snapshot, select the grove by name once, ask `StartJob` with the container identity they saw (`--expect GROVE_ID:CONTAINER_ID` carries an earlier selection; a grove made again under the name is refused), wait for the job's observed end, check again that the same container is running, and only then exec in it by its full id over Podman's socket (`groves_engine::Exec`, no scripts installed, nothing started). No service, no start and no host shell. `groves default` with no argument still reads the file with no bus. The window's own starts (the card's Start, and the start before Open) and its default changes go through the same host in the same process; making a grove from a custom image, package updates, Reset, Recreate, Delete, limits and exports are still the window's own until #961 and #962. Exit status: 0, 1 failure or unknown outcome, 2 usage, 3 not found, 4 service unavailable, 5 refused, 130 cancelled. A second service on the same runtime directory cannot run (exit 73).

**Reading has no side effect (#959).** The engine installs the bundled scripts when a container is about to be made or started, not when it connects, and the service checks for package updates only while its window is on screen.

**Opening other apps.** One job, one app: Groves does not start a terminal, an editor or the file manager itself. "Open terminal", "Open VS Code" and "Open home in Files" (the card, the detail page and the menu) build an `alder-apps` offer for the grove ("Open in Terminal", "Open in VS Code", "Show in Files"), plan it against what is installed, and hand the plan to the adapter's launcher, so the button and the launcher's or Files' row are the same plan carried out by the same code. A stopped grove is started by Groves' own machinery first, then the launch runs. If there is no matching offer or the launcher reports the app missing, Groves shows a toast ("No terminal is installed", "VS Code is not installed"). `Groves1.OpenTerminal` runs the same plan; `OpenEditor` is gone (interface `Version` 2: an older caller gets `UnknownMethod`). Groves takes the door every Alder app has: `groves --grove NAME`, or the application's `show-grove` action, raises the window on that grove's page, and a name that is no grove leaves the window where it was. What stays Groves': `systemctl --user enable --now podman.socket`, and `groves enter` and `groves run`.

**VS Code, the first time (#308).** VS Code attaches to a grove through Microsoft's Dev Containers extension, which runs `docker`; Alder has Podman, and its VS Code is a Flatpak with no `docker` in the sandbox. The first "Open VS Code" therefore asks once ("Set up VS Code for groves?") and, on consent, installs the extension with `code --install-extension` and gives the Flatpak a `docker` that runs the host's Podman: a script in Groves' data directory (`groves/bin/docker`, `flatpak-spawn --host podman "$@"`) put first on the app's PATH by a Flatpak override. The user's `settings.json` is never touched. What is missing is read from files (VS Code's `extensions.json`, the shim, the override), so an open that needs nothing starts no process; if the extension is removed later, the next open repairs it without asking again. The folder link names the container as Podman does (`rust`, not Docker's `/rust`). VS Code's own one-time "Attaching to a container may execute arbitrary code" notice is not ours to suppress.

**Resources, for Monitor (#349).** Version 3 of `dev.alderlinux.Groves1` adds `Resources()`, one row `(name, cgroup, cpu_limit, memory_limit)` for each grove `List` returns, in its order, and the signal `ResourcesChanged` with the new row whenever a row is no longer what it was. The cgroup is `State.CgroupPath` of the running container's inspection (empty when it is not running), read once for each container Groves sees running; the limits are the definition's for a grove Groves made and Podman's for an adopted box, in thousandths of a core and bytes, with `0` meaning none. An older Groves answers a caller that asks for version 3 as "not available".

**Notifications.** One toast when an update or a creation finishes, following the notification design: what happened, and that nothing needs doing. The toast carries the grove chip. Failures stay in the notification centre until dismissed.

**The terminal alone.** Groves does not replace the terminal tools and does not hide them. A box made with `distrobox create` shows up as a card and can be opened like any grove. A grove is an ordinary Podman container, so `podman ps` lists it and `podman exec` enters it.

## In the shell

A grove is where a window runs, so Alder's shell says so wherever a window is named. This is the part of Groves that only Alder has; on another desktop, Groves built from source works without it. It is built in [Alder's repository](https://github.com/alderlinux/alder), and [`design/groves.md`](https://github.com/alderlinux/alder/blob/main/design/groves.md#in-the-shell) there governs it. Groves supplies the D-Bus interface. The design calls for a terminal window per grove so the shell can name the grove on its preview.

![Groves in the shell](design/08i-groves-in-the-shell.png)

- **The grove chip.** The grove's monogram and its name, on one small mark. It appears under the picture on a taskbar preview card, under each window in the overview, before the action on a launcher result, and beside the actions on a toast. A window that runs on Alder itself has no chip. There is no "host" chip: absence is the statement.
- **The Groves icon in the taskbar.** It shows progress while Update all or a creation runs, and asks for attention when a grove needs it, the same way any app's icon does.
- **The icon's menu.** A right click lists the groves first, each opening a terminal in that grove, then New grove and Update all, then what every icon has.
- **The launcher.** As above: a grove is a result, and the Groves filter lists them all.

The chip never replaces the name in a window's title. It is there so that three terminal windows on the taskbar can be told apart without reading three titles.

## Depends on

The mockups are a promise, so each element that rests on something unproven is listed with what the user sees if it does not hold.

| Element | Depends on | Fallback |
| --- | --- | --- |
| Sidebar that runs the full height, header integrated in the main pane | libadwaita's split view, which is built this way | None needed. |
| Disk size per grove | Asking Podman for container sizes is slow (seconds). Computed in the background and cached, refreshed after stop, update and reset | A dash until the first measurement; if measuring proves too slow, the base image size only, labelled "image". |
| CPU and memory on the card | `podman stats` for rootless containers, which needs the cpu and memory controllers delegated to the user session (a drop-in in the image) | The two cells are removed and the strip has two columns: Disk and Updates. Never invented numbers. |
| Usage sparklines in the detail view | Sampling every few seconds while that view is open | Current values without the line. |
| Resource limits (6 of 12 cores, 8 of 32 GB) | `--cpus` and `--memory` on rootless Podman, and `podman update` to change them later | The "Limit resources" option and the "Change" links are not shown; the cells read "no limit". |
| "14 available" | Running the package manager's check inside a running grove, at start and daily | The cell shows only when the grove was last updated, and Update is always offered, without a count. |
| "9 of 14" and the package name during an update | Parsing each package manager's progress output | A moving bar without a count, and the last line of output. |
| Open terminal in a grove | The shared offer and [Terminal's door](https://github.com/alderlinux/alder/issues/479) for the grove and folder | Without a terminal: "No terminal is installed". |
| A full-screen program in the tab | VTE and `groves enter` | None: full-screen programs are part of [Terminal's replacement test](../../../docs/rfcs/2026-12-12-alder-terminal.md#the-replacement-test). |
| Tab title beginning with `rust` | Terminal labels the tab with the grove before the title reported by the program | The grove's name stays visible even when the program does not name it. |
| New tabs open in the default grove | Terminal reads `Groves::default_grove` ([#367](https://github.com/alderlinux/alder/issues/367)) | With no default or no answer, "Alder (system)". |
| VS Code attached to a grove | Microsoft's VS Code with the Dev Containers extension, configured for Podman | VS Code opens the folder on the host with an integrated terminal profile that enters the grove. The button stays; the status bar then shows no container. |
| The grove chip on a terminal window | The shell can identify the window's grove. One window per grove is [design v3's default](../../../design/v3.md#decisions), not a guarantee of the door. | No chip. The tab title still names the grove. |
| The grove chip on a VS Code window | The window title, which the Dev Containers extension ends with the container's name. Proposed | No chip on VS Code windows. Not an acceptance point. |
| The grove chip on an exported app | The desktop entry Groves writes for the app carrying the grove's name in a key of its own | The name as written: "Hotspot (on rust)". |
| The grove chip on a toast | A hint on Groves' own notifications. For a notice sent from inside a grove, matching the sender's process to a container through its cgroup. Proposed | The chip on Groves' own notices only. |
| Progress and attention on the taskbar icon | The launcher-entry D-Bus signal that Plasma's task manager also reads. Groves sends `com.canonical.Unity.LauncherEntry.Update` for `application://dev.alderlinux.Groves.desktop` (`progress`: finished jobs plus each running job's own "9 of 14", over all jobs of the batch; `urgent`: a grove is in error) and Alder's shell reads it (#244). It works with the window closed, because a running job keeps Groves alive; a job that ends with no window sends a notification (#249) | No bar on the icon. The card and the toast still say it. |
| Groves in the taskbar icon's menu | Desktop-file actions for New grove and Update all (`gapplication action dev.alderlinux.Groves new-grove`/`update-all`; Update all waits for the list when Groves was cold). The list of groves is no new interface: the taskbar asks `Groves1.List` and a click is the same plan as Open in Terminal (#249) | New grove and Update all only. |
| Alder Terminal window radius 14 | libadwaita's `--window-radius` variable in the generated `gtk.css` | libadwaita's own radius, one pixel larger. |
| Boxes made with Distrobox appearing as cards | Recognising them by the labels Distrobox puts on its containers | They are listed as plain containers under Images, without the Open actions. |
| Any image, not only the curated ones | Distrobox's first-start scripts keeping the contract Groves records | The curated images only, started by Groves' own init. |
| Open VS Code from a sandbox | Being allowed to start a program on the host (native on Alder, `flatpak-spawn` in a local Flatpak) | A `vscode://` link opened through the desktop's portal, which is untested. |
| Frame shape, shadow and window buttons of VS Code and Chrome | The apps themselves | Whatever they draw. These are not acceptance points. |

## Not drawn yet

The mockups cover the overview, one grove, creation, updating, the launcher, the terminal and editor, first run and every card state. These are specified above in words only, and should be drawn before they are built:

- The Export, Reset and Delete dialogs. They follow the form of New grove: a title, one sentence, the choices, Cancel and one named action.
- The two Library pages, Exported apps and Images.
- The update log.
- Groves in the dark style. Every colour used is a token with a value in each of the four dark palettes, and the state colours have dark variants in `tokens.json`.
- The Groves filter of the launcher, and the overview with several grove windows.
- The diagnosis screens: Podman missing, too old, socket off, rootless prerequisites missing, Docker only.
- An adopted box's card, with its note.
- The list form of 0.1 beyond the one image above: its New grove and its delete confirmation.

## Not in the first version

- Rename (the name is the container's name and host name; it would be a recreate).
- Sharing a grove definition with someone else, or creating one from a file.
- Snapshots of a grove before an update.
- A "run this project" action per folder.

## Open questions

1. Should a new grove have its own home by default? The mockups say yes; the cost is that a new grove starts without the user's shell configuration.
2. Is "Update all" allowed to start stopped groves without asking? The mockups say yes, and stop them again afterwards.
3. Should the default grove also apply to VS Code's integrated terminal when VS Code runs on the host?
4. Which six distributions are in the curated list, and who keeps their images current?
5. The app icon was drawn before the name was chosen: two stacked tiles with a prompt. It works, but nothing in it says "grove". Redraw it, or keep it?
6. The home folder for groves is `~/Groves/<name>`. Visible in Files, which is honest; some will prefer it hidden under `~/.local/share`.
7. Which D-Bus interface serves the list of groves in the taskbar icon's menu, and whether other desktops' docks would read the same one.
8. How much of Alder's look does Groves carry on other desktops: the user's theme entirely, or Alder's accent and type inside a libadwaita window?
9. One Alder Terminal window for each grove is design v3's default (decision 9): add a tab to that grove's window or open it. The alternative is tabs from several groves in one window, which loses the grove chip. The owner may change it.
10. Answered: 0.1 is the cards, with Open VS Code as best effort. See [above](#what-01-is).
