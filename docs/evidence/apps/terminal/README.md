# Terminal: the tabbed window, default grove and new-tab menu (#366–#368)

| Fixture | Headless GTK window | Approved mockup |
| --- | --- | --- |
| `three-tabs`, light, 1300 × 852 | [Light](three-tabs-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) |
| `host-only`, light, 1300 × 852 | [Light](host-only-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (window), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `new-tab-menu`, light, 1300 × 852 | [Light](new-tab-menu-light.png) | [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) |
| `three-tabs`, warm charcoal, 1300 × 852 | [Dark](three-tabs-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure; the mockup is light) |
| `host-only`, warm charcoal, 1300 × 852 | [Dark](host-only-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `new-tab-menu`, warm charcoal, 1300 × 852 | [Dark](new-tab-menu-dark.png) | [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (structure; the mockup is light) |
| `three-tabs`, light, 1300 × 920 | [Full transcript](three-tabs-tall.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (extra height to show every row) |

The model supplies the three sessions and the transcript from [terminal.js](../../../../design/mockups/src/terminal.js). `host-only` uses the unavailable `FakeGroves` and a recorded host prompt. The backend feeds the recording to VTE as **output**, not commands. No shell, PTY, Groves service or running Alder session is involved in the pictures.

## Comparison, light first

- The window has one header. From left to right: new tab and arrow, `work alder` (raised, ochre underline and close), `work hugo server` (activity dot), `rust cargo watch`, search, menu, rule and window controls. The kit's chip has a smaller flat monogram (14 rather than 16 logical pixels), different dyes from the mockup's distribution gradients and different lettering. The tab shadow, weights, spacing, icon sizes and positions differ slightly. Inactive titles use ink, names ink-2. The arrow opens the new-tab menu as of #368. The right-hand search and main menu are still insensitive. The fullscreen capture also dims minimise and maximise. The picture excludes the surrounding desktop, taskbar and external shadow.
- The [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md) and the existing backend use 13.5 **points**; [terminal.css](../../../../design/mockups/src/terminal.css) uses 13.5 **pixels**. The grid is larger, with a slightly smaller left inset, uniform row spacing and no extra gaps between commands. At the mockup window size the first two lines (`git pull --rebase` and `Updating …`) are in scrollback. The taller capture changes only the window height. VTE renders the ANSI colours, glyphs and block cursor (copper rather than ink). The grid ground is the terminal token: paper-raised in light, deeper than paper-raised in warm charcoal.
- No command gutter, exit or timing labels, scroll-edge marks, hover highlight, path underline, pointer, tooltip or hover actions. These belong to later work. No splits. For the open menu see `new-tab-menu` below.
- `three-tabs` keeps the drawn distribution letters U and F. The Groves port supplies **name** monograms W and R for `work` and `rust`, and supplies its own dyes. The fixture is a visual reference, not a live port response.
- Neither mockup shows this host-only window. Instead of three tabs in two groves and command history, there is one neutral-underlined tab with a lock before “Alder (system)” in the kit's tag, a `rowan@alder` prompt and an otherwise empty grid. In 16c the lock follows the name in a menu row beside an Alder mark, shortcut and description. No hatched band or first-run offer here (#375).

## New-tab menu beside [16c](../../../../design/mockups/16c-terminal-new-tab.png)

- The arrow beside + opens the chooser over the three recorded tabs. The window and grid differences above still apply. The native popover sits slightly higher and is a little wider than drawn. The arrow alone shows the open state, not a joined + and arrow. Search field, border, shadow, spacing, typography, icons, Default tag and keycaps follow GTK and the kit rather than the HTML. The host row uses the symbolic computer fallback instead of the Alder mark, with a solid lock. The unfocused grid cursor is hollow.
- TM4 takes precedence over the order in 16c. After the default `work`, the rows are `data`, `rust`, `sandbox` in name order, with **Ctrl+Alt+2**, **3**, **4** respectively. The default shows **Ctrl+Shift+T**, not Ctrl+T. With no default, numbering starts at 1. Filtering by name never renumbers the rows. After position 9 there is no digit hint; use search or keyboard navigation. New grove… follows the groves. The separated, locked **Alder (system)** is always last, on **Ctrl+Alt+0**.
- The kit uses flat 24-pixel monograms instead of 30-pixel gradient tiles, and status pills instead of a middle dot and plain text. The fixture includes distribution labels and initials as drawn. The current Groves port supplies no distribution label or version; a live row uses its name monogram, dye and state. The 16c fixture uses the port's blue Fedora dye instead of the older `three-tabs` fixture's slate.
- The shots show keyboard focus on `rust` (third, not second), with a focus outline and a coloured edge rather than the mockup's pointer hover. There are no split controls until #369. The provisional keyboard shortcut for the chooser is **Ctrl+Shift+Down**, also in the arrow tooltip. Neither Ctrl+T nor Ctrl+Alt+T is a Terminal binding.

The menu reads a fresh list on open. Choosing a grove rechecks its **name**, even for the default row. A stale choice, failed start, timeout or spawn failure shows a notice instead of silently opening a different target. This differs from an unspecified new tab below. New grove… asks the shared Launcher to activate Groves; it does not create a grove itself.

## What the default-grove check covers

The live binary gets the **unavailable fake** until #439, so new windows, the plus button and Ctrl+Shift+T currently reach the host. No real Groves service, `groves enter` child or VM drill was exercised. The model and driver tests use the scripted port, not a second implementation of default selection.

- TM2 qualification: the tests check a **usable** default, not that every row marked default can be entered. No answer, no default, a malformed answer, `error`, `image-missing` or `deleting` opens the marked host, never another grove. A future state word preserves the requested default on initial lookup.
- `creating` and `stopped` show “Starting…” with input disabled. Watch and recheck the named grove, requesting Start only once if stopped. `running` or `updating` allows entry; a queued Start or an unknown word alone does not. The driver rechecks at a 30-second deadline in case a signal was lost. A failed start, removal while waiting, timeout or failure to spawn falls back once to a fresh, marked host session. No input is replayed.
- After spawn the session is left alone, even after grove removal. VTE reports a child exit, not whether `groves enter` reached a shell: even a fast, nonzero exit ends the pane and never launches a replacement host shell. Real-service timing and this distinction need checking in #439.

## Reproduce

From the repository root, in the Fedora build container:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-terminal --features fixture
out=docs/evidence/apps/terminal
for scheme in light dark; do
  for fixture in three-tabs host-only; do
    image/vm/dev-build.sh xtask shot --out "$out/$fixture-$scheme.png" --size 1300x852 -- target/debug/alder-terminal --fixture "$fixture" --scheme "$scheme"
  done
  image/vm/dev-build.sh xtask shot --out "$out/new-tab-menu-$scheme.png" --size 1300x852 \
    --then 'wtype -s 100 -k Home -s 30 -k Down -s 60 -k Down -s 60 -k Down -s 5000' \
    -- target/debug/alder-terminal --fixture new-tab-menu --scheme "$scheme"
done
image/vm/dev-build.sh xtask shot --out "$out/three-tabs-tall.png" --size 1300x920 -- target/debug/alder-terminal --fixture three-tabs --scheme light
```

For #368, two captures per scheme matched byte for byte. Without `--then` the menu opens with focus in search. In disposable headless Sway, selecting `RuS` with Return and using Ctrl+Alt+3 while filtering for `data` both opened `rust`. Checked the arrow, grove, New grove… and host by pointer as well. Fixture choices did not invoke a marker `SHELL`, `groves` on `PATH` or a test Groves desktop entry. Without `--fixture`, Escape restored input to bash, Ctrl+T transposed `xy` to `yx`, Ctrl+Alt+0 opened a distinct host shell, and New grove… launched the test desktop entry once per activation through GioLauncher. This tested neither a real Groves app nor a real grove.

For #367, two captures of each 1300 × 852 fixture and scheme matched byte for byte. Both `three-tabs` files were unchanged from #366. In headless Sway, opening and navigating real host tabs again gave the shell PID sequence A, B, A, B, A below. In **both** fixtures, neither a marker `SHELL` nor a marker `groves` on `PATH` was invoked, including after six Ctrl+Shift+T presses and a close.

The original #366 checks reproduced all three `three-tabs` SHA-256 hashes. Separately, in disposable headless Sway with `wtype` and real bash children, recording `$BASHPID` after opening, Ctrl+Shift+T, Ctrl+Page Up, Ctrl+Page Down and Ctrl+Shift+W gave A, B, A, B, A. B disappeared from `/proc` while A continued. Exiting another shell returned to A, and closing the last tab exited Terminal. With a container init, both original shell PIDs disappeared; without an init, the last shell exited but PID 1 did not reap it. Also checked title changes and the hidden-output dot. In fixture mode a marker executable supplied as `SHELL` was not invoked, even after opening enough tabs to scroll the strip. These are not the VM replacement test, an input method check or a long-running leak test.
