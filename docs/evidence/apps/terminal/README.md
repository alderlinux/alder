# Terminal: the tabbed window and default grove (#366, #367)

| Fixture | Headless GTK window | Approved mockup |
| --- | --- | --- |
| `three-tabs`, light, 1300 × 852 | [Light](three-tabs-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) |
| `host-only`, light, 1300 × 852 | [Light](host-only-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (window), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `three-tabs`, warm charcoal, 1300 × 852 | [Dark](three-tabs-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure; the mockup is light) |
| `host-only`, warm charcoal, 1300 × 852 | [Dark](host-only-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure), [16c-terminal-new-tab.png](../../../../design/mockups/16c-terminal-new-tab.png) (host name and lock) |
| `three-tabs`, light, 1300 × 920 | [Full transcript](three-tabs-tall.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (extra height to show every row) |

The model supplies the three sessions and the transcript from [terminal.js](../../../../design/mockups/src/terminal.js). `host-only` uses the unavailable `FakeGroves` and a recorded host prompt. The backend feeds the recording to VTE as **output**, not commands. No shell, PTY, Groves service or running Alder session is involved in the pictures.

## Comparison, light first

- The window has one header. From left to right: new tab and arrow, `work alder` (raised, ochre underline and close), `work hugo server` (activity dot), `rust cargo watch`, search, menu, rule and window controls. The kit's chip has a smaller flat monogram (14 rather than 16 logical pixels), different dyes from the mockup's distribution gradients and different lettering. The tab shadow, weights, spacing, icon sizes and positions differ slightly. Inactive titles use ink, names ink-2. The arrow, search and menu are insensitive pending their surfaces. The fullscreen capture also dims minimise and maximise. The picture excludes the surrounding desktop, taskbar and external shadow.
- The [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md) and the existing backend use 13.5 **points**; [terminal.css](../../../../design/mockups/src/terminal.css) uses 13.5 **pixels**. The grid is larger, with a slightly smaller left inset, uniform row spacing and no extra gaps between commands. At the mockup window size the first two lines (`git pull --rebase` and `Updating …`) are in scrollback. The taller capture changes only the window height. VTE renders the ANSI colours, glyphs and block cursor (copper rather than ink). The grid ground is the terminal token: paper-raised in light, deeper than paper-raised in warm charcoal.
- No command gutter, exit or timing labels, scroll-edge marks, hover highlight, path underline, pointer, tooltip or hover actions. These belong to later work. No splits or menu contents here. The [new-tab mockup](../../../../design/mockups/16c-terminal-new-tab.png) shows an open menu with Ctrl+T. The command table and #367 use **Ctrl+Shift+T**; the menu is #368.
- `three-tabs` keeps the drawn distribution letters U and F. The Groves port supplies **name** monograms W and R for `work` and `rust`, and supplies its own dyes. The fixture is a visual reference, not a live port response.
- Neither mockup shows this host-only window. Instead of three tabs in two groves and command history, there is one neutral-underlined tab with a lock before “Alder (system)” in the kit's tag, a `rowan@alder` prompt and an otherwise empty grid. In 16c the lock follows the name in a menu row beside an Alder mark, shortcut and description. No hatched band or first-run offer here (#368, #375).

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
done
image/vm/dev-build.sh xtask shot --out "$out/three-tabs-tall.png" --size 1300x920 -- target/debug/alder-terminal --fixture three-tabs --scheme light
```

For #367, two captures of each 1300 × 852 fixture and scheme matched byte for byte. Both `three-tabs` files were unchanged from #366. In headless Sway, opening and navigating real host tabs again gave the shell PID sequence A, B, A, B, A below. In **both** fixtures, neither a marker `SHELL` nor a marker `groves` on `PATH` was invoked, including after six Ctrl+Shift+T presses and a close.

The original #366 checks reproduced all three `three-tabs` SHA-256 hashes. Separately, in disposable headless Sway with `wtype` and real bash children, recording `$BASHPID` after opening, Ctrl+Shift+T, Ctrl+Page Up, Ctrl+Page Down and Ctrl+Shift+W gave A, B, A, B, A. B disappeared from `/proc` while A continued. Exiting another shell returned to A, and closing the last tab exited Terminal. With a container init, both original shell PIDs disappeared; without an init, the last shell exited but PID 1 did not reap it. Also checked title changes and the hidden-output dot. In fixture mode a marker executable supplied as `SHELL` was not invoked, even after opening enough tabs to scroll the strip. These are not the VM replacement test, an input method check or a long-running leak test.
