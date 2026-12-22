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
- Search and the menu are drawn and do nothing. The wallpaper row leads nowhere yet: no chooser is drawn.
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
