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
page since #416, Power since #418 and Network since #417, so none is one of them now. Sharing, Printers,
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

## Network (#417)

| Fixture | Light | Warm charcoal | Mockup |
| --- | --- | --- | --- |
| `network` | [GTK](network-light.png) | [GTK](network-charcoal.png) | [21-settings-network.png](../../../../design/mockups/21-settings-network.png) |
| `network-password` | | [GTK](network-password-charcoal.png) | [21b-settings-network-password-dark.png](../../../../design/mockups/21b-settings-network-password-dark.png) |
| `network-wrong-password` | [GTK](network-wrong-password-light.png) | | [21c-settings-network-states.png](../../../../design/mockups/21c-settings-network-states.png) |
| `network-off` | [GTK](network-off-light.png) | | 21c |
| `network-wired-only` | [GTK](network-wired-only-light.png) | | 21c |
| `network-saved` | [GTK](network-saved-light.png) | | 21c |
| `network-vpn-failed` | [GTK](network-vpn-failed-light.png) | | 21c |

Differences: the window alone, as above; `network` also has a modem row, which the issue asks of
the fixture; a fixture's password field is empty (live, what was typed stays); the eye in it is
GTK's glyph. A connected wired row has no arrow and the modem row has none: no page behind them is
drawn. A VPN's arrow opens a page with only "Remove this VPN", which is not drawn either.

Run in the development VM against NetworkManager 1.58.1 with two simulated radios
(`mac80211_hwsim`, `hostapd` in its own network namespace; `kernel-modules-internal`, `hostapd` and
`dnsmasq` installed into the running VM only): a WPA2 network was listed; a wrong password kept the
sheet, said it was not accepted and left no profile; the right one connected, and the saved
network's page showed its address; "Connect automatically" off changed the profile and kept its
password; Forget deleted it; a network with a hidden name was joined; `nmcli radio wifi off` showed
in the open page and the switch turned Wi-Fi on again; a WireGuard file and an OpenVPN file were
imported through the file chooser (NetworkManager connects an imported WireGuard profile at once);
the WireGuard switch disconnected it; an OpenVPN server that is not there showed the failed row,
with no reason because NetworkManager gave none. Joining also raised KDE's wallet password dialog
on this VM's disk.

Only real hardware can show: a real Wi-Fi card (signal strength, WPA3, a company sign-in, the
hardware kill switch), a wired port's speed and unplugged cable, a mobile-broadband modem, and a
VPN server that answers.

## Bluetooth (#417)

| Fixture | Shot | Mockup |
| --- | --- | --- |
| `bluetooth` | [GTK](bluetooth-light.png) | [13m-settings-bluetooth.png](../../../../design/mockups/13m-settings-bluetooth.png) |
| `bluetooth-device` | [GTK](bluetooth-device-charcoal.png) | [13n-settings-bluetooth-device-dark.png](../../../../design/mockups/13n-settings-bluetooth-device-dark.png) |
| `bluetooth-pair` | [GTK](bluetooth-pair-light.png) | [13o-settings-bluetooth-pair.png](../../../../design/mockups/13o-settings-bluetooth-pair.png) |
| `bluetooth-pin` | [GTK](bluetooth-pin-charcoal.png) | [13p-settings-bluetooth-pin-and-files.png](../../../../design/mockups/13p-settings-bluetooth-pin-and-files.png) |
| `bluetooth-off` | [GTK](bluetooth-off-light.png) | |

Differences: the window alone, as above; a device's page also has Connect or Disconnect, which
the issue asks for and `13n` does not draw; a capture shows a still glyph beside "Looking…",
where the running page has a spinner. Earbuds found live read as headphones: BlueZ does not tell
them apart.

The development VM has no Bluetooth hardware. Run there against `python-dbusmock`'s BlueZ
(installed into the running VM only) in place of `bluetoothd`: the list; pairing (the device
paired and trusted); a confirmation number, with Pair answering the agent; a request about a
device nobody chose, refused; rename; forget; the adapter switched off from outside and on from
the page; discovery and visibility switched off on leaving the page.

Not exercised: any real device, a PIN, connect and disconnect, battery, the codec and profile
rows against a sound card, sending a file, and receiving one.

Receiving: Plasma's Bluetooth service (`bluedevil`), which the session runs, holds the one agent
`obexd` allows, so a file is asked about and saved by it. Settings' own notification (`13p`) is
used only when that service is not there, and has not been run.

## Displays (#421)

| Fixture | Shot | Mockup |
| --- | --- | --- |
| `displays` | [GTK](displays-light.png) | [21f-settings-displays.png](../../../../design/mockups/21f-settings-displays.png) |
| `displays-keep` | [GTK](displays-keep-charcoal.png) | [21g-settings-displays-keep-dark.png](../../../../design/mockups/21g-settings-displays-keep-dark.png) |
| `displays-one` | [GTK](displays-one-light.png) | [21h-settings-displays-one.png](../../../../design/mockups/21h-settings-displays-one.png) |

Differences: the window alone, as above; a display other than the laptop's and a single desk
display goes by its connector's name (KScreen reports no product name).

Plasma 6.8 has no display service on the bus, so the page reads and applies with
`kscreen-doctor`, not the D-Bus interface the RFC names. The countdown is guarded outside
Settings: `alder-display-try.service` applies the change, waits 17 seconds and puts the old
arrangement back unless Keep removed the file holding it, and `alder-display-revert.service`
does the same at the next sign-in.

Run in the development VM with two virtual displays (the unit files and script copied in):

- 125% was applied, and after 15 seconds without an answer the scale was 100% again.
- Settings was killed with `SIGKILL` during the question: the old scale came back.
- Keep left the new scale in force 20 seconds later. Escape and Alt+F4 put the old one back.
- The computer was reset (`sysrq b`) during the question: the old scale came back at sign-in.
- Mirror applied mirroring; Alt and an arrow key moved a display, and it went back unanswered.

Not exercised: dragging with a pointer, a real monitor (names, several refresh rates, a change
the panel cannot show), a laptop's brightness, unplugging a display during the question, logging
out during the question, and three or more displays. Settings is not yet in the image (#1403).

