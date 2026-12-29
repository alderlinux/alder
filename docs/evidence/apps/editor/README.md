# Editor

## Split view and Quick open "Open beside" (#1068)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `split-view`, light | [Light](split-view-light.png) | [17o-editor-split-dark.png](../../../../design/mockups/17o-editor-split-dark.png) (structure; the reference is dark) |
| `split-view`, warm charcoal | [Dark](split-view-dark.png) | [17o-editor-split-dark.png](../../../../design/mockups/17o-editor-split-dark.png) |

Two panes sit side by side in a horizontal `GtkPaned` inside one window. Each pane has its own header with the file name, live caret position (`Ln X, Col Y`), unsaved dot when modified, and a close button. The focused pane carries a copper accent hairline under its header and owns the active tab, location strip, Outline, Find, and Focus mode; the unfocused pane is slightly dimmed (`opacity: 0.82`). Every open document keeps a single `GtkSourceView` `Buffer` keyed by `DocumentId`, so opening the same file in both panes shares the live buffer and undo/redo history in step.

Quick open (`17c`) now enables `Ctrl+Enter` ("Open beside") for files and open tabs, routing through the single document identity, draft-recovery, and disk-loading path (`Event::OpenBeside` / `Event::SelectBeside`) without a parallel loader. `Ctrl+Enter` on line jumps or commands refuses cleanly without substituting an ordinary open. `Ctrl+\` (`view.split`) and the header bar split button toggle split view.

In Fedora 45 headless Sway, all 14 GTK display tests passed (`cargo test -p alder-editor --features fixture --locked -- --ignored`), including `split_view_supports_focus_switching_shared_buffers_undo_close_and_unsaved_safety` (focus switching, independent edits in both panes, shared-buffer synchronized editing and undo/redo, unsaved-close discard confirmation and cancellation in both panes, and pane close preserving tabs) and `quick_open_navigates_and_never_substitutes_an_unsupported_open` (`Ctrl+Enter` refusal on commands, `Ctrl+Enter` opening files and tabs beside).

### Reproduce the split-view captures

```sh
cargo build --locked -p alder-editor --features fixture
for scheme in light dark; do
  cargo xtask shot --bus --out "docs/evidence/apps/editor/split-view-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- \
    target/debug/alder-editor --fixture split-view --scheme "$scheme"
done
```

## Distinct ordinary search matches in GtkSourceView (#942)

Updated `find-open` captures: [Light](find-open-light.png) and [Dark](find-open-dark.png) (reference: [17f-editor-find-dark.png](../../../../design/mockups/17f-editor-find-dark.png)).

`alder-theme-bridges` now derives `search-match` from `syntax.number` mixed at 22% over `syntax.background` (`#EADEC6` light, `#4D4029` warm charcoal), keeping ordinary search matches clearly distinct from copper text selection (`#F5E8DD` / `#413227`), `current-line`, and the current match treatment (`accent` 30% mix + outline). Verified both in pure unit tests (`alder-theme-bridges`) and live `GtkSourceView` `SearchContext` light ↔ warm charcoal switching tests (`find::tests::revision_and_tab_changes_invalidate_the_current_match`) with syntax highlighting, active line, and overlapping text selection.

## A save that failed (#1337)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `save-failed`, light | [Light](save-failed-light.png) | [17p-editor-save-failed.png](../../../../design/mockups/17p-editor-save-failed.png) |
| `save-failed`, warm charcoal | [Dark](save-failed-dark.png) | [17p-editor-save-failed.png](../../../../design/mockups/17p-editor-save-failed.png) (structure; the reference is light) |

Differences from the drawing: the strip has no folder breadcrumb (“Trips /”) outside a grove; the drive chip is the fixture's, and a real window does not yet classify a drive, so it shows the file name alone. The other differences of the [Lisbon comparison](#native-markdown-preview-385) apply.

