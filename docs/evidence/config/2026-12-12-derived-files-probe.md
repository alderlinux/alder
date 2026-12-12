# Probe: do keys we set in KDE's and KWin's files survive, and what picks them up

Run on 2026-12-12 in the dev VM (Alder 26.12 development image, KWin 6.8.4, Plasma session,
headless QEMU), over `ssh`, with `kwriteconfig6`, `gdbus` and `plasma-apply-colorscheme`. The
user's files were copied first and put back afterwards. For #598 (RFC "Configuration is plain
text in ~/.config/alder", the "not verified" list).

## What was tried and seen

| Question | Result |
|---|---|
| A key set in `kwinrc` from outside (`[org.kde.kdecoration2] ButtonsOnLeft`, `[Windows] FocusPolicy`, and an unknown group `[Alder]`): does it survive KWin rewriting the file? | Yes. KWin rewrote the file when a virtual desktop was created and removed (`[Desktops] Number` went 1, 2, 1, tiling groups were written). Our keys, the unknown group and its key were all still there, unchanged. KConfig rewrites a file as a whole but keeps what it did not change. |
| Is a `kwinrc` change picked up with no signal? | No. Three seconds after `kwriteconfig6 ... FocusPolicy ClickToFocus`, `supportInformation` still said `FocusFollowsMouse`. After `org.kde.KWin.reconfigure` it said `ClickToFocus`. So a `kwinrc` write must be followed by `reconfigure`. |
| `kdeglobals` keys set from outside (`[General] font`, `[Icons] Theme`, `[WM] activeBackground`) after `plasma-apply-colorscheme` switched the scheme and back | All three kept. The tool changes `ColorScheme`, `ColorSchemeHash` and the `[Colors:*]` and `[WM]` colour keys it owns, not other keys. Caution: `plasma-apply-colorscheme` aborted (core dump, after writing) when run over `ssh` in this headless VM on the second and third runs; it printed normally on the first. The service already runs it in the background and ignores its result. |
| `kcminputrc` (`[Mouse] cursorTheme`, `cursorSize`) and `kxkbrc` (`[Layout] LayoutList`, `Use`) set from outside, then `reconfigure` | The files kept the keys. Whether KWin applied the cursor size live could not be seen headless: `supportInformation` has no cursor theme line. Not verified. The layout and pointer devices are exposed by KWin (`/org/kde/KWin/InputDevice/event*`) for a live change; the files are what a new session reads. |
| Does `kded6`'s `gtkconfig` module (kde-gtk-config) write `gtk-3.0/settings.ini` and `gtk-4.0/settings.ini`? | It is loaded, and the two files in the VM are its output (mode 0600, `gtk-font-name=Noto Sans,  10`, `gtk-cursor-theme-name=breeze_cursors`). A `kdeglobals` font change plus a `KGlobalSettings` `notifyChange` was not followed into either file within 3 seconds. So `gtkconfig` can rewrite those files at its own moments, with KDE's values. |
| Flatpak GTK apps | Flatpak is installed with apps (Chrome, VS Code). The user override from the appearance service is in place: `xdg-config/gtk-3.0:ro` and `xdg-config/gtk-4.0:ro`, so a sandboxed GTK app reads `settings.ini` and `gtk.css` from the host's config folder. The cursor reaches a sandboxed app through that `settings.ini` (`gtk-cursor-theme-*`) and the portal; a cursor theme folder must also be visible in the sandbox. Not exercised with a running sandboxed app. |
| GSettings | `org.gnome.desktop.interface` has `font-name`, `cursor-size`, `icon-theme` and `cursor-theme`; `font-name` read `'Noto Sans  10'`, `cursor-size` 24. |

## What the design takes from it

1. Named keys are safe to write into `kdeglobals`, `kwinrc`, `kcminputrc` and `kxkbrc`: KWin and
   KDE's tools keep keys they do not own. The writer edits only the keys it lists (an INI edit
   in Alder's own code, so no helper process is needed, and nothing else in the file is read,
   reordered or removed).
2. After a `kwinrc` write the service calls `org.kde.KWin.reconfigure`; without it nothing
   changes until the next sign-in. `kdeglobals` fonts and icons also need a
   `KGlobalSettings.notifyChange` for running Qt apps (sent with the write).
3. `gtkconfig` writes the same two `settings.ini` files. Alder generates them too (whole files
   with its first line), and writes the same values into `kdeglobals`, so what `gtkconfig`
   writes from `kdeglobals` agrees with what Alder wrote. A `settings.ini` that is not Alder's
   is kept as a backup the first time, as for `gtk.css`.
4. Cursor and keyboard layout changes live in KWin are not verified here; the pull request
   lists them as needing a new session until a VM check says otherwise.
