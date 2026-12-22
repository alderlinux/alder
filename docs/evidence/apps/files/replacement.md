# Files replacement test: the shipping bar (#410, 20 December 2026)

The twenty rows of the [Files RFC](../../../rfcs/2026-12-12-alder-files.md#the-replacement-test), run for the image gate under
the owner's provisional re-scope on #410. Rows 1, 3, 5, 6 (inside Files and between its windows), 7, 15, 16, 18 and 20 are the
bar, and row 19 for the actions in them. A row of any number that shows data loss or a security defect holds the image. **None did.**

**Method.** `alder-files` and the launcher, services and icons were taken out of an image built from this branch
(`podman build -f image/Containerfile .`, Fedora 45) and run in the build container (`localhost/alder-buildenv:7`, the same
Fedora 45 libraries), under headless sway 1300 x 828 with software rendering, a private session bus, a disposable `HOME` and real
files. Keys by `wtype`, a pointer by a small virtual-pointer client (`wlr-virtual-pointer`), screenshots by `grim`; state read
from the filesystem and the Trash directory, not from the screen alone. The image itself was checked with `image/check-apps.sh`,
`bootc container lint` and `gio mime inode/directory`, and `alder-files` was started inside it on Broadway. **Not run:** a
booted session, KWin, the development VM (nothing was booted), either reference machine, GNOME Files for any comparison, a
screen reader.

## The bar

| # | Result | What was run |
| --- | --- | --- |
| 1 Find a file by looking | **Partly run.** A folder of 10,000 files and 3 folders opened and scrolled: 40 Page Down presses cost 0.6 s of CPU in all; 73 MB resident (59 MB at start). A folder of 1,000 files named `.jpg` opened (no thumbnails: row 8). Grid shown; list view shown on the Trash page; sort by date, size, type and hidden files not exercised. No stall was measured against the polish budget (no reference machine). Names sort as text (`file-1339.txt` before `file-134.txt`), not by number. | [10k folder](replacement-1-10k-folder.png) |
| 3 Open a file | **Pass.** Enter on `zz.txt` ran the default app for `text/plain` (a stub entry set in `mimeapps.list`) with the file's path. A file with no app, and Open with: not run (#787 follows). | stub log |
| 5 Make, rename and remove | **Pass.** Ctrl+Shift+N made `New folder`, renamed in place by typing (`made`). F2 renamed `zz.txt` (`renamed`) with an Undo toast. Delete moved `b.txt` to the real Trash (`Trash/files/b.txt` and its `.trashinfo`, `Path=` right). The toast's Undo put it back, `cmp` identical. Shift+Delete asks ("Delete "b.txt" permanently? This cannot be undone."); Escape kept the file, the button deleted it and nothing landed in the Trash. A taken or illegal name for New folder and rename: not run. | [Shift+Delete](replacement-5-shift-delete.png) |
| 6 Copy and move | **Pass for copy inside Files and between its two tabs.** Ctrl+C in one tab, Ctrl+V in the other. A different `a.txt` in the target asks: Keep both made `a (2).txt` (NEW) and kept `a.txt` (OLD); Replace left NEW; Skip left OLD. Cut and move, drag and drop, other apps, and 5 GB to a USB stick: not run. | [question](replacement-6-conflict.png) |
| 7 Get something back | **Pass, with one difference.** The Trash page lists name, where from, when and size, with the 30-day line. Restore put `b.txt` back byte for byte. Restore when the name is taken **refuses** ("Could not restore "c.txt": something with that name is already there.") and overwrites nothing; the RFC says it asks. Empty Trash asks ("2 items (26 B) will be deleted for good"), Cancel kept both, the button emptied `Trash/files` and `Trash/info`. Delete permanently from the page: not run separately. A drive's own Trash: not run (#790). Restore is not undoable (#1221). | [page](replacement-7-trash.png), [taken](replacement-7-restore-taken.png) |
| 15 The desk's file manager | **Pass for what a bus can show.** In the image: `inode/directory` resolves to `dev.alderlinux.Files.desktop`; `org.freedesktop.FileManager1.service` is the only provider of the name; no package requires Nautilus. With nothing running, `ShowFolders` on the bus started Files at the folder; `ShowItems` selected `a.txt` in a new tab of the same window; `gio open` of a folder used the running instance (one process). "Show in Files" from Alder's apps, the launcher and a browser's "Show in folder": not run. | [ShowItems](replacement-15-showitems.png) |
| 16 Keep their places | **Met for Files' half (#1236); an app's Open dialog not run.** Files reads and writes `~/.config/gtk-3.0/bookmarks`, the file GTK's chooser reads, so the two share one store by construction. In headless Sway with a temporary HOME: the file's folders show under Bookmarks (a line for `sftp://` is kept untouched and not shown); Ctrl+D added the folder in view as `file:///...`, and Ctrl+D again took the line out and it stayed out; a line appended by another process appeared without a restart; a bookmark whose folder does not exist stays, reads "Not found" and can still be renamed, moved or removed. See [Bookmarks](README.md#bookmarks-1236). An Open dialog from another app showing Files' bookmarks, and the reverse, was not run. | [sidebar](bookmarks-external-light.png) |
| 18 Leave it running | **Pass for the keep-alive half; the rest not run.** Idle: 4 ticks (0.04 s) of CPU in 30 s, 72 MB resident. A job outliving the last window is #975's evidence (README). The notification on finish needs the shell's notifier: not run. No GNOME Files figures. | |
| 19 Keyboard (for the bar's actions) | **Partly.** Open, rename, New folder, Delete, Shift+Delete, Copy, Paste and tab switching were all done by key. Restore, Empty Trash, Undo and the conflict answers were done with the pointer; whether each has a key was not checked. Accessible names and a screen reader: not run. | |
| 20 Survive an update and rollback | **Not run here.** The A to B to A drill is CI's `drill` job on this pull request (Files' state is its `apps/files.toml` under `~/.config/alder`). | CI |

## Jobs outlive windows, the two cases #975 left (real files)

- **A question survives the window.** With a conflict asked (`0 of 1 items copied · 1 waiting for you`), the last window was
  closed: the application stayed, `dest/a.txt` unchanged. A new window (`--folder`) showed the same question in the ring and
  popover.
- **A forwarded request never answers it.** `alder-files --folder` and `alder-files --show` sent to the running instance
  with the question outstanding left the destination unchanged (OLD) and the question open.
- **Answering from the reopened window (#1237, #1228).** First run, before the fix: the pointer did nothing on the popover
  in the reopened window although the main loop was alive. Cause: the popover and the ring were rebuilt about once a
  second, and a widget replaced under a still pointer leaves the pointer's target dead until it moves, so the next press
  is lost (the virtual pointer is always still; the reopened window had never seen it move). Fixed in #1237's change: the
  ring, the rows and the buttons are updated in place and rebuilt only when the question or the set of jobs changes. Run
  again on the release binary, headless sway: with the virtual pointer, Keep both from the reopened window made
  `a (2).txt`; with sway's own seat cursor on a 120,000-file copy, Pause and Resume clicked 60 times (80 ms, 250 ms and
  80 ms with 100 ms between) took effect 60 times (an intermediate build that still replaced the button's label took
  effect on every other click, 10 of 20 at 80 ms); Cancel at 80 ms cancelled; Tab then Return operated the buttons. A
  paused job reads "Paused", with no speed or time left. Not run: KWin, a real pointer, a screen reader.

## Follows shipping (not run, none blocks)

2 type to search (#407), 4 Open with (#787), 8 thumbnails (#403), 9 drives (#790), 10 network (#791), 11 a phone (#792),
12 Properties (#786), 13 Compress and Extract (#453), 14 Share (#584), 17 groves (#440), 19's palette (#408), the cross-app half
of 6 (#788). Each is deferred to the issue named; none was run for this change.

## Findings

- No data loss or security defect in any row run.
- Row 16 is met for Files' half (#1236); no other app's Open dialog was run against it. Restore onto a taken name refuses instead of asking (safe, a difference from the RFC).
- Answering a conflict from a window opened after the last one closed was not obtained in the first run (#1237); it works after the fix (above).
- Sorting is by text, so `file-134` follows `file-1339`; GNOME Files sorts by number. Not filed: whether Files should sort naturally is a design call.
- GNOME Files is not in the image and nothing depends on it: no package requires it, `FileManager1` has one provider, and
  `check-apps.sh` fails an image that has it or its launcher.
