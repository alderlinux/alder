# The jump list with recent files, against 08i (#687)

Shots of the taskbar jump list with the `Recents` port fed three files (`tools/shot-fixtures/recents.sh`, which writes a `recently-used.xbel`): `2026-12-12-jump-list-recents-light.png` and `-dark.png`. Command, from `docs/design-parity.md`, with `--with /src/tools/shot-fixtures/recents.sh` added (and `dark.sh` for the dark one). Newest first, at most five, files that are present.

Against `design/mockups/08i-groves-in-the-shell.png`:

- 08i draws the **Groves icon's** menu ("Open a terminal in" with each grove, New grove, Update all, Unpin, Close window). That is the Groves app's own entry and waits on Groves serving a menu over D-Bus (the mockup says so: "the interface is not decided"). It is not part of this jump list.
- The jump list of any other app (New Window, the app's actions, Open in rows of its grove, recents, Pin or Unpin) has no mockup of its own; it follows 08i's menu: group separators, row height, shell ink, the panel.
- Not drawn yet: row icons (08i has one for Unpin and Close), the Close window row for a running app, and the grove chip on Open in rows.
