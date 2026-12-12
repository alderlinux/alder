# Milestones in pictures

What Alder looks like at each milestone, on the decided stack: a Fedora bootc image, KWin as the compositor
without Plasma's shell, Alder's shell written in Rust with GTK 4, GNOME apps, and Alder's own apps in GTK 4 with
libadwaita. The design language is [v3](v3.md).

**The images are the contract.** A milestone is done when the running system matches its images at the points
listed under each one. The points are written so that two people looking at the same screen agree on whether
each one holds.

This replaces an earlier milestone set, drawn for a different base and shell, which is not in this repository.

## How to read and check them

- Every image is 1728 × 1080 logical pixels, rendered at 2×. The story is one computer, `alder`, belonging to
  Rowan, on Thursday 10 December 2026 at 08:14.
- **Phase 0 is drawn as it will really look**, which is rough: stock KDE Plasma, then a black screen with a
  plain bar. Nothing in those three images is Alder's design, and nothing in them should be polished to match
  it. They exist so nobody expects more from Phase 0 than it delivers.
- Points marked **S** are structure: what is on screen, where, in what order, and what it does. They must hold
  exactly.
- Points marked **L** are look: colours, radii, type, spacing. They must match [`tokens.json`](tokens.json),
  and a difference is a bug in the theme, not in the milestone, unless the point says otherwise.
- Software that is not Alder's (Chrome, VS Code, Ghostty's terminal area, Konsole, Dolphin, KDE System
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
| Apps | Dolphin, Konsole, then GNOME apps | GNOME apps, Ghostty, VS Code, Chrome | The same, plus Welcome | The same |
| Groves | None | 0.1: a list, open terminal, open VS Code | All of [groves.md](groves.md) | The same |
| Light and dark | Whatever each toolkit does | Light | Light, and dark in four palettes | Adds high contrast |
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
| Lock screen and login | KWin's locker and Plasma Login Manager (Fedora 45's KDE login manager; not SDDM), both themed in QML | Phase 0 gate. Not drawn | The stock screens with Alder's wallpaper |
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

**Gates not drawn:** the lock screen and login screen themed, a first KWin effect, and the text lab's
photographs of real screens. They are checked on the reference laptop and recorded with photographs.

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
field with results; toasts; a quick settings panel with four controls; the wallpaper; GNOME apps, Ghostty, VS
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
- **L** Files is GNOME Files with libadwaita's own header bar and window buttons, in Alder's colours.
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

Groves ships first, on Flathub, for any distribution. In 0.1 it is a list.

**Decided after this image was drawn (owner, 10 December 2026): Groves 0.1 ships the cards of the full
design ([`08-groves.png`](mockups/08-groves.png)), not this list.** The seven points below still apply, read
on cards: a row is a card, and delete is in the card's More menu and still asks first. Open VS Code is best
effort in 0.1: it works where VS Code and its Dev Containers extension are on the host, and the app says why
where it cannot. Of the "Not yet" line, only export and the grove chip in the shell still hold.

- **S** The window lists every grove with its monogram, name, distribution and state in a word.
- **S** Each row has Open terminal and Open VS Code, in that order, and a delete button that asks first.
- **S** Open terminal opens Ghostty inside that grove; the tab title begins with the grove's name. A stopped
  grove is started first, and its row then reads Running.
- **S** New grove creates one from a short list of distributions and a name.
- **S** A box that was made with Distrobox appears in the list and can be opened the same way.
- **S** The state changes when the container is started or stopped from a terminal, without a refresh button.
- **S** In the terminal, `/etc/os-release` is the grove's distribution and `~/Projects` is the same folder as
  on the host.
- Not yet: cards, statistics, updates, export, the detail view, the grove chip in the shell.

**Depends on:** Podman's REST socket and its event stream; Ghostty accepting a command to run.

---

## M2: MVP

The whole of v3. The images are the v3 set, which [v3.md](v3.md) describes element by element; the points here
are the ones that decide whether the milestone is met.

**In it:** everything in M1 in its full form, and: live pictures in previews; the grid button and the
full-screen app grid; the notification centre and calendar; the overview; the full quick settings panel with
media; dark, in four palettes; Alder's Settings with Appearance and System Updates; Welcome; Groves in full,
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
| [`10-desk-dark.png`](mockups/10-desk-dark.png), [`10b-quick-settings-dark.png`](mockups/10b-quick-settings-dark.png), [`09-dark-options.png`](mockups/09-dark-options.png) | Dark: the default palette on the desk, and all four side by side |
| [`13-settings-appearance.png`](mockups/13-settings-appearance.png), [`13b-settings-appearance-dark.png`](mockups/13b-settings-appearance-dark.png) | Choosing the style, the dark palette and the accent |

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
- **S** Choosing a dark palette in Settings changes every dark surface at once, without signing out.
- **L** The four dark palettes are exactly `color.dark` in `tokens.json`; warm charcoal is the default.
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
- **S** "Your apps" shows Ghostty, VS Code and Chrome with their real state: ready, or installing with a
  measured progress bar and size.
- **S** "Start here" has four rows: the launcher, the first grove, more apps, and appearance. Each opens the
  thing it names.
- **S** The switch decides whether Welcome opens at the next sign-in. Done closes it.
- **L** The left panel is the dusk wallpaper with the brand serif. This is one of the few places the serif
  appears.

**Depends on:** Flatpak's installation progress for the three apps.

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
- **S** The appearance step offers Light, Dark and Follow the sun, each with a small picture of the desk; the
  four dark palettes; and the accent. A choice applies to the panel at once.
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

**Depends on:** GtkSourceView 5 for text and syntax; `GtkSourceFileLoader` for encodings; a polkit helper for administrator saves; Groves' folders for grove chips.

---

## The earlier milestone images

An earlier set, drawn for the plan this one replaced, is superseded by the images here. Three things carried
over unchanged: the A/B/A update test, the wording of System Updates and Welcome, and the installer's steps.
