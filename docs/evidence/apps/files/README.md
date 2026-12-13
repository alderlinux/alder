# Files · Home (#398)

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `home` | Light (checked first) | [home-light.png](home-light.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) |
| `home` | Warm charcoal (default dark) | [home-dark.png](home-dark.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) for structure; the reference is light |

These are headless GTK windows at 1300 × 828, scale 1, not a booted Alder
session. The reference also shows the desktop, wallpaper, window shadow and
panel. The comparison here is of the window interior.

## Comparison

- Home is selected in Places. Four groves have monograms and state dots;
  Devices, Network and the pinned Trash (12) follow. The path shows Home,
  Grid is active, and the caption reads **IN HOME** with **Name ↓ · folders
  first**. The six-column grid has the same 17 names, order and secondary
  lines, including the Projects star. Pictures has the soft selection fill,
  its name on the accent, and the 1,206-item selection summary. The left
  status reads **9 folders, 8 files · 212 GB free of 512 GB**.
- Continue and thumbnails are outside #398. The grid therefore starts higher
  and leaves more paper beneath it. Files use theme MIME icons, without the
  mockup's previews, type badges or movie duration. There is no pointer over
  `tax-return-2025.pdf` in these captures.
- The installed Alder folder shapes, shading, glyphs and glyph colours differ
  from the drawing. Projects uses a symbolic repository emblem and an outline
  star. Groves uses the themed symbolic folder in the Fen dye with the boxes
  glyph, not the reference's filled teal folder ([#895](https://github.com/alderlinux/alder/issues/895)).
- The kit brand shows the theme folder rather than the orange app tile and
  has no trailing square-plus. The kit displays Grid and List as adjacent
  tools, not one segmented background. The Trash count is a badge. The
  sidebar and header are slightly narrower and shorter; section spacing,
  tile padding, label weights, sort text, window buttons and icon proportions
  reflect the kit and GTK rather than the HTML drawing.
- Unavailable actions are visibly dimmed: Recents, Starred, eject, Network,
  Trash, Search, List, Details and Menu. Only in-memory folders open. Trying
  to open a sample file shows a toast instead of starting another app.

## Reproduce

From the repository root, using the Fedora development container with the
image's generated Alder icon theme on the data search path:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/shotcache -e XDG_DATA_DIRS=/src/image/rootfs/usr/share:/usr/local/share:/usr/share'
image/vm/dev-build.sh build --locked -p alder-files --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/files/home-$scheme.png" \
    --size 1300x828 --bus -- target/debug/alder-files --scheme "$scheme" --fixture home
done
```

For the keyboard check, use a separate `--out` under `target/` and insert
`--then 'wtype -k Shift_L -s 100 -k Left -s 100 -k Return -s 350 -k BackSpace -s 300 -M alt -k Left -m alt'`
before `--`. From Pictures, Left selects Music, Enter opens it, Backspace
returns to Home, and Alt+Left returns to Music (214 files). Appending
`-s 350 -M alt -k Right -m alt` returns to Home. The initial Shift lets the
virtual keyboard acquire focus. From a fresh Home, Down, Up, Right, Down,
Enter selects `keymap.svg` and displays the sample-file toast.
