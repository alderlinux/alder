# Settings: the window and Appearance (#413)

GTK windows from **fixtures**, not a live machine or an Alder session. Nothing is written.

| Fixture | Light | Warm charcoal | Mockup |
| --- | --- | --- | --- |
| `appearance-light` | [GTK](appearance-light-light.png) | [GTK](appearance-light-charcoal.png) | [13-settings-appearance.png](../../../../design/mockups/13-settings-appearance.png) |
| `appearance-dark` | [GTK](appearance-dark-light.png) | [GTK](appearance-dark-charcoal.png) | [13b-settings-appearance-dark.png](../../../../design/mockups/13b-settings-appearance-dark.png) |
| `appearance-error` | [GTK](appearance-error-light.png) | | [13g-settings-file-error.png](../../../../design/mockups/13g-settings-file-error.png) |
| `appearance-managed` | [GTK](appearance-managed-light.png) | | [13h-settings-file-managed.png](../../../../design/mockups/13h-settings-file-managed.png) |

From the workspace root in the Fedora build environment:

```sh
cargo build --locked -p alder-settings --features fixture
cargo xtask shot --out docs/evidence/apps/settings/appearance-light-light.png --size 1200x760 --scale 2 -- \
  target/debug/alder-settings --scheme light --fixture appearance-light
```

## Differences from the mockups

