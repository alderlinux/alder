# A Qt Flatpak app and the theme (#867)

VM, KWin 6.8.4, `org.kde.kcalc` and `org.kde.dolphin` from Flathub (KDE runtime 6.11).

- A freshly started KCalc follows the style: `2026-12-13-flatpak-kcalc-dark.png`,
  `2026-12-13-flatpak-kcalc-light.png` (palette, font, icons).
- An already open KCalc or Dolphin does not repaint fully on a live switch: some colour sets
  (View, Header, button text) keep the old palette. A native Qt app (Font Viewer) repaints fully.

## What was found

1. The sandbox never receives `org.kde.kconfig.notify` / `org.kde.KGlobalSettings`. A listener on
   the host session bus hears both; the same subscription from inside a Flatpak hears neither,
   with the sender made visible (`see`) or talkable (`talk`) by an override. The bus proxy drops
   broadcasts.
2. `--filesystem=xdg-config/kdeglobals:ro` binds one inode. `kdeglobals` is replaced by rename
   (this service and `plasma-apply-colorscheme` both do), so a running sandbox keeps reading the
   old file (checked with `nsenter`: old inode, old colours). A new sandbox sees the new file.
   Pointing `~/.config/kdeglobals` at a file in a directory that is shared instead makes a running
   sandbox see the new content, but did not change the repaint.
3. KDE Frameworks reads and watches `kdeglobals` through the Settings portal inside a sandbox, in
   `org.kde.kdeglobals.<Group>` namespaces. Alder's Settings backend served none of them. It now
   does, and announces each changed key as `SettingChanged` (93 signals for a light/dark switch,
   verified from a second Flatpak; same value format as Plasma's backend).
4. With 1 to 3 in place the repaint of a running KDE Flatpak is still partial, so the remaining
   cause is in how KDE Frameworks applies those signals; #867 stays open for it.

# Screencast from a Flatpak (full session)

From the Calendar Flatpak (python and GStreamer in the sandbox), against the fixed portal:
`CreateSession`, `SelectSources(types=window)`, `Start` (KDE's chooser listing Welcome and KCalc
with live previews; KCalc picked), `OpenPipeWireRemote`, then `pipewiresrc` on the returned node:
5 frames received (a window that does not change sends few). `streams = [(60, {pipewire-serial,
source_type: 2})]`.

## Correction and fix (second pass, #867)

Reading plasma-integration (`qt6/src/platformtheme/khintssettings.cpp`): in a sandbox the platform
theme reloads the palette only when `org.kde.kdeglobals.General ColorScheme` changes
(`slotPortalSettingChanged`, line 331), and `slotNotifyChange(PaletteChanged)` starts with
`mKdeGlobals->reparseConfiguration()` (line 233), which reads the *file*. `loadPalettes()` (line 425)
builds only the `QPalette` from the portal's `Colors:*` groups; everything else (Breeze's Header
colours, KColorScheme objects an app builds itself) comes from the shared file. So the file the
sandbox sees must be current. It is the bind-mounted inode of `~/.config/kdeglobals` (the
sandbox's `$XDG_CONFIG_HOME/kdeglobals`), which a rename leaves behind. The earlier symlink
experiment did not test this: its directory was not where the sandbox looks.

Fix: `alder-appearance` makes `~/.config/kdeglobals` a link to `~/.local/share/alder/kde/kdeglobals`,
shares that directory read-only (`--filesystem=xdg-data/alder/kde:ro`), drops the single-file
grant (`--nofilesystem=xdg-config/kdeglobals`) and adds the directory to the sandbox's
`XDG_CONFIG_DIRS`. Result in the VM: a KCalc that is open during a dark to light switch repaints
fully (`2026-12-13-flatpak-kcalc-live-to-light.png`), and back.

Still partial: Dolphin (`2026-12-13-flatpak-dolphin-live-to-light.png`; file area and header stay
dark). It builds its own palettes, so this looks like the app's, not the file's. Left open on #867.
