# Theme evidence

Screenshots from the development VM (a development image, with the changes of the pull request deployed into a transient `bootc usr-overlay`, not a rebuilt image).

| File | What it shows | Issue |
| --- | --- | --- |
| `p63-gtk-apps-copper.png` | GNOME Calculator and Text Editor started after `alder-appearance sync` wrote `~/.config/gtk-4.0/gtk.css`, with no session restart. The suggested-action button is copper `#B85C2A`, windows are paper. Beside the mockup [`p0-3-theme.png`](../../../design/mockups/p0-3-theme.png). The editor's text area is white because GtkSourceView draws its own style scheme (the Editor's style is #383). | #63 |
