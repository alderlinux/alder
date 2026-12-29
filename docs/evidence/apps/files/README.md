# Files · Home, tabs, groves and project list

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `home` | Light (checked first) | [home-light.png](home-light.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) |
| `home` | Warm charcoal (default dark) | [home-dark.png](home-dark.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png) for structure; the reference is light |
| `home-no-groves` | Light (checked first) | [home-no-groves-light.png](home-no-groves-light.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png), service unavailable |
| `home-no-groves` | Warm charcoal (default dark) | [home-no-groves-dark.png](home-no-groves-dark.png) | [15-files-home.png](../../../../design/mockups/15-files-home.png), same layout without the Groves section |
| `project` | Light (checked first) | [project-light.png](project-light.png) | [15b-files-project-list.png](../../../../design/mockups/15b-files-project-list.png), project row and list |
| `project` | Warm charcoal (default dark) | [project-dark.png](project-dark.png) | [15b-files-project-list.png](../../../../design/mockups/15b-files-project-list.png), project row and list structure; the reference is light |
| `grove-rust` | Light (checked first) | [grove-rust-light.png](grove-rust-light.png) | [15c-files-grove-dark.png](../../../../design/mockups/15c-files-grove-dark.png), same structure; the reference is dark |
| `grove-rust` | Warm charcoal (default dark) | [grove-rust-dark.png](grove-rust-dark.png) | [15c-files-grove-dark.png](../../../../design/mockups/15c-files-grove-dark.png) |

These are headless GTK windows at 1300 × 828 unless noted, scale 1, not a booted Alder
session. The reference also shows the desktop, wallpaper, window shadow and
panel. The comparison here is of the window interior.

## Independent tabs (#1025)

| Reference | Light (checked first) | Warm charcoal |
| --- | --- | --- |
| [15b-files-project-list.png](../../../../design/mockups/15b-files-project-list.png) | [tabs-light.png](tabs-light.png) | [tabs-dark.png](tabs-dark.png) |

These are the **header and tabs** of the real window, not a separate
rendering of the strip. Both captures use `cargo xtask shot --size 1300x880
--bus` with `--fixture project` and `--scheme light` or `dark`, and the
image's icon theme on the data search path (see [Reproduce](#reproduce)).
The keyboard opened **Documents** and **Music**, each from a new Home tab
(Ctrl+T, arrows, Return), then returned with Ctrl+PageUp.
The active tab has its repository icon, fill and close button. The others
share the width and have a divider. The close button on a background tab
appears on hover or keyboard focus. With one tab, **+** is in the path
header instead of showing a second row. With many, the row scrolls.

