# Configuration reference

<!-- Generated from the schemas by `cargo xtask config-docs`. Do not edit. -->

Alder is pre-alpha: these keys are not stable until a release reads them.

Alder's whole desktop is configured in plain text files in `~/.config/alder`, one file per area. Any dotfiles tool can carry that folder from one machine to another.

- **Where.** `~/.config/alder/<area>.toml` is yours. `/etc/alder/<area>.toml` is an administrator's, and the image's defaults are in `/usr/share/alder/defaults`. Your file wins over the administrator's, which wins over the image's.
- **Every key is optional.** A key you leave out has its default. A file that is missing or empty is the defaults.
- **A mistake is not a failure.** A key with a wrong value is ignored and the desk keeps the last good value; Alder says which file, line and key, and where to fix it. A whole file that does not parse is skipped the same way.
- **Changes apply live.** Save the file and the desk follows; nothing needs a restart.
- **Dotfiles.** Keep the TOML files. Do not keep the derived files listed below: they are regenerated at sign-in and on every change. `alder-config` reads and writes these files from a terminal.

Settings, the shell and the apps read and write the same files. Settings keeps your comments and your layout when it changes a value.

## appearance.toml

`~/.config/alder/appearance.toml`. A complete file, every key at its default:

```toml
style = "light"
frost = true
accent = "copper"
icon_theme = "Alder"

[fonts]
interface = "Inter 10"
document = "Inter 11"
monospace = "JetBrains Mono 10"
scale = 1.0
hinting = "slight"
antialiasing = "grayscale"

[cursor]
theme = "breeze_cursors"
size = 24

[wallpaper]
mood = "automatic"
file = ""
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `style` | one of `light`, `dark`, `auto` | `"light"` | The colour style of the desk and every app: "light", "dark", or "auto" to follow the sun (dark from an hour before sunset to sunrise). |  |
| `frost` | true or false | `true` | Whether the taskbar and panels are frosted (translucent). Off makes them opaque; windows are always opaque. |  |
| `accent` | the name of an accent | `"copper"` | The accent colour, by name. |  |
| `icon_theme` | text | `"Alder"` | The icon theme, by its folder name under /usr/share/icons. |  |
| `fonts.interface` | font, `Family Size` | `"Inter 10"` | The font of controls and menus, with its size in points. |  |
| `fonts.document` | font, `Family Size` | `"Inter 11"` | The font for reading and writing documents, with its size in points. |  |
| `fonts.monospace` | font, `Family Size` | `"JetBrains Mono 10"` | The fixed-width font of terminals and code, with its size in points. |  |
| `fonts.scale` | number, 0.5 to 3 | `1.0` | Scales all text: 1.0 is the sizes above, 1.25 is a quarter larger. |  |
| `fonts.hinting` | one of `none`, `slight`, `medium`, `full` | `"slight"` | How strongly glyph outlines are fitted to the pixel grid. |  |
| `fonts.antialiasing` | one of `none`, `grayscale`, `rgba` | `"grayscale"` | How glyph edges are smoothed: "rgba" uses the screen's sub-pixels. |  |
| `cursor.theme` | text | `"breeze_cursors"` | The cursor theme, by its folder name under /usr/share/icons. |  |
| `cursor.size` | whole number, 8 to 128 | `24` | The cursor's size in pixels. |  |
| `wallpaper.mood` | one of `automatic`, `dawn`, `dusk`, `night` | `"automatic"` | Which of the desk's wallpapers to show: "automatic" follows the time of day. |  |
| `wallpaper.file` | path (empty means none) | `""` | A picture of your own to show instead (empty: the desk's wallpapers). |  |

## desk.toml

`~/.config/alder/desk.toml`. A complete file, every key at its default:

```toml
[taskbar]
pins = ["dev.alderlinux.Files", "dev.alderlinux.Terminal", "dev.alderlinux.Editor", "dev.alderlinux.Settings"]
grid_button = true
pager_names = false
battery_percent = false

[launcher]
files = true
recents = true
windows = true
groves = true

[quick_settings]
tiles = ["wifi", "bluetooth", "do_not_disturb", "night_light", "dark_style", "power_profile"]

