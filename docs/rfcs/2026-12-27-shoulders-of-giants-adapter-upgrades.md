---
rfc: "2026-12-27-shoulders-of-giants-adapter-upgrades"
title: "Shoulders of giants: pragmatic adapter upgrades, bug fixes and dead-code removal"
status: accepted
implementation: in-progress
authors:
  - Gemini
created: 2026-12-27
updated: 2026-12-28
issue: https://github.com/alderlinux/alder/issues/1514
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Shoulders of giants: pragmatic adapter upgrades, bug fixes and dead-code removal

Alder's rule is functionality and clean desktop UX over architectural purity: keep custom code where existing Linux tools create fragmented or quirky UX (`alder-theme-bridges`, `alder-config`, `groves-podman`, `alder-proc` cgroup/`pidfd`, `alder-kwin`), and lean fully on battle-tested libraries where hand-rolled adapters currently introduce bugs, performance cliffs, or artificial feature limits.

## Summary and motivation

A reuse and runtime audit across all crates on 27 December 2026 identified seven concrete places where Alder either handcuffs a library it already links or hand-rolls fragile I/O / subprocess scraping:

1. **`alder-editor` disables 100+ already-linked `GtkSourceView 5` languages and breaks Markdown preview on code blocks.** `apps/editor/model/src/view.rs:7-43` restricts syntax highlighting to a 5-variant enum (`Markdown`, `Rust`, `Toml`, `Shell`, `Plain`), rendering `.py`, `.ts`, `.js`, `.json`, `.yaml`, `.go`, `.c`, `Containerfile`, and shebang scripts as unhighlighted text even though `GtkSourceView 5` is already linked. And `apps/editor/model/src/preview.rs:124-135` bails out to raw Markdown text on any fenced code block, nested list, horizontal rule, or image.
2. **`alder-system` scrapes `wpctl` ASCII art and spawns 4 `pactl` subprocesses per volume tick.** `crates/alder-system/src/lib.rs:384-430` parses `wpctl status` Unicode box-drawing trees (`│`, `├`, `└`), and `sound.rs:150-245` synchronously spawns 4 `pactl --format=json` subprocesses on every event (including dragging a volume slider) plus `parec`/`pacat`. Additionally, `lock()`/`log_out()` silently no-op when `XDG_SESSION_ID` is unset (common in `systemd --user` units), and `call_sync` blocks the GTK main thread inside D-Bus signal handlers.
3. **`alder-fileops/src/search_walk.rs` has an O(N×M) per-line heap-allocation loop and incomplete `.gitignore`.** `content_hit` allocates two `Vec`s per line of every text file, and the custom `.gitignore` parser ignores parent `.gitignore` files above `query.under` (searching `~/Groves/app/src` misses `~/Groves/app/.gitignore`).
4. **`alder-archive` buffers entire archives + unpacked files in RAM simultaneously.** Currently unwired (0 callers in `apps/`), its `Codec` signature reads up to 1 GiB into `Vec<u8>` and unpacks all files into `Vec<Member>` in RAM (~2 GiB RSS), refuses >1 GiB archives, and rejects `.tar.xz`, `.tar.bz2`, `.7z`, and encrypted zips.
5. **`alder-procfs/src/machinefs.rs` ignores NVIDIA GPUs and has two per-tick perf bugs.** Despite shipping pinned negativo17 NVIDIA drivers in `image/Containerfile`, `machinefs.rs:380` hardcodes `amdgpu | i915 | xe` (so NVIDIA GPUs show nothing in Monitor), re-reads 1.5 MB `/usr/share/hwdata/pci.ids` on every tick, walks every `/proc/<pid>/fd/*` symlink across all processes on every tick, and reads the first alphabetical `hwmon` power sensor instead of Intel/AMD RAPL.
6. **`alder-tray` leaks D-Bus subscriptions and breaks submenus/PNG icons for Flatpak tray apps.** `crates/alder-tray/src/item.rs:120-150` calls `std::mem::forget` on 6 D-Bus signal subscriptions per tray item, and `menu.rs:59-99` skips `AboutToShow` on submenus and ignores `icon-data` PNG bytes (breaking Discord, Slack, Steam, 1Password).
7. **Dead/heavy subsystems:**
   - `alder-admin` / `alder-admind` (3,853 LOC, not installed in `Containerfile`): ~2,400 LOC (`WriteFile` for `/etc`) has **zero callers**, rejects symlinked `/etc` files, and `polkit.rs:45-58` calls blocking `call_sync` with a 10-minute timeout on the single-threaded GLib main loop while holding `RefCell::borrow_mut()`.
   - `alder-backup-fs/src/copy.rs:32` calls `out.sync_all()` (`fsync`) on **every single file copied** (50k small files in `~/Groves` = 50k synchronous disk flushes) and rejects exFAT/NTFS USB drives.
   - `groves-podman/src/client.rs:604,656` allocates `vec![0u8; len]` directly from an uncapped `u32` stream header (up to 4 GiB on malformed framing).

