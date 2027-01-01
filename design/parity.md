# Parity points

The checkable statements that say when running software matches a mockup. The process is in [docs/design-parity.md](../docs/design-parity.md). Each point has a stable ID and a milestone that owes it. An issue that builds a surface links its mockup and copies the points it owes into its acceptance criteria.

There are two kinds of point:

- **Points under an image.** [milestones.md](milestones.md) lists them beneath each image. They are the contract for that image.
- **Points that hold everywhere**, below. They are checked at every parity review.

Milestones: **P0** Phase 0, **M1**, **M2**, **1.0**. These and the `Apps: ...` names in the last column are the design's stages and the work queues as they were named before 1 January 2027, when the GitHub milestones were rebuilt ([the old map](https://github.com/alderlinux/alder/issues/1569), [the new order](https://github.com/alderlinux/alder/issues/1579)). Points for Alder Editor and Alder Monitor are owed by nobody since the [settled direction](../docs/rfcs/2027-01-01-settled-direction.md) cut those apps, and the points for Alder Files are frozen with it; the rows stay until the cut issues move them, with the apps, to the parked repository.

## Points under an image

The text of each point lives in one place, [milestones.md](milestones.md), under its image. Its ID is `DP-<image>-<n>`: the image's short name in capitals, and the point's position in the list under it, counting the **S** and **L** points and not the "Not acceptance points" lines. **S** is structure: what is on screen, where, in what order and what it does; it must hold exactly. **L** is look: colours, radii, type and spacing; it must match `tokens.json`.