- The window alone: no desk, taskbar or window shadow.
- The fixture's scheme is chosen on the command line, so `appearance-light` in charcoal (and the reverse) has no drawing.
- Search and the menu are drawn and do nothing. The wallpaper row opens a menu and the system file chooser; neither is drawn, so both are provisional (#1404).
- The preview cards have no drop shadow under the little window, and the dark wallpaper's stars are too faint to see at this size.
- The wrong-value banner does not quote the word found (#1331), and the managed banner sets the file names in the text face, not monospace.
- In the managed state the accent row's words keep their colour and the swatches dim, as drawn; GTK dims a little differently from the mockup's half opacity.

## Sound (#416)

| Fixture | Light | Warm charcoal | Mockup |
| --- | --- | --- | --- |
| `sound` | [GTK](sound-light.png) | [GTK](sound-charcoal.png) | [21d-settings-sound.png](../../../../design/mockups/21d-settings-sound.png) |
| `sound-test` | [GTK](sound-test-light.png) | [GTK](sound-test-charcoal.png) | [21e-settings-sound-test-dark.png](../../../../design/mockups/21e-settings-sound-test-dark.png) |

Differences: the window alone, as above; the two app icons are the repository's `web` and Settings
icons, not a browser's own.

Run against PipeWire 1.6.12 in the development VM (QEMU's HDA card, with `pulseaudio-utils`
installed by hand into the older image): a volume set with `wpctl` and a new player showed without
reopening the page; choosing another output and input changed the system's default; the level bar
moved on a looped-back source; the test tone, recorded from the virtual card, was on the left
channel only, then the right only, then silent after Stop; mute and the sliders changed the sink;
leaving the page stopped `parec` and `pactl`. A balance set here is centred again by the next
`wpctl set-volume`, which quick settings and the volume keys use.

Only real hardware can show: a Bluetooth headset and its switch to calls, HDMI outputs and their
names, laptop speakers and a real microphone, and what is heard.

## Changing the desk (#414)

A dev VM (virtio-vga, 1920x1200, not hardware) switched to an image built from this change, with
`alder-settings` copied in by `image/vm/deploy-bin.sh` because Settings is not in the image (#1403).

| Shot | What it shows |
| --- | --- |
| [live-light.png](live-light.png) | Light with the moss accent: the desk, the taskbar, an open GNOME Calculator and Settings |
| [live-dark.png](live-dark.png) | The same after Dark was clicked in Settings; nothing was restarted |
| [live-wallpaper-menu.png](live-wallpaper-menu.png) | The provisional wallpaper menu |
| [live-broken-file.png](live-broken-file.png) | A hand edit that does not parse: the page keeps what it showed, dimmed |

Tried by hand in that VM, by pointer and by keyboard:

- Style, accent, the frost switch, each Fen and a picture from the file chooser each wrote
  `~/.config/alder/appearance.toml`; comments and a key Alder does not know stayed.
- A hand edit moved the page, the taskbar and the open app.
- A file that is a link into a writable folder was written through the link. A read-only one
  showed the managed banner and was not touched.
- With the VM's blur on, `frost = false` made the launcher opaque without a restart.

Open GNOME apps follow light and dark at once and take a new accent when reopened.

## Power (#418)

| Fixture | Light | Warm charcoal | Mockup |
| --- | --- | --- | --- |
| `power` | [GTK](power-light.png) | [GTK](power-charcoal.png) | [21i-settings-power.png](../../../../design/mockups/21i-settings-power.png) |
| `power-desktop` | [GTK](power-desktop-light.png) | [GTK](power-desktop-charcoal.png) | [21j-settings-power-desktop-dark.png](../../../../design/mockups/21j-settings-power-desktop-dark.png) |

Differences: the window alone, as above.

Run in the development VM (PowerDevil 6.8.4, power-profiles-daemon 0.30, no battery and no lid):
the page showed the desktop layout and only the two modes the daemon offers; choosing Power saver
changed the daemon's profile; choosing 1 min wrote `power.toml`, `powerdevilrc` followed, and the
screen turned off about a minute later; an edit of `power.toml` by hand showed in the open page.

Only real hardware can show: the battery group and its time left, the percentage beside the
taskbar's battery, the two supplies, the lid, sleep and the power button.

## About, and the pages not written yet (#415)

| Shot | What it shows | Mockup |
| --- | --- | --- |
| [about-light.png](about-light.png), [about-charcoal.png](about-charcoal.png) | About from the `about` fixture | [13l-settings-about-folder.png](../../../../design/mockups/13l-settings-about-folder.png) |
| [unwritten-page-light.png](unwritten-page-light.png) | The row of a page that opens in KDE's settings, from the `unwritten-page` fixture | none |
| [live-about.png](live-about.png) | About in the dev VM, reading the VM | 13l |
| [live-fallback.png](live-fallback.png) | Mouse & Touchpad in the dev VM | none |

In the dev VM (`alder-settings` copied in, as above): the settings-folder row opened Files at
`~/.config/alder`; the Mouse & Touchpad row opened both its modules; each of the eleven mapped
modules was started with `kcmshell6` and was still running after five seconds. Sound has its own
page since #416 and Power since #418, so neither is one of them now. Sharing, Printers,
Desk & Taskbar, Backup, System Updates and Firmware have no KDE module in the image and say they
are not written yet.

Differences from 13l: no badge on System Updates (nothing reports waiting updates yet), and the
version is the image's `VERSION_ID`.

## The door (#481)

In the dev VM, with a release build copied to `/tmp` (the app is not in the image yet, so its
sidebar glyphs that only the image installs are missing):

```
$ alder-settings --page sound        # opens at Sound
$ alder-settings --page keyboard     # the same window moves to Keyboard; one process
$ alder-settings --page wifi         # "ignoring the door"; the window stays
$ alder-settings --wat               # refused by the shared parser; the window stays
$ gapplication action dev.alderlinux.Settings open "['--page','about']"
```

`door-about.png` is the window after the last command. With the app not running and its D-Bus
service file in place, `gapplication action ... open "['--page','printers']"` started it on the
Printers placeholder.

## In the image (#1403)

The RFC's replacement test, walked in the dev VM on an image built from the branch, starting from
a user with no Alder settings. The RFC is a draft. One VM, virtio GPU, no physical hardware, no
screen reader.

| # | Step | Result |
| --- | --- | --- |
| 1 | Open Settings from Welcome, the launcher, the taskbar and the quick settings gear | Met, with one remark. Welcome, the gear and the pinned taskbar tile open it at Appearance; the launcher starts it at Appearance, and when it is already open the launcher's row shows the page it was on. KDE's System Settings is not listed as an app. |
| 2 | Each quick settings chevron, and the sound menu's "Sound settings" | Not met for Night light, which has no page and still opens KDE's window (#1450). Wi-Fi, Bluetooth and Power reach their fallback rows, Sound its page, the notification centre's "Notification settings" the Notifications row. |
| 3 | Change style, accent and frost | Met. The desk follows, `appearance.toml` holds the values, and a hand edit moves the controls. |
| 4 | Open every page in the sidebar | Not met. Appearance, Sound and About are written; eleven pages show the fallback row, and each row was clicked and started the module it names. Sharing, Printers, Desk & Taskbar, Backup, System Updates and Firmware are neither: they say they are not written yet. |
| 5 | Break `appearance.toml` by hand | Met. The page shows the state of 13g ([image-unreadable.png](image-unreadable.png)) and the desk keeps its look. |
| 6 | About | Met as 13l draws it: the version, the core count (no processor model), memory and disk. |

Since that walk, night light has a page of its own (#1450) and the six pages in row 4 say what to
use meanwhile (#1468). Both were checked in a VM with the app's binary copied in; rows 2 and 4 have
not been walked again on an image.

Also repeated on this image: Tab, Tab, Space changes the accent; a change through a linked
`appearance.toml` is written to the target and the link stays; a read-only target shows the
managed banner when the page is opened (a `chmod` while the page is open is not noticed); with
frost off the launcher draws opaque.

Found on the way:

- The notification's "Open Settings" button did nothing: the appearance service has no display, so
  what it started exited at once. It now activates the app through the bus, and was walked again.
- Pressing a toast's button aborts `alder-notifyd` (#1452). In one of the walks the action was
  lost with it.
