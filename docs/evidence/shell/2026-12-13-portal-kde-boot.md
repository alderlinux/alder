# xdg-desktop-portal-kde at boot (#858)

VM boot, KWin 6.8.4, Plasma 6.8.4 portal backend.

## Before

`coredumpctl` after a cold boot: SIGABRT for `xdg-desktop-portal-kde`, `org_kde_powerdevil`,
`kscreen_osd_service` (and `polkit-kde-authentication-agent-1`), all at the same second, each
logging `Failed to create wl_display (No such file or directory)`. The units are wanted by
`alder-workspace.target`, but a target ordered `After=` KWin orders only itself; the services had
only `After=plasma-core.target` and started in parallel with the compositor.
The portal then came back by D-Bus activation, so nothing looked broken, but the first start
was a coredump every login.

## Second finding, same unit

With the portal running, `busctl --user introspect` showed 10 `org.freedesktop.impl.portal.*`
interfaces. ScreenCast, Screenshot, RemoteDesktop, Background, InputCapture, Clipboard,
GlobalShortcuts and Wallpaper were missing, so a Flatpak got
`No such interface 'org.freedesktop.impl.portal.ScreenCast'` and
`AvailableSourceTypes` read 0. Cause: the backend registers those only when `XDG_CURRENT_DESKTOP`
names KDE; the session says `Alder`. This was true before the ordering fix too (checked by
removing the drop-ins and rebooting: still 10).

## After (drop-ins in `image/rootfs/usr/lib/systemd/user/plasma-*.service.d/`)

- `After=plasma-kwin_wayland.service` on the portal, powerdevil, kscreen-osd and polkit agent.
- `Environment=XDG_CURRENT_DESKTOP=KDE` on the portal process only.

Cold boot: no coredump from any of the four; 18 interfaces; from the Calendar Flatpak,
`ScreenCast.AvailableSourceTypes` = 7, `CreateSession` returns a request, `FileChooser.OpenFile`
opens the themed KDE dialog (`2026-12-13-portal-kde-filechooser.png`), and
`Settings.Read org.freedesktop.appearance color-scheme` still answers from Alder (1 = dark).
`plasma-apply-colorscheme` still aborts in this VM image: that is the appearance service's, fixed
by #215 and not in this older image.
