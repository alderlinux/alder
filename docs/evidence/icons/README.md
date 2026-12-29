# Icon theme evidence

## The symbolic set (#1301)

[`symbolic-set.png`](symbolic-set.png): the Icons row of [`01-design-language`](../../../design/mockups/01-design-language.png) above every icon of [`design/icons.toml`](../../../design/icons.toml) as GTK 4.24 draws it from `image/rootfs/usr/share/icons/Alder`, light and warm charcoal. Each of the 159 names (158 icons and one alias) resolved to a file of Alder's theme, not to an inherited one. The fifteen glyphs of the mockup's row are all in the set.

[`files-home-before-after.png`](files-home-before-after.png): Files' `home` fixture from the old `crates/alder-ui/icons` copy and from the image's theme. The glyphs are pixel for pixel the same, in these and in the gallery's captures. The only pixels that differ are folders: a development run now takes them from Alder's theme, as the image does.

Run in the Fedora build container under headless sway. Not run: the images were not looked at in the built OS or a VM session.

## File types (#1307)

Files draws a file from its name alone: a paper page with a tinted glyph and an extension tag in the grid, a tinted Lucide tile in lists and in Trash. Mockup left, GTK capture right: [`files-home-vs-15.png`](files-home-vs-15.png), [`files-list-vs-15b.png`](files-list-vs-15b.png).

One file of each family (`--fixture kinds` and `kinds-list`): grid [light](files-kinds-light.png) and [dark](files-kinds-dark.png), list [light](files-kinds-list-light.png) and [dark](files-kinds-list-dark.png).

