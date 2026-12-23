# The desktop, as the website shows it (#1396)

22 December 2026. The development VM (software renderer, 1280×800, 1×), running the image built from `21b9812c` with the development overlay. Screens are QEMU `screendump`s, not retouched.

| Picture | What was done |
| --- | --- |
| [welcome.png](welcome.png) | Sign-in, Welcome as it opens |
| [files.png](files.png) | Files opened from the taskbar, blur on |
| [launcher.png](launcher.png) | The launcher on an empty desktop, blur on |
| [quick-settings.png](quick-settings.png) | Quick settings from the status group, blur on |
| [lock.png](lock.png) | `loginctl lock-sessions`, then a key |

Blur is forced with `image/vm/vmctl.sh blur on`, as real graphics hardware would load it; with a window open it hides the window behind the launcher ([#1413](https://github.com/alderlinux/alder/issues/1413)). The launcher cuts off "System Settings" ([#1412](https://github.com/alderlinux/alder/issues/1412)).

Set up by hand, to look like an installed machine: the account's full name is the sample name "Test User", and `/var/home` is its own `home` subvolume, mounted, as the installer lays it out. Not run: real hardware, a GPU, an installer-made disk.
