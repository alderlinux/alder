# Phase 0 gates 1 and 2: KWin without plasmashell, and a GTK 4 taskbar on KWin's window list

Date: 2026-12-10. Image: `localhost:5000/alder:kwin3` (Fedora bootc 45, KWin 6.8.4, GTK 4.24.2,
gtk4-layer-shell 1.3.0, Plasma 6.8.4). VM: QEMU/KVM, virtio-vga, software rendering, 1280x768.
Everything below marked "image" was run from the built image (`kwin3`, booted after `bootc switch`
and a reboot, with no local edits in `/etc` or `/usr`). Items marked "dev loop" were run earlier on
`kwin1` with a transient `bootc usr-overlay` binary.

## Verdict

| Gate | Status | Evidence |
| --- | --- | --- |
| 1. KWin Wayland session without plasmashell, usable desktop | **Passed** for a usable session; see "What is missing" for what a user would miss | `evidence/phase0/gate1-image-no-plasmashell.png` |
| 2. GTK 4 Rust taskbar on gtk4-layer-shell, fed by KWin's real window list, icons only, grouped, focused/running marks, click focuses | **Passed** (route A, `org_kde_plasma_window_management`), with one KWin bug worked around | `evidence/phase0/gate2-image-*.png`, the taskbar log |

Not covered: frost/blur (`ext-background-effect-v1`), previews, workspaces, the theme bridge, a
physical GPU, fractional scaling. The bar was deliberately unstyled beyond tokens-ish colours when this was measured; the v3 styling is a later change.

## What was built

- `crates/` (cargo workspace, `cargo tauten check`: 0 errors)
  - `alder-shell-model` (core tier): `WindowId`, `AppId`, `WindowState`, `Window`, `WindowEvent`,
    `WindowList::apply`, `WindowList::taskbar()` (grouping), `TaskbarItem::click()` (activate / minimise /
    cycle). No I/O. 11 tests, 5 of them proptest properties (partition, single focus, close/title
    stability, click targets its own group and cycling visits every window, determinism).
  - `alder-kwin` (edge, `adapter` layer; first named `alder-kwin-windows`): `org_kde_plasma_window_management` through
    wayland-client and wayland-scanner (protocol XML vendored from plasma-wayland-protocols 1.23). No
    threads: it exposes an fd and a `dispatch()` that returns model events.
  - `alder-taskbar` (edge, `app` layer): gtk4-rs + gtk4-layer-shell 0.9, bottom edge, 48 px, exclusive
    zone, one icon per `AppId`, 1 to 3 marks for running windows, wide copper mark when the app has
    focus, centred; clock at right. The window list is a `glib_unix::unix_fd_add_local` source: no polling.
- Image (`image/Containerfile` and `image/dev/`): a build stage compiles the shell against Fedora's GTK; session files below.
- Helpers: `image/vm/`: `build.sh`, `dev-build.sh` (inner loop, same Fedora environment), `deploy-bin.sh`,
  `vmctl.sh`, `app.sh`, `click.sh` (+ `uinput-click.py`), `login.sh`.

## The session

`/usr/share/wayland-sessions/alder.desktop` runs `/usr/libexec/alder-session`, which sets
`XDG_CURRENT_DESKTOP=Alder`, `XDG_SESSION_DESKTOP=alder`, `XDG_MENU_PREFIX=plasma-`, `KDE_FULL_SESSION`,
`QT_QPA_PLATFORMTHEME=kde`, imports the environment into the systemd user manager and starts
`alder-workspace.target`. That target is Alder's own, because `plasma-core.target` pulls plasmashell.
It `BindsTo` `plasma-kwin_wayland.service` (so the session ends if KWin ends) and wants
`plasma-kded6`, `plasma-powerdevil`, `plasma-polkit-agent`, `plasma-xdg-desktop-portal-kde`,
`plasma-kscreen-osd`, `alder-taskbar.service` and `xdg-desktop-autostart.target`. The script then waits
while the target is active. Plasma's own `plasma-kwin_wayland.service` is reused unchanged.

Process check on the image: `pgrep -c plasmashell` is 0, `XDG_CURRENT_DESKTOP` is `Alder`.

