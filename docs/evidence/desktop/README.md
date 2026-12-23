# The desktop, as the website shows it (#1396, #1500)

23 December 2026. The development VM (software renderer, 1280×800, 1×), running the second ISO's image (`0ffdf5a`, `sha256:78952e47…`) with the development overlay, less its calculator package. Screens are QEMU `screendump`s, not retouched or composed. Blur is not forced.

| Picture | What was done |
| --- | --- |
| [desk.png](desk.png) | Files in list view and Terminal, opened from the taskbar, sized with a KWin script; a few commands typed |
| [welcome.png](welcome.png) | Welcome once VS Code and Chrome had installed |
| [files.png](files.png) | Files in Home, sized with a KWin script |
| [launcher.png](launcher.png) | The launcher with Terminal minimised |
| [quick-settings.png](quick-settings.png) | Quick settings from the status group |
| [lock.png](lock.png) | `loginctl lock-sessions`, then a key |

Set up by hand, to look like an installed machine: a sample account `test` (full name "Test User") signed in automatically, the computer named `test-laptop`, a few example files in its home, and `/var/home` as its own `home` subvolume, mounted, as the installer lays it out. Not run: real hardware, a GPU, an installer-made disk, the release image without the overlay.
