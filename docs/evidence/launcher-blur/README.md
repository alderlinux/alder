# Blur behind the launcher and the app grid (#1375)

The dev VM at 1728x1080 (the mockups' logical size), KWin 6.8.4, GTK 4.24.2, llvmpipe, image built
from the #1111 branch (the launcher's stylesheet rules for blur are the same as on `main`). The
clock was set to the mockup's time so the wallpaper is the morning one.

- `blur.png`, with KWin's blur effect loaded (`image/vm/vmctl.sh blur on`). Top: mock 04, the VM's launcher. Middle: mock 04b,
  the VM's app grid. Bottom: launcher and grid in the dark style.
- `no-blur.png`, KWin's blur effect unloaded and the shell restarted: launcher and grid, light then
  dark. The panel is opaque and the desk dimmed; text stays readable.
- `two-rows.png`: nine pinned apps wrap after seven. Mock 04 has two rows because it pins fourteen;
  the default has four (`taskbar.pins`).

Not run: a GPU. How strong the blur is, and what it costs, is for the owner's machine (#1355).
