# Launches from the launcher, the taskbar and quick settings, and the jump list: dev VM, 12 December 2026

Dev VM (the kit lane's `t3` image, KWin 6.8.4, software rendering), binaries built from main at 7912f5f and deployed with `image/vm/deploy-bin.sh`. The image's launcher and quick-settings units still named `org.alder.*`, so the repo's current units were copied into the VM's usr overlay too. Clicks by `image/vm/click.sh`. Part of #467, #626 and #687.

| Check | Result |
| --- | --- |
| A pinned app from the taskbar | Clicking the pinned Settings icon started `systemsettings`. |
| A launch from the launcher | Clicking Calculator in the grid started `gnome-calculator`. |
| Jump list of a pinned, running app (`2-jump-list-running-pinned.png`) | New window, the app's own desktop actions (Global Theme, Users, Screen Locking, Power Management, Display Configuration) and "Unpin from taskbar". |
| A desktop-action row (`3-after-action-row.png`) | Clicking "Power Management" took the running Settings to that page: `Launch::Action` works. |
| The jump list of a grove app (`7-jump-list-grove-app.png`) | The pinned "Mousepad (on rust)" shows "Open in Terminal", "Open in VS Code" and "Unpin from taskbar". Before PR #704 only the pin row appeared: the image's default terminal and VS Code's url handler were not found. |
| Running a grove offer (`8-after-open-in-terminal.png`) | "Open in Terminal" started the stopped grove `rust` (Groves shows it Running). No terminal window appeared; podman logged `conmon: Runtime did not set up terminal`. The terminal on this image is `org.alder.TerminalSystem`, not `dev.alderlinux.Terminal`. |
| A settings page from quick settings (`9-quick-settings.png`) | **Not working.** The panel opens, but clicking the gear closed it without starting Settings, and nothing was logged. Not investigated further. |

Other things seen:

- The jump list's text is dim on the dark popover and the rows have no visible separators (`task-menu` styling).
- The launcher grid drew two tiles ("Bazaar", "Mousepad (on rust)") out of place, over the window behind it; the grid is also drawn while the window behind shows through. Both are the launcher's, not new.
- Pins added to `desk.toml` while the taskbar ran did not appear within a few seconds; they did after a restart. Not confirmed as a bug (the screenshot may have been early).
- "Show in Files" says Files is not installed: the Files role is `dev.alderlinux.Files`, which does not exist yet.

Not exercised: recent files in the jump list (the VM has none), a grove app in a running state, the 08i side-by-side.
