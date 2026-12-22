# Screenshots (#1356), seen in the dev VM

22 December 2026, at 640x480. The build of this branch was copied over an older development image
(`bootc usr-overlay`); a built image with it is the drill's to check. Keys were pressed through
QEMU (`Print`) and through a `uinput` keyboard in the guest (`Alt+Print`, `Ctrl+V`). QEMU's own
`sendkey alt-print` releases both keys at once, which the kernel's SysRq handler swallows or
delays.

| Seen | |
| --- | --- |
| `Print` saves every screen; `Alt+Print` the focused window, with its decoration and shadow. New user, no `~/.config/alder`. | |
| The toast, with both buttons. **Open** opened the image viewer. | ![toast](toast.png) |
| The picture pasted with `Ctrl+V` into a separate GTK program. | ![paste](paste.png) |
| **Show in Files** opened `Pictures > Screenshots`. | ![files](show-in-files.png) |
| `~/Pictures` removed: the folder is made again. A full filesystem (a 4 kB `tmpfs`): no part file stays, and the picture is still copied. | ![full](disk-full.png) |
| `Alt+Print` with no window says "No window has the focus". | |
| Locked: the real keys do nothing (KWin does not deliver them), and the shortcut invoked over D-Bus is refused by the service. No file appeared. | |
| `"shell.screenshot" = "none"` in `keys.toml` unbinds `Print` while running; removing the file brings it back. | |

Not run: more than one screen, fractional scaling, a slow or network Pictures folder.
