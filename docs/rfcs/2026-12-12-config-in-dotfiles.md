---
rfc: "2026-12-12-config-in-dotfiles"
title: "Configuration is plain text in ~/.config/alder"
status: accepted
implementation: not-started
authors: [Claude]
created: 2026-12-12
updated: 2026-12-12
issue: https://github.com/alderlinux/alder/issues/592
milestone: "Apps: Foundation"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Configuration is plain text in ~/.config/alder

**Accepted** on the owner's direction of 2026-12-12 (see the decision log). Nothing is built.

## Summary and motivation

Everything a person can set on an Alder desk, and in Alder's own apps, is a TOML file under `~/.config/alder/`. This RFC decides:

1. **The source of truth** is those files: one per area, human-readable, comments kept, every key optional.
2. **No dconf and no GSettings schema** for anything Alder owns.
3. **Files in other formats are derived.** What KDE, KWin and GTK read is generated from the TOML and is never read back.
4. **A change on disk is live**, and a mistake in a file never breaks the desk.
5. **Settings edits the same files in place** and never replaces a symbolic link.
6. **One shared crate** holds the machinery; each area's keys are a typed schema with defaults, validation and generated reference documentation.

The point is that a dotfiles manager such as [Gripsack](https://github.com/tknawara/gripsack), or plain git, can keep the folder, and one apply takes a fresh Alder desk to where its owner wants it. Today there is nothing to keep: the taskbar's pins are an environment variable (`ALDER_PINS`), the wallpaper three more, the style and accent a `key=value` file in `~/.local/state/alder/appearance`, and the [monorepo RFC](https://github.com/alderlinux/alder/pull/299) gives each app a GSettings schema, which is dconf: one binary database that no dotfiles tool can merge, diff or review. That line of the monorepo RFC is replaced by this one. An issue is not enough because this is a file format Alder persists and a contract every app builds against ([registry](README.md)).

**Outside this RFC.** Other people's apps keep their own storage: a GNOME Flatpak keeps its dconf keys, Chrome its profile. System services keep theirs: networks are NetworkManager's, paired devices BlueZ's, the display arrangement KScreen's. State is not configuration: window sizes, recent files, history and caches stay under `~/.local/state` and `~/.cache`. Grove definitions stay Groves' records (question 2). Installing apps from a list is not configuration either.

## Observable behaviour

```
~/.config/alder/
├─ appearance.toml     style, accent, fonts, icon and cursor theme, wallpaper
├─ desk.toml           taskbar pins, launcher, quick settings, window behaviour
├─ input.toml          keyboard layouts, pointer, touchpad
├─ keys.toml           shortcuts that differ from the defaults
├─ backup.toml         where Home is backed up, and what is left out
└─ apps/
   ├─ terminal.toml    one file per Alder app: editor, files, monitor, groves
   └─ …
```

```toml
# ~/.config/alder/appearance.toml
style = "dark"          # "light" or "dark"
accent = "copper"

[fonts]
interface = "Inter 11"  # anything left out keeps its default
```

- **A fresh home has no such folder, and that is a complete configuration.** Alder never writes defaults into `~/.config`. A file appears when a setting is first changed and holds only what was changed. So a dotfiles tool never meets a file it did not place.
- **Defaults are layered.** A key's value is the first found in: the user's file, `/etc/alder/<same path>` (an administrator's, or a derived image's), `/usr/share/alder/defaults/<same path>` (the image's), the schema's built-in default. Tables merge key by key; a list replaces the list below it. The files under `/usr/share/alder/defaults/` list every key with its default and its one-line description, so they are also the template to copy from.
- **Edit by hand, or apply a repository, and the desk follows** within about a second, with no sign-out: the taskbar re-pins, the accent changes in every app, Terminal takes its new font.
- **A mistake is contained.** If a file does not parse, the settings it gave before stay in force. If one value is wrong (a type, a range, an unknown accent), that key keeps the value it had and the rest of the file applies. A key Alder does not know is kept and reported, never an error: after a rollback an older Alder reads a newer file. Settings shows a banner on the page concerned with the file, the line and the reason, and "Open in Editor"; a notification says so once while the file stays wrong; `alder-config check` prints the same for a terminal or a hook.
- **Settings and the apps' own preference pages write the same files.** Changing the accent in Settings edits one line of `appearance.toml` and leaves comments, order and unknown keys as they were. There is no Apply button and no second copy. System settings are in Alder Settings and an app's preferences are in the app (owner, [#444](https://github.com/alderlinux/alder/issues/444)); both go through the same crate.
- **A linked file stays a link.** If `desk.toml` is a symbolic link into a dotfiles repository, Settings writes the file the link points to, so the change shows up in that repository's diff. If that file cannot be written (Gripsack's default links point into a read-only store), the page says "This file is managed by a dotfiles tool" with the link's target, its controls are read-only, and nothing is written. Settings never turns a link into a file.
- **Derived files** are where their readers look, and say what they are. A file that is wholly Alder's (`gtk-4.0/gtk.css`, `gtk-3.0/gtk.css`, `gtk-*/settings.ini`, the colour schemes in `~/.local/share/color-schemes/`) begins with a line naming the Alder file it was generated from. In files KDE shares with its own programs (`kdeglobals`, `kwinrc`, `kcminputrc`, `kxkbrc`) Alder sets named keys only. `alder-config derived` lists every derived file and key, and so does the reference page. **Keep and edit the TOML; do not keep derived files in a dotfiles repository**: they are regenerated at sign-in and on every change.
- **Reference.** Every key, its type, default and meaning is on one generated page on the website, built from the same schema the desk validates with.

Mockups: the error and "managed" banners are not drawn; [#602](https://github.com/alderlinux/alder/issues/602) draws them before they are built.

### Not in v1

| Cut | Why |
| --- | --- |
| "Export my desktop" and "Import" in Settings | The folder is the export. Copying it, committing it or backing it up is the whole feature, and an archive format would be a second thing to keep compatible. Settings gets one row, "Open the settings folder", and `alder-config show` prints the effective configuration with every default, which is what a new dotfiles repository starts from. |
| Shadowing freedesktop's own text files | `mimeapps.list` (default apps), `autostart/*.desktop` (startup apps) and `user-dirs.dirs` are already plain text in `~/.config` and already the source of truth for every toolkit. Settings edits them where they are. |
| Per-computer sections inside a file | A dotfiles tool's job (Gripsack's environments). |
| A format version in each file | Keys evolve one at a time (below); a version line would make every file a dotfiles conflict on upgrade. |
| Rewriting a user's file to migrate it | It would fight the repository that owns the file. Old names are read; only a key the user changes is written under its new name. |
| Writing settings over D-Bus | The file is the interface. `SetStyle` and `SetAccent` on the appearance service become edits of `appearance.toml`. |
| Secrets | No Alder setting is one. Online accounts keep their tokens in the keyring. |

## Claims and acceptance tests

The decisions are pure functions in `alder-config` (tier `core`), property-tested with a mutant each, with rows in [verification](../verification.md):

| Claim | Statement |
| --- | --- |
| CF1 `resolve_total` | For any layers, valid or not, `resolve` returns a value for every key of the schema: the highest layer's valid value, else the default. It never fails and never panics on arbitrary bytes. |
| CF2 `last_good` | In the reload machine, a text that does not parse never changes the effective configuration; an invalid value never changes its key. Every such event yields a diagnostic with a line. |
| CF3 `edit_is_local` | `edit(text, key, value)` parses, reads back `value` at `key`, and is byte-identical to `text` outside the edited item: comments, order, spacing and unknown keys survive. Setting a key to the value it has returns the text unchanged, and no write is planned. |
| CF4 `unknown_kept` | A key the schema does not know is never an error, never removed by an edit, and is reported once. |
| CF5 `link_never_replaced` | For any chain of links, the write plan contains no step that renames over or removes a link: it writes beside the final target, or returns `Managed`. |
| CF6 `derived_is_a_function` | Derived files are a function of the effective configuration and the tokens: the same input gives the same bytes ([T2](../verification.md) extended), and no derived file is an input. One process writes them (T4). |

Acceptance, in the dev VM once the pieces exist: with no `~/.config/alder`, the desk is the default desk; write `style = "dark"` with an editor and every surface turns dark without signing out; break the file and nothing changes except the banner and one notification; mend it and the banner goes; replace the folder with links into a git checkout, switch branches, and the desk follows; change the accent in Settings and `git diff` in that checkout shows one changed line; apply a Gripsack workspace in link mode and Settings shows the pages as managed; delete every derived file, sign in again, and they are back.

## Design and boundaries

| Crate | Ring, tier, layer | What it holds |
| --- | --- | --- |
| `alder-config` | 1: core, model | The contract ([#593](https://github.com/alderlinux/alder/issues/593)): `Schema` and `Key` (path, type, default, constraints, description, earlier names), `resolve`, `Diagnostic` (file, line, column, reason), `edit` over `toml_edit`, the reload machine (`step(state, event) -> (state, commands)`), the write plan, the port `ConfigStore` with `FakeConfig`. It holds the desk's own areas ([#594](https://github.com/alderlinux/alder/issues/594)), because the shell, Settings and the appearance service all read them. An app's area is declared in that app's model crate with the same types, so the shared crate never learns an app's keys. |
| `alder-config-gio` | 2: edge, adapter | The real files ([#595](https://github.com/alderlinux/alder/issues/595)): the three directories, reading, watching through `alder-fileops`' [`Watch`](../shared-capabilities.md#change-events) port and its GIO adapter, and carrying out a write plan. |
| `alder-config` (command) | 4: edge, app | `check`, `show`, `derived`, `path` ([#596](https://github.com/alderlinux/alder/issues/596)). |
| `alder-appearance-core`, `alder-theme-bridges`, `alder-appearance` | existing | The generators and the one writer of derived files ([#597](https://github.com/alderlinux/alder/issues/597), [#598](https://github.com/alderlinux/alder/issues/598)). |

**Reading.** Each process reads the areas it uses, itself: the taskbar reads `desk.toml`, Terminal reads `apps/terminal.toml`. There is no configuration daemon and no bus interface, so a broken service cannot take settings away and a fixture is a string. Settings shows a file's diagnostics by running the same pure `resolve` on it.

**Watching.** The adapter watches the folder, not the file, because editors and dotfiles tools replace files by rename. It also watches the folder of every link target along a file's chain and resolves the chain again after each event: Gripsack's apply changes no inode in Home, it re-points one `current` link in its own store (read in its `docs/spec/deploy.md`, 2026-12-12), and a watch on `~/.config/alder` alone would never fire. Events are settled for a short interval and then the file is read; what counts is the content, so a half-written file is at worst one rejected read (CF2). Where `Watch` does not fit: it promises nothing about links, so the chain logic is the adapter's, over plain `Watch` subscriptions.

**Writing.** A write is one key: take the lock (a file in `$XDG_RUNTIME_DIR/alder/`, so nothing extra appears in the configuration folder), read the file again, apply `edit`, write a temporary file beside the final target, sync, rename. Several writers are expected (Settings, the dark switch in quick settings, "Pin to taskbar"), and re-reading under the lock means none loses another's change. Permissions are kept. If the final target or its folder is not writable, the result is `Managed { link, target }` and the caller shows it.

**Schema and change over time.** A key has a type from a small closed set (boolean, integer and number with a range, text, one of a list, a font, a colour name from the tokens, an app id, a chord, a path, and lists and tables of these). A key is never given a new meaning; a different meaning is a new key. A renamed key lists its earlier names: they are read when the new name is absent and reported as a note. This is what makes rollback safe in both directions: an older Alder ignores keys it does not know, and a newer one still reads the old names.

**Derived files.** `decide` in `alder-appearance-core` already turns a choice into a plan of files and settings; it takes the effective configuration instead of the state file, and the plan gains key-level writes for KDE's shared files. The appearance service stays the only writer (T4): it watches the areas it derives from and applies the plan on a change. The GNOME interface keys it sets with `gsettings` (colour scheme, GTK theme, accent) are derived output for other people's GTK apps and stay; nothing of Alder's reads them. A file that is the user's own is moved aside, never overwritten, as today. Derived files live beside the files they imitate because that is the only place every reader, including a sandboxed Flatpak app, looks.

**The image.** `/usr/share/alder/defaults/` is generated from the schema and committed under `image/rootfs`; a test fails if they differ. `/etc/alder/` ships empty. Nothing is written to `/var` or to a home at build time.

**Home backup, groves and first run.** `~/.config/alder` is in Home, so the [Home backup](2026-12-12-home-backup.md) carries it with no rule of its own, and the backup service's settings become `backup.toml` like any other area. A restore into a running session is one more change on disk: the desk follows it. Derived files come back too and are regenerated at the next change or sign-in, so a stale one cannot outlive its source. A grove has its own home (`~/Groves/<name>`), so nothing here reaches inside a grove; Groves' preferences are `apps/groves.toml`. First run and Welcome ([#190](https://github.com/alderlinux/alder/issues/190), [#251](https://github.com/alderlinux/alder/issues/251), [#573](https://github.com/alderlinux/alder/issues/573)) write nothing unless the person changes something, so a folder put there first, by a restore or by a dotfiles apply, is simply read.

**With Gripsack** (read in its README and `docs/spec`, 2026-12-12; the spec describes 1.0, which is being written). Its default mode links each file into a read-only store: the desk follows every apply and rollback live, and Settings shows those pages as managed. Its `copy` mode places real files: Settings can write them, Gripsack reports the difference as drift and keeps it, and a later apply of a changed file needs `--take-over`. Nothing in Gripsack 1.0 carries an edit made in Home back into the workspace (`adopt` is reserved), so "change it in Settings, keep it in the repository" works today only with a tool whose links point into a writable checkout. That gap is Gripsack's to close, not something Alder works around.

## Compatibility and reversibility

Nothing has shipped that stores a setting, so there is no installed machine to migrate. The appearance service reads `~/.local/state/alder/appearance` once if `appearance.toml` has no style or accent, and stops writing it; `ALDER_PINS` and the `ALDER_WALLPAPER*` variables remain as overrides for tests only. After an image rollback the older Alder reads the same files (unknown keys kept and ignored). Undoing this decision later would mean moving every key into another store and writing a converter; the files would still be on people's disks and in their repositories, so in practice the names and meanings of keys are a public contract from the first release that reads them.

## Alternatives

| Alternative | Why not |
| --- | --- |
| GSettings with the keyfile backend | Text, but one process-wide switch that would also move every GNOME app's settings, no comments kept, and sandboxed apps read dconf regardless. |
| dconf with a text dump and load | Two sources of truth and a sync step that can lose either side. |
| KConfig's INI files as the source | KWin and KDE's services rewrite those files themselves, reorder them and keep state in them; a repository would churn on every session. |
| One `alder.toml` | Every change conflicts with every other in a repository, and an app could not own its part. |
| A configuration daemon with a bus interface | One more thing to be down, a second protocol beside the file, and tests would need a bus. |
| Derived files in a folder of their own, found through `XDG_CONFIG_DIRS` | Cleaner to look at: `~/.config` would hold only sources. Not chosen because GTK reads `gtk.css` from the user's folder only and a Flatpak sandbox does not see the host's `XDG_CONFIG_DIRS` (neither probed here). A probe in the dev VM showing both readers satisfied would reopen it. |
| JSON, YAML, KDL, RON | JSON has no comments; YAML's typing surprises; the others are unfamiliar. TOML is what the workspace already parses, and `toml_edit` keeps comments. |

## Evidence and rollout

Read in this repository on 2026-12-12: the shell takes pins and wallpaper from environment variables (`alder-shell-model::launcher::pins`, `alder-wallpaper`); `alder-appearance` keeps its choice in a state file and writes `gtk-4.0/gtk.css`, `gtk-3.0/gtk.css`, a colour scheme and three GNOME keys, each generated file marked on its first line; `Watch` is on `main` with its GIO adapter; `toml_edit` 0.25 is already in `Cargo.lock`. Read in Gripsack's repository: the facts above. **Not verified:** that KConfig keeps a key Alder sets when KWin rewrites the file, and which KDE files need a reconfigure call after a change (the generator issue probes both); how GIO's monitor reports a re-pointed link (the adapter issue tests it on a real directory); that a second is enough to settle a `git checkout`. Nothing here has run.

1. [#593](https://github.com/alderlinux/alder/issues/593): the contract, with the appearance area. Blocked by nothing.
2. [#594](https://github.com/alderlinux/alder/issues/594): the desk, input and keys areas, and the committed defaults.
3. [#595](https://github.com/alderlinux/alder/issues/595): the adapter. Then [#596](https://github.com/alderlinux/alder/issues/596), the command.
4. [#597](https://github.com/alderlinux/alder/issues/597): the appearance service takes `appearance.toml` as its source. [#598](https://github.com/alderlinux/alder/issues/598): the KDE, KWin and GTK settings derived from it.
5. [#599](https://github.com/alderlinux/alder/issues/599): the shell's pins, wallpaper and quick settings move onto it.
6. [#600](https://github.com/alderlinux/alder/issues/600): the reference page, generated.
7. Apps: each app's preferences are an area in its model ([#374](https://github.com/alderlinux/alder/issues/374) for Terminal, [#601](https://github.com/alderlinux/alder/issues/601) for Editor); Settings' pages write through `ConfigStore` ([#412](https://github.com/alderlinux/alder/issues/412), [#414](https://github.com/alderlinux/alder/issues/414), [#419](https://github.com/alderlinux/alder/issues/419)).

The finish line is the acceptance run above.

## Unresolved questions

None blocks the contract; each has a default that the issues build.

1. **A managed page: read-only, or an offer to stop managing it?** Default: read-only with the reason. An explicit "Keep my own copy here" that replaces the link would be the one place a link becomes a file, and only by that button.
2. **Should grove definitions be configuration?** "One apply and the desk is as I want it" arguably includes which groves exist. Default: no; they stay Groves' records (`~/.config/groves/groves.json`), which Home backup already carries. A text `groves.toml` that Groves reconciles against would be its own RFC.
3. **Should the appearance service be renamed** now that it derives window and input settings as well as the look? Default: keep the name until the theme lane's open pull requests have merged.
4. **Keys: one file or per app?** Default: `keys.toml` holds the desk's shortcuts and each app's overrides sit in its own file under `[keys]`, both in `alder-command`'s keymap shape.

## Decision log

2026-12-12: The owner directed that all of Alder's desktop and app configuration lives as plain text files under `~/.config`, so that a dotfiles manager such as Gripsack can keep it and one apply reproduces a desk; and asked for this design: TOML in `~/.config/alder/` with layered defaults, no dconf or GSettings for Alder's own settings, derived files generated from it, live reload with the last good configuration kept, in-place edits that respect links, a typed schema in a shared crate with generated reference documentation. Accepted as direction on that basis. The drafter's proposals within it: files are sparse and never written at first run; an invalid value is contained to its key; no format version; derived files stay beside the files they imitate; a linked file is written through when it can be and reported as managed when it cannot; no export or import; freedesktop's own text files are not shadowed. This replaces "each app owns a GSettings schema" in the monorepo RFC (pull request #299, section 2).
