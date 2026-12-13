# Terminal: the tabbed window (#366)

| Fixture | Headless GTK window | Approved mockup |
| --- | --- | --- |
| `three-tabs`, light, 1300 × 852 | [Light](three-tabs-light.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) |
| `three-tabs`, warm charcoal, 1300 × 852 | [Dark](three-tabs-dark.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (structure; the mockup is light) |
| `three-tabs`, light, 1300 × 920 | [Full transcript](three-tabs-tall.png) | [16-terminal.png](../../../../design/mockups/16-terminal.png) (extra height to show every row) |

The model supplies the three sessions and the transcript from [terminal.js](../../../../design/mockups/src/terminal.js). The backend feeds the recording to VTE as **output**, not commands. No shell, PTY, Groves service or running Alder session is involved in the pictures.

## Comparison, light first

- The window has one header. From left to right: new tab and arrow, `work alder` (raised, ochre underline and close), `work hugo server` (activity dot), `rust cargo watch`, search, menu, rule and window controls. The kit's chip has a smaller flat monogram (14 rather than 16 logical pixels), different dyes from the mockup's distribution gradients and different lettering. The tab shadow, weights, spacing, icon sizes and positions differ slightly. Inactive titles use ink, names ink-2. The arrow, search and menu are insensitive pending their surfaces. The fullscreen capture also dims minimise and maximise. The picture excludes the surrounding desktop, taskbar and external shadow.
- The [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md) and the existing backend use 13.5 **points**; [terminal.css](../../../../design/mockups/src/terminal.css) uses 13.5 **pixels**. The grid is larger, with a slightly smaller left inset, uniform row spacing and no extra gaps between commands. At the mockup window size the first two lines (`git pull --rebase` and `Updating …`) are in scrollback. The taller capture changes only the window height. VTE renders the ANSI colours, glyphs and block cursor (copper rather than ink). The grid ground is the terminal token: paper-raised in light, deeper than paper-raised in warm charcoal.
- No command gutter, exit or timing labels, scroll-edge marks, hover highlight, path underline, pointer, tooltip or hover actions. These belong to later work. No splits or menu contents here. A live new tab runs the host shell; choosing a default grove and the host band are not part of this check.

## Reproduce

From the repository root, in the Fedora build container:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-terminal --features fixture
out=docs/evidence/apps/terminal
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "$out/three-tabs-$scheme.png" --size 1300x852 -- target/debug/alder-terminal --fixture three-tabs --scheme "$scheme"
done
image/vm/dev-build.sh xtask shot --out "$out/three-tabs-tall.png" --size 1300x920 -- target/debug/alder-terminal --fixture three-tabs --scheme light
```

A second capture produced the same three SHA-256 hashes. Separately, in disposable headless Sway with `wtype` and real bash children, recording `$BASHPID` after opening, Ctrl+Shift+T, Ctrl+Page Up, Ctrl+Page Down and Ctrl+Shift+W gave A, B, A, B, A. B disappeared from `/proc` while A continued. Exiting another shell returned to A, and closing the last tab exited Terminal. With a container init, both original shell PIDs disappeared; without an init, the last shell exited but PID 1 did not reap it. Also checked title changes and the hidden-output dot. In fixture mode a marker executable supplied as `SHELL` was not invoked, even after opening enough tabs to scroll the strip. These are not the VM replacement test, an input method check or a long-running leak test.