## Observable behaviour

- **Editor:** Opening Python, TypeScript, Go, C, JSON, YAML, HTML, CSS, `Containerfile`, or shebang scripts highlights immediately using GtkSourceView 5; Markdown preview renders fenced code blocks (highlighted!), nested lists, and horizontal rules cleanly instead of bailing to raw source.
- **Audio & Quick Settings:** Dragging volume sliders or opening Settings → Sound is instant with zero subprocess spawning; lock/log-out works reliably from systemd user sessions; Wi-Fi signal changes never stall the GTK main thread.
- **Search & Archives:** In-folder search is ~100× faster and respects parent `.gitignore` files; opening or extracting `.zip`, `.tar.xz`, `.tar.zst`, `.tar.bz2`, and `.7z` archives streams to `.alder-stage-<n>` without blowing RAM or hitting a 1 GiB wall.
- **Monitor & Tray:** NVIDIA GPUs appear in Monitor alongside AMD/Intel; Monitor's idle CPU/syscall footprint drops sharply; Flatpak tray apps (Discord, Slack, Steam, 1Password) render icons and submenus cleanly without leaking subscriptions.
- **Backup & Admin:** Ending another user's process in Monitor works via a small async Polkit helper in the image (no 10-minute daemon freeze); Home backups no longer stall on per-file `fsync`.

## Claims and acceptance tests

No new unsafe abstractions are introduced; existing safety invariants (Zip-Slip/symlink confinement in `archive::confine`, `End::accounts_for` search coverage, `pidfd_send_signal` verification in `alder-procfs`, Polkit authorization before `SignalProcess`) are preserved.

Acceptance tests:
1. **Editor:** Open `.py`, `.ts`, `.json`, `Containerfile`, and an extensionless `#!/usr/bin/env bash` script—each highlights cleanly. Preview a Markdown document containing fenced Rust code, nested lists, and `---`—renders natively without falling back to raw source.
2. **Audio & logind:** Drag volume slider in Quick Settings and Settings → Sound while tracing `execve`—zero `wpctl`/`pactl` spawns; trigger Lock and Log out with `XDG_SESSION_ID` unset—both succeed via `/org/freedesktop/login1/session/auto`.
3. **Search:** Search inside a nested subdirectory of a Git repo—parent `.gitignore` rules exclude `target/`/`node_modules/`; benchmark against a 10k-file tree shows >10× speedup.
4. **Archives:** Extract a 1.5 GiB `.tar.xz` and a `.zip` containing a `../escape` path—valid archive extracts with <100 MiB peak RSS; traversal entry is refused by `archive::confine`.
5. **Monitor & Tray:** On an NVIDIA GPU, Monitor displays GPU model, VRAM, and utilization; `pci.ids` is opened once per process; starting/stopping a test tray item 50 times leaks zero D-Bus subscriptions and submenus/PNG icons render.
6. **Admin & Backup:** Ending a root process from Monitor succeeds via async Polkit without blocking concurrent requests; backing up 10k small files completes without per-file `fsync` stalls.

