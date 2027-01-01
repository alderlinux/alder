# Milestones in pictures

What Alder looks like at each milestone, on the decided stack: a Fedora bootc image, KWin as the compositor
without Plasma's shell, Alder's shell written in Rust with GTK 4, GNOME's everyday apps, and Alder's own apps in GTK 4 with
libadwaita. The design language is [v3](v3.md).

**The images are the contract.** A milestone is done when the running system matches its images at the points
listed under each one. The points are written so that two people looking at the same screen agree on whether
each one holds.

This replaces an earlier milestone set, drawn for a different base and shell, which is not in this repository.

**1 January 2027: the settled direction** ([RFC](../docs/rfcs/2027-01-01-settled-direction.md)). KWin and Alder's
GTK 4 shell stay, so the desk, the taskbar, the launcher, quick settings and notifications below stand as drawn. What
changes in this document:

- The scenes under [The settled desk](#the-settled-desk-22-to-26) are the newest and hold where they differ from an
  earlier image of the same surface. They add the palette, the shortcut guide and the display question.
- Alder Editor (`17` to `17p`) and Alder Monitor (`14` to `14r`) are cut from the image and parked, not deleted. Their
  images and points stay below until the issues that park the apps move them, with the code, to the parked repository
  ([#1571](https://github.com/alderlinux/alder/issues/1571), [#1573](https://github.com/alderlinux/alder/issues/1573));
  nothing is built to them meanwhile, and they remain the contract for those apps if they return.
- Alder Files (`15` to `15z`) is frozen and not in the image; Nautilus is the file manager
  ([#1575](https://github.com/alderlinux/alder/issues/1575)). Its images are the contract for Alder Files if it returns.
- The Backup pages (`13c` to `13f`, `m2-2b`, `m2-2c`) stay Alder's; they are redrawn where rustic changes what is
  true ([#1574](https://github.com/alderlinux/alder/issues/1574)).
- KWin's overview (`07`) and Alder's window decoration are parked, provisionally.
- "Phase 0", "M1", "M2" and "1.0" here are the stages the design was drawn in. They are no longer the names of
  GitHub milestones, which were rebuilt on 1 January 2027: the order of work is in
  [#1579](https://github.com/alderlinux/alder/issues/1579) and the old grouping in
  [#1569](https://github.com/alderlinux/alder/issues/1569).

## How to read and check them

- Every image is 1728 × 1080 logical pixels, rendered at 2×. The story is one computer, `alder`, belonging to
  Test User, on Thursday 10 December 2026 at 08:14.
- **Phase 0 is drawn as it will really look**, which is rough: stock KDE Plasma, then a black screen with a
  plain bar. Nothing in those three images is Alder's design, and nothing in them should be polished to match
  it. They exist so nobody expects more from Phase 0 than it delivers.
- Points marked **S** are structure: what is on screen, where, in what order, and what it does. They must hold
  exactly.
- Points marked **L** are look: colours, radii, type, spacing. They must match [`tokens.json`](tokens.json),
  and a difference is a bug in the theme, not in the milestone, unless the point says otherwise.
- Software that is not Alder's (Chrome, VS Code, Bazaar, GNOME's everyday apps, Konsole, Dolphin, KDE System
  Settings) is drawn as a stand-in. Its own frame, menus and content are never acceptance points. What Alder
  controls about it is: its colours where it takes them, its font, and its place on the taskbar.
- Each milestone lists what its images depend on. Where a dependency was read in source or documentation but
  not run, it says so. The research behind the KWin and GTK facts is recorded in [v3.md](v3.md).

To check an image: put the running system in the state the image shows, take a screenshot at 1728 × 1080
logical, and go down the list.

## Summary

| Milestone | What the user gets | Images |
| --- | --- | --- |
| **Phase 0**: gates, 6 to 8 weeks | Proof, not a product. The image boots and updates itself; KWin runs without Plasma's shell; a GTK bar shows KWin's real windows; GNOME apps take Alder's colours | `p0-1` to `p0-3` |
| **M1**: alpha | A desk a developer can live on: the taskbar, the launcher, a first quick settings panel, and Groves 0.1 | `m1-1` to `m1-4` |
| **M2**: MVP | The whole v3 desk: previews, notifications, overview, full quick settings, Alder's Settings, Welcome, updates, Groves in full, light and dark | `02` to `10b`, `13`, `13b`, `m2-1` to `m2-3` |
| **1.0** | Installable by anyone: installer, first-run setup, accessibility | `m3-1` to `m3-3` |

| Feature | Phase 0 | M1 | M2 | 1.0 |
| --- | --- | --- | --- | --- |
| Image, A/B updates, rollback | From a terminal | From a terminal, plus a toast | Settings, System Updates | The same |
| Compositor | KWin, stock | KWin, Alder's settings | KWin with Alder's decoration and effects | The same |
| Bar | Plasma's panel, then a plain GTK bar | v3 taskbar: icons, marks, pager, status, clock | Adds previews with live pictures, progress, attention, the app grid button | The same |
| Launcher | Plasma's, then none | Search: apps, files, settings, windows | Adds groves, actions, pinned grid, the full-screen grid | The same |
| Quick settings | Plasma's tray, then none | Wi-Fi, Bluetooth, power mode, volume | The full panel, with media | The same |
| Notifications | Plasma's, then none | Toasts | Toasts, the centre, the calendar, do not disturb | The same |
| Overview | KWin's own | KWin's own | Alder's, as a KWin effect | The same |
| Settings | KDE System Settings | KDE System Settings in Alder's colours | Alder's Settings; KDE's for pages not yet written | Alder's Settings for everything a user needs |
| Apps | Dolphin, Konsole, then GNOME apps | Alder's own Files, Terminal, Editor and Settings, GNOME's everyday apps, VS Code, Chrome | The same, plus Welcome | The same |
| Groves | None | 0.1: a list, open terminal, open VS Code | All of [groves.md](groves.md) | The same |
| Light and dark | Whatever each toolkit does | Light | Light, and dark (warm charcoal) | Adds high contrast |
| Install | `bootc switch` from Fedora | The same | A disk image | The installer |

## Depends on, across milestones

| Element | Depends on | Status | If it does not hold |
| --- | --- | --- | --- |
| A session without Plasma's shell | KWin started by Alder's own session, with no `plasmashell`. KDE does not test this configuration | Phase 0 gate. Not run yet | Ordinary Plasma arranged and themed as Alder: Plasma's panel in the taskbar's layout, Alder's colour scheme and wallpaper. The v3 taskbar, previews and panels are then Plasma's own widgets and will not match the images |
| The bar and the panels | `wlr-layer-shell`, through gtk4-layer-shell 1.3 | KWin placed a layer surface correctly in the review's spike | None needed |
| Icons and marks for real windows | KWin's `org_kde_plasma_window_management` protocol, offered to unsandboxed clients (not to Flatpak ones) | Run on KWin 6.8.4; [findings](../docs/kwin-findings.md). Phase 0 gate 2 passed | A KWin script that reports windows over D-Bus |
| Frost | `ext-background-effect-v1`, in KWin 6.7 and later; GTK 4.24 sends the blur region itself | Read in source, not run | The opaque colour of the same surface. Every frosted surface is drawn to work that way |
| Live pictures in previews and the overview | KWin's screencast protocol into PipeWire, as Plasma's task manager does it | Read in source. The GTK side is not verified | A still picture from KWin's screenshot interface, then the app icon |
| Alder's colours in GNOME apps | A generated `gtk.css` for GTK 4 and libadwaita, and Alder's own settings portal for the colour scheme and accent | Phase 0 gate | Stock Adwaita colours with Alder's font, as in `p0-2` |
| Alder's colours in KDE apps | A generated KDE colour scheme and font in `kdeglobals` | Standard KDE mechanism | Breeze colours. KDE apps are not in the default set after Phase 0 |
| Window frames of KDE and X11 apps | Alder's KWin decoration: a fork of Breeze's, in C++, because the simpler theme format has no corner radius | Not started. M2 | Breeze's frame in Alder's colours, as in `m1-3` |
| Wallpaper | KWin draws none without Plasma's shell. Alder's shell draws it as a background layer surface | M1 | A plain colour from the tokens |
| Lock screen and login | KWin's locker and Plasma Login Manager (Fedora 45's KDE login manager; not SDDM), both themed in QML | Phase 0 gate. Drawn in `19` to `19f` | The stock screens with Alder's wallpaper |
| Overview | A KWin effect written in QML | M2 | KWin's own overview with Alder's colours |
| Updates page | `bootc status` and `bootc upgrade` over D-Bus or their JSON output | M2 | The toast and the terminal, as in M1 |

---

## Phase 0: gates

Six to eight weeks. The output is a decision, not a release. If the gates hold, the stack is confirmed and M1
starts. If KWin without Plasma's shell proves too brittle, Alder falls back to ordinary Plasma in Alder's look
and the plan is reconsidered.

**In it:** an image that boots a Plasma session and updates itself; a second session that starts KWin with no
`plasmashell`; a first GTK bar on the bottom edge that lists KWin's real windows; GNOME's core apps in the
image; the generated GTK colours.

**Not yet:** any of the v3 shell. No launcher, no notifications, no wallpaper, no quick settings, no previews.
The bar has no design: it is stock GTK widgets in a row.

**Gates not drawn:** a first KWin effect, and the text lab's
photographs of real screens (the lock and login screens are drawn in `19` to `19f`). They are checked on the reference laptop and recorded with photographs.

### `p0-1-plasma.png`: the image boots, and updates itself

![Phase 0: stock Plasma on the Alder image](mockups/p0-1-plasma.png)

Stock KDE Plasma from the Alder image: Breeze, Plasma's own panel and wallpaper, Dolphin and Konsole. Nothing
here is themed. The image is about what the terminal says.

- **S** The session is KDE Plasma as Fedora ships it, started from the Alder image. Plasma's panel is at the
  bottom with its launcher, task icons, tray and clock.
- **S** `bootc status` names an Alder image as booted and a different one as staged.
- **S** The A/B/A log holds: boot image A and write a file in the home directory; `bootc upgrade` stages B;
  reboot into B and the file is there; `bootc rollback`; reboot into A and the file is there.
- **S** `bootc upgrade` downloads only the layers that changed, and says how many.
- **S** A notification appears when an update has been staged. Here it is sent with `notify-send` and shown by
  Plasma.
- Not acceptance points: every colour, font, icon and shape in this image. It is Breeze.

**Depends on:** Fedora's bootc base and Fedora's KDE Plasma packages; a registry for the image. All are
released and in use by other projects.

### `p0-2-first-bar.png`: KWin without Plasma, and the first bar

![Phase 0: KWin with no Plasma shell, the first GTK bar](mockups/p0-2-first-bar.png)

The second session. KWin runs alone, so the screen behind the windows is black: nothing draws a wallpaper. At
the bottom is Alder's first shell process, a GTK 4 layer-shell bar with no styling. GNOME Files is in stock
Adwaita blue; Konsole has Breeze's frame. The two do not match, and that is the honest state.

- **S** No `plasmashell` process is running, and `XDG_CURRENT_DESKTOP` is `Alder`.
- **S** The bar is a layer-shell surface on the bottom edge. A maximised window stops at its top edge.
- **S** The bar shows one entry for each open window, with the window's own icon and title, read from KWin.
  Opening and closing a window adds and removes its entry within a frame or two, with no polling.
- **S** The focused window's entry is marked, and the mark follows the focus.
- **S** A click on an entry focuses that window.
- **S** The bar shows the time.
- **S** Killing the bar's process brings it back within two seconds, started again by systemd, and the windows
  are unaffected.
- **S** Windows can be moved, resized, maximised and closed. `Alt`+`Tab` switches between them.
- Not acceptance points: the look of the bar, the black background, the mismatch between the two windows.

**Depends on:** KWin starting without Plasma's shell; `org_kde_plasma_window_management` being open to the
bar; gtk4-layer-shell on KWin. The first two are the gate.

### `p0-3-theme.png`: GNOME apps in Alder's colours

![Phase 0: the GTK bridge](mockups/p0-3-theme.png)

The same session after the theme bridge: Files and Calculator take paper, ink and copper from a generated
`gtk.css`, and Inter from the font setting. The bar takes the same colours. Konsole takes Alder's colour scheme
and font, and keeps Breeze's square frame.

- **L** No Adwaita blue is left in a GTK 4 window: selection, the suggested button and focus are copper
  `#B85C2A`.
- **L** GTK window backgrounds are paper `#F7F4ED`, sidebars `#F1EDE4`, cards `#FDFBF6`, text `#1D2320`.
- **L** The interface font in GTK and KDE apps is Inter.
- **S** `~/.config/gtk-4.0/gtk.css` is generated from `tokens.json` by a tool in the image, not written by
  hand, and says so in its first line.
- **S** A GNOME app started after the bridge needs no restart of the session to pick the colours up.
- **L** Folder icons are Alder's, not Adwaita's.
- Not acceptance points: Konsole's frame shape and its menu bar; the black background; the bar's layout.

**Depends on:** libadwaita reading its named colours from the user's `gtk.css`. Read in its documentation. An
accent chosen through the portal is snapped by libadwaita to one of its nine named accents, so copper has to
come from `gtk.css`.

---

## M1: alpha

The first build someone other than the authors can use for a working day. It has the v3 taskbar and three of
the surfaces that open from it, each in a first, smaller form.

**In it:** the docked, frosted taskbar with one icon for each app, marks for its windows, the pager, the status
group and the clock; previews on hover with the app icon in place of a live picture; the launcher as a search
field with results; toasts; a quick settings panel with four controls; the wallpaper; Alder's own apps, GNOME's everyday apps, VS
Code and Chrome in Alder's colours where they take them; Groves 0.1, which is also published on Flathub.

**Not yet:** live pictures in previews; the notification centre and calendar; the overview; the pinned grid
and the full-screen app grid, so the taskbar has no grid button yet; Alder's own Settings; dark; Alder's window
decoration for KDE and X11 apps.

### `m1-1-desk.png`: the desk

![M1: the desk](mockups/m1-1-desk.png)

- **S** The taskbar is docked to the bottom edge, full width, 52 px high. Left: the Alder mark, then the pager.
  Centre: one icon for each pinned or running app. Right: the tray chevron, the status group, the clock with
  the time over the date.
- **S** There are no window titles in the taskbar. An app with one window has one mark under its icon; with
  two, two marks; with three or more, three.
- **S** The focused app's icon has a tinted backing and a wide copper mark.
- **S** The pager names the current workspace and shows the others as dots: filled when the workspace has
  windows, a ring when it is empty.
- **S** Resting the pointer on an icon for 350 ms opens the preview above it: one card for each window of that
  app, with the window's title, and the workspace it is on. In M1 the picture is the app's icon.
- **S** A click on a preview card focuses that window, on whichever workspace it is.
- **S** A toast appears at the bottom right, 8 px above the taskbar, with the app's icon, a title and one line.
  It leaves after six seconds. Nothing is written into the taskbar.
- **S** The wallpaper is Fen, drawn by Alder's shell.
- **L** The taskbar and the preview are frosted: the wallpaper shows through, blurred. With blur off they are
  the opaque colour `solid-bar`.
- **L** Files is Alder Files, with libadwaita's header bar and window buttons, in Alder's colours.
- Not yet, and not a failure: the grid button beside the mark.

**Depends on:** the Phase 0 gates; frost; the wallpaper layer.

### `m1-2-launcher.png`: the launcher

![M1: the launcher](mockups/m1-2-launcher.png)

- **S** `Super`, or a click on the Alder mark, opens the launcher centred, 760 px wide. The mark in the taskbar
  shows as pressed.
- **S** Typing filters at once. Results are grouped under Apps, Settings, Files and Windows, in that order,
  with at most four in a group.
- **S** The first result is selected; `Enter` opens it. `Esc` closes the launcher. `Tab` moves along the filter
  chips: All, Apps, Files, Settings, Windows.
- **S** A window result names its app and its workspace, and opening it goes to that window.
- **S** A settings result in M1 opens the page in KDE System Settings.
- **L** The desk behind is dimmed and blurred. The panel is frosted, radius 24.
- Not yet: the pinned grid, the Groves and Actions filters, the calculator.

**Depends on:** KWin treating a layer surface that asks for the keyboard as focusable (read in source); an
index of files in the home directory, for which the choice is not made.

### `m1-3-quick-settings.png`: quick settings, first form

![M1: quick settings](mockups/m1-3-quick-settings.png)

The window behind is KDE System Settings, which M1 uses for everything the panel does not cover. It wears
Alder's colour scheme and font; its frame and layout are KDE's.

- **S** A click on the status group opens the panel above it, 392 px wide, 8 px above the taskbar and 8 px from
  the screen edge. The status group shows as pressed.
- **S** The panel has three tiles: Wi-Fi with the network's name, Bluetooth with the device's name, and the
  power mode. A tile's left part toggles; its chevron opens a list.
- **S** One slider: volume. The footer shows the battery percentage and time left, and buttons for Settings
  and the power menu.
- **S** The Settings button opens KDE System Settings.
- **L** An active tile is copper with dark text on it.
- **L** KDE System Settings uses Alder's light colour scheme: paper window, copper selection, Inter.
- Not acceptance points: the shape of System Settings' frame, its sidebar layout and its page content.

**Depends on:** NetworkManager, BlueZ, PipeWire and power-profiles-daemon over D-Bus, all standard; UPower for
the battery.

### `m1-4-groves-early.png`: Groves 0.1

![M1: Groves 0.1](mockups/m1-4-groves-early.png)

This early drawing predates the native packaging decision. Flathub distribution is parked.

**Decided after this image was drawn (owner, 10 December 2026): Groves 0.1 ships the cards of the full
design ([`08-groves.png`](mockups/08-groves.png)), not this list.** The seven points below still apply, read
on cards: a row is a card, and delete is in the card's More menu and still asks first. Open in VS Code is best
effort in 0.1: it works where VS Code and its Dev Containers extension are on the host, and the app says why
where it cannot. Of the "Not yet" line, only export and the grove chip in the shell still hold.

- **S** The window lists every grove with its monogram, name, distribution and state in a word.
- **S** Each card has Open terminal and Open VS Code, in that order, and a delete action that asks first.
- **S** Open terminal opens Alder Terminal inside that grove; the tab title begins with the grove's name. A stopped
  grove is started first, and its row then reads Running.
- **S** New grove creates one from a short list of distributions and a name.
- **S** A box that was made with Distrobox appears in the list and can be opened the same way.
- **S** The state changes when the container is started or stopped from a terminal, without a refresh button.
- **S** In the terminal, `/etc/os-release` is the grove's distribution and `~/Projects` is the same folder as
  on the host.
- Not yet: cards, statistics, updates, export, the detail view, the grove chip in the shell.

**Depends on:** Podman's REST socket and its event stream; the grove handoff to Alder Terminal.

### Native Groves windows

Owner-approved on 15 December 2026. These are **designs**, not screenshots. Each pair shows the same
1440 × 840 window in light and warm charcoal. Use these for the native layout, labels and marks where
older drawings differ. Keep the seven points above and the other [card states](mockups/08h-groves-states.png).
The figures and names are examples, not defaults. Never add a reading, action or grove just to match a picture.

#### 08j · [All groves](mockups/08j-groves-overview.png) · [Charcoal](mockups/08j-groves-overview-dark.png)

- **S** The name initial, distribution, state and actions belong to the same grove. The neutral Default marker stays on work when keyboard focus moves to rust-dev. Only the focused card highlights its enabled primary action.
- **L** Align the header, cards and totals beside the 212 px sidebar. At normal text size, fit two columns at 1260 × 556 with a 16 px gap. Align the four metric cells between cards and aim for 32 px actions. Reflow before clipping.

#### 08k · [First run](mockups/08k-groves-first-run.png) · [Charcoal](mockups/08k-groves-first-run-dark.png)

- **S** Show the Groves icon, explanation, New grove, three starting points and the Podman and Distrobox hint. Omit the empty Groves subgroup.
- **L** Centre the title, copy and primary action on the same axis. The three distribution tiles have equal widths and separate captions.

#### 08l · [Grove detail](mockups/08l-groves-detail.png) · [Charcoal](mockups/08l-groves-detail-dark.png)

- **S** Group actions with the grove identity. Keep usage, exports, maintenance and properties distinct. No flat zero graph for missing history.
- **L** Align the resource tiles and two columns with the page edges. Keep numeric values prominent, with limits and check age legible below.

#### 08m · [New grove](mockups/08m-groves-new.png) · [Charcoal](mockups/08m-groves-new-dark.png)

- **S** Keep six choices, another image, name, options and the actual source reference in one sheet. Selection has a check mark distinct from keyboard focus.
- **L** Use a compact three-by-two grid at full width and a common inset for the sections and footer. Reflow when narrow without hiding controls.

---

## M2: MVP

The whole of v3. The images are the v3 set, which [v3.md](v3.md) describes element by element; the points here
are the ones that decide whether the milestone is met.

**In it:** everything in M1 in its full form, and: live pictures in previews; the grid button and the
full-screen app grid; the notification centre and calendar; the overview; the full quick settings panel with
media; dark (warm charcoal); Alder's Settings with Appearance and System Updates; Welcome; Groves in full,
with the grove chip throughout the shell; Alder's window decoration.

**Not yet:** the installer, first-run setup, high contrast and the screen reader path.

### The v3 images

| Image | Decides |
| --- | --- |
| [`02-desk.png`](mockups/02-desk.png) | The desk at rest: three windows, the taskbar with the grid button, nothing moving |
| [`03-taskbar.png`](mockups/03-taskbar.png) | Every state of a taskbar icon, the three groups, the preview card |
| [`04-launcher.png`](mockups/04-launcher.png), [`04b-launcher-fullscreen.png`](mockups/04b-launcher-fullscreen.png) | The launcher with its pinned grid; the full-screen grid from the grid button |
| [`05-quick-settings.png`](mockups/05-quick-settings.png) | Six tiles, two sliders, media, the footer |
| [`06-notifications.png`](mockups/06-notifications.png), [`06b-toast.png`](mockups/06b-toast.png) | The centre and calendar behind the clock; a toast with actions and a grove chip |
| [`07-overview.png`](mockups/07-overview.png) | Workspaces along the top, the current one's windows below |
| [`08-groves.png`](mockups/08-groves.png) to [`08i-groves-in-the-shell.png`](mockups/08i-groves-in-the-shell.png) | Groves, as specified in [groves.md](groves.md) |
| [`10-desk-dark.png`](mockups/10-desk-dark.png), [`10b-quick-settings-dark.png`](mockups/10b-quick-settings-dark.png) | Dark: warm charcoal on the desk |
| [`13-settings-appearance.png`](mockups/13-settings-appearance.png), [`13b-settings-appearance-dark.png`](mockups/13b-settings-appearance-dark.png) | Choosing the style and the accent |

Points across those images:

- **S** The taskbar has the grid button between the mark and the pager. It opens the full-screen grid of every
  app; the mark opens the launcher. Settings can hide the button.
- **S** A preview card shows the window itself, scaled to fit and never cropped, and updates while it is open.
- **S** A window that runs in a grove carries the grove chip on its preview card, in the overview, on its
  launcher result and on its toasts. A window on the host carries none.
- **S** The clock opens the notification centre above it with the calendar beneath; unread notifications show
  as a count beside the clock and nowhere else. Do not disturb swaps the count for a moon.
- **S** The pager, or a three-finger swipe up, opens the overview. Dragging a window onto a workspace moves it.
- **S** Dark is one switch: Alder's apps, GNOME apps, the taskbar and the panels change together, and Chrome
  and VS Code follow where they read the system's colour scheme.
- **S** Choosing dark in Settings changes every dark surface at once, without signing out.
- **L** The dark theme is exactly `color.dark` in `tokens.json`: warm charcoal, the only dark theme.
- **L** Panels are 392 px wide, radius 16, and float 8 px above the taskbar. The taskbar itself has no radius.
- **L** KDE and X11 windows have Alder's decoration: radius 14, the same three buttons as libadwaita's.

### `m2-1-system-updates.png`: System Updates

![M2: Settings, System Updates](mockups/m2-1-system-updates.png)

Alder's own Settings, a GTK 4 and libadwaita app.

- **S** Settings has a sidebar of pages and a main pane. The page title is centred in the header; the window
  buttons are libadwaita's.
- **S** When an update has been downloaded, the top card says which version is ready and offers two actions:
  restart now, or tonight at a stated time.
- **S** "Versions on this computer" lists the staged version, the running one and the previous one, each with
  a word for its role. The previous one has Roll back, which asks first.
- **S** Rolling back and restarting boots the previous version with the home directory unchanged.
- **S** Downloading happens in the background and waits on a metered connection. The switch turns it off.
- **S** App updates are stated on this page but belong to Bazaar. Groves are not mentioned: they update only
  when asked.
- **S** The sidebar entry carries a count when an update is ready, and the same fact is in the notification
  centre.
- **L** The primary action is the only copper button on the page.

**Depends on:** bootc's status and upgrade interfaces; a polkit rule for staging and rollback.

### `m2-2-welcome.png`: Welcome

![M2: Welcome](mockups/m2-2-welcome.png)

- **S** Welcome opens on the first sign-in and is an ordinary window with an icon in the taskbar.
- **S** "Your apps" shows Terminal, VS Code and Chrome with their real state: ready, or installing with a
  measured progress bar and size.
- **S** "Start here" has five rows: restoring from a backup, the launcher, the first grove, more apps, and appearance. Each opens the
  thing it names.
- **S** The switch decides whether Welcome opens at the next sign-in. Done closes it.
- **L** The left panel is the dusk wallpaper with the brand serif. This is one of the few places the serif
  appears.

**Depends on:** Flatpak's installation progress for the three apps.

### Backup: `13c` to `13f`, `m2-2b`, `m2-2c`

Home backup, drawn from the [RFC](../docs/rfcs/2026-12-12-home-backup.md); example data only (Test laptop and Test drive). Points are `DP-13C-<n>` and so on. Copper is the primary action of each view and nothing else.

#### `13c-settings-backup.png` and `13d-settings-backup-dark.png`: the page, set up

- **S** "Backup" is a row in the sidebar's third group, after Accounts. The page opens on one sentence: what a backup is.
- **S** Location is one row: the drive's name, the folder `Alder Backup/<computer>/Home` and the free space, with Change…. Beneath it, quietly, that the copy is not encrypted, and where the files are on the drive.
- **S** Back up now is the page's one copper button, beside "Last backup: Today, 08:02" with its file count and size.
- **S** "Back up when this drive is connected" is a switch, in its own card.
- **S** "Left out of the backup" lists Caches, Trash, downloaded packages and build caches, apps' own files, Groves' containers and images, and the folders the person added, each with a remove button. Groves' containers and images say "Always left out" and have no remove button. "Add a folder…" is the last row.
- **S** "Restore from a backup…" is the last card, with a chevron. No schedule, no history, no second location, no encryption switch.
- **L** `13d` is the same page in warm charcoal; copper is the accent only on Back up now, the switch and the focus.

#### `13e-settings-backup-states.png`: the states of the page

- **S** Not set up: an empty state with one copper button, "Choose a drive or folder…".
- **S** Running: progress in files and bytes, and Cancel; the other controls stay.
- **S** The drive is not connected: a "Not connected" pill, Back up now disabled, and the last backup named with its age.
- **S** Finished with files that could not be read: the count is a row that opens the list; the rest was copied.
- **S** Failed because the drive was removed: says so and that the last backup, with its time, is intact.
- **S** A drive that cannot be used is refused with the reason (exFAT cannot keep links and permissions) and the way out: Open Disks, or Choose another.
- **S** A backup this account cannot read uses the words of #662: it says nothing was copied, names the file or folder it could not read inside the backup (`.config/groves`), says it belongs to another account on the drive, and what to do (open the drive as that account, or change who owns the Alder Backup folder).
- **S** A setting kept by another tool says which setting did not change and that its file is kept elsewhere, and offers Show in Files.
- **S** A setting that cannot be saved (its file cannot be written) says which setting did not change and what to check, and offers to open the settings folder.

#### `13f-settings-restore.png`: restoring, four steps in one dialog

- **S** The dialog says "n of 4" in its header. Step 1 lists the backups found on the drive by computer, date, size and number of groves; a backup this account cannot read is listed, greyed, with why and what to do, and cannot be chosen.
- **S** Step 2 states, before anything is written, how many files will be added, how many are already here and how many differ, then the one choice for the ones that differ: Keep the files on this computer, or Use the backup's files ("moved to the Trash first").
- **S** Neither choice is selected, and Restore is disabled, with "Choose one to go on", until one is.
- **S** Step 2 names the groves that will be rebuilt from their images, and any whose name is taken, which is left as it is.
- **S** Step 3 shows the files' progress, then each grove (Creating, Waiting), with Cancel, and says nothing here is replaced.
- **S** Step 4 says how many files were restored and kept, and each grove as Running, Failed with the reason in plain words, or Skipped. Done is the copper button.

#### `m2-2b-welcome-restore.png` and `m2-2c-welcome-restore-dark.png`: Welcome's restore

- **S** Welcome has one more row at the top of "Start here": "Restore from a backup. Coming from another Alder? Bring back your files and groves."
- **S** The row opens the same dialog as `13f`, shown here at step 2; it is the same widget in Welcome and in Settings.
- **S** Nothing else on Welcome changes: the apps, the other four rows, the switch and Done.
- **L** `m2-2c` is the same in warm charcoal.

### Settings, a file with a mistake or one managed elsewhere: `13g` to `13l`

The two states every settings page can be in when its file is not plain, from the [configuration RFC](../docs/rfcs/2026-12-12-config-in-dotfiles.md). Drawn on Appearance; every page and every app's preferences page reuses the banners as drawn. Points are `DP-13G-<n>` and so on.

#### `13g-settings-file-error.png` and `13i-settings-file-error-dark.png`: a value is wrong

- **S** A banner across the top of the page, under the header bar, in the warning tone: the file, the line, and the reason in a sentence ("“orange” is not an accent. Accents are copper, ochre, ...").
- **S** The sentence says what still works: the key keeps the value it had, the rest of the file applies. No sentence blames the person.
- **S** The controls show the last good values and stay usable; using one writes the file, which is how the value is mended without leaving Settings. The banner has one action, Open in Editor.
- **S** A notification is raised once while the file stays wrong: the file named in its title, the line and the reason in its body, and one action, Open Settings.
- **L** `13i` is the same in warm charcoal; the banner's ground is a mix of the warning role and the paper, never a literal colour.

#### `13h-settings-file-managed.png` and `13j-settings-file-managed-dark.png`: a managed file

- **S** The banner is neutral (the lock tone): "This file is managed by a dotfiles tool", the file's link and its target as a path, and where to change it. Its one action is Show in Files.
- **S** The controls are read only and look it: dimmed, no hover, the chosen value still visible. Nothing is written.
- **S** The page does not offer to replace the link with a file; that choice is the owner's open question 1 in the RFC and the default, read only, is what is drawn.
- **L** `13j` is the same in warm charcoal.

#### `13k-settings-file-unreadable.png`: a file that does not parse at all

- **S** The banner is in the danger tone: "appearance.toml cannot be read", the line and the reason, that the settings Alder had before the mistake stay in force, and that nothing on the page can be changed until the file can be read. Its one action is Open in Editor.
- **S** The controls are dimmed as for a managed file, because no write can succeed until the file parses.

#### `13l-settings-about-folder.png`: the settings folder

- **S** About has one row for the files behind every page, "Open the settings folder", with a sentence that they are plain text in `~/.config/alder`, one for each part of the desk; the row opens the folder in Files.

### Settings, the wallpaper chooser: `13w` and `13x`

What the Wallpaper row of Appearance opens (#1404). Points are `DP-WALLPAPER-<n>`.

#### `13w-settings-wallpaper.png` and `13x-settings-wallpaper-own-dark.png`

- **S** The row opens a dialog, "Wallpaper", over the page. A choice applies at once and the dialog stays open; Done, the close button and Escape close it, and nothing is confirmed or reverted.
- **S** "Fen" comes first with four thumbnails: Follows the day (the default, drawn as dawn and dusk in one), Dawn, Dusk and Night. The one in force has the accent ring and its radio checked.
- **S** "Your picture" follows. With none chosen it holds only the "Choose a picture…" tile, which opens the system's file chooser.
- **S** A picture of one's own shows as a thumbnail with its file name, ringed while in force, with "Choose a picture…" beside it; the row on Appearance says the file name.
- **S** Going back is choosing any Fen thumbnail; while a picture of one's own is in force the dialog says so.
- **L** `13x` is the dialog in warm charcoal, with a picture of one's own chosen.

### Settings, the hardware pages: `13m` to `13v`

Bluetooth, Sharing, Printers and Firmware, drawn in #585 for the services the image carries. Sidebar: Sharing (after Bluetooth) and Printers (after Sound) are in the first group, Firmware follows System Updates; the other Settings images show the new rows. Points are `DP-13M-<n>` and so on. Copper is a page's one primary action. Example data only.

#### `13m-settings-bluetooth.png`: the page

- **S** The adapter switch is first, with a line that the computer is visible while the page is open.
- **S** "Your devices" lists paired devices with their connection state ("Connected · Music") and battery; a low battery is in the warning colour; each row opens the device's page.
- **S** "Nearby" lists devices found while the page is open, with a "Looking…" mark and Pair on each row. The page has no copper button.

#### `13n-settings-bluetooth-device-dark.png`: a headset

- **S** A device's page names the device and its state, with Rename… and Send a file….
- **S** For audio: "Use for" Music or Calls, and a note that calls use a different profile with lower quality.
- **S** The codec in use is stated ("In use now: LDAC"), and a choice lists Automatic (selected), LDAC, AAC, aptX, SBC and LC3; a codec the device does not support is dimmed and says so.
- **S** Forget is the last row, in the danger colour, and says the device must be paired again.

#### `13o-settings-bluetooth-pair.png`: pairing

- **S** Pairing opens a sheet over the page: "Pair with <device>?", the number to compare in large figures, and the note that it must be the same on the device. Pair is copper; Cancel is beside it.

#### `13p-settings-bluetooth-pin-and-files.png`: a PIN, and a file from a phone

- **S** A device that asks for a PIN: the sheet shows the PIN to type on the device and says it waits; only Cancel.
- **S** A file from a phone arrives as a notification: who and what (name and size) and where it is saved; Accept (copper) and Decline.
- **S** While it arrives, the notification shows the progress in bytes and Cancel; when it is done it says where the file is and offers Show in Files.

#### `13q-settings-sharing.png`: Sharing

- **S** The computer's name, the one other machines see, with Rename… and the name as it is reached.
- **S** File sharing is one switch that stops all sharing, with the count; each shared folder is listed with its address, its access in words and Stop sharing.
- **S** A line says how to share another folder: from Files. Remote desktop is held, dimmed, as "Not yet".

#### `13r-settings-printers.png`, `13s-settings-printer-dark.png`, `13t-settings-printers-states.png`: Printers

- **S** Printers lists those added, with the default marked, where each is, its state and the toner where reported; "Found" lists printers on the network and by USB with Add; one that needs a driver says Alder installs it.
- **S** A printer's page: state, Print a test page (copper), the default switch, ink and toner levels with a low level in the warning colour, the queue with Cancel on each job, and Remove.
- **S** A printer that needs a driver shows the install's progress and says nothing is asked of the person. A printer that cannot be reached says what to check and that jobs wait; it offers Try again and Remove.
- **S** With no printers the page says what to do, and that most are added with one click.

#### `13u-settings-firmware.png`, `13v-settings-firmware-current-dark.png`: Firmware

- **S** Firmware sits beside System Updates and says its updates come from each device's maker.
- **S** Each device with an update shows its name and the versions, what it changes, and Install; "Install all" is the one copper button. An update that needs a restart says it finishes then and that nothing changes until then.
- **S** The page says when it last looked. With nothing to install it says "Everything is up to date", when it last looked, and Check now, and lists the devices checked.
- **S** After an update that needs a restart, the device's row (`13t`) says the firmware is ready and offers Restart now.

### Settings, Network, Sound, Displays and Power: `21` to `21j`

Drawn in #1364, in the parts the other Settings pages use. Behaviour follows the draft [Settings RFC](../docs/rfcs/2026-12-22-alder-settings.md). What a page shows agrees with quick settings. Points are `DP-NETWORK-<n>`, `DP-SOUND-<n>`, `DP-DISPLAYS-<n>` and `DP-POWER-<n>`. Copper is a page's one primary action. Example data only. Decisions here are provisional until the owner reviews them.

#### `21-settings-network.png`, `21b-settings-network-password-dark.png`, `21c-settings-network-states.png`: Network

- **S** Wired is first and says whether it is connected, or that no cable is plugged in. Wi-Fi follows under its own switch, then VPN.
- **S** Each network in range shows its name, its signal in words (strong, good or weak) and a lock if it asks for a password; an open one says it is not encrypted. The connected one is first and says so. "Join a hidden network…" is last.
- **S** Each VPN shows its kind and state with a switch; "Import a VPN file…" is last.
- **S** Joining a secured network opens a sheet over the page: the network's name, a masked password field with a way to show it, Cancel, and Join in copper. A wrong password keeps the sheet and says it was not accepted.
- **S** With Wi-Fi off, one row says so beside the switch. With no Wi-Fi hardware there is no switch: the wired row and a line saying why. A mobile-broadband row shows only when there is a modem.
- **S** A saved network's page offers Connect automatically, its address and Forget (danger colour). A VPN that would not connect says the service's reason, shows the switch off and offers Try again.

#### `21d-settings-sound.png`, `21e-settings-sound-test-dark.png`: Sound

- **S** Output lists each device with the one in use selected, then its volume (the same value as quick settings) and Test.
- **S** Input lists each microphone, then its volume and a live level. A headset's microphone says that choosing it switches the headset to calls.
- **S** "Apps playing sound" has one row per app with its icon and volume, and says "Nothing is playing." when empty.
- **S** While the test tone plays the page names the speaker it is playing on, Left and Right choose it, and Test reads Stop.
- **S** With no microphone, Input says so and that one appears when plugged in or connected.

#### `21f-settings-displays.png`, `21g-settings-displays-keep-dark.png`, `21h-settings-displays-one.png`: Displays

- **S** With two displays each is drawn as a small desk in proportion, numbered and named, in the places they sit; dragging moves them; the chosen one has the accent ring. Join or Mirror follows.
- **S** The chosen display's main-display switch, resolution, scale and refresh rate are below.
- **S** A change applies at once and asks "Keep these display settings?" over the page, counting down from 15 seconds, with Keep (copper) and Revert. Revert, Escape, closing and the countdown ending put back what was there.
- **S** With one display there is no arrangement and no Join or Mirror; a built-in one has brightness (the same value as quick settings), and a line says another display appears when plugged in.

#### `21i-settings-power.png`, `21j-settings-power-desktop-dark.png`: Power

- **S** A laptop shows the battery first: percentage, time left and a bar, and the switch for the percentage in the taskbar, off by default.
- **S** Power mode is one choice of Power saver, Balanced and Performance, each with what it costs; the one in use is the one quick settings names. Only modes the computer offers are listed.
- **S** "When idle" sets when the screen turns off and when the computer sleeps, on battery and plugged in.
- **S** The lid row says what closing it does, and that with another display connected it keeps running.
- **S** A computer without a battery has no battery group, no lid row, one value for each idle setting, and a power button row; its taskbar has no battery glyph.

### Lock screen and login screen: `19` to `19f`

Drawn in #242, as they will be built: the locker takes its screen from the shell package and the login manager from its own theme, so both draw from the tokens and the same parts, and neither can blur the wallpaper (docs/kwin-findings.md). The clock is the one place the brand serif is used on the desk. Points are `DP-19-<n>` and so on; the images use the series after Editor's, `19`.

#### `19-lock-screen.png`: the lock screen, at rest

- **S** The wallpaper is dimmed with the scrim token, not blurred; no windows, bar or notices show.
- **S** The clock is large, in the brand serif (Fraunces), with the date under it in Inter. Choose their ink for the wallpaper: light-palette brand green over Fen at dawn, pale lettering over dusk and night. Check the dimmed sky under both, not just the card theme.
- **S** One frost-panel card holds the avatar (the account's initial in the brand colour), the name, one password field and one round unlock arrow.
- **S** The field has the focus (the copper ring) and the word "Password"; the arrow is dimmed until there is something to send, and the line under says "Type your password to unlock."
- **S** No power or session controls: they belong to the login screen.
- **S** The wallpaper is the same picture as the desk's, so nothing flashes between desk and lock.

#### `19b-lock-screen-wrong-dark.png`: a wrong password, in warm charcoal

- **S** The field turns red and a line says "That password is not right. Try again." in the danger text colour; the dots stay and the field keeps its focus.
- **S** The clock, the name and the card do not move.
- **S** With two or more keyboard layouts, a layout chip appears at the bottom right with the layout in use.
- **L** The same screen in warm charcoal: the wallpaper at dusk, the card in the dark frost, the avatar in the soft brand colour.
- **S** The arrow stays copper, the one primary colour on the screen.

#### `19c-login-screen.png`: the login screen

- **S** It is the lock screen with the same clock, avatar, name, field and arrow, so the two read as one.
- **S** The session chip sits at the bottom left ("Alder"); the keyboard layout chip, when there are two layouts, beside it.
- **S** Three round buttons at the bottom right: sleep, restart and shut down, each opens nothing until used.
- **S** The wallpaper is dimmed the same way; the card is at the same height as on the lock screen.
- **S** The field's line says "Type your password to unlock." as on the lock screen.

#### `19d-login-screen-dark.png`: Caps Lock and the session menu

- **S** Caps Lock says so in the warning colour before it costs a try.
- **S** The session chip opens a list above itself: Alder (marked) and Alder, text only.
- **L** The screen in warm charcoal.
- **S** The layout chip appears beside the session chip when there is more than one layout.

#### `19e-lock-screen-states.png`: typing, checking, a mistake

- **S** Typing: dots, a caret, "Press Enter to unlock." and the arrow turns copper.
- **S** Checking: the arrow rests and the line says "Checking…"; nothing else moves.
- **S** A wrong password: the field's ring and the line turn to the danger colour; a new try replaces the old one.
- **S** Caps Lock is on: the line is in the warning colour with the warning icon.

#### `19f-login-screen-controls.png`: session, layout, power, and what a theme cannot change

- **S** The session list shows Alder (marked) and Alder, text only.
- **S** The layout list shows each layout, the one in use marked; the chip is shown only with more than one.
- **S** Sleep, restart and shut down are named in their list; nothing happens until one is chosen.
- **S** The wallpaper is dimmed and not blurred; it is one still picture.
- **S** The lock screen and login screen show the same card, so nothing flashes between them; power and sessions are the login manager's and the lock screen has neither.

### `m2-3-maximised.png`: a maximised window

![M2: a maximised window](mockups/m2-3-maximised.png)

- **S** A maximised window fills the screen down to the top edge of the taskbar, with square corners and no
  gap. The taskbar does not change shape, colour or height.
- **S** Chrome draws its own tabs and buttons in the title bar area. Alder adds no frame to it.
- **S** A volume key shows the on-screen display at the bottom right, 8 px above the taskbar, for two seconds:
  an icon, a bar and the number.
- **L** With a maximised window behind it the taskbar is still frosted, over the window's content.
- Not acceptance points: anything inside Chrome.

**Depends on:** frost over client windows, which is the same protocol as over the wallpaper.

---

## 1.0

**In it:** an installer; first-run setup; accessibility, including high contrast, text size, reduced motion
and a tested screen reader path; Alder's Settings covering every page a user needs.

### `m3-1-installer.png`: the installer

![1.0: the installer](mockups/m3-1-installer.png)

The live session started from the USB drive. The taskbar is the ordinary one with one workspace.

- **S** Five steps, listed at the left with the current one marked and finished ones ticked: Language,
  Keyboard, Disk, Your account, Install.
- **S** The Disk step lists every disk with its size, device name and what is on it. The disk the installer
  runs from is listed and cannot be chosen.
- **S** The chosen disk is marked "Will be erased" before anything is written. Nothing is changed until the
  last step, and the window says so.
- **S** Alder uses the whole disk. There is no option to install beside another system.
- **S** Encryption is on by default and asks for a passphrase twice. Continue is disabled until both match.
- **S** The footer states that the image was verified, and against which version.
- **L** The window is an ordinary libadwaita window in Alder's colours.

**Depends on:** `bootc install to-disk`; a signed image. The installer's own front end is not chosen.

### `m3-2-first-run.png`: first-run setup

![1.0: first-run setup](mockups/m3-2-first-run.png)

- **S** First-run setup is one frosted panel over the wallpaper, with no taskbar until it is finished.
- **S** Five steps, shown as dots; the current one is wide. Back and Continue are at the bottom right.
- **S** The appearance step offers Light, Dark and Follow the sun, each with a small picture of the desk; and
  the accent. A choice applies to the panel at once.
- **S** Everything on this step can be changed later in Settings, Appearance, and the panel says so.
- **L** The title is in the brand serif. The pictures are drawn from the tokens, not screenshots.

**Depends on:** the same settings Appearance writes.

### `m3-3-accessibility.png`: accessibility, high contrast

![1.0: accessibility, high contrast](mockups/m3-3-accessibility.png)

- **S** Settings has an Accessibility page with three groups: Seeing, Hearing and speaking, Typing and
  pointing.
- **S** High contrast changes Alder's apps, GNOME apps and the shell together: every card, control and window
  has a visible edge, and text is darker.
- **S** Keyboard focus is always visible as a copper ring outside the control.
- **S** Text size scales the interface font in the shell and in apps, without clipping any label in these
  images.
- **S** Reduce motion replaces every movement in the shell with a 120 ms fade.
- **S** The screen reader can be started with a key at any time, including on the login screen, and reads the
  taskbar, the launcher, toasts and the notification centre.
- **L** In high contrast, text on paper has a contrast ratio of at least 7:1.

**Depends on:** GTK 4's accessibility support for layer-shell surfaces under Orca, which is not tested; KWin's
zoom effect for the magnifier.

## The settled desk: `22` to `26`

The direction the owner settled on 1 January 2027: KWin and Alder's GTK 4 shell stay, windows float, and two shell surfaces are new, the palette and the shortcut guide. Alder's Terminal, Groves and Settings stay. Files, the text editor and the system monitor are borrowed apps under Alder's theme. Where these images differ from an earlier one of the same surface, these hold. They are drawn at 1920 × 1080 logical.

#### `22-settled-desk.png` and `22b-settled-desk-coding-dark.png`: the desk

- **S** Windows float, overlap and cast shadows. No ring marks the window in front: its shadow and its mark on the taskbar do.
- **S** The taskbar is 52 px, with one icon for each app and no window titles. When the window in front runs in a grove, a pill beside the pager names the grove.
- **S** The file manager is Nautilus and the text editor is GNOME Text Editor, each with Alder's icon on the taskbar.
- **S** Terminal is Alder's: a grove's letter and colour on each tab, and borderless window buttons.
- **L** Light is warm paper and dark is warm charcoal; copper marks only the window in front, a selection or a count.
- Not acceptance points: anything inside Chrome, and the programs running in the terminal.

#### `23-palette.png`, `23b-palette-dark.png`, `23c-palette-states.png`, `23d-palette-states-dark.png`: the palette

The launcher grown into one list of windows, apps, notices, copied text, sound outputs and browser tabs. The filter names, `Ctrl M` and `Ctrl X` are proposals.

- **S** Super opens it and so does the mark in the taskbar; Super again or Escape closes it.
- **S** It is 760 × 452 px, centred, 132 px from the top, and keeps that place and size in every state.
- **S** The filters are All, Windows, Apps, Notices, Clipboard, Audio and Tabs. Tab moves along them and keeps what was typed.
- **S** With All, one list mixes the kinds. Each row has an icon, a name, where it belongs and, at the right, what it is or when it happened. A window in a grove carries the grove's chip.
- **S** Before anything is typed it shows the pinned apps and what was open last.
- **S** The first row is chosen and Enter acts on it. The footer names the keys that work with the current filter, and counts the rows.
- **S** Clipboard never stores a secret. A line says "Not kept: marked as a password", with the app and the time; the text is not stored, and the line cannot be chosen.
- **S** With nothing found, it repeats what was typed and suggests fewer letters or another filter.
- **L** The panel is frost. The desk behind it is dimmed and not blurred. The chosen row has the copper tint and the left rail.

#### `24-shortcut-guide.png` and `24b-shortcut-guide-dark.png`: the shortcut guide

Super and Space, every letter and the 300 ms wait are proposals. The keys at the ends of the rows are Plasma's usual defaults, written from memory and not checked on a running system. The Groves and System groups are not drawn.

- **S** Super and Space open it, and Super alone still opens the palette. Keys typed before the wait is over act at once and the guide never appears.
- **S** There are two levels and never three. A chevron marks a group; every other entry acts at once and closes the guide. Apps, Clipboard and Notices open the palette with that filter on.
- **S** It is 840 px wide, centred, 8 px above the taskbar, and its lower edge never moves. Nothing behind it is dimmed.
- **S** The header shows the keys pressed so far. Escape closes it at either level; Back returns from a group.
- **S** The Windows group has three columns: Place, Go to, This window. A command that has keys of its own shows them at the end of its row.
- **L** The guide is frost. Only the last key pressed is copper.

#### `25-display-confirm.png`: the question after a display change

- **S** The shell asks it, over the desk, whichever program made the change. It is the dialog of `21g`, with a line that names the display and what changed.
- **S** It reads "Keep these display settings?" and "Going back in 12 seconds", counting down from 15, with a bar that empties.
- **S** Only Keep keeps the change. Revert, Escape, the close button and the end of the countdown put back what was there.
- **S** It says what to do when the screen cannot be read: "If the screen is unreadable, wait: the old settings return."
- **L** Keep is copper and Revert is plain.

#### `26-borrowed-apps.png` and `26b-borrowed-apps-dark.png`: borrowed apps

Nautilus, GNOME Text Editor and GNOME System Monitor, each with only what a theme can change. The system monitor is a provisional choice. They are drawn from knowledge of the apps, not from screenshots.

- **S** Each app keeps its own layout, words and controls. Alder adds no grove chip, git state or selection rail to them.
- **S** The window buttons are minimise, maximise and close, in that order, at the right.
- **L** Window, sidebar, view, text and accent colours are Alder's in light and dark; the interface is in Inter and plain text in JetBrains Mono; the icons are from Alder's icon theme.
- Not acceptance points: the apps' content, System Monitor's graph colours and Text Editor's syntax colours, which the apps choose.

---

## Alder's own apps (after 1.0)

The first images of each of Alder's own apps (see [v3.md](v3.md#images)); points are numbered as under every other image, `DP-<image>-<n>`.

### Editor (`dev.alderlinux.Editor`)

#### `17-editor.png`: A Markdown note with its preview

![Editor: A Markdown note with its preview](mockups/17-editor.png)

- **S** The header holds the sidebar toggle, the tabs, the preview toggle, search and the main menu, in that order; the window buttons are libadwaita's.
- **S** The strip under the header says where the file is (a folder's name, or a grove's chip for anything under `~/Groves/<name>`), the file's language, the caret's line and column, and its save state.
- **S** Everything is saved as you type; a file that is saved shows "Saved", and nothing ever asks. A document that has no file shows a dot on its tab and is kept across a restart.
- **S** The sidebar's Outline lists the headings; the one the caret is in is copper and follows the caret. The preview scrolls with the source.
- **S** Markdown in the source keeps its markup in quiet colours; the words carry the weight.
- **L** Copper appears on the caret, the selection, the current outline row and the preview's marker for the current heading only. Syntax colours are the non-copper accents from `tokens.json`.

#### `17b-editor-code-dark.png`: A Rust file in a grove, dark

![Editor: A Rust file in a grove, dark](mockups/17b-editor-code-dark.png)

- **S** A file under `~/Groves/<name>` shows that grove's chip in the strip and on its tab, and is written straight to the grove's folder.
- **S** The sidebar lists the file's symbols (structs, impls, functions, tests) with their line numbers; the one the caret is in is copper.
- **S** Indent guides and matching brackets are drawn; the guide of the block the caret is in is stronger.
- **S** "Open folder in VS Code" in the strip opens the grove's folder in VS Code, attached to the grove.
- **L** In warm charcoal the same layout holds; syntax colours are the dark values in `tokens.json`.

#### `17c-editor-palette.png`: Quick open

![Editor: Quick open](mockups/17c-editor-palette.png)

- **S** Ctrl+P opens one field over the window. Without a prefix it finds file names in the home folder and in every running grove; `@` finds symbols, `:` a line, `>` commands.
- **S** A grove's files carry its chip. Results are grouped: files in groves, recent, commands. Enter opens, Ctrl+Enter opens beside.
- **S** The matched letters are bold; the selected row is the only copper one.

#### `17d-editor-changed-on-disk.png`: A file changed on disk

![Editor: A file changed on disk](mockups/17d-editor-changed-on-disk.png)

- **S** When a file changes on disk while it has unsaved edits, a banner says what changed, when, and whether the two overlap. Nothing is replaced silently.
- **S** Both sides are shown against the text Editor last loaded: the disk's on the left, the reader's on the right, unchanged stretches folded.
- **S** When nothing overlaps, "Keep both" is the primary action and saves all the changes; "Use the disk's version" is always offered.
- **S** When changes overlap, "Keep both" is not offered; the overlapping lines are marked and the reader picks a side for each.

#### `17e-editor-system-file-dark.png`: Saving a system file, dark

![Editor: Saving a system file, dark](mockups/17e-editor-system-file-dark.png)

- **S** A file that needs administrator rights opens with a banner and a shield on its tab, before the first keystroke.
- **S** Saving shows Editor's own dialog first: the exact change as a diff, how to go back, and that `/etc` survives updates. Only then does the system ask for a password.
- **S** Editor runs no part of itself as root; the write is one privileged helper call.
- **L** The dialog is 452 px wide; its icon and banner use the warning colours, not copper. "Save as administrator" is the primary action.

#### `17f-editor-find-dark.png`: Find and replace, dark

![Editor: Find and replace, dark](mockups/17f-editor-find-dark.png)

- **S** Ctrl+F opens a small panel at the top right of the text: a find field with the count ("3 of 4") and the options (case, regular expression, whole word) inside it, previous and next, close; a replace field with Replace and All.
- **S** Every match is marked in place; the current one is copper with an outline, and the others use the number colour.
- **S** The text does not move or dim while searching; Esc closes the panel and keeps the caret on the current match.

#### `17g-editor-focus.png`: Focus mode

![Editor: Focus mode](mockups/17g-editor-focus.png)

- **S** F11 hides the tabs, sidebar and strip; one column of text, 700 px wide, stays, with the word count and "Esc leaves focus" in a pill at the bottom.
- **S** The paragraph with the caret is at full strength; the rest is faded to 38%.
- **S** Moving the pointer to the top-left corner shows the way out; Esc leaves at any time.

#### `17h-editor-folder.png`: The Folder view of the sidebar

![Editor: The Folder view of the sidebar](mockups/17h-editor-folder.png)

- **S** The sidebar header switches between Outline and Folder. Folder shows the tree of the folder the front file lives in (the project's root, not just its parent), with its name and, in a grove, the grove's chip.
- **S** Files that are open are bold; the one in front is the only copper row; a file with unsaved edits has a dot.
- **S** What `.gitignore` names is dimmed and tagged "ignored", never hidden. A filter field above the tree narrows it by name.
- **S** A click on a file opens it in a tab (or switches to its tab). Nothing in the tree renames, moves or deletes: that is Files'.
- **L** Rows are 28 px high, indented 16 px a level; folders use the open or closed folder icon.

#### `17i-editor-menu.png`: The main menu

![Editor: The main menu](mockups/17i-editor-menu.png)

- **S** The menu lists, in groups: New document, New window, Open, Open folder, Open recent; Save as, Revert to the saved file; Line numbers, Wrap long lines, Preview Markdown, Split view, Focus mode; Preferences, Keyboard shortcuts, About.
- **S** There is no Save entry, since saving is automatic; Save as makes a copy elsewhere.
- **S** Toggles show a check at the right, never a switch; each entry shows its key.
- **L** The menu is 300 px wide, radius 12, and opens under the menu button.

#### `17j-editor-preferences-dark.png`: Preferences, dark

![Editor: Preferences, dark](mockups/17j-editor-preferences-dark.png)

- **S** Preferences has pages Editing, Fonts and colours, Files, Keyboard; the first shows two columns of boxed lists: Text and Colours, Editing and Files.
- **S** Every control changes the open windows at once; there is no Apply or Save.
- **S** "Open files as" names the encoding used when a file is not valid UTF-8; the default asks.
- **L** Toggles use copper only when on; the sample shows the syntax colours of the chosen scheme.

#### `17k-editor-read-only.png`: A read-only file of the system

![Editor: A read-only file of the system](mockups/17k-editor-read-only.png)

- **S** A file under `/usr` opens read-only, with a lock on its tab and a banner saying it is part of Alder and what to do instead.
- **S** Where the file is a unit, config or desktop file that has an override place in `/etc` or `~/.config`, "Make an override in /etc" is the primary action, and creates the override with the original as comments. "Save a copy…" is always offered.
- **S** The caret can move and text can be selected and copied; typing does nothing and shows no error.

#### `17l-editor-large-file.png`: A very large file

![Editor: A very large file](mockups/17l-editor-large-file.png)

- **S** A file over 512 MB opens read-only, read from the disk as needed, with syntax colours, the outline and the preview off. The banner states its size and line count.
- **S** Scrolling, search and "Jump to the end" work on the whole file; a scroll bar shows the place.
- **S** "Edit anyway" asks once, says how much memory it will take, and then edits normally; "Open with…" hands the file to another app.
- **S** Opening never freezes the window: the first screen appears at once.

#### `17m-editor-binary-dark.png`: A binary file, dark

![Editor: A binary file, dark](mockups/17m-editor-binary-dark.png)

- **S** A file that holds NUL bytes or is not text opens as bytes, read-only: offset, sixteen bytes in two groups of eight, and the text beside them.
- **S** Zero bytes are dimmed and long runs of zeros are folded into one line saying how many.
- **S** The banner offers "Open with…" and "Read as text anyway"; no way to edit the bytes is offered.

#### `17n-editor-encoding.png`: A file that is not UTF-8

![Editor: A file that is not UTF-8](mockups/17n-editor-encoding.png)

- **S** A file that is not valid UTF-8 is read in the encoding Editor guessed, and says so in a banner before the first edit.
- **S** The encoding in the strip is a button; it opens a list of candidates, each with the file's second line read that way, so the right one can be seen.
- **S** Saving keeps the file's encoding unless "Save as UTF-8" is switched on. Characters that damage a reading are marked in brick.
- **S** "Looks right" dismisses the banner for this file and remembers the choice.

#### `17o-editor-split-dark.png`: Split view, dark

![Editor: Split view, dark](mockups/17o-editor-split-dark.png)

- **S** Split view shows two files side by side in one window; each pane has its own header with the file's name, caret position and a close button.
- **S** The pane with focus has a copper line under its header; the other is slightly dimmed.
- **S** Each file keeps its own tab; the strip describes the pane with focus. A file can be open in both panes and stays in step.

#### `17p-editor-save-failed.png`: A save that failed

![Editor: A save that failed](mockups/17p-editor-save-failed.png)

- **S** When a save fails, the tab shows a warning icon, a banner says why in plain words, and the strip says "Not saved" in brick.
- **S** The banner says that nothing is lost: the text stays in Editor and is kept across a restart. Editor tries again when the place comes back.
- **S** "Save a copy in Documents" is the primary action; "Save as…" is always offered. A save that succeeds clears the banner and the warning without a message.

**Decided (owner, 12 December 2026; images from #393, PR #430, accepted as drawn):**

- "Make an override in /etc" is the primary action on a read-only `/usr` file.
- A file over 512 MB opens read-only; "Edit anyway" asks once.
- A file keeps its own encoding by default; saving as UTF-8 is a choice.
- Overlapping changes on disk and in Editor are resolved per line. There is no "Keep both".
- The editor's change colours reference `ok`, `warn` and `danger`, and `color.syntax.background` is a token (tokens 3.2, PR #424).

**Depends on:** GtkSourceView 5 for text and syntax; `GtkSourceFileLoader` for encodings; a polkit helper for administrator saves; Groves' folders for grove chips.

### Monitor (`dev.alderlinux.Monitor`), after 1.0

![Monitor: overview](mockups/14-monitor-overview.png)

Alder's own system monitor, a GTK 4 and libadwaita app. Points are `DP-<image>-<n>` as in [parity.md](parity.md): `DP-14-1`,
`DP-14B-1`, and so on. Every image is also checked against the points that hold everywhere. These images are drawn
for 1.0 and after; none is owed to a milestone yet, and they are given here so the app's issues can copy them.
Numbers in the images are example data for one story: a 12-core laptop with 32 GB, a build in the `rust` grove.

**Points that hold on every page of Monitor** (`DP-MON-1` to `-5`):

- **S** The sidebar lists Overview, Apps & groves, then under "Performance" Processor, Memory, Graphics,
  Storage, Network and Power, then Startup apps. The current page is the only copper row. Each Performance row
  shows its live figure on the right; Apps & groves and Startup apps show a count.
- **S** A performance page has the same order: the headline (a sentence that says what is happening, with the
  range switch at its right), the large chart, a strip of five figures, then the lists. The range switch is
  1 min, 1 hour, 1 day; it is on every Performance page and keeps its value when the page changes.
- **S** Charts take their colour from the resource (`chart-processor`, `chart-memory`, `chart-graphics`,
  `chart-storage`, `chart-network`), never copper. A dashed line is the second series of a chart.
- **S** A grove is listed like an app, with its chip, and its processes are the real ones read from its cgroup.
- **L** Cards are radius 12, the window 14, controls 9; figures use tabular numerals; the window's content
  never touches the window's edge by less than 32 px.

#### `14-monitor-overview.png` and `14b-monitor-overview-dark.png`: Overview (`DP-14-1` to `-5`)

- **S** One headline says what is happening; when nothing is working hard it says "Everything's running
  smoothly" and nothing else is raised.
- **S** Four tiles: Processor, Memory, Graphics, Network. Each has its figure, one line of detail and a chart of the
  last minute; Memory has a stacked bar of Apps, Groves and System instead. Use `ink-2` for the resource name and the accompanying temperature, capacity or connection.
- **S** "Using the most" lists six apps and groves by use, with processor and memory beside bars; "Groves" shows
  each running grove against its limits, and "Open Groves" opens Groves.
- **S** "This laptop" lists storage, temperature and battery on three rows.
- **L** The headline mark is moss when calm and the processor colour when busy; it is never copper.

#### `14c-monitor-apps.png`: Apps & groves

- **S** One tree table of apps and groves, sorted by processor, with columns Processor, Memory, Disk, Network.
- **S** A group opens in place into its processes, on a sunken band indented under the parent. A grove's footer
  says how many processes are in its cgroup and offers Open in Groves and Stop grove.
- **S** Hovering a row shows End and a menu button on it; no row shows them otherwise.
- **S** The footer counts apps, running and stopped groves and processes, and says "Updated every second".
- **S** The search field and the By app / All processes switch are in the header.

#### `14d-monitor-processor.png`: Processor

- **S** The minute is stacked by who used it: the grove (with its chip), Apps, System; each has its share in the
  legend.
- **S** Five figures: in use, speed, temperature, processes with threads, uptime.
- **S** Twelve cores, six to a row, each with its own chart; the cores a grove is limited to are marked with
  the grove's mark, and the line below says which.

#### `14e-monitor-end-dark.png`: ending an app

- **S** End asks the app to close, as its window's close would, and the row says "Ending" with how long ago.
- **S** Only if the app is still running after ten seconds does Monitor offer Force quit, in an alert that says
  what that costs (how many processes stop, that unsaved work is lost). Keep waiting is the first button.
- **S** Force quit is the only red button in Monitor.

#### `14f-monitor-memory.png`: Memory

- **S** The minute is stacked in three layers: Apps, Groves, System, with the 32 GB and 16 GB lines labelled.
- **S** Five figures: In use, Available, Cache ("can be freed"), Compressed swap, Pressure ("None" until the
  kernel reports some).
- **S** "Using the most" lists the biggest users with memory beside a bar; "Groves against their limits" shows
  each grove's use against its limit, or "no limit", with one sentence on what the limit does.
- **L** Layers are one hue at three opacities (1, .6, .3 of the chart's colour).

#### `14g-monitor-graphics-dark.png`: Graphics

- **S** One chart of graphics use with a dashed line for video memory; five figures: in use, memory, speed,
  temperature, driver.
- **S** "Using the graphics" lists the shell and KWin, then apps, each with a percentage and memory.
- **S** On a GPU that shares system memory, a note says so and says that Memory counts it as in use.
- **S** On a computer with no readable GPU the page is not in the sidebar.

#### `14h-monitor-storage.png`: Storage

- **S** One chart of writing (solid) and reading (dashed) in MB/s.
- **S** "Drives" lists every mounted drive with its model, size, health and a bar split into Apps, Groves, Your
  files, System and free, with a key below; free space is the figure on the right.
- **S** "Writing the most" lists the processes that write, with their grove's chip where they run in one.
- **S** A removable drive says it is mounted and where, and that it is ejected from Files; Monitor never
  ejects or formats.

#### `14i-monitor-network.png`: Network

- **S** One chart of down (solid) and up (dashed); five figures: connection, signal, link speed, address, today.
- **S** "Using the network" lists apps and groves with down and up columns.
- **S** With several connections the connection figure becomes a menu; the chart follows the one chosen.

#### `14j-monitor-power-dark.png`: Power

- **S** The chart is the draw in watts. Five figures: Battery, Time left, Health, Charge limit, Power mode.
- **S** "Using the most power" lists estimates and says that they are estimates.
- **S** The note under it offers a different power mode and states what it costs; it never changes the mode
  without a click.
- **S** On a computer with no battery the page is "Power" with the draw only, and the battery figures are gone.

#### `14k-monitor-startup.png`: Startup apps

- **S** Two groups: Apps and Groves. Each row has its name, one line saying what it does, its impact (None,
  Low, Medium, High) and a switch. High is the only impact written in the warning colour.
- **S** The switch changes what starts at the next sign-in; nothing is stopped or uninstalled.
- **S** The note says the shell and KWin always start and are not listed, and states the sign-in time with and
  without the heaviest items.
- **S** A grove's row says so in its chip and "Set in Groves" opens Groves.

#### `14l-monitor-search.png`: search results

- **S** Typing in the header search replaces the table with results in two groups: "Apps and groves", then
  "Processes", each with its count; the match is marked in every name.
- **S** The field has the copper ring while it has focus; Escape clears it and returns the table.
- **S** The footer counts the matches. A grove row opens to its page in Apps & groves.
- **S** Search matches names, commands and the folders a process started in; it does not search files.

#### `14m-monitor-all-processes.png`: All processes

- **S** A flat list: Name, PID, Owner, Processor, Memory, Disk, by processor, with the arrow on the sorted column.
- **S** A process in a grove carries the grove's chip; one outside has none.
- **S** The selected row is the only copper row and offers End; a root-owned process offers it only after asking
  for authorisation.
- **S** The footer says how many processes and threads there are.

#### `14n-monitor-processor-hour.png`: the hour range

- **S** The chart shows the last hour with the times along the bottom; the stacked layers are the same as the
  minute's.
- **S** The five figures change to ones that mean something over an hour: in use now, average, peak with its
  time, busiest, longest above 90%.
- **S** Per-core charts exist only on the minute range, and a note says so.

#### `14o-monitor-memory-day-dark.png`: the day range

- **S** The chart covers 24 hours. A time the computer was asleep is a hatched band labelled "Asleep", not a
  drop to zero, and the figures count it separately.
- **S** History is kept for 7 days, on this computer only, and the page says so and offers Clear history.
- **L** The hatch uses `hairline-strong`; the label sits on a raised pill.

#### `14p-monitor-loading.png`: loading

- **S** Before the first reading the page shows the shape of the page in `fill-2` blocks: no spinner, no
  invented number, the sidebar rows with no figures.
- **S** The headline says "Reading this computer…" and the page fills in within a second; a page that takes
  longer than five seconds becomes the failed state.
- **S** Blocks do not move.

#### `14q-monitor-groves-down.png`: Groves not running

- **S** One red band at the top of the page says that Groves is not running, what Monitor cannot know as a
  result, and offers Open Groves.
- **S** The processes of its containers are still counted, in one row named "Other" with a "Not named" pill; its
  limits are not shown. Every app is listed as usual.
- **S** The sidebar and the footer stop saying how many groves are running.
- **S** The band disappears by itself when Groves returns; nothing else changes.

#### `14r-monitor-no-results-dark.png`: no results

- **S** A search with no match shows one centred message that names the text searched, says what Monitor
  searches and what it does not, and offers Clear the search and Search files in Files.
- **S** The footer says "0 matches".

**Decided (owner, 12 December 2026; images from #359, PR #432, accepted as drawn):**

- Monitor keeps 7 days of local history, and the header has Clear history.
- When Groves is down, container processes show as one "Other" row and a red band (`14q`).
- Power suggests a mode and never switches without a click.
- Ending a process that runs as root asks for authorisation.
- Graphics and Power are drawn dark only, for the showcase; the app has both appearances.

Files points are named `DP-FILES-<image>-<n>` (for example `DP-FILES-15G-2`), counted as in [parity.md](parity.md).

### Files (`dev.alderlinux.Files`)

Images `15` to `15u` in [`mockups/`](mockups). Light is the hero; the dark ones are in warm charcoal. Points that hold on every Files image: the sidebar is Home, Recents, Starred, Projects, Downloads, Pictures; Groves; Devices; Network; Trash at the foot. The header has back and forward, the path bar, search, grid and list, the details pane and the menu. Copper marks the selection, the drop target and the primary action only. A grove's files carry its chip.

#### `15-files-home.png`: Home

- **S** Home opens on "Continue", four cards for the files touched last, wherever they are, each with where and when.
- **S** "In Home" is a grid, folders first, sorted by name; the sort and its direction are in the section header.
- **S** The Groves folder is drawn in the teal grove tint; a git checkout is marked in the grid as a repository count.
- **S** A starred folder carries a small star at its corner.
- **L** The selected tile has a copper-soft ground and a copper name pill; hover is `fill-1`.

#### `15b-files-project-list.png`: a project

- **S** A folder that is a git checkout shows a project row above its files: branch, commits ahead, the changed and new counts, the last commit's age.
- **S** The row offers Open in Terminal, Open in VS Code and a split button for each running grove. Nothing else is offered there. When space is tight, use **Terminal** and **VS Code** with the full names in tooltips and accessibility labels. If the group still does not fit, move it below the summary. Keep both halves of the split button, including the chevron and their focus rings, inside the row. The design does not establish which destinations are available for a host folder ([#928](https://github.com/alderlinux/alder/issues/928)).
- **S** Each file has a git badge: M changed (ochre), A or U new (moss), D deleted (clay); a folder with changes inside shows a dot.
- **S** A path ignored by git is greyed and says why. Tabs share the width; the current one has a close button.
- **S** The details pane previews the file, names it, offers Open in the default app, star, share and more, and states the git change with its diff.
- **L** The list rows are 40 px high and sit on one raised card; the pane is on `paper-side`.

#### `15c-files-grove-dark.png`: a grove's home

- **S** A grove's home is `~/Groves/<name>`. Above its files is a band with the grove's monogram, its state, what the folder is inside the grove, and Open in Terminal, Open in VS Code and Groves.
- **S** A folder shared in from the host carries a link emblem. Hidden files are counted in the section header, not shown.
- **S** A folder's menu opens it in the grove's terminal or editor, or on the host, in a separate "In the rust grove" group, with the keys.
- **S** Move to Trash is the last item, in the danger colour.
- **L** The grove's folder and monogram use that grove's colour from the tokens; never copper.

#### `15d-files-copy-conflict.png`: copying with a conflict

- **S** Progress is in the header's ring and in the taskbar icon, and the ring's popover lists each operation with Pause and Cancel.
- **S** A conflict never stops the copy: identical files are skipped by their content and counted; only the file that differs asks, with both versions side by side.
- **S** The choices are Skip, Replace and Keep both; Keep both is the primary action. "Do the same for the rest" is a checkbox.
- **S** The footer counts copied files and the ones waiting for the user. Files still to arrive are ghost tiles with their own progress.
- **S** A finished operation stays in the popover with Undo.

#### `15e-files-search.png`: search

- **S** Typing in a folder searches it and everything under it, by name and inside files, as you type; the scope chip says where and can be removed.
- **S** Results are grouped under Names and Inside files; a match is highlighted and a file's line is quoted.
- **S** A grove's result carries its chip and its path inside the grove. The pane previews the selected result.
- **S** "Search everywhere", or in a named grove, is offered at the end of the list.

#### `15f-files-palette-dark.png`: the command palette

- **S** Ctrl+K opens a field with every action by name; typing narrows the list and marks the match.
- **S** Open in lists the terminal and editor on this computer, then each grove's terminal and editor; a stopped grove says it will start first.
- **S** The footer shows the keys: choose, run, Tab for more on a grove, Esc.

#### `15g-files-properties.png`: Properties and permissions

- **S** Properties is a dialog over the window, titled with the file's name. It states the type and size (in bytes too), then where, modified, created, last opened and the app it opens with, which can be changed there.
- **S** Permissions are three rows in words: Owner (you), Group, Everyone else, each Read and write, Read only or No access. Never octal.
- **S** "Allow running as a program" is a switch, off for documents.
- **S** A note says a grove sees the same owner and permissions and can never have more access than the file has here.
- **S** The only copper control is the Close button.

#### `15h-files-rename.png`: batch rename

- **S** Rename with two or more files selected opens a dialog with three modes: Number, Replace text, Date. The name field holds the typed text and a Number token.
- **S** Start at, Digits and the order are set beside it. Every old and new name is previewed live; extensions are kept.
- **S** A name that is already taken is marked in the preview, and the Rename button is disabled with a sentence saying how to fix it. Nothing changes until Rename is pressed.
- **S** One Undo in the header ring restores every name.

#### `15i-files-drag.png`: drag and drop

- **S** While files are dragged, a folder that can take them gets a copper ring and its name in a copper pill; folders that cannot (read only) fade and show a lock.
- **S** The pointer carries a stack of up to three thumbnails with a count and a label that says what will happen: Move to X, or Copy to X when Ctrl is held, with that hint under it.
- **S** The files being dragged stay in place, softened, until the drop. Dragging onto a sidebar place or a tab behaves the same.
- **L** The drop ring is 2 px `accent`, the tile ground `accent-soft`.

#### `15j-files-archive.png`: an archive

- **S** An archive opens like a folder, read only, with the archive's name in the path bar and a band that says it is read only and how many files it holds, packed and extracted.
- **S** The band has Extract to… and Extract here; Extract here is primary. The footer says how much space extraction needs and how much is free.
- **S** A file that needs a password shows a lock and says so before it is opened. Opening a file extracts it to a temporary folder; changes are not written back.

#### `15k-files-trash-dark.png`: Trash

- **S** The Trash lists each item with where it was deleted from, when and its size. A band states the count, the total size and the 30-day rule, with Empty Trash….
- **S** Selecting items replaces the footer's text with what Restore will do, and offers Restore (primary) and Delete permanently….
- **S** A grove's Trash items are listed here with the grove's chip. An item with a few days left says so.
- **S** Restoring to a folder that no longer exists asks where to put the item.
- **S** Empty Trash and Delete permanently both ask before they act.

#### `15l-files-recents.png`: Recents

- **S** Recents lists files opened in the last 30 days, grouped Today, Yesterday, Earlier this week, with where each lives and when it was opened. It is a list, newest first.
- **S** A grove's file carries the grove's chip. A file that has moved or been deleted is greyed and says "Moved or deleted"; one opened as administrator says so.
- **S** Any type and Any place filter the list. Clear history… is in the header row; groves marked private are not recorded.

#### `15m-files-starred-dark.png`: Starred

- **S** Starred shows what you starred, folders, files and groves, wherever they are, with a star on each.
- **S** A starred item that cannot be reached stays, in its own group "Not available now", dimmed, with the reason: the device is unplugged, or it was moved or deleted.
- **S** The star can be removed from any item, reachable or not.

#### `15n-files-network.png`: network servers

- **S** Network groups Connected, Found on this network and Bookmarks. A connected server is marked in moss; one that is not reachable is dimmed and says so.
- **S** Connect to server (Ctrl+L) is a dialog: an address field, the five accepted schemes, recent servers, and a switch to remember the server. The password stays in the keyring.
- **S** Connect is the one copper button.

#### `15o-files-network-failed-dark.png`: a server that does not answer

- **S** A first connection that fails ends within 20 seconds: no spinner remains. The page names the server, what was tried, the likely causes and the network you are on.
- **S** Three actions: Edit address…, Disconnect, Try again (primary). The sidebar row and the status line carry the same warning.
- **S** A wrong password asks again for credentials instead; it is not shown as an unreachable server.

#### `15p-files-network-lost.png`: a lost connection

- **S** When a connection drops while a folder is open, the listing stays, dimmed, as it was; a warn band says the connection was lost, as of when, and that nothing was lost.
- **S** Disconnect and Reconnect (primary) are in the band. A copy to that server pauses and resumes on reconnect; the ring in the header carries the attention dot.

#### `15q-files-empty.png`: an empty folder

- **S** An empty folder says so, explains drag and paste, and offers New folder and New document.
- **S** When a removable device holds files that are not in this folder's place, one line offers to copy them here, once.

#### `15r-files-phone-locked.png`: a phone that is locked

- **S** A phone appears under Devices when it is plugged in. While it is locked or not set to transfer files, its page says so, gives three steps and waits; the sidebar row shows a spinner.
- **S** Files opens the phone's storage by itself when the phone allows it, without a click.

#### `15s-files-phone-dark.png`: a phone's photos

- **S** The phone's storage is browsed like a folder. A band says it shares files by copying and that nothing changed here is written back.
- **S** A selection offers Copy to Pictures (primary) and Delete from phone…, which asks. The footer counts the selection and its size.

#### `15t-files-narrow.png`: the narrow layout

- **S** Under 640 px the window shows one page at a time. The folder page's header has the sidebar button at the left; the button shows the places page at full width.
- **S** The folder is a list with two lines to a row, whatever the view setting; the footer keeps its count and one action.
- **S** Nothing is hidden for good: every place and action in the wide layout is reachable from the narrow one.

#### `15u-files-open-with-dark.png`: Open with

- **S** Open with… lists apps that handle the type: the default is marked, then the others on this computer, then, under "In a grove", the same apps attached to a running grove.
- **S** A search field filters the list; Other application… opens the full list.
- **S** "Always use this app for <type>" is a switch beside Open; off by default.

#### Sharing a folder: `15v` to `15z`

Drawn in #583 for the file-sharing service the image ships. Pictures is the example folder; Test laptop is `test-laptop`. Copper is the sheet's one primary action; moss says a folder is shared.

#### `15v-files-share-menu.png`: the Share entry

- **S** A folder's menu has Share… with Properties, between Rename… and Move to Trash, which stays last and in the danger colour. Share is a row in Properties too.

#### `15w-files-share-sheet.png`: the Share sheet

- **S** Share… opens a sheet over the window titled with the folder's name: the share name (the folder's name by default), who can open it, and the address.
- **S** Who can open it is "Anyone on this network", with two choices in words, "Can view" (selected) and "Can view and change". A line says what that means: anyone on the network can open these files without a password.
- **S** The address is shown in both forms, with Copy for each: `smb://<computer>/<name>` for Mac and Linux, `\\<computer>\<name>` for Windows; before sharing it is dimmed.
- **S** Share is the one copper button; Cancel is beside it.

#### `15x-files-shared-dark.png`: a folder that is shared

- **S** The sheet in its other state is titled "<name> is shared", carries a "Shared" pill, the access choice, the address, Stop sharing (danger text) and Done (copper).
- **S** A shared folder carries a small moss mark on its tile, "shared" in its caption, and the same mark on its sidebar row.
- **L** The mark and the pill use the `ok` role; never copper.

#### `15y-files-shared-by-you.png`: Network, Shared by you

- **S** Network gains a first group, "Shared by you": each shared folder with its address and access in words, and Stop sharing on its row; the header counts them. The groups below are as in `15n`.

#### `15z-files-share-problems.png`: what goes wrong, and the empty list

- **S** A folder other people cannot read: the sheet says so, names the permission in words ("Everyone else has No access; sharing needs Read only", never octal) and offers Allow read only. Nothing is shared until it is allowed.
- **S** A folder inside a grove: the sheet says shared folders belong to the computer and what to do instead; it offers only Close.
- **S** Sharing did not start: says nothing was shared and offers Try again.
- **S** The name is taken: the field is marked, the sentence asks for a different name, and Share waits.
- **S** Network with nothing shared says what sharing is and how to start, and offers nothing else.

#### Compress and Extract: `18` to `18h`

Drawn in #452, the series continuing Files after `15z` (the single letters ran out). The two flows use Files' own pieces: the menu, the dialog sheet (`15g`), the header ring and its popover and the conflict block of `15d`. Points are `DP-FILES-18-<n>`, `DP-FILES-18B-<n>` and so on. Formats are zip, tar.zst and tar.gz; encrypting an archive is out of scope.

#### `18-files-compress-menu.png`: the selection's menu

- **S** With files selected, the context menu has "Compress…" beside Properties, above Move to Trash; the status line counts the selection.
- **S** Nothing else changes: the originals stay where they are.
- **S** The menu names what Delete will do to the selection ("Move 3 items to Trash").

#### `18b-files-compress-dialog.png`: the Compress dialog

- **S** The dialog is titled "Compress 3 items" and says what is in it, by name, with the total size.
- **S** The name is one field with the extension shown, not typed, so it always matches the format.
- **S** The format is a choice of three in words: zip (opens everywhere), tar.zst (smaller, Linux and recent Macs) and tar.gz (the long-standing choice). zip is chosen by default.
- **S** A line says the file is made next to the originals; the footer says archives are not encrypted. Compress is the one copper button.

#### `18c-files-compress-progress-dark.png`: progress, then done

- **S** Compressing shows in the header's ring and its popover, as a copy does: the name, how far, a bar and Cancel.
- **S** The finished one names the new file and where it is, with Show in folder, and uses the done tone.
- **L** The popover in warm charcoal.

#### `18d-files-extract-menu.png`: an archive's menu

- **S** An archive's menu has Extract here and Extract to… above Copy, the same two choices as the band of `15j`.
- **S** Compress… stays available, so an archive can be wrapped again.

#### `18e-files-extract-progress.png`: progress, then done

- **S** Extracting shows the archive's name, where it is going (a folder named for the archive), how much of the size is done and Cancel.
- **S** The finished one says how many files and folders came out and their size, with Show in folder.
- **S** Extract here makes a folder named for the archive, never scattering files in the folder it is in.

#### `18f-files-extract-conflict-dark.png`: a file that already exists

- **S** It is the conflict of `15d`: extracting goes on with the others while it asks; identical files are skipped, byte for byte, and only a different one is shown, side by side.
- **S** Skip, Replace and Keep both are the choices; Keep both is the one copper button. A box applies the answer to the rest of this extract.
- **L** The popover in warm charcoal.

#### `18g-files-extract-password.png`: an archive that needs a password

- **S** It says which archive needs a password and how many files are locked; the files that are not can be extracted without it.
- **S** A wrong password is said in words beside the field, which stays; Extract is the one copper button and "Extract without it" is beside it.
- **S** Cancel leaves nothing behind.

#### `18h-files-extract-damaged-dark.png`: an archive that is damaged

- **S** It keeps what it could extract and says how many files came out of how many, and where they are.
- **S** The files that could not be read are counted, with a sentence on what to do (download it again, or ask for a new copy).
- **L** Show the files opens the folder; Close is the one copper button.

#### Connect to server: the trust questions, `20` to `20f`

Drawn in #851, over the Network page the Connect dialog (`15n`) was opened from. Light is `20` to `20c`; the same three questions in warm charcoal are `20d` to `20f`. **Owner approval of these images is pending.** The questions come before any password and before a listing. The words state the choice and never justify it.

#### `20-files-trust-new-host.png`: a computer Files has not met

- **S** The dialog names the computer and where it is (name, address, port) and the kind of key, and gives the key's SHA256 fingerprint as text that can be selected, with a Copy button.
- **S** There are three answers: Cancel, Always trust and Connect; Connect is the one copper button. A line says what each of the two that proceed does: Connect trusts for this visit only, Always trust remembers the key and says if it ever changes.
- **S** Nothing is sent to the computer, and no password is asked, until an answer is chosen.

#### `20b-files-trust-key-changed.png`: the key has changed

- **S** The first line says plainly that the key has changed. A band gives the usual harmless cause (the computer was reinstalled or its keys renewed) and the other one (a different computer is answering), and says to cancel and ask if the change was not expected.
- **S** The fingerprint Files remembers, with the date it was first seen, and the one the computer shows now are both shown, apart, each selectable; the new one can be copied.
- **S** The warning is the warn colour on the icon and the band, not red, and there is no alarm wording.
- **S** No button is the default and none is copper. Cancel stands apart from the two that proceed, Connect once and Replace the saved key.

#### `20c-files-trust-certificate.png`: a certificate that is not trusted

- **S** The dialog says who the server claims to be, who signed its certificate (or that it signed its own), until when it is valid and its address and port.
- **S** The first line says Files cannot check the server and the sentence under it says why: nobody this computer trusts signed the certificate.
- **S** The SHA256 fingerprint is shown as selectable text with a Copy button.
- **S** The answers and what they do are those of `20`: Cancel, Always trust, Connect (copper).

#### `20d-files-trust-new-host-dark.png`, `20e-files-trust-key-changed-dark.png`, `20f-files-trust-certificate-dark.png`

Each is the same question as its light image, in warm charcoal.

- **S** The content and the answers are those of `20`, `20b` and `20c` respectively, with no copper button in `20e`.
- **S** The fingerprints stay in the mono face, selectable, on a raised ground.
- **L** The warn band of `20e` and the lock of `20f` keep their contrast; copper marks only Connect in `20d` and `20f`.

**Decided (owner, 12 December 2026; images from #409, PR #434, accepted as drawn):**

- A phone's storage opens by itself once unlocked. MTP is copy-only: nothing is written back.
- Trash removes items after 30 days. A grove's Trash is listed in the one Trash, with the grove's chip.
- Permissions are shown in words, with "Everyone else", never octal.
- Recents keeps 30 days and has Clear history; private groves are excluded.
- The narrow layout starts at 640 px: below it the list replaces the grid.
- Open with lists the apps in a grove as their own group.
- Compress and extract are wanted, for convenience: the design is #452, the work #453.

---

## The earlier milestone images

An earlier set, drawn for the plan this one replaced, is superseded by the images here. Three things carried
over unchanged: the A/B/A update test, the wording of System Updates and Welcome, and the installer's steps.