| Image | IDs | Points | Owed |
| --- | --- | --- | --- |
| [`p0-1-plasma.png`](mockups/p0-1-plasma.png) | `DP-P0-1-1` to `-5` | 5 S | P0 |
| [`p0-2-first-bar.png`](mockups/p0-2-first-bar.png) | `DP-P0-2-1` to `-8` | 8 S | P0 |
| [`p0-3-theme.png`](mockups/p0-3-theme.png) | `DP-P0-3-1` to `-6` | 2 S, 4 L | P0 |
| [`m1-1-desk.png`](mockups/m1-1-desk.png) | `DP-M1-1-1` to `-10` | 8 S, 2 L | M1 |
| [`m1-2-launcher.png`](mockups/m1-2-launcher.png) | `DP-M1-2-1` to `-6` | 5 S, 1 L | M1 |
| [`m1-3-quick-settings.png`](mockups/m1-3-quick-settings.png) | `DP-M1-3-1` to `-6` | 4 S, 2 L | M1 |
| [`m1-4-groves-early.png`](mockups/m1-4-groves-early.png) | `DP-M1-4-1` to `-7` | 7 S | M1; six of them are owed in the [Groves repository](https://github.com/alderlinux/alder/tree/main/apps/groves) |
| [08j · All groves](mockups/08j-groves-overview.png) | `DP-08J-1` to `-2` | 1 S, 1 L | M1 |
| [08k · First run](mockups/08k-groves-first-run.png) | `DP-08K-1` to `-2` | 1 S, 1 L | M1 |
| [08l · Grove detail](mockups/08l-groves-detail.png) | `DP-08L-1` to `-2` | 1 S, 1 L | M2 |
| [08m · New grove](mockups/08m-groves-new.png) | `DP-08M-1` to `-2` | 1 S, 1 L | M1 |
| The v3 set: `02` to `10b`, `13`, `13b` | `DP-V3-1` to `-10` | 7 S, 3 L | M2 |
| [`m2-1-system-updates.png`](mockups/m2-1-system-updates.png) | `DP-M2-1-1` to `-8` | 7 S, 1 L | M2 |
| [`m2-2-welcome.png`](mockups/m2-2-welcome.png) | `DP-M2-2-1` to `-5` | 4 S, 1 L | M2 |
| Wallpaper chooser: [`13w`](mockups/13w-settings-wallpaper.png), [`13x`](mockups/13x-settings-wallpaper-own-dark.png) | `DP-WALLPAPER-1` to `-6` | 5 S, 1 L | Apps: Settings |
| [`13m-settings-bluetooth.png`](mockups/13m-settings-bluetooth.png) | `DP-13M-1` to `-3` | 3 S | Apps: Settings |
| [`13n-settings-bluetooth-device-dark.png`](mockups/13n-settings-bluetooth-device-dark.png) | `DP-13N-1` to `-4` | 4 S | Apps: Settings |
| [`13o-settings-bluetooth-pair.png`](mockups/13o-settings-bluetooth-pair.png) | `DP-13O-1` | 1 S | Apps: Settings |
| [`13p-settings-bluetooth-pin-and-files.png`](mockups/13p-settings-bluetooth-pin-and-files.png) | `DP-13P-1` to `-3` | 3 S | Apps: Settings |
| [`13q-settings-sharing.png`](mockups/13q-settings-sharing.png) | `DP-13Q-1` to `-3` | 3 S | Apps: Settings |
| Printers: [`13r`](mockups/13r-settings-printers.png), [`13s`](mockups/13s-settings-printer-dark.png), [`13t`](mockups/13t-settings-printers-states.png) | `DP-PRINTERS-1` to `-4` | 4 S | Apps: Settings |
| [`13u`](mockups/13u-settings-firmware.png) and [`13v`](mockups/13v-settings-firmware-current-dark.png) | `DP-FIRMWARE-1` to `-4` | 4 S | Apps: Settings |
| Network: [`21`](mockups/21-settings-network.png), [`21b`](mockups/21b-settings-network-password-dark.png), [`21c`](mockups/21c-settings-network-states.png) | `DP-NETWORK-1` to `-6` | 6 S | Apps: Settings |
| Sound: [`21d`](mockups/21d-settings-sound.png), [`21e`](mockups/21e-settings-sound-test-dark.png) | `DP-SOUND-1` to `-5` | 5 S | Apps: Settings |
| Displays: [`21f`](mockups/21f-settings-displays.png), [`21g`](mockups/21g-settings-displays-keep-dark.png), [`21h`](mockups/21h-settings-displays-one.png) | `DP-DISPLAYS-1` to `-4` | 4 S | Apps: Settings |
| Power: [`21i`](mockups/21i-settings-power.png), [`21j`](mockups/21j-settings-power-desktop-dark.png) | `DP-POWER-1` to `-5` | 5 S | Apps: Settings |
| [`13g`](mockups/13g-settings-file-error.png) and [`13i`](mockups/13i-settings-file-error-dark.png) | `DP-13G-1` to `-5` | 4 S, 1 L | Apps: Settings |
| [`13h`](mockups/13h-settings-file-managed.png) and [`13j`](mockups/13j-settings-file-managed-dark.png) | `DP-13H-1` to `-4` | 3 S, 1 L | Apps: Settings |
| [`13k-settings-file-unreadable.png`](mockups/13k-settings-file-unreadable.png) | `DP-13K-1` to `-2` | 2 S | Apps: Settings |
| [`13l-settings-about-folder.png`](mockups/13l-settings-about-folder.png) | `DP-13L-1` | 1 S | Apps: Settings |
| [`13c`](mockups/13c-settings-backup.png) and [`13d`](mockups/13d-settings-backup-dark.png) | `DP-13C-1` to `-7` | 6 S, 1 L | Apps: Settings |
| [`13e-settings-backup-states.png`](mockups/13e-settings-backup-states.png) | `DP-13E-1` to `-9` | 9 S | Apps: Settings |
| [`13f-settings-restore.png`](mockups/13f-settings-restore.png) | `DP-13F-1` to `-6` | 6 S | Apps: Settings |
| [`m2-2b`](mockups/m2-2b-welcome-restore.png) and [`m2-2c`](mockups/m2-2c-welcome-restore-dark.png) | `DP-M2-2B-1` to `-4` | 3 S, 1 L | M2 |
| [`m2-3-maximised.png`](mockups/m2-3-maximised.png) | `DP-M2-3-1` to `-4` | 3 S, 1 L | M2 |
| [`m3-1-installer.png`](mockups/m3-1-installer.png) | `DP-M3-1-1` to `-7` | 6 S, 1 L | 1.0 |
| [`m3-2-first-run.png`](mockups/m3-2-first-run.png) | `DP-M3-2-1` to `-5` | 4 S, 1 L | 1.0 |
| [`m3-3-accessibility.png`](mockups/m3-3-accessibility.png) | `DP-M3-3-1` to `-7` | 6 S, 1 L | 1.0 |
| [`19-lock-screen.png`](mockups/19-lock-screen.png) | `DP-19-1` to `-6` | 6 S | M1 |
| [`19b-lock-screen-wrong-dark.png`](mockups/19b-lock-screen-wrong-dark.png) | `DP-19B-1` to `-5` | 4 S, 1 L | M1 |
| [`19c-login-screen.png`](mockups/19c-login-screen.png) | `DP-19C-1` to `-5` | 5 S | M1 |
| [`19d-login-screen-dark.png`](mockups/19d-login-screen-dark.png) | `DP-19D-1` to `-4` | 3 S, 1 L | M1 |
| [`19e-lock-screen-states.png`](mockups/19e-lock-screen-states.png) | `DP-19E-1` to `-4` | 4 S | M1 |
| [`19f-login-screen-controls.png`](mockups/19f-login-screen-controls.png) | `DP-19F-1` to `-5` | 5 S | M1 |
| The desk: [`22`](mockups/22-settled-desk.png), [`22b`](mockups/22b-settled-desk-coding-dark.png) | `DP-22-1` to `-5` | 4 S, 1 L | The settled desk |
| The palette: [`23`](mockups/23-palette.png), [`23b`](mockups/23b-palette-dark.png), [`23c`](mockups/23c-palette-states.png), [`23d`](mockups/23d-palette-states-dark.png) | `DP-23-1` to `-9` | 8 S, 1 L | The settled desk |
| The shortcut guide: [`24`](mockups/24-shortcut-guide.png), [`24b`](mockups/24b-shortcut-guide-dark.png) | `DP-24-1` to `-6` | 5 S, 1 L | The settled desk |
| The display question: [`25`](mockups/25-display-confirm.png) | `DP-25-1` to `-5` | 4 S, 1 L | The settled desk |
| Borrowed apps: [`26`](mockups/26-borrowed-apps.png), [`26b`](mockups/26b-borrowed-apps-dark.png) | `DP-26-1` to `-3` | 2 S, 1 L | The settled desk |
| Monitor, every page | `DP-MON-1` to `-5` | 4 S, 1 L | Apps: Monitor |
| [`14`](mockups/14-monitor-overview.png) and [`14b`](mockups/14b-monitor-overview-dark.png) | `DP-14-1` to `-5` | 4 S, 1 L | Apps: Monitor |
| [`14c-monitor-apps.png`](mockups/14c-monitor-apps.png) | `DP-14C-1` to `-5` | 5 S | Apps: Monitor |
| [`14d-monitor-processor.png`](mockups/14d-monitor-processor.png) | `DP-14D-1` to `-3` | 3 S | Apps: Monitor |
| [`14e-monitor-end-dark.png`](mockups/14e-monitor-end-dark.png) | `DP-14E-1` to `-3` | 3 S | Apps: Monitor |
| [`14f-monitor-memory.png`](mockups/14f-monitor-memory.png) | `DP-14F-1` to `-4` | 3 S, 1 L | Apps: Monitor |
| [`14g-monitor-graphics-dark.png`](mockups/14g-monitor-graphics-dark.png) | `DP-14G-1` to `-4` | 4 S | Apps: Monitor |
| [`14h-monitor-storage.png`](mockups/14h-monitor-storage.png) | `DP-14H-1` to `-4` | 4 S | Apps: Monitor |
| [`14i-monitor-network.png`](mockups/14i-monitor-network.png) | `DP-14I-1` to `-3` | 3 S | Apps: Monitor |
| [`14j-monitor-power-dark.png`](mockups/14j-monitor-power-dark.png) | `DP-14J-1` to `-4` | 4 S | Apps: Monitor |
| [`14k-monitor-startup.png`](mockups/14k-monitor-startup.png) | `DP-14K-1` to `-4` | 4 S | Apps: Monitor |
| [`14l-monitor-search.png`](mockups/14l-monitor-search.png) | `DP-14L-1` to `-4` | 4 S | Apps: Monitor |
| [`14m-monitor-all-processes.png`](mockups/14m-monitor-all-processes.png) | `DP-14M-1` to `-4` | 4 S | Apps: Monitor |
| [`14n-monitor-processor-hour.png`](mockups/14n-monitor-processor-hour.png) | `DP-14N-1` to `-3` | 3 S | Apps: Monitor |
| [`14o-monitor-memory-day-dark.png`](mockups/14o-monitor-memory-day-dark.png) | `DP-14O-1` to `-3` | 2 S, 1 L | Apps: Monitor |
| [`14p-monitor-loading.png`](mockups/14p-monitor-loading.png) | `DP-14P-1` to `-3` | 3 S | Apps: Monitor |
| [`14q-monitor-groves-down.png`](mockups/14q-monitor-groves-down.png) | `DP-14Q-1` to `-4` | 4 S | Apps: Monitor |
| [`14r-monitor-no-results-dark.png`](mockups/14r-monitor-no-results-dark.png) | `DP-14R-1` to `-2` | 2 S | Apps: Monitor |
| [`15-files-home.png`](mockups/15-files-home.png) | `DP-FILES-15-1` to `-5` | 4 S, 1 L | After 1.0 |
| [`15b-files-project-list.png`](mockups/15b-files-project-list.png) | `DP-FILES-15B-1` to `-6` | 5 S, 1 L | After 1.0 |
| [`15c-files-grove-dark.png`](mockups/15c-files-grove-dark.png) | `DP-FILES-15C-1` to `-5` | 4 S, 1 L | After 1.0 |
| [`15d-files-copy-conflict.png`](mockups/15d-files-copy-conflict.png) | `DP-FILES-15D-1` to `-5` | 5 S | After 1.0 |
| [`15e-files-search.png`](mockups/15e-files-search.png) | `DP-FILES-15E-1` to `-4` | 4 S | After 1.0 |
| [`15f-files-palette-dark.png`](mockups/15f-files-palette-dark.png) | `DP-FILES-15F-1` to `-3` | 3 S | After 1.0 |
| [`15g-files-properties.png`](mockups/15g-files-properties.png) | `DP-FILES-15G-1` to `-5` | 5 S | After 1.0 |
| [`15h-files-rename.png`](mockups/15h-files-rename.png) | `DP-FILES-15H-1` to `-4` | 4 S | After 1.0 |
| [`15i-files-drag.png`](mockups/15i-files-drag.png) | `DP-FILES-15I-1` to `-4` | 3 S, 1 L | After 1.0 |
| [`15j-files-archive.png`](mockups/15j-files-archive.png) | `DP-FILES-15J-1` to `-3` | 3 S | After 1.0 |
| [`15k-files-trash-dark.png`](mockups/15k-files-trash-dark.png) | `DP-FILES-15K-1` to `-5` | 5 S | After 1.0 |
| [`15l-files-recents.png`](mockups/15l-files-recents.png) | `DP-FILES-15L-1` to `-3` | 3 S | After 1.0 |
| [`15m-files-starred-dark.png`](mockups/15m-files-starred-dark.png) | `DP-FILES-15M-1` to `-3` | 3 S | After 1.0 |
| [`15n-files-network.png`](mockups/15n-files-network.png) | `DP-FILES-15N-1` to `-3` | 3 S | After 1.0 |
| [`15o-files-network-failed-dark.png`](mockups/15o-files-network-failed-dark.png) | `DP-FILES-15O-1` to `-3` | 3 S | After 1.0 |
| [`15p-files-network-lost.png`](mockups/15p-files-network-lost.png) | `DP-FILES-15P-1` to `-2` | 2 S | After 1.0 |
| [`15q-files-empty.png`](mockups/15q-files-empty.png) | `DP-FILES-15Q-1` to `-2` | 2 S | After 1.0 |
| [`15r-files-phone-locked.png`](mockups/15r-files-phone-locked.png) | `DP-FILES-15R-1` to `-2` | 2 S | After 1.0 |
| [`15s-files-phone-dark.png`](mockups/15s-files-phone-dark.png) | `DP-FILES-15S-1` to `-2` | 2 S | After 1.0 |
| [`15t-files-narrow.png`](mockups/15t-files-narrow.png) | `DP-FILES-15T-1` to `-3` | 3 S | After 1.0 |
| [`15u-files-open-with-dark.png`](mockups/15u-files-open-with-dark.png) | `DP-FILES-15U-1` to `-3` | 3 S | After 1.0 |
| [`15v-files-share-menu.png`](mockups/15v-files-share-menu.png) | `DP-FILES-15V-1` | 1 S | After 1.0 |
| [`15w-files-share-sheet.png`](mockups/15w-files-share-sheet.png) | `DP-FILES-15W-1` to `-4` | 4 S | After 1.0 |
| [`15x-files-shared-dark.png`](mockups/15x-files-shared-dark.png) | `DP-FILES-15X-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`15y-files-shared-by-you.png`](mockups/15y-files-shared-by-you.png) | `DP-FILES-15Y-1` | 1 S | After 1.0 |
| [`15z-files-share-problems.png`](mockups/15z-files-share-problems.png) | `DP-FILES-15Z-1` to `-5` | 5 S | After 1.0 |
| [`18-files-compress-menu.png`](mockups/18-files-compress-menu.png) | `DP-FILES-18-1` to `-3` | 3 S | After 1.0 |
| [`18b-files-compress-dialog.png`](mockups/18b-files-compress-dialog.png) | `DP-FILES-18B-1` to `-4` | 4 S | After 1.0 |
| [`18c-files-compress-progress-dark.png`](mockups/18c-files-compress-progress-dark.png) | `DP-FILES-18C-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`18d-files-extract-menu.png`](mockups/18d-files-extract-menu.png) | `DP-FILES-18D-1` to `-2` | 2 S | After 1.0 |
| [`18e-files-extract-progress.png`](mockups/18e-files-extract-progress.png) | `DP-FILES-18E-1` to `-3` | 3 S | After 1.0 |
| [`18f-files-extract-conflict-dark.png`](mockups/18f-files-extract-conflict-dark.png) | `DP-FILES-18F-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`18g-files-extract-password.png`](mockups/18g-files-extract-password.png) | `DP-FILES-18G-1` to `-3` | 3 S | After 1.0 |
| [`18h-files-extract-damaged-dark.png`](mockups/18h-files-extract-damaged-dark.png) | `DP-FILES-18H-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`20-files-trust-new-host.png`](mockups/20-files-trust-new-host.png) | `DP-FILES-20-1` to `-3` | 3 S | After 1.0 |
| [`20b-files-trust-key-changed.png`](mockups/20b-files-trust-key-changed.png) | `DP-FILES-20B-1` to `-4` | 4 S | After 1.0 |
| [`20c-files-trust-certificate.png`](mockups/20c-files-trust-certificate.png) | `DP-FILES-20C-1` to `-4` | 4 S | After 1.0 |
| [`20d-files-trust-new-host-dark.png`](mockups/20d-files-trust-new-host-dark.png) | `DP-FILES-20D-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`20e-files-trust-key-changed-dark.png`](mockups/20e-files-trust-key-changed-dark.png) | `DP-FILES-20E-1` to `-3` | 2 S, 1 L | After 1.0 |
| [`20f-files-trust-certificate-dark.png`](mockups/20f-files-trust-certificate-dark.png) | `DP-FILES-20F-1` to `-3` | 2 S, 1 L | After 1.0 |

That is 312 points: 123 for the milestones, 67 for Monitor and 120 for Files. Each is owed by exactly one issue; the backlog's generator refuses to build otherwise.

**A point is never renumbered.** A point that is dropped keeps its place in the list, struck through, with the owner's decision beside it. A new point goes at the end of its image's list.

### Alder's own apps

The points for the first images of Alder's apps are under [Alder's own apps](milestones.md#alders-own-apps-after-10) in milestones.md. Editor: `DP-17-1` to `DP-17P-n` (`17` to `17p`, sixteen images; the IDs use the image's letter in capitals, e.g. `DP-17D-2`). They are owed by the Editor milestone's issues, which copy the points they build into their acceptance.

### What does not have points yet

- **The M2 images one by one.** `DP-V3-*` are the ten points that decide M2 across the whole v3 set. [v3.md](v3.md) describes each image element by element, and each gets its own five to ten points in milestones.md before M2 starts.
- **The lock screen and the login screen.** v3 does not draw them. They are drawn, and given points, before they are built in M1.
- **The frame of a KDE or X11 window.** Not drawn; `DP-V3-10` states what it must match.
- **Several monitors.** Not drawn or specified.
- **Empty, waiting, offline and failed states**, except Groves' (`08h-groves-states.png`), the taskbar preview's fallback (`03-taskbar.png`) and Monitor's (`14p` to `14r`).
- **The Groves screens `08` to `08h`.** The Groves specification is their contract; their points are written in the Groves repository.

## Everywhere

| ID | Point | Owed |
| --- | --- | --- |
| DP-ALL-1 | Every colour, radius, spacing step, type size and duration comes from `tokens.json`; no hard-coded value. | P0 |
| DP-ALL-2 | The accent appears only on selection, focus and the primary action. The one exception is a quick-settings tile that is on. | M1 |
| DP-ALL-3 | Inter for the interface and JetBrains Mono for code, at the sizes in the tokens. The serif appears only on the lock-screen clock, in first-run setup, in Welcome and on the website. | M1 |
| DP-ALL-4 | Text has one texture across Alder's surfaces, GTK apps, the terminal and Chromium on the reference panels, checked against the text lab's golden photographs. | M1 |
| DP-ALL-5 | Dark is the same layout as light; nothing is light-only. | M2 (M1 ships light only) |
| DP-ALL-6 | Radii come from the tokens: chip 7, control 9, tile 10, card 12, window 14, panel 16, launcher 24; the taskbar is square. An inner radius is the outer radius minus the gap. | M1 |
| DP-ALL-7 | Motion uses the tokens' durations and curves, in the shell and in KWin's effects alike: 120 ms for hover and press, 200 ms for panels and previews, 320 ms for the workspace slide and the overview. With reduced motion every movement is a 120 ms fade. | M1 (first effects), 1.0 (everywhere) |
| DP-ALL-8 | Every surface's empty, loading, failed and offline states are drawn and built. | M2 |
| DP-ALL-9 | From the firmware logo to the desktop, and through lock and unlock, the screen never shows another look, scale or cursor. | M1 |
| DP-ALL-10 | Every frosted surface is complete without blur: with blur off or unavailable it is the opaque `solid-*` colour of the same surface, and nothing becomes harder to read. | M1 |
| DP-ALL-11 | Software that is not Alder's keeps its own frame, menus and content. Alder changes only its colours where it takes them, its font, and its place on the taskbar. | M1 |