[windows]
buttons_left = ["menu", "on_all_desktops"]
buttons_right = ["minimize", "maximize", "close"]
double_click = "maximize"
middle_click = "none"
focus = "click"
snapping = true
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `taskbar.pins` | list of application id | `["dev.alderlinux.Files", "dev.alderlinux.Terminal", "dev.alderlinux.Editor", "dev.alderlinux.Settings"]` | The apps pinned to the taskbar, in order, by application id. |  |
| `taskbar.grid_button` | true or false | `true` | Whether the taskbar has the grid button that opens the full-screen grid of every app. |  |
| `taskbar.pager_names` | true or false | `false` | Whether the taskbar's pager names every workspace instead of showing the others as dots. |  |
| `taskbar.battery_percent` | true or false | `false` | Whether the taskbar shows the battery's percentage beside its glyph. |  |
| `launcher.files` | true or false | `true` | Whether the launcher searches your files. |  |
| `launcher.recents` | true or false | `true` | Whether the launcher's start page shows the files you opened recently, from the desktop's recent-files list. Off, the start page shows only open windows. |  |
| `launcher.windows` | true or false | `true` | Whether the launcher lists open windows. |  |
| `launcher.groves` | true or false | `true` | Whether the launcher lists your groves and what each can open. |  |
| `quick_settings.tiles` | list of one of `wifi`, `bluetooth`, `do_not_disturb`, `night_light`, `dark_style`, `power_profile` | `["wifi", "bluetooth", "do_not_disturb", "night_light", "dark_style", "power_profile"]` | The tiles of the quick settings panel, in order. |  |
| `windows.buttons_left` | list of one of `menu`, `on_all_desktops`, `keep_above`, `keep_below`, `shade`, `help`, `minimize`, `maximize`, `close` | `["menu", "on_all_desktops"]` | The title-bar buttons on the left, in order. |  |
| `windows.buttons_right` | list of one of `menu`, `on_all_desktops`, `keep_above`, `keep_below`, `shade`, `help`, `minimize`, `maximize`, `close` | `["minimize", "maximize", "close"]` | The title-bar buttons on the right, in order. |  |
| `windows.double_click` | one of `maximize`, `minimize`, `shade`, `lower`, `none` | `"maximize"` | What double-clicking a title bar does. |  |
| `windows.middle_click` | one of `none`, `lower`, `shade`, `close` | `"none"` | What middle-clicking a title bar does. |  |
| `windows.focus` | one of `click`, `follows_mouse`, `under_mouse`, `strictly_under_mouse` | `"click"` | How a window gets focus: by a click, or by the pointer. |  |
| `windows.snapping` | true or false | `true` | Whether dragging a window to a screen edge tiles it. |  |

## input.toml

`~/.config/alder/input.toml`. A complete file, every key at its default:

```toml
[keyboard]
layouts = ["us"]
switch = "alt_shift"
repeat_delay = 600
repeat_rate = 25.0

[pointer]
speed = 0.0
acceleration = "adaptive"
left_handed = false

[touchpad]
tap_to_click = "default"
natural_scrolling = "default"
speed = 0.0
disable_while_typing = "default"
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `keyboard.layouts` | list of text | `["us"]` | The keyboard layouts, as "layout" or "layout(variant)", such as "de(nodeadkeys)". |  |
| `keyboard.switch` | one of `alt_shift`, `ctrl_shift`, `super_space`, `caps_lock`, `none` | `"alt_shift"` | The shortcut that switches between layouts. |  |
| `keyboard.repeat_delay` | whole number, 100 to 2000 | `600` | Milliseconds a key is held before it repeats. |  |
| `keyboard.repeat_rate` | number, 1 to 100 | `25.0` | Repeats per second while a key is held. |  |
| `pointer.speed` | number, -1 to 1 | `0.0` | Pointer speed from -1 (slowest) to 1 (fastest). |  |
| `pointer.acceleration` | one of `adaptive`, `flat` | `"adaptive"` | "adaptive" speeds the pointer up with the hand; "flat" does not. |  |
| `pointer.left_handed` | true or false | `false` | Swaps the primary and secondary buttons. |  |
| `touchpad.tap_to_click` | one of `default`, `on`, `off` | `"default"` | Tapping the touchpad clicks. |  |
| `touchpad.natural_scrolling` | one of `default`, `on`, `off` | `"default"` | Content follows the fingers, as on a phone. |  |
| `touchpad.speed` | number, -1 to 1 | `0.0` | Touchpad speed from -1 (slowest) to 1 (fastest). |  |
| `touchpad.disable_while_typing` | one of `default`, `on`, `off` | `"default"` | The touchpad ignores the palm while you type. |  |

## keys.toml

`~/.config/alder/keys.toml`. A complete file, every key at its default:

```toml
[keys]
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `keys` | table of key chord, or `none` | empty | Shortcuts that differ from the defaults: a command id and a chord, or "none" to unbind. |  |