## Design and boundaries

### High-leverage upgrades (keep Alder's core models, upgrade Ring 2 / app adapters)

1. **Editor (`apps/editor`):**
   - Replace the 5-variant `Language` restriction in `apps/editor/app/src/window.rs:1136-1145` with `sourceview5::LanguageManager::default().guess_language(Some(filename), content_type)` (keeping the model's `Language` or opaque language ID string for display/status bar).
   - Extend `apps/editor/model/src/preview.rs` and `apps/editor/app/src/preview.rs` to render fenced code blocks with a read-only `sourceview5::View`, nested lists with indented `gtk::Box`, and horizontal rules with `gtk::Separator`.
2. **Audio & session (`crates/alder-system`):**
   - Replace `wpctl` + `pactl`/`parec`/`pacat` subprocesses with **`libpulse-binding`** (against PipeWire-Pulse, already shipped) or **`pipewire`** (already in `Cargo.lock` and `deny.toml`) over one persistent socket.
   - Switch `System::lock()` / `System::log_out()` to `/org/freedesktop/login1/session/auto`.
   - Move D-Bus calls inside signal handlers off blocking `call_sync` onto async `gio` callbacks or a dedicated worker thread.
3. **Search (`crates/alder-fileops/src/search_walk.rs`):**
   - Replace the custom walker and O(N×M) `find_fold` with BurntSushi's **`ignore`** + **`memchr`** (already in `Cargo.lock`), keeping `End::accounts_for` coverage accounting.
4. **Archives (`crates/alder-fileops/src/archive.rs` + `alder-archive`):**
   - Change the `Codec` port before Files wires `#827` from `(&[u8]) -> Vec<Member>` to a streaming entry/destination-staging interface backed by **`libarchive`** (already on Fedora; gives `.zip`, `.tar.{gz,xz,zst,bz2}`, `.7z`, encrypted zip) or streaming `Read + Seek` Rust decoders. Keep `archive::confine` (115 LOC) unchanged as the pure confinement gate.
5. **Hardware telemetry (`crates/alder-procfs/src/machinefs.rs`):**
   - Cache `/usr/share/hwdata/pci.ids` once via `OnceLock`.
   - Avoid scanning all `/proc/<pid>/fd/*` symlinks on every tick (only run on the Graphics tab or at a lower cadence / via `fdinfo` of DRM-opening processes).
   - Add **`nvml-wrapper`** (MIT/Apache-2.0, runtime `dlopen` of `libnvidia-ml.so`) for NVIDIA GPU metrics, and prefer `/sys/class/powercap/intel-rapl*` / AMD energy counters for package power.
6. **Tray & Podman client hardening (`crates/alder-tray`, `crates/adapters/groves-podman`):**
   - Store D-Bus signal subscription IDs on `tray::Item` and unsubscribe on `Drop` (remove `std::mem::forget`). Send `AboutToShow` for submenus and decode `icon-data` PNG bytes.
   - Cap `len` (e.g. 16 MiB) before `vec![0u8; len]` in `groves-podman/src/client.rs:604,656`.
7. **Admin (`crates/alder-admin*`):**
   - Delete the unused `WriteFile` / `/etc` `Tree` subsystem (~2,400 LOC).
   - Make `alder-admind`'s Polkit `CheckAuthorization` async (dropping the 10-minute blocking `call_sync` while holding `RefCell::borrow_mut()`), install `alder-admind` + its D-Bus/Polkit files in `image/Containerfile` (unblocking `#1410`).
8. **Backup (`crates/alder-backup*`):**
   - Remove per-file `out.sync_all()` from `crates/alder-backup-fs/src/copy.rs:32` (keep the final `sync_tree` / `syncfs` before `RENAME_EXCHANGE` so durability is preserved without 50k sequential flushes), or replace the storage backend with `rustic` per question 1.

### Explicitly kept custom (verified worth keeping)
- `alder-theme-bridges` + `alder-appearance` (unique KWin + GTK4 + Flatpak token bridge).
- `alder-config` + `alder-config-gio` (already on `toml_edit`, comment/symlink-safe).
- `groves-podman` (280-LOC sync HTTP/1.1 with byte-exact PTY hijack; avoids `tokio`+`hyper`+`bollard`).
- `alder-proc` / `alder-procfs` cgroup v2 Grove attribution + `pidfd_send_signal` core.
- `alder-kwin`, `alder-screenshot`, `alder-screencast`, and `alder-daylight` (deduplicate `/etc/localtime` zone lookup helper).

## Compatibility and reversibility

- All upgrades sit behind existing Ring 1 ports (`Sound`, `Search`, `Codec`, `Machine`, `Admin`) or internal app adapters (`editor`, `tray`).
- Deleting unused `alder-admin` `WriteFile` breaks zero callers. If GUI `/etc` editing is ever desired later, `gvfs-admin` (`admin:///`) already ships with GVFS.
- Every item ships as an independent PR.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Keep hand-rolled adapters and patch bugs incrementally** | Rejected. Scraping `wpctl`, spawning 4 `pactl` per drag tick, buffering 2 GiB archives in RAM, and ignoring NVIDIA GPUs are architectural dead ends when mature, license-clean libraries exist. |
| **Swap `alder-proc` to `sysinfo` or `groves-podman` to `bollard`** | Rejected. `sysinfo` cannot do cgroup v2 Grove attribution or `pidfd` kills; `bollard` pulls `tokio` and cannot express Podman `keep-id` + annotations. |
| **Selective "shoulders of giants" swaps behind Alder's ports (this RFC)** | **Proposed.** Eliminates real bugs and performance cliffs while keeping every feature that makes Alder cohesive. |

## Evidence and rollout

Checked (Carbon reuse audit of workspace crates and `deny.toml` on 2026-12-27):
- `apps/editor/{model,app}/src/{view,preview,window}.rs`
- `crates/alder-system/src/{lib,sound}.rs`
- `crates/alder-fileops/src/{search_walk,archive,archive_read}.rs`, `crates/alder-archive/src/lib.rs`
- `crates/alder-procfs/src/{machinefs,machine_parse}.rs`
- `crates/alder-tray/src/{item,menu,host}.rs`
- `crates/alder-admin*/src/`, `crates/alder-backup-fs/src/copy.rs`, `crates/adapters/groves-podman/src/client.rs`

Rollout: each numbered item under Design and boundaries is an independent issue/PR with no cross-blocking order (except updating `alder-archive`'s streaming `Codec` before Files wires `#827`).

## Unresolved questions

1. **Owner:** For Home Backup (`crates/alder-backup*`, 8.5k LOC), do you want to (a) keep the current plain browseable hard-link folder design (fixing per-file `fsync` → tree `syncfs`, plus destination `flock` and dedup hardening from `2026-12-27-core-verification-and-fileops-hardening`), or (b) wrap **`rustic`** (pure-Rust `restic`-compatible engine) to get encryption, content deduplication, compression, and full support for exFAT/NTFS USB drives?
2. **Owner:** For `alder-system` audio, prefer `libpulse-binding` (simplest drop-in for volume/balance/streams/mic peak via PipeWire-Pulse) or direct `pipewire` (already in `Cargo.lock`)?

## Decision log

- 2026-12-27: Carbon pragmatic reuse audit completed under owner's "functionality over purity, shoulders of giants" direction. Drafted for owner review and acceptance.
- 2026-12-28: **Accepted by owner.** Podman stream frame cap already landed in `#1533` (`cac9b102`). Remaining adapter upgrades proceed independently; Home Backup keeps plain browseable folders with tree `syncfs` / `flock` hardening for M1 unless encrypted exFAT/NTFS backup is explicitly prioritized later.
