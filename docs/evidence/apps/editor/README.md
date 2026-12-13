# Editor: the tabbed window (#381)

| Fixture | Headless GTK window | Mockup |
| --- | --- | --- |
| `lisbon`, light, 1300 × 828 | [Light](lisbon-light.png) | [17-editor.png](../../../../design/mockups/17-editor.png) |
| `lisbon`, warm charcoal, 1300 × 828 | [Dark](lisbon-dark.png) | [17-editor.png](../../../../design/mockups/17-editor.png) (structure; the mockup is light) |

The [model fixture](../../../../apps/editor/model/src/fixtures.rs) supplies all three tabs, their status and the cursor. The [note](../../../../apps/editor/model/src/lisbon.md) is inserted before listening for edits. “Saved” is the fixture's initial status, not a write performed by this app. These are fullscreen Sway captures, not a booted Alder session.

## Comparison, light first

- No surrounding desktop, taskbar, external shadow or pointer. The sidebar has the working toggle and Outline/Folder switch, but only the section heading: no heading count, rows, selection, folder contents, reading statistics or autosave footer. The kit sidebar has slightly different caption spacing and the selected switch label is heavier.
- One draggable header. All tabs have a file-text icon and a close button, including Untitled 1: its unsaved dot sits beside the close button instead of replacing it. The kit's tool and window icons, weights, tab shadows, sizes, gaps and positions differ slightly. Preview, search and menu are insensitive and dim; preview is not selected. The Notes chip uses the kit's filled tag and the available pencil instead of the outlined notebook. The strip's text, check mark and spacing differ slightly.
- GtkSourceView occupies the full remaining width; there is no split, divider or preview. Text is plain JetBrains Mono, without Markdown colours, heading and emphasis weights, dimmed completed items or italics. The fixture has the example.org listing URL. Glyph shapes, weight and the thin blinking caret differ from the mockup. The strip and native insertion point agree at line 20, column 25, before the comma.
- The native gutter is narrower, with more space between the numbers and the text. The generated [schemes](../../../../image/rootfs/usr/share/gtksourceview-5/styles) use ink-3 for numbers and **bold ink-2 rather than ink** for the current number. The native band starts after the numbers and uses the generated composite of fill-2 rather than the mockup's fill-1. Neither is patched in Editor (#437). Syntax highlighting is off; no language is assigned to the buffer. Warm charcoal uses the same layout with the dark generated scheme.

## Reproduce

From the repository root, with the Fedora build container:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/lisbon-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture lisbon --scheme "$scheme"
done
```

`wtype` supplies a virtual keyboard without entering any text. GtkSourceView draws the band only in an active window; it was absent in a seatless capture. Debug and fixture builds add the source tree's generated style directory and development icons. An installed build uses GtkSourceView's standard XDG data search path. Installed icons and live system scheme changes were not tested.

## Interaction checks

In a separate disposable Sway session using the Fedora build, `wtype`, a virtual pointer and `grim`:

- Toggled the sidebar off and on, selected Folder, clicked **+** and typed. Also used Ctrl+N, typed `typed`, selected the final two characters with Shift+Left twice and replaced them with `x`. Two Ctrl+Z presses removed `x` then restored `ed`. GTK's simple input method showed an underlined dead acute accent, then committed `é` on `e`; the strip read line 1, column 7 for `typedé`. This checks composition, not IBus or a real keyboard layout. A separate synthetic Ctrl+Shift+U sequence did not enter Unicode hex mode with `wtype`.
- Ctrl+N opened another buffer. Ctrl+Tab returned to the original text and cursor; also checked scrolling and wraparound with eight tabs. Ctrl+W closed a clean tab. Ctrl+S explained that saving is unavailable. Ctrl+W on an edited tab left the original text open and explained why: without a draft backend the app answers `KeepFailed`, never `Kept`.
- Both a compositor close request and the kit's close button prompted on unsaved text. Enter (default Cancel) and Escape preserved the window and edits. App shortcuts did not create a tab in the dialog. Explicit **Discard All** exited. The same safeguard applied with an edited *background* tab in `lisbon`; closing the clean Lisbon tab selected Groceries. A clean window closed without a prompt.

The GTK-specific buffer test can also be run on a disposable display with `cargo test --locked -p alder-editor --features fixture -- --ignored`. No file, draft, session recovery or forced-termination protection is implemented here. Copy any text you need before leaving this build.
