# A long pinned name takes a second line (#1412)

The dev VM at 1920x1200, the launcher built from this change on an image from the #1374 branch.

- `pinned.png`: the default pins, then nine pins with long names. "System Settings" is KDE's app
  under its own name until Alder's Settings ships. The panel's footer is inside the panel.

A first version let GTK wrap the label. The panel was then sized for one line and its footer fell
outside (`Trying to measure GtkBox for height of 591, but it needs at least 621`), with a flow box
and with a grid alike, so the break is made in the model (`name_lines`).
