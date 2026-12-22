# The jump list with recent files, against 08i (#687)

Shots of the taskbar jump list with the `Recents` port fed three files (`tools/shot-fixtures/recents.sh`, which writes a `recently-used.xbel`): `2026-12-12-jump-list-recents-light.png` and `-dark.png`. Command, from `docs/design-parity.md`, with `--with /src/tools/shot-fixtures/recents.sh` added (and `dark.sh` for the dark one). Newest first, at most five, files that are present.

Against `design/mockups/08i-groves-in-the-shell.png`:

- 08i draws the **Groves icon's** menu ("Open a terminal in" with each grove, New grove, Update all, Unpin, Close window). That is the Groves app's own entry and waits on Groves serving a menu over D-Bus (the mockup says so: "the interface is not decided"). It is not part of this jump list.
- The jump list of any other app (New Window, the app's actions, Open in rows of its grove, recents, Pin or Unpin) has no mockup of its own; it follows 08i's menu: group separators, row height, shell ink, the panel.
- Not drawn yet: row icons (08i has one for Unpin and Close), the Close window row for a running app, and the grove chip on Open in rows.

# The launcher's grove rows and chip (#626)

Built by #641 and #644; shots now: `2026-12-12-launcher-grove-rows-light.png` and `-dark.png` (the command is in `docs/design-parity.md`, with `tools/shot-fixtures/dark.sh` for dark). The grove `rust` is a result with its monogram, its job on the right ("Open in Terminal"); the app exported from it and the Open row carry the grove chip, as in 08e and 08i. The VM runs of #626 are in `2026-12-12-jump-list-and-launches-vm.md` (launcher, pinned app, grove app) and `2026-12-12-quick-settings-gear-opens-settings-vm.png` (a settings page from quick settings, after #719).