Differences from the mockups. There are no thumbnails (#403, #1164), so pictures, PDFs, text, spreadsheets and video show the page with a glyph. In dark, tints are the lighter ones and tags have dark text, for contrast. Sound and video tints are provisional; no mockup draws them. `15l` (Recents) is not built, so it is compared only through the list tiles.

## Packaging (#1310)

`image/check-icons.sh` on the built image. The two inherited packages, and hicolor, as `rpm` reports them on 22 December 2026 (Fedora 45); nothing of theirs is copied into Alder's theme:

| Package | Version | Licence |
|---|---|---|
| `adwaita-icon-theme` | 51.0 | `LGPL-3.0-only OR CC-BY-SA-3.0` |
| `breeze-icon-theme` | 6.33.0 | `LGPL-2.1-or-later AND LGPL-3.0-or-later AND CC-BY-SA-4.0` |
| `hicolor-icon-theme` | 0.18 | `GPL-2.0-or-later` |

The symbolic files carry a `#222222` stroke under the `gpa` attributes: librsvg drew nothing without it (0 opaque pixels for `folder-symbolic` and `printer-symbolic`), which mattered once Alder became the default and other apps could ask for those names. GTK 4.24 still recolours them; GTK 3 draws them filled.

In the dev VM switched (`bootc switch`) to the image built from the branch, default settings: [Files](packaging-files.png), [Calendar, a libadwaita Flatpak](packaging-calendar-flatpak.png), [System Settings](packaging-system-settings.png) with the Settings tile in the taskbar ([`03`](../../../design/mockups/03-taskbar.png)) and the [KDE file dialog](packaging-kde-file-dialog.png). No missing-image glyph in them. The portal's own windows carry KDE's logo as their icon.

## Quick settings and the status group (#1305)

Mockup on the left, capture on the right: [`1305-panel-light.png`](1305-panel-light.png) (`05`), [`1305-panel-dark.png`](1305-panel-dark.png) (`10b`) and, top left pair, [`1305-status-group.png`](1305-status-group.png) (`03`). That last sheet also shows the group dark with the same readings, and light with the container's own readings (wired, muted). [`1305-mains-and-edit.png`](1305-mains-and-edit.png): tiles off with the footer on mains, and the edit view, light and dark.

Captured with `cargo xtask shot --layer` under headless sway in the build container. The panel pairs and the mains and edit shots use the `fixture` feature or the container's own (absent) hardware. The status group with the mockup's readings came from a temporary patch of the bar that is not committed. Not run: a VM session or real Wi-Fi, Bluetooth or battery.

Still different from the mockup, and outside this change: every tile has a settings arrow (the mockup draws three), the play/pause button has no round fill, the media card sits inside the panel without cover art. The status shots predate #1303's glyph sizes and grid button.

## Quick settings layout (#1394)

Mockup on the left, capture on the right, the same region of each 2x picture: [`1394-panel-light.png`](1394-panel-light.png) (`05`) and [`1394-panel-dark.png`](1394-panel-dark.png) (`10b`). [`1394-states.png`](1394-states.png): a player with no cover art, then nothing playing (no card), in light and dark.

Captured with `cargo xtask shot --layer` at 1728x1080, scale 2, under headless sway in the build container, with the taskbar and the wallpaper behind, from a binary with the `fixture` feature (`ALDER_QS_ART` names the cover, cut here from the mockup itself; `ALDER_QS_SILENT` leaves the player out). `XDG_DATA_DIRS` points at `image/rootfs/usr/share` for the icon theme. The container has no compositor blur, so the frost shows flat. Not run: a VM session, a real player, or real Wi-Fi, Bluetooth or battery.

## Taskbar: the mark to the grid button (#1348)

The grid button now has `03`'s 40 px width (`shell.bar-grid`); before, it was only as wide as its glyph ([`taskbar-mark.png`](taskbar-mark.png)). [`1348-mark-gap.png`](1348-mark-gap.png): the mockup, the capture at scale 2 and the capture at scale 1 (doubled to compare), light above and dark below. The mockup's bar also has the pager, which needs KWin and so is not in the capture. Captured with `cargo xtask shot --layer` under headless sway in the build container, with the icon theme mounted at `/usr/share/icons/Alder`. Not run: a VM session.

## Folders (#238)

`alder-folders.svg` / `.png` is the drawing: the folder icons of the `Alder` icon theme, each at 64 and 32 px on paper and on warm charcoal. Geometry and emblem placement are `folder()` in `design/mockups/src/files.js` (#1306), rendered in warm linen stone (#1543, reserving copper strictly for selection) with a tone-on-tone Lucide glyph, a teal Groves folder with `boxes`, `folder-projects` with `folder-git-2`, and plain Desktop, Public and Templates folders ([licence](../../../design/assets/symbolic/LICENSE-Lucide.txt)). The files are generated by `tools/build-folder-icons.mjs` (`--check` fails if the committed copies differ) into `image/rootfs/usr/share/icons/Alder/scalable/places/`.

See [Files Home](../apps/files/README.md) for light and dark GTK captures with the staged image theme (and [`files-home-folders-light-2x.png`](files-home-folders-light-2x.png) / [`files-home-folders-dark-2x.png`](files-home-folders-dark-2x.png) at scale 2). The VM captures below show the earlier drawings from #238.

`alder-folders-in-gtk-scale1.png` and `-scale2.png`: a GTK 4 window in the development VM with `gtk-icon-theme-name = Alder`. The folders are Alder's; `text-x-generic` and `document-open` fall through to Adwaita. The theme is scalable (SVG), so one file serves scale 1 and 2: a `GtkIconTheme` lookup at scale 2 resolves to the same SVG (checked), and `GDK_SCALE=2` on Wayland did not change the window's scale, so the second shot does not show a 2x output. Not run: GNOME Files (Nautilus is not in this development image).

The mockups' drawings replace those of #238 provisionally; the owner reviews later.

## App icons (#1302)

`app-icons-parity.png`: the launcher's Pinned row and the taskbar's icons, cropped from the development VM running the image built from that branch (light and dark, scale 1 and 2), beside the same crops of the `04-launcher` and `03-taskbar` mockups. Shape, gradient and glyph match. Chrome and VS Code show their own icons, and Welcome stands where the mockup has apps Alder does not ship. The mockups also draw a soft shadow under each icon, which the shell does not yet; that is the shell's styling, not the icon. Alder Settings and Monitor are not in the image, so their icons were not seen running.

## The taskbar (#1303)

[`taskbar.png`](taskbar.png): the bar of [`03-taskbar`](../../../design/mockups/03-taskbar.png) and [`10-desk-dark`](../../../design/mockups/10-desk-dark.png) beside this crate's build in the development VM, light and dark: idle and focused apps, the hover preview, and the tray open on two items with no usable icon (both draw `app-window`). The VM ran an earlier image with this build's `alder-taskbar` and `Alder` icon theme copied over `/usr`; the two tray items were a test script.

The network, volume and battery glyphs are chosen by `alder-shell-model` and change with #1305. The VM has no battery. Not run: a multi-window preview, a built image with this change.

## Notifications and Open-with offers (#1321)

Mockup, `main`, this change: [`notify-centre.png`](notify-centre.png) (06), [`notify-toasts.png`](notify-toasts.png) (06b). [`open-offers.png`](open-offers.png) is the ten offer glyphs before and after, drawn by name in a throwaway window; `main` had no glyph for Open, Open with and Open in Monitor. Open with is `git-branch`, as the Files context menu draws it (`design/mockups/src/archives.js`).

Run in the Fedora build container under headless sway, light only, with seeded history. The toasts' app icon is the fallback for a sender with none. Not run: the built OS or a VM session, dark, the hover-only dismiss buttons.

## The mark on the bar (#1329)

[`taskbar-mark.png`](taskbar-mark.png), mockup left, development VM right: light ([`03-taskbar`](../../../design/mockups/03-taskbar.png)) and dark ([`10-desk-dark`](../../../design/mockups/10-desk-dark.png)). The bottom row is the dark bar before this change. The arms are the `shell-ink` token and the midrib is the accent (copper here, as drawn; it follows the chosen accent).

The VM ran an earlier image with this build's `alder-taskbar` and `Alder` icon theme copied over `/usr`. Not run: a built image with this change in the VM by hand, and a display scale other than 1.

## Icon shadow (#1336)

[`pinned-shadow.png`](pinned-shadow.png): the Pinned row in the development VM with the new launcher binary, light, enlarged three times, against [`04`](../../../design/mockups/04-launcher.png). The taskbar already drew its shadow. Not run: the warm charcoal scheme on screen.

## The system's everyday apps (#1374)

Every app with a launcher in the app grid of the built image and its preinstalled Flatpaks. Alder's theme draws the ones the kit has a drawing for, by icon name (`tools/export-assets.mjs`); the apps are unchanged. The mapping is provisional and the owner reviews it later.

| App | Icon name | Kit drawing |
|---|---|---|
| Files, Terminal, Editor, Groves, Welcome | `dev.alderlinux.*` | own icon, in hicolor (#1302) |
| System Settings (KDE) | `systemsettings` | `settings` (#1310) |
| Calculator | `org.gnome.Calculator` | `calc` |
| Image Viewer | `org.gnome.Loupe` | `photos` |
| Calendar | `org.gnome.Calendar` | `calendar` |
| Clocks | `org.gnome.clocks` | `clock` |
| Weather | `org.gnome.Weather` | `weather` |
| Maps | `org.gnome.Maps` | `maps` |
| Music | `org.gnome.Music` | `music` |
| Video Player | `org.gnome.Showtime` | `video` |
| Disks | `org.gnome.DiskUtility` | none |
| Document Viewer | `org.gnome.Papers` | none (`books` is a book library) |
| Online Accounts | `gnome-online-accounts-gtk` | none |
| Contacts | `org.gnome.Contacts` | none |
| Characters | `org.gnome.Characters` | none |
| Fonts | `org.gnome.font-viewer` | none |
| Audio Player | `org.gnome.Decibels` | none (`music` is Music's) |
| Camera | `org.gnome.Snapshot` | none |
| Document Scanner | `org.gnome.SimpleScan` | none |
| Disk Usage Analyzer | `org.gnome.baobab` | none |
| Logs | `org.gnome.Logs` | none |
| Connections | `org.gnome.Connections` | none |
| Bazaar, Chrome, VS Code | their own | the vendor's mark stays |

The calendar tile reads THU 10, as the mockup draws it; it does not follow the date.

[`everyday-apps-parity.png`](everyday-apps-parity.png): the full-screen grid of [`04b`](../../../design/mockups/04b-launcher-fullscreen.png) (left) beside the grid of an image built from this change, run in the development VM at 1920x1200, scale 1 (right); below, the taskbar with everyday apps running, light (Calendar's tile last; the KDE tile is a portal dialog) and dark (Calculator's last). GTK 4 (`Gtk.IconTheme`, 16 to 128 px, scale 1 and 2) and Qt (`kiconfinder6`) resolve all eight names to Alder's files in that session, the Flatpak ones included. Not run: bare metal, scale 2 on screen.

## The rest of the grid (#1398)

[`1398-grid-parity.png`](1398-grid-parity.png): [`04b`](../../../design/mockups/04b-launcher-fullscreen.png) (left) beside the grid of an image built from this change, light (middle) and dark (right), in the development VM at the mock's own size, 1728x1080 at scale 1.

| App | Wanted on the desk | Now |
|---|---|---|
| Disks | yes: the only tool for drives | `disks` |
| Document Viewer | yes: PDFs | `documents` |
| Online Accounts | yes: the only way to add an account until Alder Settings has the page | `accounts` |
| Contacts | yes: the address book behind Calendar | `contacts` |
| Characters | yes: the only way to pick a symbol or emoji | `characters` |
| Camera | yes | `camera` |
| Document Scanner | yes | `scanner` |
| Disk Usage Analyzer | yes: until Alder Monitor's Storage page | `usage` |
| Logs | yes: what one is asked to open when something breaks | `logs` |
| Connections | yes: remote desktops | `remote` |
| Audio Player | not from a grid: it plays the one file that was double-clicked, and Music is the library | off the grid |
| Fonts | not from a grid: it previews and installs the font file that was opened | off the grid |

Off the grid means installed, keeping its file types, listed when its name is typed or when it is pinned, with its own icon. Nothing left the image: #281 is the owner's list.

- The calendar tile names no date. An installed icon is one drawing, and following the day would need the shell, the grid and every toolkit's lookup to agree; the mock's THU 10 is replaced by a month of days.
- Grid metrics were the mock's in neither size nor pitch (64 px icons, 164 by 122). They are now `shell.grid-icon` 72 and a cell of 148 by 164.
- Two highlighted tiles in the #1374 capture were the keyboard's selection (the first tile, which Enter opens) and the pointer, resting at the screen's centre where the virtual machine leaves it. With the pointer moved away only the first is lit.
- GTK 4 (16 to 128 px, scale 1 and 2) and Qt (`kiconfinder6`) resolve the ten new names and the calendar to Alder's files in that session.
- The finished drawings are in [`1398-tiles.png`](1398-tiles.png). They use only colours the kit already held (`cargo xtask taste tokens`), which moved six tiles to a neighbouring gradient after the grid above was captured: Disks, Document Viewer, Characters, Camera, Disk Usage Analyzer and, by a shade, their paper.

## The portal's windows (#1392)

[`1392-portal-windows.png`](1392-portal-windows.png), in the development VM at 1728x1080. Top: Editor's Open dialog before (KDE's logo, its own icon in the bar) and after (two marks under Editor). Bottom: the same for Video Player, a Flatpak app; then a picker asked for with no parent window (`OpenFile` with an empty `parent_window`), which has the plain window tile.

What the windows are, as a KWin script reports them: `resourceClass` and `desktopFile` `org.freedesktop.impl.portal.desktop.kde` (its desktop file says `Icon=kde`), modal, not `skipTaskbar`, and transient for the app's window when the request named one.

The choice:

- A window that KWin reports as transient for another (`parent_window`) counts as that window's app, in the bar, the previews and the launcher's window list. This is true of any dialog, the portal's included, so an open picker is a second mark under the app that asked, and can be raised and closed from there.
- With no parent it stays its own item, because hiding it would leave a waiting dialog with no way back to it. Alder's theme answers the name `kde` with a plain window tile (`dialog` in the kit), so the mark is gone from the bar, the window's title bar and the switcher at once.

## The apps' tiles and GTK's own glyphs (#1342)

Monitor built with `--features fixture`, photographed with `cargo xtask shot` at 1280x800, scale 2.

- [`1342-monitor.png`](1342-monitor.png): the sample rows for VS Code and Terminal have tiles again (compare [`1308/monitor-light.png`](1308/monitor-light.png)). `gtk::Image::from_icon_name` draws the line glyph for an app icon named `code` or `terminal`; the kit's `app_icon` asks the theme for the icon itself. VS Code's sample row shows the kit's `code` tile, not the mock's stand-in for the vendor's mark, which is not exported.
- [`1342-search.png`](1342-search.png): a search entry's magnifier and clear button, and the window controls, are Alder's glyphs. GTK and libadwaita ask for `system-search`, `edit-clear` and `window-*` themselves; `design/icons.toml` now answers those names in the theme, so no app names them.
