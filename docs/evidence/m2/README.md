# M2 evidence

Screenshots taken in the QEMU dev VM (virtio-vga, no GL, so no blur; 1920x1200) from a build of
this repository. Notifications were sent to the running service with `notify-send` and the previews use real
Files and Calculator windows; nothing is fixture data. Dates and ages are the VM's clock.

| File | Mockup beside it | Data |
|---|---|---|
| `notification-centre.png` | `06-notifications.png` | Live: five real notifications sent over D-Bus, grouped by app (two from Files grouped, one with an inline reply field, one with two actions, one low-priority quiet row), the real date and a Monday-first month grid computed from the VM's clock. The agenda is absent on purpose (calendar source undecided, #236). |
| `notification-count.png` | `03-taskbar.png` | Live: three toasts timed out unopened; the copper count beside the clock is the service's `count` state. |
| `notification-dnd-moon.png` | `03-taskbar.png` | Live: do not disturb turned on from the panel's button; a notification sent afterwards did not appear as a toast, and the moon replaced the count. |
| `taskbar-previews.png` | `03-taskbar.png` (hover preview) | **Live.** Two real Files windows: each card's picture is a still taken from KWin's `ScreenShot2.CaptureWindow` when the cards opened (refreshed every second while they stay). Title from `org_kde_plasma_window_management`, workspace from the virtual-desktop protocol. |
| `taskbar-previews-minimised.png` | `03-taskbar.png` | **Live.** A minimised Calculator: KWin still renders it, so its card has a picture, and says "Minimised". |
| `lock-screen.png` | none: the lock screen is not drawn yet (#242) | Live: KWin's real locker (`kscreenlocker_greet`) running the Alder screen, brought up with `org.freedesktop.ScreenSaver.Lock` and woken with a key. Real time and user name, the desktop's own wallpaper, the Fraunces clock. |
| `lock-wrong-password.png` | none | Live: "wrong" then "abc" typed and sent to PAM; the failure is the real `pam_unix` rejection (journal: `authentication failure`). |
| `lock-caps-lock.png` | none | Live: Caps Lock toggled on the VM keyboard; the line is driven by the locker's own key-state indicator. Typing "alder" and Enter then unlocked the session. |


## Real-desktop pass: Groves, Ghostty, launcher, wallpaper (11 December 2026)

Taken in the same VM on a development image built from this repository (release recipe plus the dev
overlay) with Groves from its `main` (plus groves#70). The VM had network, so the Flatpaks arrived through the
preinstall unit; the grove is a real Fedora 45 toolbox pulled from registry.fedoraproject.org. No fixtures.

| File | Data |
|---|---|
| `launcher-grid-apps.png` | Live: the grid with Bazaar, Calculator, Document Viewer, Files, Ghostty, Google Chrome, Groves, Image Viewer, System Monitor, System Settings, Terminal (Alder system), Text Editor, Visual Studio Code, each with its icon. |
| `launcher-search-groves.png` | Live: "grov" finds Groves with its icon. |
| `groves-grove-running.png` | Live: Groves connected to Podman 6.2.1 (rootless); the `rust` Fedora 45 grove created from the "Fedora 45" card, set as default, now Running with real disk, memory and update state. |
| `groves-open-terminal.png` | Live: "Open terminal" opened Ghostty in the grove: prompt `[alder@rust Projects]$` and the title `rust: ~/Projects` (OSC 7 and the title from the shell profile), in the Alder Light theme. |
| `groves-open-vscode.png` | Live: "Open VS Code" ran the `/usr/bin/code` shim, which started the preinstalled Flatpak (`code --folder-uri vscode-remote://attached-container+...`). It opens at the first-run welcome; attaching to the container needs the Dev Containers extension, which is not installed (see below). |
| `ghostty-new-window-default-grove.png` | Live: Ctrl+Alt+T (the seeded `kglobalshortcutsrc`) opened a new Ghostty window, which ran `alder-terminal` and entered the default grove `rust`. |
| `terminal-alder-system.png` | Live: Ctrl+Alt+Shift+T, "Terminal (Alder system)": the host shell, `[alder@alder ~]$`. |
| `ghostty-host-fallback.png` | Live: a new Ghostty window with no grove yet: the host shell and the hint "No grove yet: create one in Groves." |
| `ghostty-theme-alder-dark.png` | Live: a separate Ghostty instance started with `--theme="Alder Dark"` (the generated theme) entering the default grove: warm charcoal background, prompt brackets in ink-3, `alder@rust` in ok-text green, the directory in info blue. This forces the theme; it is not the system switch (see below). |
| `launcher-exported-app.png` | Live: Mousepad installed in the grove with `dnf`, exported from Groves' "Export an app...", and found in the launcher as "Mousepad (on rust)" with its icon. |
| `desktop-day.png`, `wallpaper-dusk.png`, `wallpaper-night.png` | Live: the wallpaper service on the real clock and timezone. Day: UTC at 10:10. Dusk: `timedatectl set-timezone Asia/Tokyo`, `set-time 16:40` (sunset there is about 16:31). Night: Asia/Tokyo at 19:11. The journal shows `alder-wallpaper: dusk` and `night` as the clock and zone changed. |

What the pass found, and what it could not confirm:

- **Found and fixed:** Podman 6.2.1 (Fedora 45) refused every grove creation with 500 "bad label option label=disable", so no grove could be made on Alder; fixed in groves#70 (`selinux_opts` is `disable`). Podman 4.9 and 5.7, which Groves CI uses, accept both spellings. Groves shows the failed grove only as "Image missing / The container is not on this computer", which hides the cause (not fixed; to file).
- **Not confirmed:** the wallpaper crossfade. The service sets a 1500 ms GTK crossfade, but screen dumps taken at roughly 70 per second across two timezone changes showed one frame of the old picture and the next of the new, with no intermediate frame. The VM has no GL; whether this is the VM or the service is open.
- **Not confirmed:** that Ghostty follows the system light/dark switch. `gsettings set org.gnome.desktop.interface color-scheme prefer-dark` in the running session did not change a newly opened Ghostty window (it stayed Alder Light), so the colour scheme does not reach GTK apps in this session yet (the GTK/portal bridge, #135). The theme pair is seeded correctly; the signal is what is missing.
- **Limits of the VM drive:** the grove dialog's Create button is below the fold and the test pointer cannot scroll, so the dialog was driven with the keyboard. VS Code could not be closed from its window buttons afterwards (the session was restarted).
- **Open VS Code** opens the editor but cannot reach the container without the Dev Containers extension.
