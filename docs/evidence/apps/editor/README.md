# Editor

## Native Markdown preview (#385)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `lisbon`, light | [Light](lisbon-preview-light.png) | [17-editor.png](../../../../design/mockups/17-editor.png) |
| `lisbon`, warm charcoal | [Dark](lisbon-preview-dark.png) | [17-editor.png](../../../../design/mockups/17-editor.png) (structure; the reference is light) |

### What the marker and toggle mean

The [preview model](../../../../apps/editor/model/src/preview.rs) groups each heading and its contents through the line before the next heading, regardless of depth. The copper bar marks that section's heading. Line 20 is in **Days** (17–22); line 23 starts **Food to try**. Before the first heading, or without headings, each standalone element has its own source span. No element is marked in a gap between these spans.

Preview starts on for Markdown. The header toggle remembers its setting in this window; other languages hide the pane and disable the toggle. Source and preview scroll independently. Outline and preview share the front buffer's debounced snapshot and one worker. A tab change, edit or toggle invalidates the previous request. No preview parse is requested while hidden. GTK copies the input and creates the widgets on its own thread; parsing and building the block tree happen off-thread. No large-document performance budget was measured.

The [native widgets](../../../../apps/editor/app/src/preview.rs) use plain labels with Pango attributes, never a web view or document-provided markup. Links are visual only, with no open action. Task checkboxes are insensitive and cannot edit the document. Unsupported structures such as HTML, images, fenced code and nested lists show as source text, not loaded content. No URI is opened. The parser is `pulldown-cmark` with default features off, enabling tables and task markers at parse time.

### Comparison, light first

