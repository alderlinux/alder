# Design parity: the mockups are the contract

Whatever a milestone's mockups show must ship in that milestone. This page is the process that makes that true, and the way drift is caught.

## The rule

1. **Every milestone carries mockups** of what it builds, listed in the milestone description under "Design". The sources live in [`design/mockups/`](../design/mockups/).

   Design language v3 was approved on 10 December 2026 and is in the repository: [the language](../design/v3.md), [what each milestone looks like](../design/milestones.md) and 100 images. A few things are not drawn yet (the lock and login screens, the frame of a KDE or X11 window, several monitors, most error states); each is drawn, by an issue of its own, before it is built.
2. **Every mockup has parity points**: short, checkable statements of what must be true of the running software for it to match. The points for an image are listed under it in [`design/milestones.md`](../design/milestones.md); the points that hold everywhere, and how every point is named, are in [`design/parity.md`](../design/parity.md). Each has a stable ID (`DP-M1-1-3`) and a milestone that owes it. Points are of two kinds: **S**, structure, which must hold exactly; and **L**, look, which must match the tokens.
3. **An issue that builds or changes a surface** is labelled `design-parity`, links its mockup and copies the parity points it owes into its acceptance criteria. It is not done until a real screenshot sits next to the mockup in the pull request and each point is ticked or explicitly deferred by the owner.
4. **A milestone cannot close** until its parity review is done: every parity point it owes is met, or has a recorded owner decision (changed in the mockup, moved to a later milestone with a reason, or dropped).

If the software and the mockup disagree, one of them changes on purpose. A surface that "mostly matches" is not finished. A mockup that turns out to be wrong is fixed in `design/` first, by the design owner, and the parity points follow.

## What a parity point looks like

A point names something a reviewer can check without taste:

- a metric that comes from a token: "the taskbar is as tall as its token says, at scale 1 and scale 2";
- a behaviour the mockup depicts: "a running app's icon carries a mark; the focused one carries a stronger mark";
- a rule from the design language: "accent appears only on selection, focus and the primary action".

It does not restate the whole picture. Typical surfaces have five to ten points. Anything not covered by a point is judged by eye in the review, against the mockup.

An image also says what is **not** a point. Software that is not Alder's (Chrome, VS Code, KDE System Settings) is drawn as a stand-in, and its own frame and content are never checked. Phase 0's images are drawn as Phase 0 will really look, which is rough, and nothing in them is to be polished towards the later ones.

## Catching drift in CI

