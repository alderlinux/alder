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

## The strength (#1413)

The captures above had no window open, which hid this: at KWin's default blur strength of 15 a
window behind the launcher is blurred away. The image now sets `BlurStrength=8`
(`/etc/xdg/kwinrc`).

Measured in the dev VM (1920x1200, a Files window open): the desk outside the panel was compared,
in luma and after the best linear fit (so tint and saturation do not count), with the unblurred
capture run through ffmpeg's Gaussian blur.

| KWin strength | closest Gaussian sigma |
| --- | --- |
| 4 | 9 px |
| 5 | 12 px |
| 6, 7 | 18 px |
| 8 | 24 px |
| 9 | 30 px |
| 10 | 36 px |
| 11 | 45 px |
| 12 | 54 px |
| 15 (KWin's default) | 75 px (the widest tried) |

- `strength.png`: mock 04; the VM with strength 8; with 15; with 8 in the dark style.
- `strength-grid.png`: the app grid with strength 8.

The shader is the same on a GPU. Not run there (#1355).
