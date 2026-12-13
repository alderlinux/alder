# Files · Home and project list

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `home` | Light (checked first) | [home-light.png](home-light.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) |
| `home` | Warm charcoal (default dark) | [home-dark.png](home-dark.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) for structure; the reference is light |
| `project` | Light (checked first) | [project-light.png](project-light.png) | [15b-files-project-list.png](../../../../design/mockups/15b-files-project-list.png), list area |
| `project` | Warm charcoal (default dark) | [project-dark.png](project-dark.png) | [15b-files-project-list.png](../../../../design/mockups/15b-files-project-list.png), list structure; the reference is light |

These are headless GTK windows at 1300 × 828, scale 1, not a booted Alder
session. The reference also shows the desktop, wallpaper, window shadow and
panel. The comparison here is of the window interior.

## Live local folders (#399)

| Local Home, no `--fixture` | Light (checked first) | Warm charcoal |
| --- | --- | --- |
| [15-files-home.png](../../../../design/mockups/15-files-home.png) | [live-light.png](live-light.png) | [live-dark.png](live-dark.png) |

Captured with `grim` in disposable headless Sway (Fedora build container,
private session bus, 1300 × 828 fullscreen, Cairo). Use a fresh temporary HOME
and separate temporary XDG data, config and cache directories. Create the nine
folders and eight sparse files of the Home sample in that HOME, using the names
and byte sizes in `apps/files/model/src/fixtures.rs`. Add a hidden `.private`
folder. Run the fixture-enabled development binary **without** `--fixture`,
once with `--scheme light` and once with `--scheme dark`. This uses development
icons but the live ports. Mount names and capacity depend on the machine.

Compared with 15, no tile starts selected, and Back and Forward start disabled.
Devices shows the container mounts and available space, not the drawn laptop
and USB stick. The browser does not invent Trash or child counts, favourites,
repository badges, network shares or Groves data. The same kit chrome and
icon differences as the Home sample apply. No Continue row or thumbnails.

In this temporary Home, keyboard navigation entered Documents, an empty folder.
Creating a child made it appear without a refresh; Right and Enter opened it.
A separate session checked rename, switching folders via a second invocation,
a missing-folder reason and Back. A controlled desktop handler recorded one
activation for a spaced filename after Enter, none on selection or startup.

With 10,000 generated files the first visible item changed from `sample-00000.txt`
to `sample-00048.txt` and `sample-00096.txt` after 50 and 100 wheel events.
Elapsed times of 0.441 and 1.048 seconds include input pacing, captures and
settling. These are interaction checks, not frame times or hardware evidence.

## Project list (#400)

Only the list area of `15b` is compared. All seven folders and seven files
are present, including `.github` and `.gitignore`. README.md is selected
with the soft accent fill and accent text. The path is Home → Projects →
alder, List is active, and the footer shows **“README.md” selected, 8.4 KB**.

Differences from the reference:

- The reference says **Name ↑** but the rows are not alphabetical. FL3
  applies here too: `target` precedes `tools`, then the files are
  `.gitignore`, `Cargo.lock`, `Cargo.toml`, `CONTRIBUTING.md`, `Justfile`,
  `LICENSE`, `README.md`. The selection therefore appears on the last row.
- The shared date formatter shows **Yesterday, 00:00** for `docs` rather
  than **Yesterday**. The fixture uses midnight where no time was drawn.
  Folder times are fixture listing data. The supplied `target` size is the
  size of its one sparse sample file, not a recursive scan. Size sorting
  uses unrounded bytes, never child counts.
- No tabs, project row, Git column or badges, ignored-file dimming, change
  notes or details pane. The table starts higher, spans the space to the
  right edge and leaves space below. The status shows volume space rather
  than Git changes. There is no hover over `Justfile`.
- GTK uses a chevron for the sort direction. Header alignment, text
  weights, row spacing, dividers and outer edge differ from the drawing.
  The theme's folder and symbolic MIME icons replace the illustrated
  folders and coloured file-type glyphs. The kit frame retains the Home
  differences below, except that both view buttons now work.

### Interaction checks

In the private headless session, pointer clicks on Size, Modified and Name
in turn, twice each, produced both directions for each column. README.md
stayed selected. After switching List → Grid → List on this short folder,
the capture matched the starting light shot byte for byte. Up selected
LICENSE and Enter showed the sample-file toast.

For the long-folder check, open Pictures (1,206 entries), select `item-1`
and scroll it offscreen before switching. In List → Grid → List, the first
fully visible row was `item-1011` both times with the same partial row
above. In Grid → List → Grid, the first visible tile `item-1014` became
the first visible list entry and returned to its grid position. The footer
kept `item-1` selected throughout. The switch carries the top entry and
fraction of a row, clamping at the end of a shorter view.

## Home (#398)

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
- In the #398 captures, unavailable actions were dimmed: Recents, Starred, eject, Network,
  Trash, Search, List, Details and Menu. Only in-memory folders open. Trying
  to open a sample file shows a toast instead of starting another app.

## Reproduce

From the repository root, using the Fedora development container with the
image's generated Alder icon theme on the data search path:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/shotcache -e XDG_DATA_DIRS=/src/image/rootfs/usr/share:/usr/local/share:/usr/share'
image/vm/dev-build.sh build --locked -p alder-files --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/files/project-$scheme.png" \
    --size 1300x828 --bus -- target/debug/alder-files --scheme "$scheme" --fixture project
done
```

For Home, substitute `home` for `project` in both places. For the Home
keyboard check, use a separate `--out` under `target/` and insert
`--then 'wtype -k Shift_L -s 100 -k Left -s 100 -k Return -s 350 -k BackSpace -s 300 -M alt -k Left -m alt'`
before `--`. From Pictures, Left selects Music, Enter opens it, Backspace
returns to Home, and Alt+Left returns to Music (214 files). Appending
`-s 350 -M alt -k Right -m alt` returns to Home. The initial Shift lets the
virtual keyboard acquire focus. From a fresh Home, Down, Up, Right, Down,
Enter selects `keymap.svg` and displays the sample-file toast.