Shell surfaces are rendered offscreen from the same tokens, fonts and icons as the mockups, and compared. [How a window is photographed](#taking-a-screenshot) is settled for ordinary windows; layer-shell surfaces (#49) are not yet. An earlier offscreen renderer written for another toolkit was removed.

| Check | What it catches | State |
| --- | --- | --- |
| **Renders are produced on every push** and uploaded as artefacts | A surface that no longer renders | Planned: Phase 0, with the first GTK surface |
| **Token conformance**: metrics read back from the widget tree (sizes, radii, gaps, colours) equal the token values | A hard-coded value; a token change that did not propagate | Planned |
| **Reference comparison**: each render against its committed reference image, with a small tolerance | An unintended visual change to a surface | Planned |
| **Mockup comparison**: each render against the mockup PNG, as a reviewed difference report, not a pass/fail | Drift from the design intent. Known, named gaps (blur, letter-spacing) are masked | Planned |
| **Generated files are current**: theme files and token CSS regenerate byte for byte | A theme file edited by hand | Planned |

The reference comparison blocks a merge; the mockup comparison informs the parity review. A render that changes on purpose updates its reference in the same pull request, with the before and after in the description.

## Taking a screenshot

```sh
cargo build -p gallery
cargo xtask shot --out shots/gallery-light.png --size 960x720 [--scale 2] -- target/debug/gallery --scheme light
```

`cargo xtask shot` starts the program in a headless Wayland session and writes a PNG of its first window. It exits non-zero if the program exits first or no window appears within `--timeout` (30 s). `--size` is the window's logical size; the PNG is `size x scale` pixels. Build the program first: the command does not run cargo for it.

**Method (chosen by trying it).** sway on wlroots' headless backend with the pixman renderer (no GPU, no seat) hosts the window, made fullscreen so its size is exact. The program draws with GTK's Cairo renderer (`GSK_RENDERER=cairo`), with fontconfig seeing only the system fonts and `design/fonts`, and a private `XDG_*` tree so no user setting leaks in. grim takes the picture over wlr-screencopy. The window has settled when two pictures 250 ms apart are identical. A window that animates forever never settles and times out: disable the animation for the shot.

**Measured** (Fedora 45 container, the gallery's palette and type pages at 960x720, scale 2): 3.4 to 4.0 s from start to PNG; two runs are byte-identical (same SHA-256). This holds for one machine and one container image; the reference-comparison check will need a tolerance until it has been measured across runners. Issue #49 (layer-shell surfaces) can reuse this session, since sway implements layer-shell; the program must be a layer surface, not an xdg window, and the fullscreen rule does not apply to it.

**A session with a service, a bus and a typed query.** `--bus` gives the shot a private session bus (dbus-daemon, so nothing of the developer's own bus is used); `--with <cmd>` starts a fake service on it first; `--then <cmd>` runs a command 1.5 s after the program (a resident app is opened by activating it); `--type <text>` types into the focused surface with wtype; `--layer` waits for the output to change instead of for a window, for layer-shell surfaces. The product has no fixture mode: its data comes from a fake on the bus. `tools/fake-groves` (dev-only, in no image) serves `dev.alderlinux.Groves1` with two fixture groves (`rust`, running, 14 updates; `web`, stopped) or with the groves given as `name:state[:image[:updates]]` arguments, and is the fake for the launcher, Files, Monitor and Terminal. The launcher, as in #626:

```sh
image/vm/dev-build.sh build -p alder-launcher -p fake-groves
image/vm/dev-build.sh xtask shot --out shots/launcher-rust.png --size 1280x800 --bus --layer \
  --with target/debug/fake-groves --type rust \
  --then "gdbus call --session --dest dev.alderlinux.Launcher --object-path /dev/alderlinux/Launcher --method org.gtk.Actions.Activate toggle-search [] {}" \
  -- target/debug/alder-launcher
```

The taskbar's jump list (#687): `$ALDER_JUMPLIST_OPEN=<app id>` opens that app's menu a moment after the bar shows (there is no pointer to right-click with), `$ALDER_PINS` pins a fixture app, and `XDG_DATA_DIRS` points at a folder of `.desktop` files (the shot sets `XDG_DATA_HOME` itself). A grove app has `X-Groves-Grove=rust`; Terminal is a file named `dev.alderlinux.Terminal.desktop`.

```sh
ALDER_BUILD_PODMAN_ARGS="-e ALDER_PINS=rustc-ide -e ALDER_JUMPLIST_OPEN=rustc-ide -e XDG_DATA_DIRS=/src/target/shotdata:/usr/share" \
  image/vm/dev-build.sh xtask shot --out shots/jumplist.png --size 1280x400 --bus --layer \
  --with target/debug/fake-groves --then "sleep 4" -- target/debug/alder-taskbar
```

**Needs** sway and grim. `image/vm/dev-build.sh`'s container has them (`image/vm/dev-build.sh xtask shot ...`). Elsewhere: `dnf install sway grim`, and in a container without file capabilities `setcap -r /usr/bin/sway` (sway ships with `cap_sys_nice`, which a rootless container cannot grant, so it will not start).

**The gallery** (`tools/gallery`, `gallery [--scheme light|dark] [--page NAME] [--size WxH]`) shows the palette's swatches and the type scale from the tokens through `alder_ui::stylesheet`. Each kit widget issue adds a page: a function in its own module and one line in `PAGES` in `tools/gallery/src/pages.rs`. CI renders it in light and dark and uploads the PNGs as the `gallery-shots` artefact.

## Beyond a still picture

A mockup fixes how a surface looks at rest. Three more things are part of the contract, and each has its own evidence ([polish programme](rfcs/2026-12-10-polish-programme.md)):

- **Motion.** Each transition has a specification: curve, duration, what moves. The shell and the KWin effects take their constants from the same tokens. The evidence is a screen capture stepped through frame by frame on a reference machine.
- **Measurements.** A surface that matches its mockup and appears late is not finished. The latency and frame budgets are measured on reference hardware at each milestone.
- **Error and waiting states.** Every surface's empty, loading, failed and offline states are drawn, and owe parity points like any other state.

What CI cannot see is everything outside Alder's own surfaces: other people's apps are checked by the "looks right" matrix in the [theming RFC](rfcs/2026-12-10-theming-tiers.md); KWin's effects, the decoration, the lock and login screens are checked on a real session on reference hardware.

## Roles

- **The design owner** owns `design/`, the mockups and the parity points, and signs off the parity review.
- **Whoever builds a surface** owns the screenshot-next-to-mockup evidence and raises a disagreement with the mockup as soon as they find it, instead of quietly shipping something else.
- **Whoever closes a milestone** runs the parity review and records it on the milestone's tracking issue.

For a dark shot of any shell popover, start the appearance service with a style first: a script that writes `style = "dark"` to `$XDG_CONFIG_HOME/alder/appearance.toml` (the shot sets that variable itself) and then runs `alder-appearance serve`, passed as a `--with`. Shots of the jump list after #714: `docs/evidence/shell/2026-12-12-jump-list-{light,dark}-after-714.png`; the row text is the shell ink (`shell-ink` on the panel is held to 4.5:1 in every palette by `t1_text_meets_its_contrast_in_every_palette`).

Quick settings gear (#713), VM check on the rebuilt image: the panel's body had a click gesture that claimed every press, which cancelled the buttons' own click, so the gear and the arrows did nothing and logged nothing. The panel now closes on a click outside by where the click landed. With the fix the gear starts System Settings: `docs/evidence/shell/2026-12-12-quick-settings-gear-opens-settings-vm.png`.

The taskbar's progress and count (#244): `tools/shot-fixtures/launcher-entry.sh` sends the standard `com.canonical.Unity.LauncherEntry.Update` signal for `rustc-ide` (60 percent, count 3) once the bar is up; pass it with `--with /src/tools/shot-fixtures/launcher-entry.sh` and `ALDER_PINS=rustc-ide`. Shots: `docs/evidence/shell/2026-12-12-taskbar-progress-{light,dark}.png`. The bar reads the signal for every app, not Groves alone.
Quick settings tiles (#247): `cargo build --features alder-quick-settings/fixture -p alder-quick-settings`, then the shot with `ALDER_QS_FIXTURE=1`, the appearance service started with a style (the `dark.sh` fixture, or its light twin) and `toggle` activated on `dev.alderlinux.QuickSettings`. Shots of the Dark style tile (copper while dark, wrapping to a second row after three tiles): `docs/evidence/shell/2026-12-12-quick-settings-dark-style-{light,dark}.png`.

The launcher's start page (#246): with nothing typed under All, "Pinned" (the same pins as the taskbar, `ALDER_PINS` in a shot) with "All apps" opening the grid, then "Pick up where you left off" (open windows, then recent files), then the groves. Shots: `docs/evidence/shell/2026-12-12-launcher-start-page-{light,dark}.png`. The container shot has no files under its home, so that section is not drawn in it; it is covered by the model tests.

The taskbar's settings (#244): `taskbar.grid_button = false` hides the grid button, `taskbar.pager_names = true` names every workspace (a shot has no KWin, so the pager is empty there; the names are checked in the VM). Shots: `docs/evidence/shell/2026-12-12-taskbar-grid-button-{default,hidden}.png`.
Launcher Actions (#246): Lock, Sleep, Restart and Sign out are found by their other names ("reboot", "suspend", "logout"), grouped under Actions, with an Actions filter chip (Tab reaches it last). Enter runs the action through `alder-system`, the same way the quick settings power menu does. Shots: `docs/evidence/shell/2026-12-12-launcher-actions-{light,dark}.png`.

Launcher recents through the port (#246): "Pick up where you left off" lists open windows, then the files from the desktop's recent-files list (`alder_fileops::Recents`, `GioRecents`), not a scan of the home folder; gone files, folders and hidden paths are left out. `launcher.recents = false` in `desk.toml` turns it off (the start page then lists only open windows). Shots: `docs/evidence/shell/2026-12-12-launcher-recents-port-{light,dark}.png`.

Launcher keyboard-only check (#246). Search: type, Up/Down move the selection (wrapping), Enter opens it, Tab/Shift+Tab step the filter chips, Esc closes: all worked without a pointer. Gap found in the grid: Enter could only open the first tile and the arrows did nothing. Fixed: Left/Right/Up/Down move a visible selection over the tiles (`grid_move`, property-tested to stay inside the grid), Enter opens the selected tile, Tab steps the category chips. Shots (the selection ring is on the first tile; the arrow keys cannot be sent in the shot tool): `docs/evidence/shell/2026-12-12-grid-keyboard-selection-{light,dark}.png`.

Launcher side by side with `04-launcher` (#246): the filter chips (All to Actions), the search placeholder ("Search apps, files, settings and actions"), the Pinned grid with "All apps", "Pick up where you left off" and the Run/Open hints match. Left to do, each its own issue if wanted: the Ctrl+K "Actions" footer hint and the `=` calculator / `>` command prefixes (not built), and the Super keycap (the shell shows Esc).

Quick settings, Do not disturb and Night light tiles (#247): the default tiles are now the mockup's six (Wi-Fi, Bluetooth, Do not disturb, Night light, Dark style, Power mode) in a 3x2 grid. Do not disturb is the notification service's `dnd` action (the same state the taskbar's moon shows); the tile is disabled while the service is not running. Night light reads KWin's `org.kde.KWin.NightLight` (`available`, `enabled`): tapping it holds the Night light off (`inhibit`) and tapping again lets it go, so the schedule stays Settings'; it is disabled when the Night light is absent, and when it is switched off in Settings a press opens the Night light page. Not yet checked on a running KWin (no VM was up): the D-Bus names come from KWin's interface. Shots (fixture): `docs/evidence/shell/2026-12-12-quick-settings-six-tiles-{light,dark}.png`.

Quick settings brightness slider (#247): a row above the volume slider, drawn only where the screen has a backlight (Plasma's power service, `org.kde.Solid.PowerManagement` BrightnessControl: `brightness`, `brightnessMax`, `setBrightness`, `brightnessChanged`); a desktop monitor reports a maximum of 0 and gets no row. The slider cannot go below 1 percent, so the screen cannot be turned black from the panel. The conversions are pure and property-tested (`brightness_percent`, `brightness_value`). Not yet checked against a live power service (the dev VM has no backlight). Shots (fixture): `docs/evidence/shell/2026-12-13-quick-settings-brightness-{light,dark}.png`.

Quick settings media card (#247): shown while an MPRIS player on the session bus is playing or paused and has a title (a playing player wins; otherwise there is no card), on a surface of its own above the panel: cover art, title, artist, previous, a round play/pause, next. The cover is read only from a local `file://` URL (`local_art`); the panel fetches nothing, so a player that gives a web address gets the no-cover tile. The choice is the pure `media_card` (property-tested); the adapter reads `PlaybackStatus` and `Metadata` and follows `PropertiesChanged` and players appearing or leaving. Not yet checked against a live player in the VM. Shots (fixture): `docs/evidence/shell/2026-12-13-quick-settings-media-{light,dark}.png`.

Quick settings output chevron (#247): the arrow beside the volume slider opens a small list of the audio outputs (the default one ticked; choosing one makes it the default through `wpctl set-default`) with "Sound settings" below it. The outputs come from `wpctl status`' Sinks section through `parse_wpctl_sinks`, which skips anything it cannot read. The popover itself is not in a shot (the shot tool cannot click); the closed panel is: `docs/evidence/shell/2026-12-13-quick-settings-output-chevron-{light,dark}.png`. Not yet checked with real outputs in the VM.
Quick settings edit (#247): the pencil in the panel's footer switches the panel to an edit list: each shown tile with earlier, later and hide, the hidden ones with add, and Done. Every change is written to `quick_settings.tiles` in `desk.toml` through `alder-config` at once and the panel redraws from the file, so editing the file by hand and using the panel are the same thing. The list operations are pure and property-tested (no tile is lost or repeated). Shots (fixture): `docs/evidence/shell/2026-12-13-quick-settings-edit-{light,dark}.png`. Side by side with `05-quick-settings` and `10b-quick-settings-dark`: the six tiles in a 3x2 grid, the labels under them, the sliders, the battery line with Settings and power all match; the media card and brightness row are the additions the issue asks for.

Quick settings layout (#1394): only Wi-Fi, Bluetooth and the power mode have an arrow. The pages the other three arrows opened (`kcm_notifications`, `kcm_nightlight`, `kcm_colors`) are reached from the gear, and Night light's also by pressing its tile while it is switched off in Settings. Captures beside the mockups: [`docs/evidence/icons/`](evidence/icons/README.md#quick-settings-layout-1394).

Launcher `=`, `>` and Ctrl+K (#816): the footer now reads "Enter Open, Tab Filter, Ctrl K Actions" and, on the right, `Type "=" to calculate, ">" to run a command`, as `04-launcher` does. `=` and a sum shows one Calculator row with the result and "Copy" (Enter copies it); the evaluator (`alder_shell_model::calc`) is pure and total, with no `eval` (numbers, `+ - * / % ^`, brackets, unary signs, depth-limited), and its property tests are named for what they claim. `>` and a line shows one Command row "Run in Terminal"; Enter hands the line to the Terminal through `Launch::RunInTerminal` (`xdg-terminal-exec`), so the launcher never runs a shell itself. Ctrl+K jumps to the Actions list. Shots: `docs/evidence/shell/2026-12-13-launcher-{calc,cmd}-{light,dark}.png` (the shot tool drops the first typed character, so `==` and `>>` were typed). The terminal hand-off is not yet run in the VM.

Taskbar hover cards, live (#245): the picture on each card is now the window's live stream (KWin screencast through PipeWire, `alder-screencast`); the 1 s still shows until the first frame and is the fallback when a stream fails, closes or stays silent for 3 s. Evidence `docs/evidence/shell/2026-12-13-taskbar-live-preview-vm.png` (a Calculator card showing digits typed while the card was open; VM, llvmpipe). Frames are shrunk to 640 px and sent at most 10 a second; real-hardware smoothness is a follow-up.
