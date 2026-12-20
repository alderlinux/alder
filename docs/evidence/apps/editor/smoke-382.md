# Editor GUI smoke test for #382 (20 December 2026)

First run of the window paths of #382 on a display: headless sway (pixman) inside the build container
(`image/vm/dev-build.sh`'s image), a disposable `HOME`, a private session bus, keys sent with `wtype`,
screenshots with `grim`. No portal backend is running there, so GTK's own chooser dialog stood in for the portal's.
Not KWin, not the image, not a reference machine.

| Path | Result |
| --- | --- |
| Open files by argument (3 tabs) | Opens; the strip, tabs and status are drawn. |
| Clean document, file changed on disk | Reloaded without asking (text of the new version on screen). |
| Dirty document, file changed on disk, Ctrl+S | Refused: banner "changed on disk while you were editing it" with Overwrite, toast "Not saved". The file on disk kept the other program's text byte for byte. `smoke-conflict-banner.png` |
| CRLF file: edit, Ctrl+S, undo, Ctrl+S | Saved with CRLF endings; after the undo `cmp` with the original is identical. |
| File that is not UTF-8 | Opens read-only with the banner; typing and Ctrl+S change nothing (`cmp` identical); toast "This file is read-only". `smoke-not-utf8-banner.png` |
| Ctrl+O | The chooser opens over the window. |
| Untitled, Ctrl+S, name, Save | The file is written and the tab becomes the file's name, "Saved". `smoke-save-as-untitled.png` |

Found and fixed: with a banner showing, the window left an empty band of about 180 px between the banner and
the document strip (the banner icon's vertical expand reached the container). `window.rs` now sets
`banner.set_vexpand(false)`.

Not verified: the real portal chooser, Orca, KWin; the 17d comparison and "Use the disk's version" are
not built (#388, #386). Key delivery by `wtype` is unreliable for the first key of an invocation and for a
dialog that has not taken focus yet, so some runs did not reach the Save button; the runs that did, saved.