The frame, icon sizes, type, spacing and close target follow the kit rather
than matching every pixel. No
sidebar add button, details pane, README rendering, diff or project grove
selector. The project row and list retain the differences [below](#project-list-400-recaptured-for-404-and-987),
including the FL3 order. The extra height keeps the last row visible.
The older single-tab captures predate the **+** button.

### What was exercised

Fedora 45, GTK 4.24.2 and libadwaita 1.10.0 under headless Sway with
`wtype`, a virtual pointer and `grim`. Each run had a temporary Home, XDG
roots, Wayland display and private bus. Only synthetic data was used.

- **Ctrl+T** opened Home. Back and Forward (Alt+Left/Right) took the second
  tab between Downloads and Home and the first between alder and Projects.
  **Ctrl+PageUp/PageDown** changed tabs. Returning to the project kept List
  and the README selection; Up selected LICENSE. Clicking the active close
  button left the other history intact. **Ctrl+W** on the last tab exited.
- In `--fixture home`, **Ctrl+Enter** opened the selected Pictures folder
  in another tab. In List, with `item-1` selected offscreen, the first full
  row was `item-1029` before and after opening Home and switching back.
  Closing the original Home by its background × left Pictures and its
  selection in place. The named focus and close targets for two copies of
  Home were also tested with `GTK_A11Y=test` (`duplicate_paths_have_named_focus_and_close_buttons_with_distinct_targets`).
- Without `--fixture`, a second folder argument opened a disposable project
  alongside Home. Adding a file to the background project left the Home
  capture unchanged; returning showed three new files instead of two.
  Adding another while focused refreshed the watch and Git count to four.
  A concurrent `--fixture home` on that bus used the sample tree, not the
  live Home, and closing it left the live window running. Rapid switching
  with a 2,800-file folder settled on Home; closing Home restored the folder.
- With Pictures and a missing folder open, **Ctrl+PageUp** from the error
  page selected Pictures. **Ctrl+PageDown** returned to the error and
  **Ctrl+T** opened Home. **Ctrl+PageUp** then **Ctrl+W** closed the missing
  folder, leaving Home active. Two more closes returned to Pictures and
  exited. No pointer input. `pending_and_failed_folders_focus_the_shortcut_frame`
  also checked GTK focus on the spinner and error pages.

FL1 is property-tested, not proved. `fl1_interleaved_tabs` compares each
history with its isolated event stream. Negative controls share a Back
stack or retag an obsolete answer as current. Switching cancels the old
read and project scan. Only the foreground reply can install a watch.
GIO enumeration can outlive cancellation, so a second read can run while
the first drains. With both slots busy, only the latest location waits.
`focused_listing_completes_while_an_obsolete_read_is_held` held a simulated
read with a subscription until a real temporary folder loaded, then checked
that its late reply left the folder unchanged and its subscription dropped.
It also checked the two-read bound and coalescing during a burst.

Refocusing re-lists and reconciles the saved selection and scroll anchor
by entry identity. A handoff checks cancellation before each launch; it
cannot undo an already issued Start or launch. No real handoff, Groves
service, screen reader, desktop portal, VM, public activation contract or
hardware performance test was exercised.

## Groves as places (#401)

Both Home samples have the same in-memory folders and the same selection.
In `home`, the port lists **work**, **rust**, **sandbox**, **data**, in that
order. The first two are running. The recorded fixture uses the drawing's
U/F/A/D distribution letters; normal rows keep the port's own monograms
(W/R/S/D for those names in the scripted fake). The Home comparisons below
apply to both samples. List is now enabled, as in #400.

`home-no-groves` uses the unavailable service, not a successful list of zero
groves. Compared with 15, the Groves section is absent, Devices and Network
move up, and Trash stays pinned. There is no error message. The ordinary
Groves folder remains, with **4 items** and the usual folder icon rather
than the coloured tile and **4 groves**. No service is inferred from files
on disk. The live browser uses this unavailable port until #440; no real
service or dev VM was exercised.

The path field follows `Location`: under `~/Groves/rust/src`, the first
button is the **rust** chip and the next reads **src**. Clicking the chip
returns to the grove home; the sidebar highlights rust at either level.
Without the service the same path has text, not an invented chip. Unlike
[15c-files-grove-dark.png](../../../../design/mockups/15c-files-grove-dark.png),
the shared location omits the Home and Groves prefixes. The sidebar
and path were compared with 15c in #401; the home itself is compared below.
The kit's chip replaces the first crumb's contents, preserving the named
button and action. If the kit structure changes, the path still works as
text. The chip has a smaller monogram and
a pill background rather than the drawing's standalone distribution tile.

In the private headless session, clicking **rust** in Home's sidebar, then
Right and Enter, opened **src**. Clicking the chip went back to **rust**.
The GTK test `grove_chip_keeps_the_named_button_and_its_folder_target` ran
separately with `GTK_A11Y=test`. With no `--fixture`, a generated temporary
`~/Groves/rust/src` displayed text crumbs and no Groves rows; a new file
appeared through the folder watch without changing that sidebar.

FL4 (`fl4_places_follow_groves`) is property-tested, not proved: the ordered
rows and their monograms, dyes and running dots follow `FakeGroves`, and
unavailability leaves every other place unchanged. The scripted watch test
checks Creating → Running, Stop, Start, unavailability and removal while
folder and volume replies are independent. The fake cannot insert a new name
into an existing script. A second script adds **rust** in front of **work**
through the same snapshot path; that insertion is not a simulated bus signal.

## A grove’s home (#406)

`grove-rust` opens the exact home of **rust**, with the scripted service
reporting **Running**. There are **5 folders, 7 files** in Modified order,
plus 18 hidden entries. The selected **scratch** has 23 children. This is a
separate `MemFs` sample from the `src` navigation check above. No real
Groves service, external application or user folder was used.

The home uses the shared grove target; the menu uses the selected folder
inside that grove. Terminal and VS Code must be offered in the confirmed
grove, never on the host instead. **Open in Groves** targets the named
grove itself. The app checks the current listing and service row, the
folder and its ancestors, and the current catalogue again on activation.
A launch after Start is checked again. Path-based launches cannot bind an
inode atomically. Tests cover missing offers, removal (including during
Start), a reused name with a different home and a replaced folder. A model
test also checks that a pending folder action survives the expected
Stopped → Running update, but not a subsequent stop, selection change,
service loss or a new listing. A live service update racing a GTK redraw
has not been exercised (#440).

Differences from 15c:

- The shared breadcrumb omits Home and Groves. The banner uses the kit's
  compact chip and status pill, not the large standalone distribution tile.
  Distribution initials (#902), Fedora 45, the limits, the Projects label,
  hidden summary and 9.4 GB total are recorded sample data. `GroveInfo`
  supplies no distribution details, limits, usage or bind information;
  Files does not infer these from live paths. Real service wiring is #440.
- The kit draws text buttons; the third says **Open in Groves**, not
  **Groves**. The menu has **Open** and the two shared handoffs under
  **In the rust grove**. It sits directly below `scratch`
  rather than offset to its right, covering `perf-notes.md`. It is shorter
  and narrower, with no distribution or app icons, keyboard hints, hover
  highlight or extra menu commands.
  No Open in another grove (#928), new tab, Copy path, Star, Rename or
  Move to Trash is offered here.
- Projects is a sample directory, not a link or shared mount. There is no
  link badge, custom bench artwork or dimmed cache tile. A page with a glyph
  and tag (#1307) stands in for the flame graph and page previews. The existing Home
  differences in sidebar and header controls, typography, spacing, tile
  and icon proportions and Trash badge apply here too.

### Interaction checks (#406)

In the private GTK session, the secondary button on a folder in Grid and
on its Name in List opened the grove menu. The Menu key opened it for
`scratch`. **Open** navigated into `rust › scratch` (23 files), keeping the
chip and removing the banner. Choosing the Terminal action on `scratch`
recorded a sample launch. On the stopped **sandbox** home, **Start** changed
the pill and sidebar dot to running. In a fresh run the stopped Terminal
handoff also started **sandbox** and showed the sample-action toast. The
script uses `FakeGroves` and `FakeLauncher`, not D-Bus or external programs
for these actions. Both #404 project captures reproduced byte for byte.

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

## Project list (#400, recaptured for #404 and #987)

The comparison covers the project row, list and footer of `15b`. All
seven folders and seven files are present, including `.github` and
`.gitignore`. README.md is selected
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
- The single-tab captures have no tab strip (see #1025 above). No details
  pane (#405) or rendered README preview (Files RFC). The row and table
  start higher, span the space to the right edge and leave space below.
  There is no hover over `Justfile`.
- The sample has **main ↑2**, **4 changed, 1 new · last commit 2 hours
  ago** and the same counts in the footer. `crates` and `design` each have
  a warning dot and one change inside. `Cargo.toml` and `README.md` have
  warning **M** badges and `Justfile` a success **A**. Badges are smaller
  and rounder than drawn. `target` is grey, including its folder icon;
  **Ignored by Git** does not assume a particular ignore file or build tool.
- The project icon is the kit's neutral repository folder, not the orange
  branch tile. The branch chip has no glyph. The shared Open in bar uses
  text buttons, with the first action accented, not two neutral buttons
  with illustrated icons. At full width the labels are **Open in Terminal**
  and **Open in VS Code**. There is no **rust** control: the shared catalogue offers
  no separate grove handoff for this folder outside a grove. The fixture
  never launches either application.
- GTK uses a chevron for the sort direction. Header alignment, text
  weights, row spacing, dividers and outer edge differ from the drawing.
  Folders are Alder's and files have the drawing's tinted tiles (#1307).
  The kit frame retains the Home
  differences below, except that both view buttons now work.

### Project actions at three widths (#987, 15b)

| Window | Light | Warm charcoal | Project row |
| --- | --- | --- | --- |
| 1300 × 828 | [wide](project-light.png) | [wide](project-dark.png) | Both full labels; both recaptures match #404 byte for byte. |
| 1005 × 880 | [compact](project-compact-light.png) | [compact](project-compact-dark.png) | **Terminal** and **VS Code**, with counts and commit age intact. |
| 900 × 880 | [wrapped](project-wrapped-light.png) | [wrapped](project-wrapped-dark.png) | The group moves below the summary. Both full labels fit again. |

The constrained shots show the same window resized, without a details
pane. The window minimum leaves enough room for both full actions at the
sample text size. To exercise less space, the disposable GTK user
stylesheet set only `.files .files-project { margin-right: 210px; }` instead
of the normal 20 px. The blank space is deliberate. For the `project` fixture
in headless Sway, put that rule in a temporary `gtk-4.0/gtk.css` and pass its
parent config directory as `XDG_CONFIG_HOME` to the program **after** the
`xtask shot` separator (`-- env XDG_CONFIG_HOME=… target/debug/alder-files …`).
Nothing in the app sets these test widths. To reproduce the two constrained
sizes directly, use `--size 1005x880` or `--size 900x880`, `--bus` and
`--then 'wtype -k Shift_L -s 50 -M shift -k ISO_Left_Tab -s 60 -k ISO_Left_Tab -m shift -s 5000'`
before the separator. Keep the virtual keyboard connected through capture:
disconnecting it early can remove the focus ring. With that keyboard held,
all four constrained shots and both ordinary wide shots reproduced byte for byte.

From the list, Shift+Tab twice focused VS Code. Changing the headless output
from 1300 to 1005 to 900 and back to 1300 at height 880 kept the focus ring
inside the row and **README.md** selected. Enter on VS Code after resizing,
and on Terminal in a separate compact run, showed the sample refusal. No live
folder or application was opened. Unlike 15b, the host folder has no offered
grove, so neither a split action nor its chevron could be exercised (#928).

Files uses `AdwWrapBox` (libadwaita 1.7 minimum for Files; tested with 1.10
and GTK 4.24 on Fedora 45). The deprecated `AdwSqueezer` is confined to
choosing between two labels inside the same button by measured fit. It needs
no fixed breakpoint and never swaps the launch control. The shared kit stays
GTK-only. On a disposable display run:

```sh
GTK_A11Y=test cargo test --locked -p alder-files --features fixture \
  project_actions_shorten_wrap_and_keep_focus_and_targets -- --ignored
```

The test passed at default size and with a temporary user rule
`.files .files-project label { font-size: 150%; }`. It checks measured layout,
focus, tooltip text, accessible label presence and the two fixture action IDs
recorded on click. A separate row in that test stresses long project and
branch names, a visible start explanation and an insensitive action. The
existing `handoff_rechecks_the_folder_and_offer_before_launch` test passed
with temporary data and a fake launcher. The light `grove-rust` recapture
matched #406 byte for byte. No screen reader, system text-scale setting,
real desktop session or live launch was tested.

### Git checks (#404)

- List → Grid kept the marked files, ignored folder and README.md selection;
  returning to List reproduced the light capture byte for byte. Clicking
  each handoff showed **Sample folders cannot be opened in another app.**
- In a disposable checkout on a private Wayland display, adding a file
  refreshed the count and drew **U** without navigating. Setting `git.show`
  to `false` in `apps/files.toml` removed the project row, marks and dimming;
  turning it back on restored the same pixels. Counts include hidden paths.
  This checks the current folder's monitor, not recursive notifications.
- `fl6_git_is_read_only` builds a temporary checkout including a hook,
  fsmonitor, clean/smudge/process filters and external diff/textconv settings
  pointing at a harmless marker. It checks real status and a local tracking
  count, no marker, unchanged file bytes and unchanged file and directory
  modification times. It tests those cases, not every possible repository.
- Files uses `gix` with isolated options, enforced reduced trust and only
  API-sourced sections accepted for trusted settings. A fixed `core.symlinks`
  avoids the library's temporary symlink probe. No index updates are saved,
  submodules are not inspected for changes and no rename detection is run.
  Counts ahead/behind require standard local tracking metadata and bounded
  complete histories; absent counts are not a claim of synchronisation.
- One worker reads the checkout at the displayed root. An oversized index,
  incomplete walk or expired one-second status budget leaves the branch
  without badges. Cancellation is cooperative: a library or filesystem call
  can take longer. No Git executable, network client or real handoff was
  used to exercise the sample.

### Interaction checks (#400)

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

## Home (#398, recaptured for #401)

- Home is selected in Places. Four groves have monograms and state dots;
  Devices, Network and the pinned Trash (12) follow. The path shows Home,
  Grid is active, and the caption reads **IN HOME** with **Name ↓ · folders
  first**. The six-column grid has the same 17 names, order and secondary
  lines, including the Projects star. Pictures has the soft selection fill,
  its name on the accent, and the 1,206-item selection summary. The left
  status reads **9 folders, 8 files · 212 GB free of 512 GB**.
- Continue and thumbnails are outside #398. The grid therefore starts higher
  and leaves more paper beneath it. Files are a page with a glyph and tag
  (#1307), without the mockup's previews or movie duration. There is no pointer over
  `tax-return-2025.pdf` in these captures.
- Folders use warm linen stone (#1543) with quiet tone-on-tone Lucide glyphs, `folder-projects`
  (`folder-git-2`) for Projects and the teal `folder-groves` (`boxes`) for Groves whether or not
  any grove exists yet ([#1306](https://github.com/alderlinux/alder/issues/1306)). Desktop, Public
  and Templates are plain folders. The same icons are used in List. A theme without them falls back
  to `folder`. Projects keeps an outline star.
- The kit brand shows the theme folder rather than the orange app tile and
  has no trailing square-plus. The kit displays Grid and List as adjacent
  tools, not one segmented background. The Trash count is a badge. The
  sidebar and header are slightly narrower and shorter; section spacing,
  tile padding, label weights, sort text, window buttons and icon proportions
  reflect the kit and GTK rather than the HTML drawing.
- Unavailable actions are dimmed: Recents, Starred, eject, Network,
  Trash, Search, Details and Menu. Only in-memory folders open. Trying
  to open a sample file shows a toast instead of starting another app.

## Reproduce

From the repository root, using the Fedora development container with the
image's generated Alder icon theme on the data search path:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=2 -e XDG_CACHE_HOME=/src/target/shotcache -e XDG_DATA_DIRS=/src/image/rootfs/usr/share:/usr/local/share:/usr/share'
image/vm/dev-build.sh build --locked -p alder-files --features fixture
for scheme in light dark; do
  for fixture in home home-no-groves project; do
    image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/files/$fixture-$scheme.png" \
      --size 1300x828 --bus -- target/debug/alder-files --scheme "$scheme" --fixture "$fixture"
  done
done
```

For the grove sample, use the same build and environment. Focus the
selected tile with Left/Right, then open its actual folder menu:

```sh
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/files/grove-rust-$scheme.png" \
    --size 1300x828 --bus --timeout 45 \
    --then 'wtype -k Shift_L -s 100 -k Left -s 110 -k Right -s 120 -k Menu' --type '' \
    -- target/debug/alder-files --scheme "$scheme" --fixture grove-rust
done
```

For the Home keyboard check, use a separate `--out` under `target/` and insert
`--then 'wtype -k Shift_L -s 100 -k Left -s 100 -k Return -s 350 -k BackSpace -s 300 -M alt -k Left -m alt'`
before `--`. From Pictures, Left selects Music, Enter opens it, Backspace
returns to Home, and Alt+Left returns to Music (214 files). Appending
`-s 350 -M alt -k Right -m alt` returns to Home. The initial Shift lets the
virtual keyboard acquire focus. From a fresh Home, Down, Up, Right, Down,
Enter selects `keymap.svg` and displays the sample-file toast.

## Copy, move, rename and Trash (#402, 15d)

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `copy-conflict` | Light (checked first) | [copy-conflict-light.png](copy-conflict-light.png) | [15d-files-copy-conflict.png](../../../../design/mockups/15d-files-copy-conflict.png) |
| `copy-conflict` | Warm charcoal (default dark) | [copy-conflict-dark.png](copy-conflict-dark.png) | [15d-files-copy-conflict.png](../../../../design/mockups/15d-files-copy-conflict.png) for structure; the reference is light |

The fixture is **recorded from the job machine**, not drawn: `fixtures::copy_conflict()`
runs a real Trash of twelve files and then a copy of 49 photos from a stick into `Lisbon` on
`MemFs`, where two names hold identical files, two hold a file that differs, and stops
the machine after it has asked about the first. The ring, the popover, the footer count and the
Undo row are the app's own widgets reading that job's snapshot. The popover opens by itself in
the sample, as drawn.

Differences from the mockup, all of them:

- The kit's conflict block is the dialog card (`widgets::conflict`): a centred title, no warning
  glyph, and the "identical" line is plain text, not the green banner. The kit has no inline conflict
  or banner for a popover; a shared widget for it would be a foundation issue.
- The buttons are text (**Pause**, **Cancel**), not the pause and close glyphs, and the job has no
  copy-glyph tile. The finished operation is the kit's toast (text and **Undo**) with its age on
  a line under it, not a card with an icon and "From Downloads".
- **Skip, Replace, Keep both** are in the kernel's order, Keep both first and primary, not
  Skip, Replace, Keep both left to right. The checkbox reads "Do this for the remaining
  conflicts" (the kit's label) and is unticked.
- Words: "49 items", not "214 photos", because the job machine counts entries and Files does
  not know they are photos. The sides read "In Lisbon / From KINGSTON" with size and the shared
  date format ("Yesterday, 13:54"), not "taken 14:02". The sizes are the fixture's: 291 MB of
  371 MB, not 1.3 of 3.8 GB, and the speed and time left are computed from the fixture's
  clock, not drawn.
- The photos are file-type art, not thumbnails, and the files still to arrive
  are not drawn as ghost tiles with their own progress: the listing shows what is on disk.
- The footer's count ("42 of 49 items copied · 2 waiting for you") is a second label at the right of
  the footer, and the selected tile is whatever the listing selected (the drawing has none).
- Pause stops between files; it cannot stop the file being copied.
- Progress on the taskbar icon is the shell's and is not in this issue.

### Not a picture: what ran

Keyboard end to end under disposable headless Sway (Fedora build container, private session
bus, a temporary HOME and XDG directories): `alder-files <folder>` on a folder with `a.txt` and
`b.txt`; Right, Ctrl+C, Backspace, Right, Enter, Ctrl+V in the empty `dest` folder, Right,
Delete. Afterwards `dest/a.txt` had been copied (the source untouched), and then trashed:
`.local/share/Trash/files/a.txt` and its `.trashinfo` with the original path, and a toast **Moved 1 item to
Trash** with **Undo** was on screen. A second run: Right, F2, select all, type `renamed.txt`, Enter
renamed `a.txt` on disk (toast **Renamed a.txt to renamed.txt**, **Undo**); Right, Shift+Delete showed
"Delete “b.txt” permanently? This cannot be undone." with **Cancel** and **Delete permanently**, and
`b.txt` was still there. `xtask shot` photographs the window once it stops changing, so the keys must finish first: a
`wtype` shim earlier on `PATH` (`wtype E2E` runs the whole key script synchronously, anything else
goes to the real one) is passed with `--type E2E`, and the program after `--` is
`env HOME=… XDG_DATA_HOME=… alder-files <folder>` with every directory temporary.

## The Trash page (#785, 15k)

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `trash` | Light (checked first) | [trash-light.png](trash-light.png) | [15k-files-trash-dark.png](../../../../design/mockups/15k-files-trash-dark.png) for structure; the reference is dark |
| `trash` | Warm charcoal (default dark) | [trash-dark.png](trash-dark.png) | [15k-files-trash-dark.png](../../../../design/mockups/15k-files-trash-dark.png) |

Headless GTK windows at 1300 × 828, scale 1, from `cargo xtask shot ... --bus -- target/debug/alder-files --scheme <scheme> --fixture trash`
(build with `--features fixture`). The fixture is data (`fixtures::trash()`): seven items drawn at 20:14 on 10 December, two selected.

Differences from the mockup, all of them:

- The band says **7 items, 302 MB**, not 12 items, 340 MB: the drawing shows seven rows under a band that counts twelve, and the
  fixture has the seven. The sidebar count is 7 for the same reason.
- Two dates in the drawing cannot both be true at "Thu 10 Dec": a row "Yesterday" and a row "9 Dec", and "Goes in 5 days" beside
  "22 Nov". The fixture is consistent with the 30-day rule instead: the near item was deleted 25 days ago (15 Nov), and the
  row after "Yesterday" is 8 Dec.
- "Yesterday" and "Today" carry the time ("Yesterday, 18:00"), as the shared date format does everywhere in Files.
- The header's sort arrow on NAME is not drawn: the page is always newest deleted first (the model's order), so the column
  headers do not sort. The grid and list switch is drawn disabled with List active, because the Trash is only a list.
- The folder icon is the theme's folder, as in every other Files capture; files have the file-type tiles of #1307.
- The Restore button's glyph is `undo-2`, added to the kit's development icon theme (`tools/build-kit-icons.mjs`); the installed theme (#101) supplies it for real.
- The footer's sentence describes the first selected item (as drawn). With several, and some without a folder to return to, it says
  how many and that Restore will ask where.

### Not a picture: what ran

- **Model** (`cargo test -p alder-files-model`, 76 passed, 17 of them new in `trash_tests.rs`): the order, "Goes in 5 days", the band, the
  footer's sentence for none, one and several selected and for missing folders, the chip, Restore against `MemFs` (back; folder
  gone: asks and the item stays; name taken: refused in words, the item stays), `restore_to`, the two questions (cancel or a wrong
  button makes no permit, nothing is removed until the confirm button), a failed purge stops with the rest still listed, and
  `clear_expired` removes exactly what is 30 days old or more (31 days, exactly 30 and 29 days less a millisecond).
- **Real Trash, real temporary directories, headless sway** (`browser::trash_page::tests::the_page_restores_and_purges_the_real_trash`,
  `--ignored`, in the Fedora build container, under sway on its headless backend with a private session bus and a temporary
  `HOME` and `XDG_DATA_HOME`): four files were trashed through `GioFs`, one of them from a folder that was then removed. The page
  loaded four items; Restore put two back on disk and left two listed; asking about Delete permanently removed nothing, the
  confirm answer removed one; Empty Trash removed the last; the page then showed the empty state, and going to a folder left the page.
- **Not run**: the folder chooser of "where to put it" (a modal `GtkFileDialog`; only its model half, `restore_into`, is tested),
  a pointer or keyboard run through the dialogs, a grove's real Trash (#784's adapter reads it, and it was read, not run, there), a drive's
  Trash, and row 7 of the replacement test in the dev VM (nothing has been booted).

## New folder, New document and the empty folder (#789, 15q)

| Fixture | Scheme | Window | Compare with |
| --- | --- | --- | --- |
| `empty` | Light (checked first) | [empty-light.png](empty-light.png) | [15q-files-empty.png](../../../../design/mockups/15q-files-empty.png) |
| `empty` | Warm charcoal (default dark) | [empty-dark.png](empty-dark.png) | [15q-files-empty.png](../../../../design/mockups/15q-files-empty.png) for structure |

Headless GTK windows at 1300 × 828 from `cargo xtask shot --bus -- target/debug/alder-files --scheme <scheme> --fixture empty`.
The old `--fixture empty` (no folder open) is now `--fixture no-folder`, so that `empty` is the fixture the issue names.

Differences from the mockup, all of them:

- **The device line is not drawn** ("KINGSTON has 214 photos that are not in Pictures. Copy them here"). `Volumes` gives a volume's
  label, space and whether it ejects; it does not say what files it holds, how many are photos, or which belong in this folder's
  place. Per the issue the line is left out rather than guessed. Nothing of "once per device and folder" state was built either.
- The title is the shared empty state's headline with its ring and icon; the mockup's dashed folder art is the kit's ring.
  Ctrl+V is plain text, not key caps. The two buttons are the kit's, with the dev theme's `folder`, `file` glyphs.
- The caption row ("IN TRIP 2027 ... Name, folders first") and the footer ("0 folders, 0 files, 212 GB free") are Files' own; the
  drawing has no caption and says "0 items".
- A proposed name that is taken becomes "New folder (2)", the kernel's keep-both name, not "New folder 2" as the issue's text
  has it (the issue asks for no second rule).
- The name is asked in the same dialog F2 uses (the stem selected), not in a field inside the listing; Escape or Cancel keeps the
  proposed name. The dialog now checks the name as it is typed for both: a sentence under the field, and Enter and Rename do nothing while it shows.
- Read only: no `Tree::can_write` yet (#781), so the first refused attempt disables both commands for that folder (greyed, with the
  reason as tooltip) until the window is closed.

### Not a picture: what ran

- **Model** (`cargo test -p alder-files-model`): proposed names and keep-both, creation on `MemFs` (nothing overwritten, empty,
  Undo takes back each in turn and refuses when the document was written to), the failure sentences and nothing left behind,
  the name check, the commands and Ctrl+Shift+N, the empty state for an empty folder and for only hidden files, the
  read-only disable (disabled, not hidden, with the reason), the `empty` fixture.
- **Real directories, headless sway** (ignored test `new_folder_and_new_document_are_made_undone_and_refused_when_read_only`,
  Fedora container, temporary HOME): two New folders gave `New folder` and `New folder (2)`; New document next to an existing
  `New document.txt` gave `New document (2).txt`, empty, and the first was untouched; two Undos removed the document and the folder;
  in a folder with mode 0555 the attempt was refused, left nothing behind and disabled the commands.
- **Not run:** the folder's context menu and the dialog by pointer or key (built, not clicked); the palette (#408 has not landed; the
  commands are in the table); the Templates folder is not read, as the issue says.

## Bookmarks (#1236, replacement row 16)

Files reads and writes GTK's own file, `$XDG_CONFIG_HOME/gtk-3.0/bookmarks`, so a bookmark added here is in every
app's Open dialog that reads that file and the reverse (the dialogs themselves were not run). The sidebar's **Bookmarks**
section sits under the well-known places. The mockups draw no bookmark editing, so the menu below is this
change's design, not a drawn one.

- **Reading and writing** is the model's (`alder_files_model::bookmarks`): a line is `file:///encoded/path` and an optional name.
  Lines that are not local folders (`sftp://...`) are kept in place and written back untouched. Each edit re-reads the file,
  changes the line it names by URI, and replaces the file by rename, so a bookmark another program added in between survives.
- **Add and remove:** Ctrl+D, or "Add to Bookmarks" / "Remove from Bookmarks" in a folder's background menu.
- **Rename, Move Up, Move Down, Remove, Open in New Tab:** a bookmark row's menu (secondary click, Menu, Shift+F10). An empty
  name, or the folder's own, goes back to a bare line.
- **A missing target** stays in its place, says "Not found" and has "folder not found" in its accessible name. It goes to the
  usual missing-folder page when opened, and still has Rename, Move and Remove; Open in New Tab is off.
- **Following the file:** a file monitor, and a re-read when the window is activated (a stick plugged in, a file created in a
  folder no monitor could see).

Run: Fedora 45 build container, headless Sway 1300 × 828, `wtype` and `grim`, a temporary HOME holding four folders and a
four-line bookmarks file (one `sftp://`, one folder that does not exist). Results: the three folders show, the missing one
as "Not found" ([start](bookmarks-light.png)); Ctrl+D added `file:///.../home`, Ctrl+D again removed it and the file was
byte-identical to the start; a line appended with `echo >>` appeared in the sidebar at once
([external](bookmarks-external-light.png)); the menu on the missing bookmark ([menu](bookmarks-menu-light.png)); Move Down on
a row swapped it past the next folder line and left the `sftp://` line where it was; Rename wrote the name onto the line.
Remove from the menu and a drag to reorder were not driven in the harness (keyboard focus in the popover was unreliable under
`wtype`); Remove and Ctrl+D share one code path, which both unit tests and the run exercised. Pointer clicks on the
menu were not run. Light scheme only, development icons (the generic glyph is the same on every row).

Tests: the model's parse/render round trip, encoding, add, remove, rename and reorder (unit and property tests, including
every name surviving encoding), the sidebar section and a missing row; the edge's read and write against a temporary file,
including a line added by another program between read and write.

## Jobs outlive windows, not the application (#975, #1218)

Fedora 45 build container, GTK 4.24.2, libadwaita 1.10, headless Sway 1300 × 828, `wtype`, a Wayland
virtual pointer and `grim`; private session bus, temporary HOME and XDG directories, only generated
files (zeros and random bytes). `alder-files` is the debug build, no `--fixture`, `GioFs` on the real
filesystem. The window was closed with `swaymsg '[app_id=…] kill'`, the same close as the title bar's.

What ran, and what it showed:

- **Close the last window during a big copy.** A 3 GB file copied from `src` to `dest` (Ctrl+C in the
  source tab, a second launch with `--folder dest` for the other tab, Ctrl+V). With the window closed
  (`get_tree` showed none) the process was still alive and the staged `.big.bin.alder-copy-0` kept
  growing (2.47 GB, 2.73 GB, 3.0 GB in the next seconds). The file arrived whole (`cmp` with the
  source: identical), no staged file was left, and the process exited about one second after the copy
  ended. A 1.5 GB copy repeated after the change below: closed 0.4 s after Ctrl+V, still alive, exited
  6 s after the window closed, identical, no staged file.
- **Progress is reachable again.** A copy of a folder of nine 3 GB files, last window closed, a new
  window opened with `alder-files --folder …` while it ran: the same job, "1 of 9 items copied" in
  the footer and the ring turning; the ring's popover showed "Copying 9 items to dest4 · 6.3 GB of
  25.2 GB · 107 MB/s · 2 min 57 s left" with Resume. The window closed while the job was **paused**
  kept the application alive too (Pause is between files: nothing new was staged for four seconds).
  Not run: the identical conflict question surviving a window change on real files (model tests
  only), and a forwarded `--folder` or `--show` that must not answer a conflict (unit tests only).
- **Pointer, in the popover.** The virtual pointer opened the popover from the ring and pressed
  Pause, Resume and Cancel. Pause stopped after the file in flight and the button became Resume;
  Resume went on; Cancel (a 250 ms press) ended the job after the file in flight: the file being
  copied was removed with its staged part, the four finished files stayed (a cancel rolls nothing
  back), the source was untouched. Presses of 80 ms on Cancel were lost four times (#1228).
- **Crash.** `kill -9` of the application 1.5 s into a copy left the destination with no file at
  the final name and one hidden `.f1.bin.alder-copy-0` of 781 MB, which nothing removes (#1227).
  Cancel and a normal finish left none.
- **The tree walk was on the main thread.** Pasting a folder of 200,000 empty files: the first
  entry reached the destination 6.7 s after Ctrl+V and the main thread had used 7.07 s of CPU, with
  the window not repainting or answering keys. After the change (the walk is the job's first step,
  phase Preparing, the ring turns at once): 30 ms of main-thread CPU in the first half second,
  Ctrl+PageUp switched tabs during the walk, and the first entry still arrived after about 7 s, now
  on the job's thread. Closing the window during the walk kept the application alive. The copy then
  ran at about 100 files per second (26,944 files in 280 s on the container's overlay with a sync
  per file); that rate is not addressed here.

Automated GTK / headless-Sway integration tests (`alder-files` `--ignored`, run inside the Fedora 45
build container under `WLR_BACKENDS=headless` Sway + private `dbus-run-session` + temporary `HOME` /
`XDG_DATA_HOME`) exercise all three paths of #1218 against real `GioFs` files:

- **Job popover conflict actions, Pause/Resume/Cancel, and toast Undo**
  (`browser::tests::job_popover_conflict_buttons_pause_cancel_and_toast_undo_work_in_gtk_window`):
  opens a mapped `adw::ApplicationWindow` + `Browser`, starts a real conflicting copy of four files,
  clicks the real **Keep both**, **Replace**, and **Skip** `gtk::Button`s inside the job popover and
  verifies the resulting files on disk; starts a second conflicting copy, clicks **Pause** (verifying
  the same button switches in-place to **Resume** and `Phase::Paused`), clicks **Resume**, and clicks
  **Cancel** (verifying clean cancellation with untouched destination and source); runs a real same-device
  Move and clicks the **Undo** `gtk::Button` on the window's `.files-toast` overlay, verifying the file
  returns to its original folder.
- **In-window drag and drop**
  (`browser::tests::in_window_drag_and_drop_moves_and_copies_real_files_via_gtk_controllers`):
  verifies realized `GridView` tiles attach `gtk::DragSource` (all items) and `gtk::DropTarget` (folders
  only), invokes `DragSource::prepare` to obtain a real `gdk::ContentProvider` payload and delivers it
  into the destination folder's `DropTarget::drop` signal to execute a real Move and a conflicting Move
  (resolved via the popover's **Keep both** button), rejects empty payloads, verifies a Copy drop
  (`copy = true`) keeps the source intact, and verifies dropping onto the same parent starts no job.
- **Keep-alive after last window closes**
  (`jobs::tests::keep_alive_holds_application_after_last_window_closes_until_job_finishes`):
  runs a real `adw::Application::run_with_args`, starts a real copy job (`Host::sync_hold` acquires
  `Application::hold`), closes the only window so `app.windows().is_empty()`, confirms the application
  main loop stays alive with the hold guard active while the job waits, answers the conflict, and
  confirms the application releases the hold and exits on its own once the job settles with the file
  copied whole.

Not run: KWin, an installed VM image, or removable/network drives for these job flows.

## Drives (#790)

| Reference | Light (checked first) | Warm charcoal |
| --- | --- | --- |
| [15-files-home.png](../../../../design/mockups/15-files-home.png), the Devices section | [devices-light.png](devices-light.png) | [devices-dark.png](devices-dark.png) |

Captured with `cargo xtask shot --size 1300x880`, `--fixture devices` and
`--scheme light` or `dark`: KINGSTON mounted (eject button), SANDISK not
mounted, BACKUP ejected and waiting to be pulled out (dimmed). The mockup
draws only the mounted drive; the other two states are built from the sidebar
row. The rest of the frame differs as recorded above (no Continue strip).

The rows and the window are tested against `MemFs` devices
(`apps/files/model/src/devices_tests.rs`). Row 9 of the replacement test, a
USB drive image in the dev VM, was not run: mounting, ejecting and pulling out
have not been exercised against GIO and real hardware.

## This computer (#1437)

[`1437-devices.png`](1437-devices.png): the real Files (no fixture) in `cargo xtask shot`, in a container whose mounts are those of an installed bootc system: `/sysroot`, `/var/home` as a mount of its own, and a drive at `/var/mnt/Archive`, all from the host's disk. Devices lists "This computer" once, with the free space of the volume holding the home, and the drive; no "home". On an installed system the row leads to the home folder, on an ordinary one to `/`. The mock says "This laptop"; the row says "computer" because Files does not know the machine's shape. Not seen: an installed btrfs system.

## Narrow layout (#830)

| Width | Reference | Light (checked first) | Warm charcoal |
| --- | --- | --- | --- |
| 600 × 780 (narrow, `< 640 px`) | [15t-files-narrow.png](../../../../design/mockups/15t-files-narrow.png) | [narrow-light.png](narrow-light.png) | [narrow-dark.png](narrow-dark.png) |
| 1000 × 780 (wide check, `≥ 640 px`) | [15t-files-narrow.png](../../../../design/mockups/15t-files-narrow.png) wide counterpart | [narrow-wide-light.png](narrow-wide-light.png) | [narrow-wide-dark.png](narrow-wide-dark.png) |

Captured with `cargo xtask shot --bus` using `--fixture narrow` (`--scheme light` and `--scheme dark`) at `600x780` (narrow) and `1000x780` (wide), with `XDG_DATA_DIRS=/src/image/rootfs/usr/share:/usr/local/share:/usr/share`. Files attaches `adw::Breakpoint` directly on its `adw::ApplicationWindow` from `tokens.narrow_breakpoint()?.max_width_px()` (`639` logical px, strictly `< 640` px).

### Wide → narrow action reachability

Every place and action in the wide layout remains reachable below 640 px:

| Wide-layout place or action | Narrow-layout location (`< 640 px`) |
| --- | --- |
| Sidebar Places, Groves, Bookmarks, Devices (+ Eject), Network, Trash | Leading **Places** (`panel-left`) header button pushes the full-width **Places** page in `adw::NavigationView`; picking any place navigates to **Folder** (or **Trash**); Back button, `Escape`, or left-edge swipe pops back. |
| Path bar breadcrumbs & grove chip | Centered folder title button (`Pictures ⌄`) opens the **Parent folders** menu listing every ancestor crumb in path order (with grove chip when inside a grove). |
| Back / Forward / Parent folder | **Main menu → Navigate** (`Back`, `Forward`, `Parent folder`), plus `Alt+Left`, `Alt+Right`, and `Backspace`. |
| Folder tabs (`+`, switch, close) | **Main menu → Tabs** lists every open tab with active indicator, close (`×`) button, and **New tab**, plus `Ctrl+T`, `Ctrl+W`, `Ctrl+PageUp`, `Ctrl+PageDown`. |
| Search | **Search** (`search`) button in both the **Folder** and **Places** headers (matches wide availability until live search lands). |
| Grid / List view & Sort | Narrow mode always renders two-line rows (name over items/size & modified) regardless of the wide view choice. **Main menu → Sort & view** sorts by Name / Size / Modified and lets the user adjust the remembered wide-mode preference (`Grid` / `List`), which is restored automatically when widening to `≥ 640 px`. |
| Details pane | **Details** (`panel-right`) header button and **Main menu → Navigate → Details** push **Details** as its own full-width page (showing selection or folder metadata and actions). |
| File operations (`Open`, `Copy`, `Cut`, `Paste`, `Rename`, `Trash`, `Delete`, `New folder`, `New document`, `Bookmark`) | Compact footer keeps the count/selection summary plus one primary action (**Jobs** when a job is active/needs attention, **Open** on single selection, or **Paste** when clipboard items are ready). All remaining actions are in **Main menu → Actions**, on the **Details** page, via secondary-click menus, and via keyboard shortcuts. |
| File operation progress & conflict popover | Live progress ring stays in the **Folder** header and becomes the single primary footer action while a job is active or waiting. |
| Trash page (`Restore`, `Delete permanently…`, `Empty Trash…`) | Renders as two-line Trash rows in narrow mode with **Places** button in header, **Empty Trash…** on the banner, **Restore** in the compact footer, and all three actions in **Main menu**. |

### Comparison against `15t-files-narrow.png`

- Matches the single-page narrow structure below 640 px: `panel-left` sidebar button on the left of the Folder header, centered `Pictures` title with parent-folder dropdown, trailing action buttons and window controls, full-width two-line rows (`name` over `Today, 08:11 · 3.1 MB` / `214 items`), copper-accented selection row (`IMG_4791.HEIC`), and compact footer (`1 selected, 3.1 MB` + single copper `Open` button).
- Differences from the mockup:
  - FL3 ordering puts folders (`Lisbon`, `Screenshots`, `Wallpapers`) before files (`IMG_4790.HEIC`, `IMG_4791.HEIC`, `lease-renewal-2027.pdf`), matching the rest of Files.
  - The Folder header's middle trailing button opens the **Details** page (`panel-right`) instead of a disabled Grid toggle, since narrow mode always shows two-line rows and wide view preference lives in the menu.
  - File icons use the kit's tinted file glyphs rather than rounded square thumbnails; dates use the shared `Yesterday, 18:20` formatter.
  - The Places page header includes an explicit leading Back (`chevron-left`) button beside the Files app icon so pointer users have a visible return target alongside `Escape` and left-edge swipe.

### What was exercised

- **Pure model unit & property tests** (`apps/files/model/src/narrow_tests.rs`, 11 tests including a `proptest` state-machine suite): threshold `639` vs `640`, duplicate-free `NarrowStack` invariants, Back/Escape pops, navigation returning to `Folder`, `639 ↔ 640` resize preserving folder/selection/scroll anchor and restoring `Grid`/`List`, single-column keyboard navigation, parent crumbs, tab switcher, footer priority (`Jobs` > `Open` > `Paste`), Details facts, and the `narrow` fixture.
- **Headless Sway + GTK4 + libadwaita integration test** (`browser::narrow::tests::narrow_breakpoint_switches_pages_and_restores_wide_grid_without_losing_state`): real `adw::ApplicationWindow` at `600x780` applies `adw::Breakpoint`, enters `LayoutMode::Narrow` / `Presentation::NarrowRows`, pushes & pops `Places` and `Details` via `adw::NavigationView`, and unapplies back to wide `Grid` retaining `/home/test/Pictures` and `IMG_4791.HEIC`.
- **Headless Sway screenshots**: `narrow-light.png` / `narrow-dark.png` at `600x780` and `narrow-wide-light.png` / `narrow-wide-dark.png` at `1000x780`.
- Not run: physical touchscreen swipe gesture on real hardware, KWin window drag, or screen-reader traversal.

```sh
cargo build --locked -p alder-files --features fixture
for scheme in light dark; do
  cargo xtask shot --out "docs/evidence/apps/files/narrow-$scheme.png" \
    --size 600x780 --bus -- target/debug/alder-files --scheme "$scheme" --fixture narrow
  cargo xtask shot --out "docs/evidence/apps/files/narrow-wide-$scheme.png" \
    --size 1000x780 --bus -- target/debug/alder-files --scheme "$scheme" --fixture narrow
done
```