In Fedora 45 headless Sway, with a `tmpfs` at `/run/media/tester/Stick` as the drive: text typed with it mounted was saved; after `umount -l` and more typing the tab, banner and strip warned and a draft was kept; after `kill -9` and a restart they warned again; mounting a fresh `tmpfs` with the old file wrote the text without an edit, and the warning and the draft went. “Save a copy in Documents” (virtual pointer) wrote the text there and cleared the warning; “Save as…” opened the chooser with the file's name. No physical drive, no portal chooser and no installed session were used.

## Quick open (#391, partial)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `quick-open`, light | [Light](quick-open-light.png) | [17c-editor-palette.png](../../../../design/mockups/17c-editor-palette.png) |
| `quick-open`, warm charcoal | [Dark](quick-open-dark.png) | [17c-editor-palette.png](../../../../design/mockups/17c-editor-palette.png) (structure; the reference is light) |

### What works and what is still missing

- **One field and four providers.** Ctrl+P opens the kit palette. File names use [`alder-search`](../../../../crates/alder-search/src/lib.rs), not a private index. [Editor](../../../../apps/editor/model/src/quick_open.rs) asks for names only, at most 100 hits per root, with hidden entries off. It asks under home and each running grove's home, drops the previous runs on an edit, filters out folders, links and unconfirmed grove paths, and combines duplicate paths. Open tabs take precedence. `Recent` comes from `Recents` (up to 100 entries); a recent file in a running grove appears with its chip under Files in groves. The shared home walk can itself enter `~/Groves`, so results are filtered even when the Groves port is down. An incomplete run identifies the affected root, not every missed subfolder. Ordinary windows have an unavailable Groves port pending #441; **live grove coverage has not been demonstrated**.
- `@` uses only the front buffer's current Markdown headings or Rust/TOML declarations. `:` takes a positive decimal line within that buffer. `>` uses the same eight commands and chords as [keyboard dispatch](../../../../apps/editor/app/src/commands.rs), including Quick open. With no prefix, matching commands follow the file groups for nonempty input. Until **both** search and Recents finish, commands are visible but never selected by default: use an arrow or click to choose one, or type `>` to go straight to commands. The shared ranking function orders and marks each group. Up/Down stop at the ends; Enter chooses and Escape dismisses. The field and its selection survive result updates.
- **Open is partial.** Enter selects an existing tab, jumps, runs a command, or opens an in-memory example in `quick-open`. A new real file reports that disk opening is unavailable (#382). Ctrl+Enter reports that opening beside is unavailable; it never substitutes an ordinary open. Split view and the drawing's “Open a folder from a grove…” command need separate work. This is not a parity waiver or a replacement-test result.

### Comparison, light first

- The [fixture](../../../../apps/editor/model/src/fixtures.rs) shows `cargo` over Lisbon, with `rust` and `work` running in `FakeGroves`. `MemSearch` finds the two manifests and lockfile. `MemRecents` supplies the cheatsheet and `.cargo/config.toml`; the latter matches its parent, not its name. KB3 breaks the prefix tie by title: **Cargo.lock** is first and selected, followed by the two **Cargo.toml** rows, then **config.toml**. The drawing has the manifests first, config third and the lockfile last. No real command matches `cargo`, so there is **no Commands group**, folder icon or Ctrl+Shift+O binding in this capture.
- The panel has the same top offset, centred without a veil. It is a little narrower and shorter. Its outline, shadow, corners, field padding, search glyph, native blinking caret, prefix spacing, keycaps, section margins, row heights, weights and subtitle contrast differ. The running names share the uppercase group caption instead of a right-aligned sentence. All files have the kit's plain text-document icon, without a tile. The **R** chip follows the title, not a right-aligned **F**; the selected row has no return badge. Only its matched run is copper; the other matches are bold ink. The subtitles omit the illustrative Cargo-settings explanation and “opened yesterday”; there is no separate Notes label. The footer says **choose**, shows **Esc close** instead of offering Ctrl+Enter, and keeps the file scope.
- The [Lisbon comparison](#native-markdown-preview-385) still applies behind the panel: equal pane widths, native syntax, gutter and current-line treatment, preview typography, wrapping, table and task styles, outline spacing and **169** rather than 152 words, no autosave promise, different tab icons, close buttons and dot, Notes tag, header, switch and strip spacing. Find is now enabled; the menu is not. “Saved” is fixture state only. Both captures are fullscreen without the desktop, taskbar, pointer or exterior window frame and shadow. Charcoal keeps this layout and uses the generated dark colours.

### What was exercised

In Fedora 45 headless Sway on a private bus with a disposable home, `wtype` moved down to the workspace manifest. Ctrl+Enter left Lisbon intact and reported the missing split; Enter then displayed the example TOML. Ctrl+P returned to Lisbon, `@days` went to 17:1, `:6` to 6:1, `>focus` entered focus mode and `>new` created a tab. In a separate ordinary window, a disposable desktop XBEL entry appeared under Recent. Searching 20 matching home files scrolled to that last, deduplicated recent entry. A matching path under an unlisted grove did not appear. Enter explained the disk limitation and Escape returned to the original edited text. This exercised shared search without a running desktop index, not the index service itself.

The [display tests](../../../../apps/editor/app/src/window/quick_open.rs) hold back in-memory results to exercise both timing failures from the #1072 review. With `close.txt` still pending, Enter on `close` left the saved Lisbon tab and buffer intact; the file became selected on delivery. `>close` still closed the tab with Recents pending. A late Recents reply did not clear the Ctrl+Enter refusal. A later, higher-ranked search hit did not displace a refused disk file or erase the explanation. Moving to another row or editing the query cleared it; attempting to step past the end did not. Undo restored the complete original note. The tests also check invalid lines and stale activation after an edit. Run `cargo test --locked -p alder-editor --features fixture -- --ignored --test-threads=1` on a disposable display. No installed Alder session, live Groves service, real file open/save, split view, screen reader, reference-machine latency or large-tree budget was tested. The private bus lacked desktop Settings and Inhibit portals; GTK warned about the existing colour-scheme setting.

### Reproduce the quick-open captures

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=4 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --bus --out "docs/evidence/apps/editor/quick-open-$scheme.png" \
    --size 1300x828 --with 'wtype -s 60000' -- target/debug/alder-editor --fixture quick-open --scheme "$scheme"
done
```

## Focus mode (#390)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `lisbon`, F11, light | [Light](lisbon-focus-light.png) | [17g-editor-focus.png](../../../../design/mockups/17g-editor-focus.png) |
| `lisbon`, F11, warm charcoal | [Dark](lisbon-focus-dark.png) | [17g-editor-focus.png](../../../../design/mockups/17g-editor-focus.png) (structure; the reference is light) |

### Comparison, light first

- The [required fixture](../../../../apps/editor/model/src/lisbon.md) is **Lisbon in March**, not **A slower kind of week** in [17g](../../../../design/mockups/src/17g-editor-focus.html). Its caret is at **20:25** in the Sintra task rather than at the end of a prose paragraph. The count is **169**, not 186: whitespace-separated source words, as in the outline. “Saved” is the initial model status only. The list, link and part of the table are visible; the document continues below the viewport.
- No tabs, sidebar, strip, preview, search, line numbers, guides or current-line band. The centred writing column is at most **700 logical px** (the launcher-width clamp less one banner-icon inset on each side). This is the same editable GtkSourceView, not rendered Markdown. It keeps hard breaks, inline heading marks, generated syntax colours, native bold headings and the thin blinking caret. It uses the UI title size rather than the drawing’s 17 px prose, large serif title and separately sized subheads. Line spacing, wrapping, heading margins and the space above the pill differ. The pill has its own space; scrolling text cannot cover it.
- Per the [milestone](../../../../design/milestones.md#17g-editor-focuspng-focus-mode), only the caret’s GTK paragraph, including soft wraps, is at full strength. A non-interactive layer of the scheme’s background leaves **38%** of the other lines visible. Unlike the drawing, the title and current section heading also fade. Warm charcoal uses the dark syntax background and the same geometry.
- The top-left exit stays visible as drawn, highlights on hover and has a tooltip. Its fallback restore arrows differ from the focus glyph. The kit window controls are slightly lower and less faint; the pill’s spacing, weights, size, keycap and dividers differ. Both captures are fullscreen with no desktop, taskbar, pointer or exterior shadow.

### Behaviour checked

In disposable Fedora Sway, F11 entered and toggled back; Escape and the top-left button also left focus. Checked the sidebar and preview both on and off, moving the caret, editing, count and unsaved status, undo, horizontal scroll on a long line, vertical scroll at the end of `find-open`, and returning to Find with **3 of 4** still current. Ctrl+F/H, Ctrl+Tab, Ctrl+N and Ctrl+W left focus before acting. Ctrl+S reported unavailable saving. F11 did not enter on the empty window or change mode behind the discard dialog; Escape cancelled that dialog first.

The opt-in GTK tests check the [veil](../../../../apps/editor/app/src/focus.rs) on wrapped and empty paragraphs, and [the live window](../../../../apps/editor/app/src/window.rs) for buffer identity, selection, syntax, undo, count, status, preview and keyboard focus restoration. No typewriter scrolling, real file operations, installed session, assistive technology, large-file or hardware budget tests. The main menu remains disabled; the command is `view.focus` in the keymap and `win.focus-mode` in GTK.

### Reproduce the focus captures

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=3 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/lisbon-focus-$scheme.png" \
    --size 1300x828 --with 'wtype -s 60000' --then 'wtype -k F11' -- \
    target/debug/alder-editor --fixture lisbon --scheme "$scheme"
done
# Optional: same logical window at scale 2 (2600 × 1656 pixels, not committed).
image/vm/dev-build.sh xtask shot --out target/lisbon-focus-2x.png \
  --size 1300x828 --scale 2 --with 'wtype -s 60000' --then 'wtype -k F11' -- \
  target/debug/alder-editor --fixture lisbon --scheme light
```

## Find and replace (#389)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `find-open`, light | [Light](find-open-light.png) | [17f-editor-find-dark.png](../../../../design/mockups/17f-editor-find-dark.png) (structure; the reference is dark) |
| `find-open`, warm charcoal | [Dark](find-open-dark.png) | [17f-editor-find-dark.png](../../../../design/mockups/17f-editor-find-dark.png) |

The [fixture](../../../../apps/editor/model/src/fixtures.rs) shares the [32 visible lines](../../../../apps/editor/model/src/rust-code.txt) with `rust-code`. Its [continuation](../../../../apps/editor/model/src/find-tail.txt) uses `selected` for the active window, unlike `rust-code`. Both are example source, not compiled crates. The same ten real declarations start at the same positions. With case on, `focused` occurs on lines **8, 22, 23 and 27**. The caret starts at **23:26**; GtkSourceView reports **3 of 4**. `active` is replacement text, not a change to the initial buffer.

### Comparison, light first

- The panel overlays the upper right of the editing area without reflowing or dimming the text. Both rows are open; count and toggles sit inside Find. Compared with [17f](../../../../design/mockups/src/17f-editor-find-dark.html), the panel is slightly wider, the fields differ in length, and the border, shadow, corners, spacing, icons, toggle labels, count contrast, button weights and native blinking entry caret differ. The panel can cover underlying content. The current match has a square copper hairline and stronger copper fill, not the drawing’s thicker rounded outline. The native current-line band is still visible.
- Ordinary matches use the generated `search-match`, **not** 17f’s ochre number tint. In Fedora GtkSourceView **5.22.0**, constructing a `GtkSourceStyle` with `background` and `background-set=true` returned the requested colour but `background-set` read back false. Applying it to a fresh text tag set no background; the capture with the attempted override still showed the generated fill. [Editor](../../../../apps/editor/app/src/find.rs) therefore leaves those marks to native search. No second match scan or private scheme. The generated [light](../../../../image/rootfs/usr/share/gtksourceview-5/styles/alder-light.xml) and [dark](../../../../image/rootfs/usr/share/gtksourceview-5/styles/alder-dark.xml) schemes specify the same fill for ordinary matches and **focused text selection**. In a separate pointer drill, selecting text on the current line rendered `#EFEBE4` in light and `#38312B` in charcoal: close to, but not identical to, the ordinary marks. The current match is distinct from both and is not a text selection.
- In the captures, ordinary/current backgrounds sampled from `focused` were `#F5E8DD` / `#E8CBB9` in light and `#413227` / `#5C412E` in charcoal. For these ink-coloured identifiers, the sRGB relative-luminance contrast ratios of ink to those fills were **13.30:1 / 10.41:1** and **10.33:1 / 7.85:1** respectively. Ordinary marks against the page itself are subtle (1.16:1 and 1.31:1). This check does not cover every syntax foreground.
- The [grove comparison](#a-code-file-in-a-grove-387) still applies to the shared **R** chip rather than **F**, chips instead of tab icons, close buttons, unsaved dot, path spacing, kit controls, disabled menu and preview, outline badge sizes, row heights, indent, ellipses, gutter, guides, native syntax colours and font differences. Find is now active. Unlike 17f, the strip includes the scripted VS Code handoff. The footer has no boxes icon and reports unavailable saving instead of promising writes. “Saved” is fixture state only. Both captures omit the desktop, taskbar, pointer and exterior window treatment.

### Behaviour checked

In disposable Fedora Sway, Enter and Shift+Enter moved from the third to the fourth match and back. Ctrl+F focused Find, Ctrl+H focused Replace. Enter in Replace changed one occurrence and advanced; **All 3** changed the rest. Escape returned to the source. Two separate undos reversed the batch then the single edit. Switching tabs closed search, reopening in the empty tab retained the fields but found no matches, and closing a clean tab with search open left no panel. In `lisbon`, changing **Days** to **Nights** updated the source, outline and live preview. Undo restored all three; the tab remained unsaved and Ctrl+W did not discard it.

The opt-in [GTK tests](../../../../apps/editor/app/src/find.rs) cover native wraparound, options, invalid regex and replacement, empty query, deletion, capture groups, read-only refusal, stale callbacks, edits, tab switches and live light → dark → light tag changes. They also check **four occurrences on one line** and separate undo boundaries. [RFC replacement test row 4](../../../rfcs/2026-12-12-alder-editor.md#the-replacement-test) mentions `grep -c`, which counts matching **lines**, not occurrences: it would report one on that input. Editor reports four and replaces four. This is not the VM replacement test. No real document I/O, installed session, assistive technology, reference-hardware timing or large-file budget was exercised.

### Reproduce the find captures

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=3 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/find-open-$scheme.png" \
    --size 1300x828 --with 'wtype -s 60000' -- target/debug/alder-editor --fixture find-open --scheme "$scheme"
done
```

## A code file in a grove (#387)

| Fixture | Headless GTK window, 1300 × 828 | Mockup |
| --- | --- | --- |
| `rust-code`, light | [Light](rust-grove-light.png) | [17b-editor-code-dark.png](../../../../design/mockups/17b-editor-code-dark.png) (structure; the reference is dark) |
| `rust-code`, warm charcoal | [Dark](rust-grove-dark.png) | [17b-editor-code-dark.png](../../../../design/mockups/17b-editor-code-dark.png) |

### What the fixture demonstrates

The initial buffer starts with the [unchanged 32 lines](../../../../apps/editor/model/src/rust-code.txt) from [editor.js](../../../../design/mockups/src/editor.js). The [continuation](../../../../apps/editor/model/src/rust-code-tail.txt) supplies example source below the viewport, not a compiled crate. Tree-sitter finds the ten declarations at lines **6, 12, 15, 36, 52, 67, 88, 104, 109 and 121**. At line 27, column 77, the innermost declaration is `apply`. Its row is copper and its body has the stronger indent rule. `event.rs` and `Cargo.toml` are separate, initially empty buffers.

[Symbols](../../../../apps/editor/model/src/symbols.rs) and the [Markdown outline](../../../../apps/editor/model/src/outline.rs) now use tree-sitter in the same debounced, single-worker snapshot as the preview. Rust lists declarations, not references or a project's index. TOML lists tables, arrays of tables and keys. Columns are GTK character offsets, not parser byte offsets. The Markdown block grammar replaces the fence scanner: only top-level ATX nodes contribute rows, using the existing title and caret rules. The input accounts for GTK paragraph separators, including CRLF as one line, and an implicit line terminator for an empty heading at EOF. Both #384 properties and the example headings and fence cases still pass; this is not a claim of full CommonMark support. The #385 preview remains a separate `pulldown-cmark` rendering of the original snapshot, only for Markdown with preview on.

The [handoff](../../../../apps/editor/model/src/grove.rs) targets the file's **containing folder**, `Projects/alder/crates/alder-shell-model/src` inside the `rust` grove, not an inferred project root. The grove name and home must agree with the listed grove. At activation Editor rechecks the list and selects only the shared VS Code offer in that grove. The app uses scripted ports only: the successful button toast reports a recorded request, not a launch. Ordinary windows have an unavailable Groves port until #441. No real files, saves (#382), grove starts or VS Code launches were exercised.

### Comparison, light first

- The strip shows the grove, relative path, language, position, spaces, status and handoff. The kit's chip has the port's **R**, not the drawing's **F**. Per the [milestone](../../../../design/milestones.md), the tabs also carry the chip rather than the mockup's file icons. All have close buttons; the unsaved dot sits beside the close button. The handoff has a generic document icon rather than a blue code tile. Weights, button shapes, path spacing, switch, window controls and icon positions differ slightly. Search and menu are dim; the disabled preview tool is still visible, but there is no preview pane.
- The symbol badges use the syntax palette on a neutral fill. Their widths, indents, row heights and label weights differ, and the long test names ellipsize at different characters. The footer has no boxes icon and says saving is unavailable instead of promising writes to the grove. “Saved” in the strip is the scripted initial status only.
- [Native syntax and gutter differences](#generated-syntax-schemes-383) remain: muted italic comments, clay scope prefixes, many named types, variants and `self` in ink, unaccented function names, punctuation and ligatures. The gutter accommodates three digits. The current-line band, number weight and thin caret differ. GtkSourceView's matching parentheses use a subtle underline rather than boxes; the generated bracket and current-line backgrounds coincide. The non-interactive [indent overlay](../../../../apps/editor/app/src/guides.rs) draws token hairlines at visible four-column boundaries using native text coordinates; the space drawer alone draws whitespace glyphs. Rule positions and contrast differ slightly. No local syntax or bracket scheme overrides.
- Warm charcoal retains this layout. Both shots are fullscreen, without the desktop, taskbar, pointer or exterior shadow. No installed image, real service, reference-machine latency or large-buffer budget was tested.

### Behaviour checked

In disposable Fedora Sway, activated the handoff, clicked `focus_survives_resync` and `apply` (lines 109 and 15, column 5), inserted a line and comment, and exercised undo. The following symbols moved down a line and the tab stayed unsaved. `event.rs` showed no stale rows. Entering two TOML tables and keys in `Cargo.toml` produced four navigable rows; clicking `package` moved to line 1. Returning to Rust restored its own buffer and selection; a new plain-text tab showed no symbols. The display test also switches between Markdown and Rust during a scan, checking that a stale completion cannot install another tab's preview or rows. Scripted model tests check the exact attached folder, starting a stopped grove first, and rejection of missing, unavailable, mismatched and unusable groves, missing Code and a refused launch without a host retry.

A repeat capture after the last changes matched the warm-charcoal shot byte for byte. Light differed only at the blinking caret (18 pixels). A light `lisbon` capture also matched the [#385 preview](lisbon-preview-light.png) byte for byte.

### Reproduce the grove captures

```sh
export ALDER_BUILD_PODMAN_ARGS='--userns=keep-id -e CARGO_BUILD_JOBS=3 -e XDG_CACHE_HOME=/src/target/xdg-cache'
image/vm/dev-build.sh build --locked -p alder-editor --features fixture
for scheme in light dark; do
  image/vm/dev-build.sh xtask shot --out "docs/evidence/apps/editor/rust-grove-$scheme.png" \
    --size 1300x828 --with 'wtype -s 15000' -- target/debug/alder-editor --fixture rust-code --scheme "$scheme"
done
```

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

From the repository root at `cd9164f`, before the tree-sitter outline:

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
