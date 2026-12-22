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