## power.toml

`~/.config/alder/power.toml`. A complete file, every key at its default:

```toml
lid = "sleep"
power_button = "ask"

[screen_off]
battery = 5
plugged_in = 10

[sleep]
battery = 15
plugged_in = 0
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `lid` | one of `sleep`, `screen_off`, `lock`, `nothing` | `"sleep"` | What closing the lid does. With another display connected the computer keeps running. |  |
| `power_button` | one of `ask`, `sleep`, `shut_down`, `nothing` | `"ask"` | What pressing the power button does. |  |
| `screen_off.battery` | whole number, 0 to 1440 | `5` | Minutes without input before the screen turns off on battery; 0 never. |  |
| `screen_off.plugged_in` | whole number, 0 to 1440 | `10` | Minutes without input before the screen turns off when plugged in, which a computer without a battery always is; 0 never. |  |
| `sleep.battery` | whole number, 0 to 1440 | `15` | Minutes without input before the computer sleeps on battery; 0 never. |  |
| `sleep.plugged_in` | whole number, 0 to 1440 | `0` | Minutes without input before the computer sleeps when plugged in; 0 never. |  |

## backup.toml

`~/.config/alder/backup.toml`. A complete file, every key at its default:

```toml
when_connected = false

[location]
drive = ""
volume = 0
folder = ""