- The two panes share the width equally, so the source is wider and the preview narrower than drawn. The serif title uses the brand family and display token. The heading sizes, leading, wrapping, margins, list spacing and bullet positions differ. The lead's bold text uses its paragraph colour. The checkboxes use the native disabled appearance; tick and border weights differ. Links have a solid underline. Table columns, rules, alignment, inline-code background and quote inset differ slightly. The code span has no rounded padding. The copper bar follows the section independently of the source's scroll position.
- The [outline comparison](#markdown-outline-384) still applies to rows and metrics: **169 words · 1 min read**, not the illustrative 152, and no autosave claim. The [Markdown syntax and gutter differences](#generated-syntax-schemes-383) remain, including headings, delimiters, checked items, links, table, inline code, quote, native gutter and current-line band.
- The [window chrome](#original-tabbed-window-381-before-syntax-highlighting) still differs in spacing, weights, icons, switch, tab close buttons, Notes chip and strip. The preview button is now active. Search and menu remain dim. These fullscreen captures omit the desktop, outer shadow, pointer and taskbar. Warm charcoal uses the same layout.

### Reproduce the preview captures

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=3 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/lisbon-preview-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture lisbon --scheme "$scheme"
done
```

### Behaviour checked

In a disposable Fedora Sway session, clicked **Food to try**, then **Getting there**, and appended a word. Both the outline and preview changed. The toggle hid the preview and kept it hidden on **Groceries.md**. Showing it there produced an empty page, not the Lisbon text. Entered a new heading, checked and unchecked tasks, a link, an HTML span and an image reference: the link showed its label; the last two stayed literal. **Untitled 1** had no preview. Returning to Lisbon restored its own text and preview. Ctrl+Z removed the edit from both; Ctrl+W kept the unsaved tab open. No real files or external app were used.

`cargo test --locked -p alder-editor --features fixture -- --ignored` on the disposable display also checked non-markup labels, insensitive checkboxes, marker movement and toggling during an in-flight scan. `xtask shot` makes [Alder's fonts](../../../../design/fonts) available. The separate pointer drill without that font setup showed Greek-looking fallback glyphs in the title; neither committed capture showed that problem. No booted image, desktop session or installed font setup was exercised.

## Markdown outline (#384)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `lisbon`, light | [Light](lisbon-outline-light.png) | [17-editor.png](../../../../design/mockups/17-editor.png) |
| `lisbon`, warm charcoal | [Dark](lisbon-outline-dark.png) | [17-editor.png](../../../../design/mockups/17-editor.png) (structure; there is no dark version of the note) |

### Comparison, light first

- The [note](../../../../apps/editor/model/src/lisbon.md) has five headings on lines 1, 6, 11, 17 and 23. The last heading before the caret at line 20, column 25 is **Days**. Both shots show it in copper. The kit's rows are slightly taller, its heading markers smaller and its label weights, caption and indents slightly different from the drawing.
- **169 words · 1 min read**, not the illustrative 152 words: the [model](../../../../apps/editor/model/src/outline.rs) counts whitespace-separated source tokens, including Markdown markup, and rounds up at 200 per minute (zero for empty text). The footer uses one weight and one line. It does **not** say “Saved as you type”: there is no autosave. “Saved” in the strip is fixture data.
- The source still fills the pane; there is no preview, divider or preview marker. The [syntax comparison below](#generated-syntax-schemes-383) still applies to Lisbon's headings, emphasis, list markers, checkboxes, links, tables, inline code and quotation. The native gutter, band and thin caret still differ. No local scheme corrections.
- The [original chrome differences](#original-tabbed-window-381-before-syntax-highlighting) remain: fullscreen without the desk or exterior shadow, slightly different header, switch and strip spacing, weights and icons, all tabs with a file icon and close button, filled Notes tag with pencil, dim preview/search/menu. The Outline is now populated. Warm charcoal uses the same layout.

### Reproduce the outline captures

From the repository root at `bbfbb7e`, before the preview was added:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/lisbon-outline-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture lisbon --scheme "$scheme"
done
```

### Behaviour checked

The M1 scanner recognises top-level ATX headings outside backtick and tilde fences, not Setext headings, inline formatting, nested Markdown containers or code symbols. This is a pure scan, not the RFC's later tree-sitter parser. The GTK thread copies the front Markdown buffer after the `fast` token delay. One scan at a time runs off-thread. An edit disables old rows until refresh; switching documents clears them. A scan or click from an obsolete revision cannot navigate the new one. Moving the caret alone needs no new scan.

In disposable Fedora Sway with a virtual pointer and `wtype`:

- Clicked **Food to try**, then **Getting there**: the strip moved to lines 23 and 6, column 1, with the source still saved. Appending a word to the heading updated its row and the footer to 170 words. Ctrl+Z restored both without claiming a save.
- Ctrl+Tab to **Groceries.md** showed zero headings and zero words. Entered two headings and a third inside a tilde fence: only the two outside appeared. Clicking the first moved to line 1. **Untitled 1** showed no Markdown outline. Returning to Lisbon restored its own selection. With 40 generated headings in Groceries, the sidebar scrolled to the last row and back to the first with Ctrl+Home.
- The GTK tests (`cargo test --locked -p alder-editor --features fixture -- --ignored` on a disposable display) also checked stale buttons, switching away and back during an outstanding scan, the preamble, undo and scheme changes. No real desktop session or large-file budget was tested.

### Folder boundary (#444)

There is no open-project/root contract in Editor yet. A tab's parent folder or grove chip does not identify a project. The shared launcher supports `ShowItems`, but there is no live project to hand it. The regular window and Lisbon show the kit's **No project open** state. Only `--fixture rust-code` supplies an explicit flat example project. In Sway, Folder showed the three example files, the unsaved dot on Cargo.toml and the current tab in copper. Clicking event.rs selected its tab; closing it left its row disabled. **Show in Files** is disabled in the fixture. No project discovery, directory reads, file management or external launch takes place.

## Generated syntax schemes (#383)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `lisbon`, light | [Light](lisbon-syntax-light.png) | [17-editor.png](../../../../design/mockups/17-editor.png) |
| `rust-code`, light | [Light](rust-code-light.png) | [17b-editor-code-dark.png](../../../../design/mockups/17b-editor-code-dark.png) (structure; the mockup is dark) |
| `lisbon`, warm charcoal | [Dark](lisbon-syntax-dark.png) | [17-editor.png](../../../../design/mockups/17-editor.png) (structure; the mockup is light) |
| `rust-code`, warm charcoal | [Dark](rust-code-dark.png) | [17b-editor-code-dark.png](../../../../design/mockups/17b-editor-code-dark.png) |

The model supplies the language, tabs, initial status and caret. Only the initially selected tab receives the [note](../../../../apps/editor/model/src/lisbon.md) or [Rust excerpt](../../../../apps/editor/model/src/rust-code.txt). The excerpt is the 32 displayed lines of `MODEL` from [editor.js](../../../../design/mockups/src/editor.js), plus a final newline, not an entire Rust module. The grove chip and “Saved” status are fixture data. No grove, file access or running Alder session is needed.

### Comparison, light first

Editor uses GtkSourceView 5.22's own definitions and the [generated XML](../../../../image/rootfs/usr/share/gtksourceview-5/styles) unchanged. The mockups instead use the regular expressions in `editor.js`. The following differences apply in both schemes; the opposite-palette shots have no direct colour reference.

- **Lisbon:** The entire heading is bold heather rather than just a muted heather `#` followed by bold ink. The strong emphasis includes the asterisks. List markers are ochre, checked boxes are not moss and completed items are not dimmed. The link label is fen, but the URL is also fen and underlined, not muted. Delimiters and table rules are not subdued. Inline code lacks the moss text and soft background; the quote has a quiet marker and upright text instead of a heather marker and italic text. GtkSourceView names the styles `markdown:code-span` and `markdown:blockquote-marker`; the XML names `markdown:code` and `markdown:blockquote`. The caret is at line 20, column 25. There is still no preview, split or outline. The Notes tag uses a pencil rather than a notebook.
- **Rust:** Keywords are heather, comments muted and italic, and the derive attribute clay. Scope prefixes such as `std::collections::` and `CompositorEvent::` are clay (`rust:scope` maps to `def:preprocessor`). Other named types and variants stay ink instead of fen; `self` stays ink instead of heather. Function names are not heavier and punctuation is not muted. JetBrains Mono displays ligatures, including the match arrow. The caret is at line 27, column 77, before the semicolon. No vertical indent guides or boxed bracket pair. The kit's rust chip is a flat slate monogram. No path ancestors, “Spaces: 4”, VS Code button, symbol rows or grove footer. The insensitive preview tool is present even for Rust.
- **Both:** As in the original window captures below, the kit's spacing, shadows, weights, icons, switches and strip differ slightly. All tabs use file-text icons and have close buttons even when inactive or marked with an unsaved dot. The sidebar shows only the section heading. Search, menu and preview are dim. Fullscreen shots omit the desktop, taskbar and exterior shadow. The thinner blinking caret, native gutter spacing, full ink-3 numbers, bold ink-2 current number and stronger fill-2 band excluding the gutter differ from the drawings (#897). No local overrides for these or the syntax differences (#437).

### Reproduce the syntax captures

From the repository root at `c18cde4`, before the outline was added:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  for fixture in lisbon rust-code; do
    out=$fixture
    if [ "$fixture" = lisbon ]; then out=lisbon-syntax; fi
    image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/$out-$scheme.png" \
      --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture "$fixture" --scheme "$scheme"
  done
done
```

In disposable Sway, `cargo test --locked -p alder-editor --features fixture -- --ignored` changed the kit's GTK setting light → dark → light with both buffers alive. It checked the actual first syntax tag against `markdown:header` or `def:keyword` in `alder-light` / `alder-dark`, with no synthetic edit or undo entry. The desktop appearance service and installed image were not exercised. In a separate dark `rust-code` run, Ctrl+Tab showed empty `event.rs` and edited `Cargo.toml` tabs, then the original Rust text. Ctrl+W after typing kept `model.rs` open; Escape cancelled window discard.

## Original tabbed window (#381, before syntax highlighting)

| Fixture | Headless GTK window | Mockup |
| --- | --- | --- |
| `lisbon`, light, 1300 × 828 | [Light](lisbon-light.png) | [17-editor.png](../../../../design/mockups/17-editor.png) |
| `lisbon`, warm charcoal, 1300 × 828 | [Dark](lisbon-dark.png) | [17-editor.png](../../../../design/mockups/17-editor.png) (structure; the mockup is light) |

The [model fixture](../../../../apps/editor/model/src/fixtures.rs) supplies all three tabs, their status and the cursor. The [note](../../../../apps/editor/model/src/lisbon.md) is inserted before listening for edits. “Saved” is the fixture's initial status, not a write performed by this app. These are fullscreen Sway captures, not a booted Alder session.

### Comparison, light first

- No surrounding desktop, taskbar, external shadow or pointer. The sidebar has the working toggle and Outline/Folder switch, but only the section heading: no heading count, rows, selection, folder contents, reading statistics or autosave footer. The kit sidebar has slightly different caption spacing and the selected switch label is heavier.
- One draggable header. All tabs have a file-text icon and a close button, including Untitled 1: its unsaved dot sits beside the close button instead of replacing it. The kit's tool and window icons, weights, tab shadows, sizes, gaps and positions differ slightly. Preview, search and menu are insensitive and dim; preview is not selected. The Notes chip uses the kit's filled tag and the available pencil instead of the outlined notebook. The strip's text, check mark and spacing differ slightly.
- GtkSourceView occupies the full remaining width; there is no split, divider or preview. Text is plain JetBrains Mono, without Markdown colours, heading and emphasis weights, dimmed completed items or italics. The fixture has the example.org listing URL. Glyph shapes, weight and the thin blinking caret differ from the mockup. The strip and native insertion point agree at line 20, column 25, before the comma.
- The native gutter is narrower, with more space between the numbers and the text. The generated [schemes](../../../../image/rootfs/usr/share/gtksourceview-5/styles) use ink-3 for numbers and **bold ink-2 rather than ink** for the current number. The native band starts after the numbers and uses the generated composite of fill-2 rather than the mockup's fill-1. Neither is patched in Editor (#437). Syntax highlighting is off; no language is assigned to the buffer. Warm charcoal uses the same layout with the dark generated scheme.

### Reproduce the original window captures

From the repository root at `4cbca21`, with the Fedora build container:

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=6 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/lisbon-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture lisbon --scheme "$scheme"
done
```

`wtype` supplies a virtual keyboard without entering any text. GtkSourceView draws the band only in an active window; it was absent in a seatless capture. Debug and fixture builds add the source tree's generated style directory and development icons. An installed build uses GtkSourceView's standard XDG data search path. Installed icons and live system scheme changes were not tested.

### Interaction checks

In a separate disposable Sway session using the Fedora build, `wtype`, a virtual pointer and `grim`:

- Toggled the sidebar off and on, selected Folder, clicked **+** and typed. Also used Ctrl+N, typed `typed`, selected the final two characters with Shift+Left twice and replaced them with `x`. Two Ctrl+Z presses removed `x` then restored `ed`. GTK's simple input method showed an underlined dead acute accent, then committed `é` on `e`; the strip read line 1, column 7 for `typedé`. This checks composition, not IBus or a real keyboard layout. A separate synthetic Ctrl+Shift+U sequence did not enter Unicode hex mode with `wtype`.
- Ctrl+N opened another buffer. Ctrl+Tab returned to the original text and cursor; also checked scrolling and wraparound with eight tabs. Ctrl+W closed a clean tab. Ctrl+S explained that saving is unavailable. Ctrl+W on an edited tab left the original text open and explained why: without a draft backend the app answers `KeepFailed`, never `Kept`.
- Both a compositor close request and the kit's close button prompted on unsaved text. Enter (default Cancel) and Escape preserved the window and edits. App shortcuts did not create a tab in the dialog. Explicit **Discard All** exited. The same safeguard applied with an edited *background* tab in `lisbon`; closing the clean Lisbon tab selected Groceries. A clean window closed without a prompt.

The GTK-specific buffer test can also be run on a disposable display with `cargo test --locked -p alder-editor --features fixture -- --ignored`. No file, draft, session recovery or forced-termination protection is implemented here. Copy any text you need before leaving this build.
