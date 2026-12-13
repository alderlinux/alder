# Shell pass in the dev VM (main-7a0edd9), 2026-12-13

Real KWin on llvmpipe, the shell services as installed, clicks by uinput. The guest has
`left_handed = true`, so "right" is the primary click.

| Surface | Result |
| --- | --- |
| Quick settings tiles | Six tiles in 3 by 2. Wi-Fi and Bluetooth read "No Wi-Fi" and "No Bluetooth": the VM has neither. Do not disturb was disabled in the real shell and is fixed in #836. Dark style and Balanced render and answer. Night light reads "Night light off": KWin reports `enabled = false` here, so the tile is correct; the click path was not exercised (no night colour in the VM, to check on hardware). |
| Brightness slider | The VM has a Plasma virtual backlight (`brightnessMax` 10000). The slider moved it (10000 to 4400) and the screen dimmed. |
| Output list | The chevron opens a list with "Dummy Output" (checked) and "Sound settings". There is one sink in the VM, so choosing another was not possible. |
| Edit view | The pencil opens the list. Hiding Night light and moving Wi-Fi wrote `[quick_settings] tiles = [...]` to `~/.config/alder/desk.toml`; adding it back restored it. |
| Media card | A Python MPRIS service (`org.mpris.MediaPlayer2.test`) in the guest showed "Weightless / Marconi Union"; the pause button sent `PlayPause` and the card flipped to the play icon. |
| Pager names | Two desktops added through KWin's `VirtualDesktopManager`; with `taskbar.pager_names = true` the bar reads "Desktop 1, Mail, Music". Found and fixed in #837: the taskbar never followed `desk.toml`. |
| Launcher Actions | Ctrl+K opens the Actions filter (Lock, Restart, Sign out, Sleep) with the footer hint. Lock ran (`action lock` in the journal, `LockedHint=yes`, the lock screen showed). Sign out, Sleep and Restart were not run. |
| Grid arrow keys | Right, Right, Down from the first app selected Disks (third column, second row). |

Side effect to know about: key events queued while the compositor lagged ("Key repeat discarded")
reached the Welcome app's Restore from a backup flow and ran a real restore from the 01:15 backup
in the guest (11 files replaced, the old ones in its Trash). The VM only; the guest's configuration
is back to the backup's.
