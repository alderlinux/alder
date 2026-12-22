# Editor replacement test: the shipping bar (#394, 20 December 2026)

The RFC's fifteen rows, run against the release build of `alder-editor` as far as a container allows. Method: headless
sway (pixman, software rendering) in the build container (`image/vm/dev-build.sh`'s image), disposable `HOME`, private
session bus, keys by `wtype`, screenshots by `grim`. This is **not** the development VM, **not** KWin and **not** either
reference machine, and no GNOME Text Editor was installed to compare with (the RFC's walk of its feature list and every
"no later than GNOME Text Editor" clause are not run). `wtype` drops the first key of an invocation and sometimes does
not reach the window, so the tests type a throwaway first character and check bytes on disk, not the screen alone.
The owner's provisional re-scope (#394, "Shipping bar") applies: rows 1, 2, 6, 9, 12 and 15 are the bar.

## The bar

| # | Result | What was run |
| --- | --- | --- |
| 1 Open from Files or `xdg-open` | **Partly run.** Default handler: pass (`gio mime` in the built image, see the pull request). Opening a 1 MB file: window mapped 0.31 to 0.38 s after launch, three runs, and typing took effect. Files is not in the image yet (#410), so "from Files" and the polish budget on a reference machine are not run. | run log (not kept as a file) |
| 2 Change it and have it saved | **Pass for Ctrl+S.** With the file open, a typed edit and Ctrl+S put the text in the file with no dialog. After undoing the edit and Ctrl+S again, `cmp` with the original was identical for LF with final newline, LF without, CRLF with and CRLF without (unit tests in `files.rs` cover the same on `MemFs` and real files). The save-as-you-type half is #386 and follows. | four files, byte comparison |
| 6 Code and configuration in colour | **Pass by eye** for Rust, TOML, shell and Markdown in light and dark (`--scheme`), debug build because the container has no installed icon theme. Not compared with a mockup side by side beyond the earlier evidence in this folder. "Every language GtkSourceView ships" is not enumerated. | `replacement-6-*.png` |
| 9 Not lose work to another program | **Pass.** Clean document: reloaded with the new text. Edited document: Ctrl+S refused with the banner and a toast, disk kept the other program's bytes, nothing reloaded. See `smoke-382.md`. | `smoke-conflict-banner.png` |
| 12 Type in any language | **Partly run.** Hebrew, Arabic, emoji and a ZWJ sequence open and are laid out right to left correctly (the Arabic line is right-aligned, numbers keep their order); the container has no Hebrew, Arabic or CJK fonts, so the glyphs are boxes there (the image ships Noto emoji; the other fonts are not checked). **IBus composition was not run**: no IBus in the container, and `wtype` cannot type non-ASCII here. This row stays open until the VM. | `replacement-12-rtl-emoji.png` |
| 15 Not wait for it | **Partly run.** Release build, 1 MB file, software rendering: window mapped in 0.31 to 0.38 s; resident memory 67 to 68 MB after three seconds. No GNOME Text Editor figure, no reference machine, so the "no slower than" and "1.5 times" clauses are not decided. | run log |

No row of the bar showed data loss or a security defect. Row 12's IBus part and the comparisons of rows 1 and 15 are
owed to the VM and the reference machines (the RFC owes them with the full test).

## Follows shipping (run where cheap, none blocks)

| # | State |
| --- | --- |
| 3 Untitled document survives quit and crash | Not run. Drafts are #386; until then an untitled document is lost with the window. Expected to fail; deferred to #386. |
| 4 Find and replace against `grep -c` | Not run. Search exists (Ctrl+F opens the panel); counts were not compared. Owner note on #394: compare per line and per occurrence. |
| 5 Several files | Tabs work (three files opened as three tabs). Restoring tabs on reopening and side by side are not built (#1068). |
| 7 Not UTF-8 | **Fails, deferred.** A Latin-1 file opens read-only with a banner and the byte shown as the replacement character; it is not readable as Latin-1 and cannot be saved back. Encoding choice is not built (17n). UTF-16 with BOM not run. |
| 8 Something big | A 107 MB, 1.1 million line log opened in about 2 s with the first page drawn, 300 MB resident (`replacement-8-log-100mb.png`). Scrolling and searching it, and a file over 512 MB, were not run. |
| 10 System file | Not built here (#392; the helper exists as `alder-admind`). Deferred. |
| 11 Spell checking | Not built, no issue yet. Deferred. |
| 13 Preferences | Not built (#601); defaults apply. |
| 14 Keyboard and screen reader | Not run. Ctrl+O, Ctrl+S, Ctrl+N and the palette exist; Orca was not run. |
