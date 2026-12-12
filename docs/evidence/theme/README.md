# Theme evidence

Screenshots from the development VM (a development image, with the changes of the pull request deployed into a transient `bootc usr-overlay`, not a rebuilt image).

| File | What it shows | Issue |
| --- | --- | --- |
| `p63-gtk-apps-copper.png` | GNOME Calculator and Text Editor started after `alder-appearance sync` wrote `~/.config/gtk-4.0/gtk.css`, with no session restart. The suggested-action button is copper `#B85C2A`, windows are paper. Beside the mockup [`p0-3-theme.png`](../../../design/mockups/p0-3-theme.png). The editor's text area is white because GtkSourceView draws its own style scheme (the Editor's style is #383). | #63 |
| `p123-style-light.png`, `p123-style-dark.png` | The same session before and after `alder-appearance set style dark`: the running Calculator and Text Editor (libadwaita), the taskbar (Alder's stylesheet) and the window title bars (KWin, from the generated KDE colour scheme) all switch in one step. Apps already open keep their old accent or dark palette if those change (GTK does not reload `gtk.css`); light and dark are live because both live in the file under `prefers-color-scheme`. | #123 |
