# End-to-end run of #667 in the dev VM

2026-12-12, KWin 6.8.4, the dev VM's session, `alder-appearance serve` built from the branch and
started by hand as a transient user unit (the VM image predates the service, so it has no unit of
its own). Files edited by hand in `~/.config/alder/`, nothing else touched.

## What was edited

```toml
# appearance.toml          # desk.toml                         # input.toml
[fonts]                    [windows]                            [keyboard]
interface = "Cantarell 16" focus = "follows_mouse"              layouts = ["us", "de"]
[cursor]                   buttons_left = ["menu"]
size = 32                  buttons_right = ["close"]
```

## What was seen

| Setting | Where it was seen | Live? |
|---|---|---|
| `windows.focus` | KWin `supportInformation`: `focusPolicy: ClickToFocus` became `FocusFollowsMouse`; `kwinrc [Windows] FocusPolicy` | Yes, within seconds, no sign-out |
| `windows.buttons_*` | `kwinrc [org.kde.kdecoration2] ButtonsOnLeft=M`, `ButtonsOnRight=X`. A libadwaita app (GNOME Text Editor, client-side title bar): see `3-after-fixed.png`, one close button, the open window changed as it ran | Yes, after the fix below. KWin's own server-side decorations were not seen: no such window could be opened in the run (`kcmshell6` did not appear in 8 s) |
| `keyboard.layouts` | `org.kde.keyboard /Layouts getLayoutsList`: `us` became `us, de` | Yes, after the fix below |
| `fonts.interface` | `gtk-font-name=Cantarell 16` as seen by a GTK 3 process (`Gtk.Settings`), `font-name` in gsettings, `kdeglobals [General] font`; a GTK 4 / libadwaita window drew its title in the larger font (`2-after.png`) | Yes for new and open GTK 4 windows |
| `cursor.size` | `gtk-cursor-theme-size=32` in GTK 3's settings, `kcminputrc cursorSize=32`, gsettings `cursor-size` | Written and read by GTK; KWin's cursor on screen not verified |
| `style` (`light`) | GTK 3 `gtk-application-prefer-dark-theme False`; the libadwaita window turned light | Yes |

GTK 3 was checked through `Gtk.Settings` in a Python process: the VM has no GTK 3 application.

## What did not apply, and the fixes

1. **Keyboard layouts did nothing** after the file was written. KWin's keyboard layouts follow KDE's
   change notice (`org.kde.kconfig.notify.ConfigChanged` on `/kxkbrc`), which `kwriteconfig6
   --notify` sends and a write by hand does not. The service now sends it for every shared file it
   changed, naming the groups and keys. Checked: with the notice, `getLayoutsList` shows both layouts.
2. **The title-bar buttons did not change in GTK / libadwaita apps.** On Wayland they read
   `org.gnome.desktop.wm.preferences button-layout` from GSettings ahead of `gtk-decoration-layout`
   in `settings.ini` (a GTK 3 process still said `:minimize,maximize,close`). The service now sets
   that key too. Checked: `3-after-fixed.png`.
3. **KDE's `gtkconfig` module rewrote `settings.ini`** within seconds of each change, with KDE's
   values, so Alder moved it aside every time (`settings.ini.alder-backup.N` piled up). The image
   already switches the module off (`/etc/xdg/kded5rc`, which kded6 does read: checked by installing
   it in the VM and restarting kded6, `gtkconfig` was no longer loaded). The VM's image predates that
   file. No change needed; on a current image the problem does not occur.

## Files

`2-after.png` (first run, before fix 2), `3-after-fixed.png` (after).