### Dev-image traps found on the way (all fixed in the image)

1. **Plasma Setup first-boot wizard** (`plasma-setup.service`, new in 6.8) takes the greeter and tty
   before the login manager until `/etc/plasma-setup-done` exists. Switched off by the development overlay (`image/dev/`); a release image keeps the wizard, which is how a real user gets an account.
2. **Autologin** works from `/etc/plasmalogin.conf.d/50-alder-dev.conf` with `Session=alder.desktop`
   (the `.desktop` suffix matters). It takes effect at boot; restarting `plasmalogin.service` with a
   leftover session is a trap (the user manager and the old KWin survive, so the new session has no DRM
   master and shows a text console). Always reboot.
3. **The greeter shows nothing until it gets input** in this VM (just the wallpaper). `image/vm/login.sh` wakes it
   and types the password with `sendkey` (Alder is preselected, #1111). Not needed with autologin.
4. A stable VM resolution needs `kscreen-doctor output.1.mode.22` once (1280x768); KScreen (kded) remembers
   it, which also shows that KScreen works without plasmashell.

## Gate 2: the window-list route

**Route used: A, `org_kde_plasma_window_management`, bound directly.** Fallback B (a KWin script
reporting over D-Bus) was not needed and not built.

Facts established on KWin 6.8.4:

1. **The interface is advertised (version 21) to an ordinary client.** In KWin 6.8
   (`src/wayland_server.cpp`, `KWinDisplay::allowInterface`) the "restricted" list
   (`org_kde_plasma_window_management`, `org_kde_kwin_fake_input`, `zkde_screencast_unstable_v1`, ...) is
   withheld **only from sandboxed clients** (`ClientConnection::isSandboxed`, i.e. Flatpak or a security
   context). An unsandboxed process gets it. **Negative control, image:** a copy of the binary at `/tmp`,
   matching no desktop file, bound `org_kde_plasma_window_management v21` and listed the windows
   . So `X-KDE-Wayland-Interfaces` in `dev.alderlinux.Taskbar.desktop` is not what grants
   access on 6.8. It is shipped anyway, as documentation and for older KWin, but **no Alder code may rely on
   it**, and the design text ("restricted: the shell's desktop file must name it") should be corrected. The
   design consequence is better than expected for a native shell and worse for any sandboxed one (a Flatpak
   shell component would not get the interface).
2. **`get_window` (by internal id) is broken in KWin 6.8.4.** In
   `PlasmaWindowManagementInterfacePrivate::org_kde_plasma_window_management_get_window` the success
   branch has no `return`, so it falls through to the "create a temporary window to send `unmapped`" path
   under the **same new object id**. The client sees, after the window's real state, `state_changed(0)`,
   a second `initial_state` and `unmapped`, for every window. More seriously, it leaves a dangling resource
   on the window: later, **KWin itself crashed with SIGSEGV** in
   `PlasmaWindowInterfacePrivate::setState -> wl_resource_post_event -> log_closure -> wl_list_empty`,
   when a new window was added and the previous active window (xwaylandvideobridge, which the old binary had
   fetched through `get_window` at boot) changed state. The KWin wrapper restarted KWin; every client lost
   its connection. **Use `get_window_by_uuid`** (the `window_with_uuid` event gives the uuid): that code path
   is correct. After the switch, repeated stress (restart the bar and start four windows at once, three
   times) did not crash KWin. Worth reporting upstream; any other shell on this protocol must avoid
   `get_window`.
3. **Version 21 adds a `mapped` event.** A window is announced before it is mapped, and `initial_state` may
   arrive before or after `mapped`. The edge crate waits for both before emitting `Opened`.
4. **Initial population works:** restarting the bar lists every existing window (konsole x2, calculator,
   nautilus, even the polkit dialog) from the two roundtrips in `connect`.
5. **Skip flags:** the xwaylandvideobridge helper window is `skiptaskbar`, and is correctly not listed.
6. App ids are the desktop-file ids for Qt and GTK apps (`org.kde.konsole`, `org.gnome.Nautilus`,
   `org.gnome.Calculator`), so `gio::DesktopAppInfo::new("<app_id>.desktop")` finds the icon. The protocol also
   sends `themed_icon_name_changed` and an `icon_changed` (fd-based pixmap) as fallbacks. XWayland windows
   will report the X11 class, which often has no desktop file: untested here, needs a fallback table.

### Behaviour verified on the image

| Check | Result |
| --- | --- |
| Open window adds an icon, no polling | yes (log: `window list: 3 windows, 3 icons ...` per event) |
| Two windows of one app share one icon, two marks | yes (`gate2-image-grouped.png`, `org.kde.konsolex2*`) |
| Focused app has a wide copper mark and a tinted button; the mark follows focus (also via Alt+Tab) | yes |
| Click on an unfocused icon focuses (and raises, un-minimises) that app's last window | yes (`click org.gnome.Calculator: Activate(WindowId(3))`, `gate2-image-click-activate.png`) |
| Click on the focused single-window icon minimises; next click restores | yes (`...click-minimize.png`; focus passes to the next window) |
| Closing a window removes its icon (and the icon when it was the last window) | yes (`gate2-image-after-close.png`) |
| Maximised window stops at the bar (exclusive zone honoured by KWin) | yes (`gate2-image-maximised.png`) |
| Killing the bar with SIGKILL: systemd brings it back, windows untouched, list repopulated | yes, 1.5 s measured in the dev loop (`RestartSec=1`); the image run printed the repopulated list () |
| A layer surface on KWin placed at the bottom edge, 48 px, exclusive | yes |
| Click injection | `uinput-click.py` creates an absolute pointer inside the VM (QEMU HMP `mouse_move` is relative only and unusable). Clicks therefore go through libinput, KWin and the layer surface, not around them |

Limits of this route:

- It is a KWin-private protocol and the one bug above shows it is not exercised much. Pin a KWin range in
  CI, and keep the D-Bus/KWin-script fallback designed (not built).
- No stacking order is used (the model orders icons by first-seen order). `stacking_order_changed_2` and
  `org_kde_plasma_stacking_order` exist for previews and the overview.
- Activation via `set_state(active|minimized, active)` works from a plain client: KWin did not apply focus
  stealing prevention to it.
- Virtual desktops and activities are ignored: a window on another desktop is still listed.
- `org_kde_plasma_window.set_minimized_geometry` is not called, so minimise has no genie target.

## Gate 1: what a KWin session without plasmashell lacks

Everything was probed on the image or the dev loop in the Alder session.

| Area | Result |
| --- | --- |
| KWin Wayland, DRM, XWayland, input | Works. KWin owns `org.kde.kglobalaccel` itself in 6.8, so global shortcuts and Alt+Tab work with no plasmashell and no `kglobalacceld`. |
| KScreen | Works (kded module, mode persisted, `kscreen-doctor` fine). `plasma-kscreen-osd.service` **aborts** (core dump) at start in the VM; no OSD on mode change. Probably the missing GPU or an output assumption; not investigated. |
| PowerDevil | Runs (`org.kde.Solid.PowerManagement`, `org.freedesktop.PowerManagement` owned). Its tray, battery popup and brightness OSD are plasmashell's, so absent. |
| Portals | `xdg-desktop-portal` + `-kde` + `-gtk` run. A `alder-portals.conf` (`default=kde;gtk`) is shipped, with the Settings interface routed to Alder's own backend (`alder.portal`), because the KDE backend answers colour scheme and accent from the Qt palette (Breeze blue). "Failed to register with host portal" lines in the journal for services started by systemd are noise from sandbox-less app ids. |
| Polkit agent | Works: `plasma-polkit-agent.service` showed the stock "Authentication Required" dialog for `pkexec` (`evidence/phase0/polkit-agent.png`, dev loop); the dialog gets a taskbar icon. |
| **Notifications** | **Missing.** Nothing owns `org.freedesktop.Notifications`. The D-Bus activation file `org.kde.plasma.Notifications.service` runs `plasma_waitforname org.freedesktop.Notifications`, which waits for plasmashell. `notify-send` then **blocks** (still blocked when killed at 40 s) and kdeconnect logs "Could not query capabilities from notifications server". Alder must ship its own daemon and shadow that service file, otherwise every app that notifies stalls. |
| **Lock screen** | KWin's locker works: `org.freedesktop.ScreenSaver.Lock` brings up `kscreenlocker_greet`, the stock clock plus password box, and typing the password unlocks (`evidence/phase0/lock-screen-stock.png`, dev loop). Two gaps: `loginctl lock-session` does **nothing** (presumably the logind `Lock` signal is handled on plasma's session side, not by KWin; not traced), so Alder must bridge `Lock` to `ScreenSaver.Lock`; and the greeter QML is loaded from `/usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen/`, i.e. it depends on the plasma-desktop package even though no Plasma shell runs. Theming means shipping an Alder look-and-feel package. The bar is not drawn over the lock screen. |
| **Wallpaper** | None: black. (Plasma's `plasma-wallpaper.service` is not started.) Alder draws it as a background layer surface, M1. |
| **Tray / StatusNotifier** | `org.kde.StatusNotifierWatcher` is owned by kded6 and apps register, but nothing displays items. Alder's bar needs a host. |
| **Keyboard shortcuts** | KWin's own work (Alt+Tab shown). Anything that was a plasmashell/krunner shortcut (Alt+Space, Meta opening a launcher) does not exist; volume/brightness OSDs are absent. Media and brightness keys were not tested. |
| Session management | `plasma-ksmserver`, `plasma-restoresession` and `kcminit` are not started: no session restore, and kcminit-applied settings (keyboard layout from `kxkbrc` is read by KWin itself and fine; touchpad via KWin; cursor theme untested) may be missing. Not tested: logout/shutdown UI (there is none; `loginctl terminate-session` or `systemctl reboot` only). |
| App menus, global menu | `org.kde.kappmenu` via kded works but nothing renders it. |
| Login, setup | `plasma-setup` and Plasma Login need the traps above; Plasma Login's greeter is Plasma-themed (Alder theme is a later task). |
| Crash behaviour | When KWin dies the wrapper restarts it, but every client dies with it. One KWin crash was seen (see Gate 2, item 2). `alder-workspace.target` is `BindsTo` the KWin service, so a *failed* restart ends the session. |

Defaults the Alder session must set itself because startplasma is not used: environment (done in
`alder-session`), `QT_QPA_PLATFORMTHEME`, icon theme / cursor theme / fonts via `kdeglobals` and
`gtk` settings, and the `WAYLAND_DISPLAY` name (it is `wayland-1` in this session, not `wayland-0`;
services started after KWin get it through the manager environment).

## What Alder must provide (in order of how soon a user notices)

1. A notification daemon plus a D-Bus service file that shadows Plasma's `org.freedesktop.Notifications`
   activation (otherwise apps that notify hang).
2. Wallpaper surface (background layer).
3. A logind `Lock` -> `ScreenSaver.Lock` bridge, an idle lock hook through PowerDevil's existing
   settings, and a themed lock-screen look-and-feel package (or accept Plasma's).
4. Tray host (SNI watcher is already there), OSD for volume/brightness (KScreen's OSD service crashes here).
5. A logout/shutdown surface.
6. Kcminit-equivalent: apply settings Plasma applies at startup that are not KWin's.
7. A launcher (not in scope here).

## Honest caveats

- Software rendering only (`virtio-vga`, llvmpipe); no GL/Vulkan, so effects, blur and the screencast
  protocol were not exercised (blur has been since, forced: see the findings below). GTK renders with `GSK_RENDERER=cairo` (set in the unit).
- Screenshots are QEMU `screendump`s: no pointer, no animation. Click evidence is the taskbar log plus the
  before/after screenshots.
- One VM boot of `kwin3` plus a few hours of dev-loop runs on `kwin1`. No soak test, no multi-monitor, no
  suspend/resume.
- The VM disk now tracks `10.0.2.2:5000/alder:kwin3`, not `:dev`. The A->B->A drill reinstalls from scratch,
  so it is unaffected, but `SKIP_INSTALL=1` would start from this state.

## Recommendations

1. Keep route A with `get_window_by_uuid`; file the missing `return` upstream (KWin
   `plasmawindowmanagement.cpp`, `get_window`), with the crash backtrace.
2. Correct the design text: access to `org_kde_plasma_window_management` is by being unsandboxed on 6.8, not by
   desktop-file declaration; add a CI test that binds it from a copied binary and a KWin-version guard.
3. Build the D-Bus/KWin-script fallback only if a KWin update breaks route A.
4. Next: notification daemon, wallpaper, lock bridge (these three make the session livable), then the v3
   taskbar styling from `tokens.json`, then workspaces via `org_kde_plasma_virtual_desktop`.
5. Port `crates/` and `image/Containerfile` and `image/dev/` into the public repo; the `Containerfile` already builds from the
   repository root.

## Findings from the Phase 1 session (KWin 6.8.4, GTK 4.24.2, Fedora 45 VM)

- **`ext-background-effect-v1` is advertised but may not blur.** KWin sends `capabilities(0)` while its blur effect is not loaded (the software-rendered VM). Check the `capabilities` event for the blur bit, not just the global. `alder-ui::frost::supported()` does, and the stylesheet falls back to the opaque `solid-*` colours. Blur on real hardware is unverified.
- **Why the VM shows a sharp desk behind the launcher (#1375; KWin 6.8.4, source and VM).** KWin's blur effect is supported but not loaded: `BlurEffect::enabledByDefault()` is false for a software renderer. The VM composites with OpenGL ES on llvmpipe, so `[Plugins] blurEnabled=true` and `loadEffect blur` are enough (`image/vm/vmctl.sh blur on`). KWin then sends the blur capability and GTK sends `set_blur_region` for the launcher: the desk behind the panel and the grid is blurred, light and dark ([evidence](evidence/launcher-blur/README.md)). Alder neither enables nor disables the effect, so on a GPU KWin's default loads it; that is not yet seen on hardware (#1355).
- **KWin ignores the blur radius a surface asks for (#1413).** One strength for every blurred surface, `[Effect-blur] BlurStrength`, 1 to 15, default 15, which is a Gaussian of sigma 75 px or more: a window behind the launcher vanishes into the wallpaper. The image sets 8, sigma 24 px, the design's `shell.blur` ([measurements](evidence/launcher-blur/README.md)). `kwriteconfig6 --delete` on this key writes `BlurStrength[$d]`, which hides the system default as well and gives 15 again.
- **The shell asks whether KWin can blur once, when a process starts.** Turning KWin's blur effect off in a running session leaves the panels translucent over a sharp desk until the shell restarts.
- **GTK 4.24 requests the blur itself.** A `backdrop-filter` in CSS makes GTK bind the manager and call `set_blur_region`. A second `get_background_effect` for the same surface is a protocol error (error 0, the shell exits). Do not add protocol code of our own.
- **Linking `libwayland-client` ahead of gtk4-layer-shell breaks layer surfaces** ("Failed to initialize layer surface"). Use the pure-Rust wayland-client backend (no `gdk4-wayland` `wayland_crate` feature) for any extra connection.
- **`org.freedesktop.Notifications` can be owned by our daemon** once Plasma's activation file of the same name is shadowed; `notify-send` returns at once and critical notifications stay up.
- **`loginctl lock-session` from ssh locks the ssh session**, not the graphical one; use `loginctl lock-session <id of the tty1 session>` or `lock-sessions`. A user service is outside the session scope, so `GetSessionByPID` fails: look the session up by `XDG_SESSION_ID` or the user's `Display` session. With the bridge, KWin's stock locker shows (unthemed).
- **SVG wallpapers render** through `gtk::Picture` (Cover) on a `Layer::Background` surface.

## Findings from the launcher (KWin 6.8.4, image `l2`)

- **Super alone is a global shortcut, not a `kwinrc` key.** The `[ModifierOnlyShortcuts]` group no longer exists in KWin 6.8 (`strings` on `libkwin` finds none; a `Meta=service,path,interface,method` entry in `/etc/xdg/kwinrc` and in `~/.config/kwinrc`, followed by `reconfigure`, never made KWin call D-Bus). KWin 6.8 contains kglobalacceld; a client registers `Qt::Key_Meta` (`0x01000022`) as a sequence with `org.kde.KGlobalAccel.doRegister` and `setShortcutKeys` (flags `SetPresent | NoAutoloading`), and KWin emits `globalShortcutPressed(component, action, timestamp)` on `/component/<component>`. `alder-launcher` does this, and a QEMU `sendkey meta_l` toggles the panel from the image. `a(ai)` is a list of one-field structs, not `aai`; getting it wrong is `UnknownMethod`.
- **A new window takes the keyboard from an exclusive overlay surface.** With the launcher open (`keyboard_interactivity = exclusive`, layer `overlay`), an app started from elsewhere got the focus and the typed text. Opening the launcher and picking an entry is unaffected, because the launcher hides itself before the app maps.
- **A fresh `GApplication` activates itself.** The resident service must run with `G_APPLICATION_IS_SERVICE`; without it the panel opened at login.
- **Actions over D-Bus are enough for the taskbar.** `gio::DBusActionGroup` on `dev.alderlinux.Launcher` gives the bar the toggles and a read-only `mode` state (for the pressed button) with no protocol of our own; listing the actions also activates the service.
- **Translucent panels need the blur capability, not the global.** `alder_ui::blur_enabled()` now asks `frost::supported()` as well; without it a `frost-panel` surface showed the unblurred window behind it in the VM.
- **`kcm_*.desktop` files are the System Settings pages** and `AppInfo::all()` returns them; they carry their own `Exec=systemsettings kcm_x`, so opening a settings result is launching its desktop file.

## Findings from the notification centre (KWin 6.8.4, GTK 4.24.2)

- **A parent that claims the click swallows its buttons' clicks.** A `GestureClick` on the card that calls `set_state(Claimed)` in `pressed` (to stop the veil behind it closing the panel) made every button inside it dead under real pointer input: the button hovered but never emitted `clicked`. The centre lets the veil test what was hit (`pick`) instead. Quick settings uses the claiming pattern for its card; its buttons should be checked under real clicks.
- **A resident presenter exports its state as `GAction`s.** `dev.alderlinux.Notifyd` (the same process as the toasts) exports `toggle` plus read-only `mode`, `count` and `dnd`; the taskbar reads them through `gio::DBusActionGroup`, as it does for the launcher and quick settings. `DBusActionGroup` emits `action-added` (not `state-changed`) for the initial state, so the bar syncs on both.
- **The history survives a `SIGKILL` of the presenter** because it is saved to `$XDG_STATE_HOME/alder/notifications.gv` after every change; systemd restarts the service in a second and it reloads. Ages are wall-clock seconds saved with each entry (the model's clock is monotonic).

## Findings from the tray (KWin 6.8.4, kded6 from Plasma 6.8.4, Fedora 45)

- **kded6 owns `org.kde.StatusNotifierWatcher` as a name, loaded or not.** With `autoload=false` for the module (`/etc/xdg/kded5rc` — KF6's kded still reads `kded5rc`, not `kded6rc`) `isModuleAutoloaded` says false, but the name stays with kded6 and the object `/StatusNotifierWatcher` does not exist (`UnknownObject`). So Alder cannot reliably "be" the watcher by racing kded for the name. `alder-tray` tries to own the name (it wins when kded is not running, verified by stopping `plasma-kded6`: items registered with the taskbar's own watcher, and an item whose app exits is unregistered), and otherwise calls `org.kde.kded6 /kded loadModule statusnotifierwatcher` and uses kded's watcher as a plain host. Both paths were exercised against nm-applet.
- **Items register in two forms.** Plasma apps pass their bus name (object path `/StatusNotifierItem`); libappindicator/ayatana apps (nm-applet) pass an object path and the sender is the bus name. The watcher lists `name + path`.
- **dbusmenu needs `AboutToShow(0)` before `GetLayout`**; nm-applet fills its menu then. `GtkPopoverMenu` from a `GMenuModel` renders labels, checkmarks, separators (as sections) and submenus; radio items are drawn as checks.
- **GtkPopover works as an `xdg_popup` of a layer-shell surface** (the chevron's popover and the item menu above it, one nested in the other), so no extra layer surface is needed.
- `IsStatusNotifierHostRegistered` is `true` from kded's module even with no host. Apps therefore never fall back to XEmbed on their own; items from XWayland apps need `xembedsniproxy` (an autostart entry in the image) and were not tested.

## Findings from window previews (KWin 6.8.4, software rendering, Fedora 45 VM)

- **`org.kde.KWin.ScreenShot2.CaptureWindow(uuid, options, fd)` works for the taskbar.** It takes the uuid that `window_with_uuid` already gives us (with braces: `{847bfc90-...}`), replies with `type/width/height/stride/format/scale` and writes the raw `QImage` bytes to the pipe passed as a unix fd, closing it at the end. It was allowed for the taskbar's systemd user service with no entry in `X-KDE-DBUS-Restricted-Interfaces`; whether a release session still allows it should be re-checked on every KWin bump. `format` was 18 (`Format_RGBA8888_Premultiplied`) here; `alder_kwin::thumbnail` reads 4, 5, 6 and 18 and returns `None` for anything else.
- **A minimised window is still captured** (KWin renders it off screen); only a refusal or an unknown format shows the app icon on the card.
- **GIO's `UnixFDList` keeps its own duplicate of the descriptor**: the read end never reaches end-of-file until the list is dropped, however the caller closes its copy. (A script that forgot this hung for ever.)
- **The captures are slow in the VM**: a 1900x1100 window takes a noticeable fraction of a second and, with three windows being captured every second, calls sometimes ran into the 4 s timeout until captures were not allowed to pile up (one in flight per window).
- **The live stream (#245) works on llvmpipe.** `zkde_screencast_unstable_v1` v6 is offered to an ordinary client; `stream_window(uuid, pointer = 0)` answers `created(node)` within a few ms, and a PipeWire stream on that node (raw video, BGRx, memfd buffers, no modifiers offered) delivers frames from a window that changes: the taskbar's card showed a typed number as it was typed, and a window that does not change sends one frame and then nothing (so a quiet card keeps its last picture). `alder-screencast` does it; the stills stay as the fallback when a stream fails, closes or sends nothing in 3 s. A killed PipeWire daemon is reported as a connection error and the card goes back to stills. Not measured: real GPUs (dmabuf buffers, cost with several cards, idle cost), which is the follow-up.
- **A `GtkPicture` asks for the size of its paintable**, so a window picture made the popover as big as the window; the card holds it in a `GtkScrolledWindow` that does not propagate its child's size, and the picture is drawn contained.
- **Popover calls re-enter the app.** `popup()`, `popdown()` and `set_parent()` can deliver the pointer's enter/leave events synchronously; holding the shell's `RefCell` across them panicked on the first test (a core dump, restarted by systemd in a second). Widget calls are made with no borrow held.

## Findings from the lock screen (KWin 6.8.4 / kscreenlocker 6.8.4, Fedora 45)

- **The locker takes its screen from the *shell* package, not from a look-and-feel package.** `kscreenlocker_greet` loads `<shell package>/contents/lockscreen/LockScreen.qml`; the shell package is named by the `PLASMA_DEFAULT_SHELL` environment variable (default `org.kde.plasma.desktop`, i.e. the plasma-desktop package even though no Plasma shell runs). The `[KDE] LookAndFeelPackage` in `kdeglobals` and `[Greeter] Theme` in `kscreenlockerrc` change nothing. Alder ships a minimal `Plasma/Shell` package, `org.alder.shell` (`usr/share/plasma/shells/org.alder.shell/`), and `alder-session` exports `PLASMA_DEFAULT_SHELL=org.alder.shell` before it hands the environment to the user manager, so KWin (and the greeter it starts) inherits it.
- **The package must carry `"X-Plasma-APIVersion": "2"`**; without it the greeter logs `Lockscreen QML outdated, falling back to default` and loads the stock screen from plasma-desktop, with no other sign that the package was found.
- **The greeter's contract** (what `LockScreen.qml` must provide): `notification`, `clearPassword()`, `notificationRepeated()`, `viewVisible`; context properties `authenticator` (`respond()`, `startAuthenticating()`, `failed(kind)`, `succeeded()`), `kscreenlocker_userName`, `kscreenlocker_userImage`; `Qt.quit()` on success.
- **Qt's SVG renderer ignores SVG filters**, which the wallpaper's fog and grain are made of: loaded as an `Image` it reports `Ready` and draws near-black. The image build rasterises `fen-dawn.svg` once with librsvg (stage `lockpaper`, 2560x1600) and the lock screen draws the PNG.
- **Shader effects (`FastBlur`) draw nothing under the VM's software renderer** (the stock screen's blurred wallpaper was black here too), so the lock screen has no blur: it dims the wallpaper with the `scrim` token. A blur is worth trying on real graphics, where it can be checked.
- **Do not kill the greeter to reload it.** Two quick `SIGTERM`s make KWin conclude the locker is broken ("unlocking is not possible anymore", needs `loginctl unlock-session N` from a tty or ssh). Unlock with `loginctl unlock-sessions`, then lock again.
- **Testing in the dev VM**: the environment variable is read when KWin starts, so a new session is needed. Stop `plasmalogin`, stop the user's `alder-workspace.target` and `plasma-kwin_wayland.service`, `unset-environment WAYLAND_DISPLAY DISPLAY XAUTHORITY`, start `plasmalogin` (a KWin left over from the old session makes the new one run nested, and the screen stays blank).
- **`startAuthenticating()` is not one call** (#1426). The first one only starts the PAM worker process; PAM is reached by a later call, once the worker is up, and a `respond()` before PAM has asked for the password is thrown away (`no pending prompt`). The screen asks again every second while the card is up, as upstream's does, and Enter is held until `promptForSecretChanged`.
- **The key that wakes a dark screen never reaches the greeter.** KWin's DPMS filter consumes it (`dpmsinputeventfilter.cpp`), so a password typed straight into a dark screen is one character short. Alder turns the display off after 60 s idle on mains, and Escape on the lock screen turns it off at once. Keys typed while only the card is down do arrive: the field keeps the keyboard.
- **The lock screen is not in the v3 mockups** (#242 draws it); this one is built from the tokens: the clock in Fraunces (the brand serif, the one allowed place), Inter elsewhere, the `frost-panel` card, `accent` for the unlock button and focus, `danger-text` and `warn-text` for the wrong-password and Caps Lock line. `tools/build-lock-tokens.mjs` writes `Tokens.qml` from `tokens.json`, and CI fails if the committed copy is stale. Not done: the dark palette was not exercised (the VM runs the light scheme), the keyboard-layout chip needs two layouts, fingerprint and the login screen (#121's other half, for Plasma Login Manager) are not started.

## Dead keys and compose (#1472)

GTK 4.20 and later compose nothing in the Wayland input context; KWin composes only through an input method, and Alder starts none. So `alder-session` sets `GTK_IM_MODULE=simple`, GTK's own composing context, at sign-in (`image/rootfs/usr/libexec/alder-gtk-compose`).

It is not set when any of these holds:

| What | How the session sees it |
| --- | --- |
| The person's own `GTK_IM_MODULE`, any value, empty included | set in the session's environment (PAM, `~/.bash_profile`) or in the user manager's (`environment.d`) |
| KWin's input method | `kreadconfig6 --file kwinrc --group Wayland --key InputMethod` is not empty |
| Fcitx or IBus running | a process of the user named `fcitx5` or `ibus-daemon` |
| Fcitx or IBus about to start | an entry in `~/.config/autostart` or `/etc/xdg/autostart` whose `Exec` names it, unless `Hidden=true` |

It is decided once, at sign-in: an input method turned on later counts from the next one. An input method started some other way (a shell, a unit of the person's own that starts after sign-in) is not seen; set `GTK_IM_MODULE` in `environment.d` for it. A `gtk-im-module` line in GTK's `settings.ini` is not read, and the variable overrides it; Alder generates that file.

**Lost while it is set:** GTK apps talk to no input method, so no on-screen keyboard appears for them and nothing they are not composing themselves (CJK) can be typed. Touch and CJK are #1489. Qt apps are not affected.

Plasma's keyboard as the input method was tried and dropped: about 210 MB, and it composes nothing in terminals (#1482).