[exclude]
rules = ["caches", "trash", "tagged_cache_folders", "node_modules", "flatpak_apps"]
folders = []
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `when_connected` | true or false | `false` | Back up when the drive is connected. |  |
| `location.drive` | text | `""` | The drive that holds the backup: its filesystem UUID, as `lsblk -f` shows it (or `id:` and the drive's own number in hex when it has none). Empty: none chosen. |  |
| `location.volume` | whole number, 0 or more | `0` | Replaced by `location.drive`; an old file with this number is read once and rewritten (0: none chosen). |  |
| `location.folder` | path (empty means none) | `""` | The folder on that drive, from the drive's own root (empty: none chosen). |  |
| `exclude.rules` | list of one of `caches`, `trash`, `tagged_cache_folders`, `node_modules`, `flatpak_apps` | `["caches", "trash", "tagged_cache_folders", "node_modules", "flatpak_apps"]` | What is left out of the backup, by rule. |  |
| `exclude.folders` | list of path (empty means none) | `[]` | Folders of your own to leave out, from your home folder (such as "/Videos"). |  |

## apps/editor.toml

`~/.config/alder/apps/editor.toml`. A complete file, every key at its default:

```toml
[files]
save_as_you_type = true
keep_untitled = true
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `files.save_as_you_type` | true or false | `true` | Write a file a moment after you stop typing. Off: Ctrl+S saves, and drafts still keep your text. |  |
| `files.keep_untitled` | true or false | `true` | Keep documents that have no file when Editor quits. |  |

## apps/files.toml

`~/.config/alder/apps/files.toml`. A complete file, every key at its default:

```toml
[git]
show = true
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `git.show` | true or false | `true` | Show the project row, Git badges and ignored entries dimmed. |  |

## apps/terminal.toml

`~/.config/alder/apps/terminal.toml`. A complete file, every key at its default:

```toml
[tabs]
when-stopped = "start"
without-grove = "host"
colour-by-grove = true

[text]
font = ""
size = 13.5
ligatures = true

[colours]
theme = "desk"

[cursor]
shape = "block"
blink = false

[commands]
marks = true
notify = true
notify-after = 10

[scrollback]
lines = 10000
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `tabs.when-stopped` | one of `start`, `ask` | `"start"` | A tab in a stopped grove: "start" the grove, or "ask" first. |  |
| `tabs.without-grove` | one of `host`, `groves` | `"host"` | With no grove: "host" opens Alder (system) and offers to make a grove, "groves" opens Groves. |  |
| `tabs.colour-by-grove` | true or false | `true` | Colour the line under the current tab, and the split labels, by grove. |  |
| `text.font` | text | `""` | The text family; empty is Alder's mono family. |  |
| `text.size` | number, 6 to 72 | `13.5` | The text size in points. Ctrl+ and Ctrl- change one window and are not saved. |  |
| `text.ligatures` | true or false | `true` | Draw ligatures where the font has them. |  |
| `colours.theme` | one of `desk`, `light`, `dark` | `"desk"` | "desk" follows the desk; "light" is Alder Light; "dark" is Alder Dark. |  |
| `cursor.shape` | one of `block`, `bar`, `underline` | `"block"` | The cursor: "block", "bar" or "underline". |  |
| `cursor.blink` | true or false | `false` | Blink the cursor; it stops after 10 seconds without typing. |  |
| `commands.marks` | true or false | `true` | The gutter: each command's status, and its time when over a second. |  |
| `commands.notify` | true or false | `true` | Notify when a command finishes in a hidden tab. |  |
| `commands.notify-after` | whole number, 0 to 86400 | `10` | Seconds a command must have run before it notifies. |  |
| `scrollback.lines` | whole number, 0 to 1000000 | `10000` | Lines kept above the screen. |  |

## apps/welcome.toml

`~/.config/alder/apps/welcome.toml`. A complete file, every key at its default:

```toml
show_at_sign_in = true
```

| Key | Type | Default | What it does | Earlier names |
| --- | --- | --- | --- | --- |
| `show_at_sign_in` | true or false | `true` | Open Welcome when I sign in. The switch at the foot of the window. |  |

## Derived files

Alder writes these from your settings. Keep the settings, not these.

| File or key | Format | From | Alder owns |
| --- | --- | --- | --- |
| `~/.config/gtk-4.0/gtk.css` | CSS | appearance: accent | whole file |
| `~/.config/gtk-3.0/gtk.css` | CSS | appearance: style, accent | whole file |
| `~/.config/gtk-4.0/settings.ini` | INI | appearance: style, icon_theme, fonts.*, cursor.*; desk: windows.buttons_* | whole file |
| `~/.config/gtk-3.0/settings.ini` | INI | appearance: style, icon_theme, fonts.*, cursor.*; desk: windows.buttons_* | whole file |
| `~/.local/share/color-schemes/AlderLight.colors` | INI | appearance: accent | whole file |
| `~/.local/share/color-schemes/AlderDark.colors` | INI | appearance: accent | whole file |
| `kdeglobals [General] font, menuFont, toolBarFont, fixed; [WM] activeFont, inactiveFont` | INI | appearance: fonts.interface, fonts.monospace | named keys |
| `kdeglobals [General] XftAntialias, XftHintStyle, XftSubPixel` | INI | appearance: fonts.antialiasing, fonts.hinting | named keys |
| `kdeglobals [Icons] Theme` | INI | appearance: icon_theme | named keys |
| `kcminputrc [Mouse] cursorTheme, cursorSize` | INI | appearance: cursor.theme, cursor.size | named keys |
| `kcminputrc [Keyboard] RepeatDelay, RepeatRate` | INI | input: keyboard.repeat_delay, keyboard.repeat_rate | named keys |
| `kxkbrc [Layout] Use, LayoutList, VariantList, Options` | INI | input: keyboard.layouts, keyboard.switch | named keys |
| `kwinrc [org.kde.kdecoration2] ButtonsOnLeft, ButtonsOnRight` | INI | desk: windows.buttons_left, windows.buttons_right | named keys |
| `kwinrc [Windows] FocusPolicy, TitlebarDoubleClickCommand, CommandTitlebarWheel` | INI | desk: windows.focus, windows.double_click, windows.middle_click | named keys |
| `kwinrc [Windows] ElectricBorderMaximize, ElectricBorderTiling` | INI | desk: windows.snapping | named keys |
| `powerdevilrc screen off, sleep, lid and power button keys` | INI | power: screen_off.*, sleep.*, lid, power_button | named keys |
| `gsettings org.gnome.desktop.interface color-scheme, gtk-theme, accent-color` | GSettings | appearance: style, accent | named keys |
| `gsettings org.gnome.desktop.interface font-name, document-font-name, monospace-font-name, text-scaling-factor, font-antialiasing, font-hinting, icon-theme, cursor-theme, cursor-size` | GSettings | appearance: fonts.*, icon_theme, cursor.* | named keys |
| `gsettings org.gnome.desktop.wm.preferences button-layout` | GSettings | desk: windows.buttons_left, windows.buttons_right | named keys |
| `KWin InputDevice properties (pointer and touchpad, live, per device)` | D-Bus | input: pointer.*, touchpad.* | named keys |

`alder-config derived` prints this table.

## What is not here

- **Default apps** are `~/.config/mimeapps.list`.
- **Startup apps** are `~/.config/autostart/*.desktop`.
- **Displays** (arrangement, scale, refresh rate) are KScreen's.
- **Networks, paired devices, sound devices and power profiles** belong to NetworkManager, BlueZ, PipeWire and power-profiles-daemon; Settings talks to them.
- **State** such as window sizes, recent files and history is not configuration and is not kept here.
