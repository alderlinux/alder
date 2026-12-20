# Terminal: command table and live configuration (#1009)

Replacement rows 11, 17 and 20 of the [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md),
without the palette window or the preferences page. Pre-alpha: nothing here ran in a booted session.

## What ran (20 December 2026, Fedora build container for the GTK crate, host for the rest)

| Claim | Check |
| --- | --- |
| The table is the one the window binds, with the existing ids and chords | `alder-terminal-model` `commands::tests` (ids and chords pinned); `alder-terminal` `commands::tests::every_bound_command_is_dispatched` |
| The shipped `apps/terminal/data/dev.alderlinux.Terminal.commands.json` is the table | `the_shipped_file_is_the_table` (regenerate with `ALDER_WRITE_COMMANDS=1`) |
| KB2: every enabled command is in the palette list with the chord that runs it | `kb2_every_enabled_command_is_in_the_palette_with_its_chord` |
| No chord takes Ctrl or Alt plus C, D, Z, R, T, L or another shell letter | `no_chord_takes_a_key_a_shell_uses` |
| The area `apps/terminal` is registered, validated and documented | `cargo xtask config-defaults --check`, `config-docs --check`, `alder-app-schemas` tests |
| Editing the file changes open tabs; a broken file and a refused value keep the last good values; mending it applies again | `settings::tests::editing_the_file_reaches_the_window_and_a_mistake_changes_nothing`: real `alder-config-gio` store over a temporary directory, real file events |
| A file written by a later Terminal (extra keys, a comment) reads, and writes by either keep those keys (the A -> B -> A file leg) | `a_file_written_by_a_later_terminal_still_reads_and_keeps_its_keys` |
| Logs carry a key and a position, never a value | `settings::report` logs `key`, `line`, `column` only |

## What did not run

- Not in a booted Alder session or on an image; no A -> B -> A over a real `bootc` rollback (row 20's
  image leg waits for #377's VM run).
- Applied live to open grids: font family, size, cursor shape and blink, scrollback, theme, and the
  notification switch and threshold. Not wired yet: `tabs.*` (no consumer exists in the model),
  `commands.marks` and `tabs.colour-by-grove` (gutter and header code), and `text.ligatures`: VTE
  has no switch for it, so the key is declared and validated and does nothing.
- `Ctrl+C` and the other shell keys were checked against the table, not typed into a live VTE grid.
