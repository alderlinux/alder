---
rfc: "2026-12-31-ownership-ladder-and-app-decommissioning"
title: "Four-stratum persistence (bootc + gripsack + declarative groves + rustic), ownership ladder, and commodity app decommissioning"
status: superseded
implementation: n/a
authors:
  - Alder-RFC
created: 2026-12-31
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/1568
milestone: null
supersedes: []
superseded_by: ["2027-01-01-settled-direction"]
blocked_on: []
---

# RFC: Four-stratum persistence (`bootc` + `gripsack` + declarative `groves` + `rustic`), ownership ladder, and commodity app decommissioning

> **Withdrawn on 1 January 2027 and superseded by [The settled direction](2027-01-01-settled-direction.md).** Nothing below is in force, and the words "accepted" and "resolved" in this text record 31 December only. **Kept from it:** cutting Alder Editor, parked with its history and not deleted, ([#1571](https://github.com/alderlinux/alder/issues/1571)), Alder Monitor ([#1573](https://github.com/alderlinux/alder/issues/1573)) and the Home Backup copying engine in favour of rustic under Alder's own pages ([#1574](https://github.com/alderlinux/alder/issues/1574)); and Nautilus for the first native install, with Alder Files frozen and not deleted ([#1575](https://github.com/alderlinux/alder/issues/1575)). A declarative grove specification is a candidate for an RFC of its own ([#1561](https://github.com/alderlinux/alder/issues/1561)). **Not kept:** deleting Terminal and Groves' app, replacing Terminal with Ghostty, the four-stratum model, and baking gripsack, collet, strop and haft into the image (provisionally not; [#1550](https://github.com/alderlinux/alder/issues/1550)). This RFC no longer supersedes the [monorepo](2026-12-11-monorepo-and-app-architecture.md), [Terminal](2026-12-12-alder-terminal.md) or [Files](2026-12-12-alder-files.md) RFCs. Its line counts are corrected in the new RFC.

> **Decision status:** **ACCEPTED (31 December 2026) — Path B Familiar-First Hybrid Selected.** Supersedes [`2026-12-11-monorepo-and-app-architecture.md`](2026-12-11-monorepo-and-app-architecture.md), [`2026-12-12-alder-files.md`](2026-12-12-alder-files.md), [`2026-12-12-alder-monitor.md`](2026-12-12-alder-monitor.md), [`2026-12-12-alder-terminal.md`](2026-12-12-alder-terminal.md), [`2026-12-12-alder-editor.md`](2026-12-12-alder-editor.md), and [`2026-12-12-home-backup.md`](2026-12-12-home-backup.md). Tracking Epic: [#1568](https://github.com/alderlinux/alder/issues/1568) (`2.0-M3` & `2.0-M4`).

## Summary and motivation

On `main` (`77c217f1`), Alder Linux owns **248,692 lines of Rust**, of which **~165,000+ LOC (66%)** are spent rebuilding six commodity desktop applications (`Files`, `Monitor`, `Terminal`, `Editor`, `Home Backup`, and the `Groves` GTK 4 card GUI) under a December 2026 *"no stand-ins"* rule written for a mass-market distribution. Meanwhile:

1. **Every retired clone either lags vetted giants by years or violates $\mathcal{M}_{\text{alder}}$ axioms:**
   - `apps/files` + `alder-fileops*` (**49,835 LOC**, 20% of the OS): still had no right-click menu on ISO 2 (`docs/evidence/first-boot/second-iso-gate.md:107`), while **`yazi`** + GNOME **`Nautilus`** already cover keyboard tree navigation and full GUI GVFS/SMB/MTP/drag-drop/thumbnails.
   - `apps/monitor` + `alder-proc*` (**28,249 LOC**): GUI-only, unshipped in the image, zero port table, zero `--jsonl` — while first-party Collet **`gauge`** already delivers `/proc` + cgroups v2 + PSI + listening ports + `pidfd` signaling *with* `--jsonl`.
   - `apps/terminal` (**16,014 LOC**): CPU-rendered `vte4` using VTE-private `OSC 666` (diverging from standard `OSC 133;D`), while **`Ghostty`** is already native GTK 4/libadwaita, GPU-rendered, speaks standard `OSC 133`, and includes a native Wayland layer-shell `F12` Quick Terminal.
   - `apps/editor` + `alder-admin*` (**17,462 LOC**): non-modal GtkSourceView notepad with cognitive complexity **`127`** ratcheted in `tauten-structure-ratchet.toml:17` and zero project-wide content search — while first-party **`strop`** (modal Rust editor with project search, git, and LSP) + `sudoedit` + native **VS Code** already exist.
   - `alder-backup*` (**10,586 LOC**): unencrypted, single-generation (`current/`) hard-link copier that rejects exFAT/NTFS drives and **immediately overwrites the only backup** if the user plugs in their drive after accidental file corruption (**Axiom A7 failure**) — while **`rustic`** provides AEAD-encrypted, deduplicated, multi-snapshot backups onto any filesystem or S3.
   - `apps/groves` GTK 4 card GUI (**~27k LOC**): encourages imperative `apt`/`dnf` mutations inside mutable Podman containers with no lockfile, so `groves reset` or backup restore destroys installed packages (**Axiom A3 failure**), duplicating what **Gripsack (`grip`)** solves natively on the host without container namespace overhead.
2. **Mechanical irredundancy test:** Once `grip`, `collet`, `strop`, `Ghostty`, `yazi`/`Nautilus`, and `rustic` are present in `docs/basis/tools.toml`, removing all five custom app clones breaks **`0 / 28`** tasks in $\mathcal{B}_{\text{alder}}$.

This RFC proposes adopting the **Four-Stratum Persistence Model** ($\mathcal{I}_{\text{os}} \times \mathcal{O}_{\text{grip}} \times \mathcal{C}_{\text{box}} \times \mathcal{W}_{\text{home}}$), executing a clean **zero-leftover decommissioning** of the ~165k LOC of commodity clones, keeping and polishing the ~32k–35k LOC that only Alder can own, and bridging vetted graphical & terminal giants under `design/tokens.json` with zero visual seam loss.

## Observable behaviour

### Four Orthogonal Persistence Strata ($\mathcal{P}_{\text{store}}$)

| Stratum | Backing Engine | User Action & Undo |
|---|---|---|
| **1. $\mathcal{I}_{\text{os}}$ (Boot Image)** | Fedora `bootc` + `alder-updated` | Signed background OCI staging, next-reboot apply, automatic `OnTrial` rollback after 2 failed sign-ins (`U1–U12`). |
| **2. $\mathcal{O}_{\text{grip}}$ (Host Userland & Dotfiles)** | **`gripsack` (`grip`)** baked into `/usr/bin` | `grip lock && grip apply` materializes pinned compilers, CLIs (`collet`, `strop`, `rg`, `fd`, `jq`, `duckdb`, `yazi`), LSPs, and dotfiles into `~/.local/share/gripsack/`; `grip rollback` reverts in $<1\text{ s}$. |
| **3. $\mathcal{C}_{\text{box}}$ (Foreign-Distro & Daemon Sandboxes)** | **Slim declarative `groves`** (`--jsonl` + `groves-init`) + Flatpak (`bwrap`) | Used strictly for genuine foreign-distro FHS / daemon / untrusted isolation; every grove is backed by a declarative `grove.toml` / `Containerfile` (`BoxSpec`), so `groves reset` reconstructs identical tool state (**A3**). |
| **4. $\mathcal{W}_{\text{home}}$ (Irreplaceable Work)** | Local POSIX `/home` + **`rustic`** (via `desk backup` & `alder-settings`) | Automated AEAD-encrypted, deduplicated, multi-snapshot backups to USB drives (ext4, btrfs, exFAT, NTFS) or S3; restore any historical version of any file without risking overwrite (**A7**). |

### Visual & Ergonomic Cohesion Over Borrowed Giants (Zero Seam Loss)

Under both Path A and **Path B (Familiar-First Hybrid)**, users do **not** experience a mismatched patchwork of unstyled apps:
- `alder-theme-bridges` (pure one-way $\Delta(C_{\text{eff}}, \text{Tokens})$) generates coordinated **Warm Paper (`#F7F4ED`) / Warm Charcoal (`#201E1C`) + Copper** palettes, Inter/JetBrains Mono/Fraunces typography, and concentric radii for:
  - `niri` (`~/.config/niri/config.kdl`),
  - GTK 4 / libadwaita & GTK 3 (`Nautilus`, `Loupe`, `Papers`, `Calculator`, `Bazaar`, `alder-settings`, `alder-desk`),
  - `Ghostty` (`~/.config/ghostty/config` — native GTK 4/libadwaita chrome + GPU font rendering + `OSC 133` + `F12` Quick Terminal),
  - `strop`, `collet` (`gauge`, `seam`, `stride`, `reel`), `yazi`, and native `VS Code`.
- `desk doctor` verifies that every bridge target exists, matches `design/tokens.json` contrast (`VC1`), and does not violate symlink constant-complement (`CF5`).

## Claims and acceptance tests

| Claim | Property / Invariant | Verification |
|---|---|---|
| **OL-1** | **Stratum commutativity (A3):** Rolling back $\mathcal{I}_{\text{os}}$ (`bootc`), rolling back $\mathcal{O}_{\text{grip}}$ (`grip rollback`), and resetting $\mathcal{C}_{\text{box}}$ (`groves reset`) never mutate $\mathcal{W}_{\text{home}}$, and `groves reset` reconstructs declared `BoxSpec` packages deterministically. | VM rollback + reset drill checking SHA-256 of `~/Projects` and declared package list inside grove. |
| **OL-2** | **Encrypted multi-gen backup (A7):** Corrupting a file in `~/Projects`, running `rustic backup`, and restoring snapshot `N-1` recovers the original byte-for-byte; backup repository is AEAD-encrypted and succeeds on an exFAT loopback volume. | Automated `rustic` integration test on ext4 + exFAT loopback images. |
| **OL-3** | **Zero-leftover decommissioning:** After removal, workspace builds with `0` references to deleted crates/apps, `0` entries in `tauten-structure-ratchet.toml`, and `28 / 28` passing in `crates/alder-basis-tests/tests/basis.rs`. | `cargo xtask gate --full` + `cargo tauten check` + `tests/basis.rs`. |
| **OL-4** | **Bridge non-aliasing & WCAG parity (A5, C4):** Every generated theme/config file (`niri`, GTK 3/4, Ghostty, Strop, Collet, Yazi, VS Code) lies strictly outside `~/.config/alder/` user inputs and passes `VC1` contrast checks. | `alder-theme-bridges` unit tests + `desk doctor`. |

## Design and boundaries

### Complete Ownership Ladder (248,692 LOC $\to$ ~32k–35k LOC)

| Rung | Components | Action | Target LOC |
|---|---|---|---:|
| **4 · OWN (Keep & Prove)** | `image/`, `alder-update-{kernel,core}`, `alder-updated` | Keep; purge KDE; prove `alder-update-kernel` in Lean 4 | ~4,500 |
| **4 · OWN (Keep & Extend)** | `alder-tokens`, `alder-config*`, `alder-theme-bridges`, `alder-appearance*` | Keep; add `niri`, `Ghostty`, `strop`, `collet`, `yazi`, `rustic` bridges | ~9,000 |
| **4 · OWN (Build Clean)** | `alder-desk-kernel`, `alder-desk-core`, `alder-desk` | Unified `--jsonl` control plane + bar + `desk pick` + `notifyd` + locker | ~10,000–13,000 |
| **4 · OWN (Slim & Declarative)** | `groves-kernel`, `groves-core`, `groves-init`, headless `groves` CLI | Add declarative `BoxSpec` + fix `--jsonl`; **delete 27k-LOC GTK card GUI** | ~6,000 |
| **4 · OWN (Slim)** | `alder-vscode-sync`, slim `alder-settings` | Remove `kcmshell6` fallbacks; route Displays/Audio/Network/Backup/Updates through `desk` `SysPatch` | ~4,500 |
| **3 · PRESENT** | JSON/socket adapters inside `alder-desk` | Consume `niri`, `bootc`, `fwupdmgr`, `rustic`, PipeWire, NM, UPower (`0` prose scraping) | <1,000 |
| **2 · BRIDGE** | Generated configs/themes/keymaps | `Ghostty`, `Collet`, `Strop`, `Yazi`, `Nautilus`, `Rustic`, `VS Code` | (in bridges) |
| **1 · BORROW (DECOMMISSION)** | `apps/files` + `alder-fileops*` (-49.8k), `apps/monitor` + `alder-proc*` GUI (-28.2k), `apps/terminal` (-16.0k), `apps/editor` + `alder-admin*` (-17.5k), `alder-backup*` (-10.6k), `apps/groves` GTK GUI (-27k+), `apps/settings` KDE shims (-8k) | **Delete cleanly with zero dual-track leftovers** (~165k LOC removed) | **0** |

### Image Layout (`/usr`, `/etc`, `/var`)

- **`/usr/bin` (baked into signed OCI image):** `niri`, `greetd`, `alder-desk` (`desk`), `alder-tab-bridge`, `alder-updated`, `alder-appearance`, `alder-settings`, `alder-vscode-sync`, `groves`, `groves-init`, `grip` (Gripsack), `gauge`/`seam`/`stride`/`reel` (Collet), `strop`, `haft`, `ghostty`, `yazi`, `rustic`, `nautilus`, `loupe`, `papers`, `gnome-calculator`, `gnome-disk-utility`, `bazaar`.
- **`/etc`:** Read-only OS defaults & `greetd` / systemd unit drop-ins only.
- **`/var` & `/home`:** Unmodified across OS rollbacks; userland tools live in `~/.local/share/gripsack/`, sandboxes in Podman/Flatpak storage, and encrypted backup config in `~/.config/alder/backup.toml`.

## Compatibility and reversibility

- **Existing Groves (`~/Groves/<name>`):** User files under `~/Groves/<name>` are untouched; existing containers continue working with headless `groves enter`, with an optional `groves export-spec` helper to generate a declarative `grove.toml`.
- **Existing `alder-backupd` drives:** Old plain-directory `current/` backups remain directly readable as normal files on disk; `rustic` initializes its encrypted repository in a distinct `alder-rustic/` path so old backups are never overwritten during migration.
- **Reversibility:** Deleting 165k LOC is reversible via git history, though re-integrating retired crates after months of drift would be costly — which is why **explicit owner sign-off on every item in the decommissioning table is required before execution**.

## Alternatives

- **Keep all 6 owned apps (Path C):** Preserves theoretical 100% UI control, but requires a multi-engineer team to reach feature parity with Nautilus, Ghostty, rustic, gauge, and strop while burning down 170+ Tauten ratchets.
- **Partial decommissioning (selective keep):** Keep *one* or *two* owned apps if the owner identifies a genuinely irreplaceable UX capability not covered by borrowed giants, and retire the rest. (Explicitly open as Question 1 below!)
- **NixOS instead of `bootc` + `gripsack`:** Breaks standard FHS ELF ABI (`ld-linux`) for Conda-forge prefixes, prebuilt musl/glibc assets, and user-space VS Code, directly fighting Gripsack's architecture.

## Evidence and rollout

- **Checked:** Measured LOC across all 50 crates at `77c217f1`; `docs/evidence/first-boot/second-iso-gate.md:107`; `tauten-structure-ratchet.toml:17`; `docs/rfcs/2026-12-12-home-backup.md:81`; `docs/rfcs/2026-12-12-alder-terminal.md:117`; `image/check-apps.sh:81`.
- **Not yet verified:** Fedora 45 packaging status/versions for `ghostty`, `yazi`, and `rustic` (check Fedora repos vs. static upstream release assets pinned in `image/Containerfile` per `docs/redistribution.md`).
- **Rollout (only if accepted):**
  1. Verify licences and packaging sources (Fedora repo vs. pinned signed static binaries for `grip`, `collet`, `strop`, `ghostty`, `rustic`).
  2. Land `docs/basis/{tools,tasks}.toml` + `tests/basis.rs`.
  3. Execute one clean zero-leftover decommissioning PR per confirmed retirement group, burning `tauten-structure-ratchet.toml` to zero.
  4. Add declarative `BoxSpec` to `groves` and wire `rustic` into `desk backup` + `alder-settings`.

## Unresolved questions

All three questions resolved by the owner on **31 December 2026**:

1. **Resolved (Owner):** All six retirement candidates (`Files` + `fileops`, `Monitor` + `alder-proc` GUI, `Terminal`, `Editor` + `alder-admin`, `Home Backup` / `alder-backup*`, and `Groves` GTK 4 card GUI) are approved for zero-leftover decommissioning under `2.0-M4` ([#1565](https://github.com/alderlinux/alder/issues/1565)).
2. **Resolved (Owner):** Under Path B, GNOME `Nautilus` (alongside `Papers`, `Loupe`, `Chrome`, `Ghostty`, `strop`, `Collet`, `haft`, `yazi`, `rustic`) ships baked into `/usr` for instant first-boot availability and seamless `alder-theme-bridges` Warm Paper / Charcoal styling ([#1560](https://github.com/alderlinux/alder/issues/1560), [#1563](https://github.com/alderlinux/alder/issues/1563)).
3. **Resolved (Owner):** Baking first-party `gripsack`, `collet`, `strop`, and `haft` release binaries into `/usr/bin` pinned by SHA-256 digest in `image/Containerfile` is approved ([#1563](https://github.com/alderlinux/alder/issues/1563)).

## Decision log

- **2026-12-31 (Draft):** Drafted as companion proposal to `2026-12-31-world-model-and-desktop-completeness-basis`.
- **2026-12-31 (Accepted — Path B Selected):** Owner accepted Four-Stratum persistence, approved borrowing `Nautilus` + `Chrome` + `Ghostty` + `strop` + `Collet` + `haft` + `yazi` + `rustic` unified via `alder-theme-bridges`, approved zero-leftover decommissioning of the ~165k LOC of commodity clones (`2.0-M4`), and superseded the six prior monorepo/app/backup RFCs under Master Epic [#1568](https://github.com/alderlinux/alder/issues/1568).

- **2027-01-01 (Withdrawn):** Superseded by [The settled direction](2027-01-01-settled-direction.md). The cuts of Editor, Monitor and the backup engine were kept; the rest was declined or made provisional.
