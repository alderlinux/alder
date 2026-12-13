# Terminal: tabs, groves, splits and scrollback search (#366–#370)

| Fixture | Headless GTK window | Approved mockup |
| --- | --- | --- |
| `three-tabs`, light, 1300 × 852 | [Light](three-tabs-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) |
| `host-only`, light, 1300 × 852 | [Light](host-only-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (window), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `three-splits`, light, 1300 × 852 | [Light](three-splits-light.png) | [16b-terminal-splits-dark.png](../../../../design/mockups/16b-terminal-splits-dark.png) (structure; the mockup is dark) |
| `search-open`, light, 1300 × 852 | [Light](search-open-light.png) | [16b-terminal-splits-dark.png](../../../../design/mockups/16b-terminal-splits-dark.png) (structure; the mockup is dark) |
| `new-tab-menu`, light, 1300 × 852 | [Light](new-tab-menu-light.png) | [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) |
| `three-tabs`, warm charcoal, 1300 × 852 | [Dark](three-tabs-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure; the mockup is light) |
| `host-only`, warm charcoal, 1300 × 852 | [Dark](host-only-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `three-splits`, warm charcoal, 1300 × 852 | [Dark](three-splits-dark.png) | [16b-terminal-splits-dark.png](../../../../design/mockups/16b-terminal-splits-dark.png) |
| `search-open`, warm charcoal, 1300 × 852 | [Dark](search-open-dark.png) | [16b-terminal-splits-dark.png](../../../../design/mockups/16b-terminal-splits-dark.png) |
| `new-tab-menu`, warm charcoal, 1300 × 852 | [Dark](new-tab-menu-dark.png) | [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (structure; the mockup is light) |
| `three-tabs`, light, 1300 × 920 | [Full transcript](three-tabs-tall.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (extra height to show every row) |

The model supplies the three sessions and the transcript from [terminal.js](../../../../design/mockups/src/terminal.js). `host-only` uses the unavailable `FakeGroves` and a recorded host prompt. The backend feeds the recording to VTE as **output**, not commands. No shell, PTY, Groves service or running Alder session is involved in the pictures.

## Comparison, light first

- The window has one header. From left to right: new tab and arrow, `work alder` (raised, ochre underline and close), `work hugo server` (activity dot), `rust cargo watch`, search, menu, rule and window controls. The kit's chip has a smaller flat monogram (14 rather than 16 logical pixels), different dyes from the mockup's distribution gradients and different lettering. The tab shadow, weights, spacing, icon sizes and positions differ slightly. Inactive titles use ink, names ink-2. The arrow opens the new-tab menu as of #368. The older captures show insensitive search and main menu buttons. Search is now enabled (#370); the main menu is not. The fullscreen capture also dims minimise and maximise. The picture excludes the surrounding desktop, taskbar and external shadow.
- The [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md) and the existing backend use 13.5 **points**; [terminal.css](../../../../design/mockups/src/terminal.css) uses 13.5 **pixels**. The grid is larger, with a slightly smaller left inset, uniform row spacing and no extra gaps between commands. At the mockup window size the first two lines (`git pull --rebase` and `Updating …`) are in scrollback. The taller capture changes only the window height. VTE renders the ANSI colours, glyphs and block cursor (copper rather than ink). The grid ground is the terminal token: paper-raised in light, deeper than paper-raised in warm charcoal.
- No command gutter, exit or timing labels, scroll-edge marks, hover highlight, path underline, pointer, tooltip or hover actions. These belong to later work. See `three-splits` and `new-tab-menu` below for the other surfaces.
- `three-tabs` keeps the drawn distribution letters U and F. The Groves port supplies **name** monograms W and R for `work` and `rust`, and supplies its own dyes. The fixture is a visual reference, not a live port response.
- None of these mockups shows the host-only window. Instead of three tabs in two groves and command history, there is one neutral-underlined tab with a lock before “Alder (system)” in the kit's tag, a `rowan@alder` prompt and an otherwise empty grid. In 16c the lock follows the name in a menu row beside an Alder mark, shortcut and description. No hatched band or first-run offer here (#375).

## Split panes beside [16b](../../../../design/mockups/16b-terminal-splits-dark.png)

`three-splits` shows one tab with `rust` at `~/Projects/alder` focused on the left, the `rust` test watcher at `~/Projects/alder/crates/snap` above the `work` site server at `~/Projects/site` on the right. The recordings follow the [16b source](../../../../design/mockups/src/16b-terminal-splits-dark.html). The left pane takes 1.32 shares to the right column's one; the column divides equally. The other tabs are `rust release build` (finished while hidden) and `work site`.

- Light is a scheme comparison; 16b draws warm charcoal only. The same window, font, cursor, colours and header differences as in `three-tabs` apply. At 13.5 points rather than pixels, the Clippy command, diagnostics, test results and server output wrap more and fill more of the grids. There are no extra gaps around command blocks.
- The kit's flat distribution chips, label backgrounds, type, hairlines and focus underline differ from the drawn tiles, blended ground and 96-pixel line. Inactive grids use the available opacity token (75%, not 62%). The pane count uses the theme's split-view icon, and the check uses the kit colours and a theme glyph. The check here is a recorded model event; there is no live command-mark parsing or shell toast.
- Search is closed here (see `search-open` below); no command bars, durations or watcher/server time labels (#372). The desktop, taskbar and notification in 16b are outside the window capture.

**Ctrl+Shift+D** splits right and **Ctrl+Shift+S** splits down in the focused target, without guessing a directory. A split in a grove, including one from the menu, rechecks its name and uses the start/wait rules below, but never substitutes the host on failure. A waiting grid takes no input. **Alt+arrows** cross the longest shared edge, with display order breaking ties and no wrapping; an unsplit grid keeps those keys. Drag a divider to resize. **Ctrl+Shift+W** closes the focused pane; the last pane closes the tab. The tab's × closes the whole tab. A close or child exit promotes the neighbouring subtree (#870). Confirmation for running commands is separate work (#759).

## Scrollback search beside [16b](../../../../design/mockups/16b-terminal-splits-dark.png)

`search-open` is `three-splits` with the field open on the left **rust** pane. The fixture supplies `warning` and the second position, not a total or coordinates. Both schemes show **2 of 4** from the actual VTE recording: two diagnostics and two occurrences on the summary line, including the prefix of `warnings`.

- Light is checked first; only warm charcoal has a drawn reference. The split, header, colours, type, wrapping and deferred gutter/desktop differences above apply. The GTK field, count, icon shapes, option buttons, separators, padding, inset, corner radius, shadow and caret differ from the HTML. The grid cursor is hollow while the field has focus.
- The overlay tints the cells and outlines the current hit in copper instead of replacing the text colour on solid copper. VTE alone draws the glyphs. The four yellow ticks follow actual scrollback rows, not the mockup's hand-placed percentages. Two ticks sit close together on the same row. Dense marks may coincide. This recording fits the left viewport at the capture size, so there is no artificial thumb. When there is history above the viewport, the edge also shows its viewport indicator.

**Ctrl+Shift+F** or the search button opens the focused pane's field. **Enter** and **Shift+Enter** (or the arrows) wrap forward and back. **Aa** starts on; `.*` enables Rust `regex` syntax (Unicode, no lookaround or backreferences). Matches are non-overlapping within logical lines: soft wraps join, hard breaks do not. Empty queries clear the result; zero-width matches don't count. Invalid patterns show “Invalid regex” rather than copying user input into the error. **Esc** closes and restores the grid. Switching panes or tabs discards the search. No query or output is logged or saved by search; it doesn't use the clipboard or VTE selection.

VTE's native directional search returns only a boolean. For this field the backend instead exports rows in batches; a common scanner supplies the count, navigation, highlight spans and marks. Resizing and output invalidate the result; a continuously changing pane may not settle until output pauses. VTE exports logical columns; visual alignment on bidirectionally reordered text is unverified. “Search too large” replaces the entire result on reaching a limit, not a partial count: 4 KiB expression, 256 KiB compiled pattern, 4,096 columns, 32,768 rows, 32 KiB logical line, 16 MiB input, 65,536 hits or 64 MiB of cumulative candidate suffixes during match iteration.

## New-tab menu beside [16c](../../../../design/mockups/16c-terminal-new-tab.png)

- The arrow beside + opens the chooser over the three recorded tabs. The window and grid differences above still apply. The native popover sits slightly higher and is wider than drawn to fit the kit pills, two split buttons and keycaps. The arrow alone shows the open state, not a joined + and arrow. Search field, border, shadow, spacing, typography, icons, Default tag and keycaps follow GTK and the kit rather than the HTML. The host row uses the symbolic computer fallback instead of the Alder mark, with a solid lock. The unfocused grid cursor is hollow.
- TM4 takes precedence over the order in 16c. After the default `work`, the rows are `data`, `rust`, `sandbox` in name order, with **Ctrl+Alt+2**, **3**, **4** respectively. The default shows **Ctrl+Shift+T**, not Ctrl+T. With no default, numbering starts at 1. Filtering by name never renumbers the rows. After position 9 there is no digit hint; use search or keyboard navigation. New grove… follows the groves. The separated, locked **Alder (system)** is always last, on **Ctrl+Alt+0**.
- The kit uses flat 24-pixel monograms instead of 30-pixel gradient tiles, and status pills instead of a middle dot and plain text. The fixture includes distribution labels and initials as drawn. The current Groves port supplies no distribution label or version; a live row uses its name monogram, dye and state. The 16c fixture uses the port's blue Fedora dye instead of the older `three-tabs` fixture's slate.
- The shots show keyboard focus on `rust` (third, not second), with a focus outline and a coloured edge rather than the mockup's pointer hover. Hover or focus a grove to reveal Split right and Split down. Tab reaches each button; the theme uses a split-view glyph and its rotation instead of the two plain outlines. The focus ring surrounds the main choice, not the buttons or keycaps. The provisional keyboard shortcut for the chooser is **Ctrl+Shift+Down**, also in the arrow tooltip. Neither Ctrl+T nor Ctrl+Alt+T is a Terminal binding.

The current menu shots include #369. [The original #368 captures](https://github.com/alderlinux/alder/tree/156f081a430f5efd684eb1b31a24083ab74ab87f/docs/evidence/apps/terminal) predate the split buttons.

The menu reads a fresh list on open. Choosing a grove rechecks its **name**, even for the default row. A stale choice, failed start, timeout or spawn failure shows a notice instead of silently opening a different target. This differs from an unspecified new tab below. New grove… asks the shared Launcher to activate Groves; it does not create a grove itself.

## What the default-grove check covers

The live binary gets the **unavailable fake** until #439, so new windows, the plus button and Ctrl+Shift+T currently reach the host. No real Groves service, `groves enter` child or VM drill was exercised. The model and driver tests use the scripted port, not a second implementation of default selection.

- TM2 qualification: the tests check a **usable** default, not that every row marked default can be entered. No answer, no default, a malformed answer, `error`, `image-missing` or `deleting` opens the marked host, never another grove. A future state word preserves the requested default on initial lookup.
- `creating` and `stopped` show “Starting…” with input disabled. Watch and recheck the named grove, requesting Start only once if stopped. `running` or `updating` allows entry; a queued Start or an unknown word alone does not. The driver rechecks at a 30-second deadline in case a signal was lost. A failed start, removal while waiting, timeout or failure to spawn falls back once to a fresh, marked host session. No input is replayed.
- After spawn the session is left alone, even after grove removal. VTE reports a child exit, not whether `groves enter` reached a shell: even a fast, nonzero exit ends the pane and never launches a replacement host shell. Real-service timing and this distinction need checking in #439.

## Reproduce

From the repository root, in the Fedora build container. The commands below regenerate the current window. To reproduce the historical captures exactly, use `6981319` for `three-tabs` (including tall), `22ead33` for `host-only` and `cdf22e7` for `three-splits` and `new-tab-menu`, running only the corresponding commands. Those revisions predate the active search button.

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=3 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-terminal --features fixture
out=docs/evidence/apps/terminal
for scheme in light dark; do
  for fixture in three-tabs host-only three-splits search-open; do
    image/vm/dev-build.sh xtask shot --out "$out/$fixture-$scheme.png" --size 1300x852 -- target/debug/alder-terminal --fixture "$fixture" --scheme "$scheme"
  done
  image/vm/dev-build.sh xtask shot --out "$out/new-tab-menu-$scheme.png" --size 1300x852 \
    --then 'wtype -s 100 -k Home -s 30 -k Down -s 60 -k Down -s 60 -k Down -s 5000' \
    -- target/debug/alder-terminal --fixture new-tab-menu --scheme "$scheme"
done
image/vm/dev-build.sh xtask shot --out "$out/three-tabs-tall.png" --size 1300x920 -- target/debug/alder-terminal --fixture three-tabs --scheme light
```

For #370, two captures per scheme matched byte for byte. In `search-open` the keyboard toggles changed `WARNING` from zero to four hits and matched `warning[s]?`; `[` showed an error and `^` gave zero hits. The pointer opened the field from the header, advanced, went back and dismissed it. The shell, `groves` and launcher markers were untouched. The opt-in `ALDER_TEST_VTE=1` test in disposable Sway exercised a nonzero history origin with leading blank lines and a moved cursor, hard versus soft breaks, wide and combining characters, tabs, rewrap and additional output. A separate live bash run searched 120 numbered lines for `named-1`, stepped from 1 to 2 and back through 1 to 32, then checked that a second pane had no hits. Escape and directional focus returned typing to the expected shell PIDs. These are headless Fedora checks, not a VM or an Alder desktop session.

For #369, two captures of each scheme for both `three-splits` and `new-tab-menu` matched byte for byte. In disposable headless Sway, Ctrl+Shift+D then Ctrl+Shift+S gave three different bash PIDs. The same PIDs survived directional focus, dragging both separators, clicking between panes and switching to a fourth shell in a second tab and back. Closing the lower-right pane selected the upper-right one. Exiting that shell returned to the original left one. Removing the disposable shell symlink before a split produced “Cannot open Alder (system)” and left the original PID taking input. All four PIDs disappeared on closure. In `new-tab-menu`, both keyboard and pointer controls split right in `rust` and down in `data` without invoking the shell, `groves` or the desktop-entry markers. Real stopped-grove readiness and cancellation remain model/port tests, not a VM run.

For #368, two captures per scheme matched byte for byte. Without `--then` the menu opens with focus in search. In disposable headless Sway, selecting `RuS` with Return and using Ctrl+Alt+3 while filtering for `data` both opened `rust`. Checked the arrow, grove, New grove… and host by pointer as well. Fixture choices did not invoke a marker `SHELL`, `groves` on `PATH` or a test Groves desktop entry. Without `--fixture`, Escape restored input to bash, Ctrl+T transposed `xy` to `yx`, Ctrl+Alt+0 opened a distinct host shell, and New grove… launched the test desktop entry once per activation through GioLauncher. This tested neither a real Groves app nor a real grove.

For #367, two captures of each 1300 × 852 fixture and scheme matched byte for byte. Both `three-tabs` files were unchanged from #366. In headless Sway, opening and navigating real host tabs again gave the shell PID sequence A, B, A, B, A below. In **both** fixtures, neither a marker `SHELL` nor a marker `groves` on `PATH` was invoked, including after six Ctrl+Shift+T presses and a close.

The original #366 checks reproduced all three `three-tabs` SHA-256 hashes. Separately, in disposable headless Sway with `wtype` and real bash children, recording `$BASHPID` after opening, Ctrl+Shift+T, Ctrl+Page Up, Ctrl+Page Down and Ctrl+Shift+W gave A, B, A, B, A. B disappeared from `/proc` while A continued. Exiting another shell returned to A, and closing the last tab exited Terminal. With a container init, both original shell PIDs disappeared; without an init, the last shell exited but PID 1 did not reap it. Also checked title changes and the hidden-output dot. In fixture mode a marker executable supplied as `SHELL` was not invoked, even after opening enough tabs to scroll the strip. These are not the VM replacement test, an input method check or a long-running leak test.
