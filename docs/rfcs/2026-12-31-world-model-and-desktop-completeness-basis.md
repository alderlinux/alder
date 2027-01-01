---
rfc: "2026-12-31-world-model-and-desktop-completeness-basis"
title: "World model (M_alder), desktop completeness basis (B_alder), empirical audit, and strategic interaction-model paths"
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

# RFC: World model ($\mathcal{M}_{\text{alder}}$), desktop completeness basis ($\mathcal{B}_{\text{alder}}$), empirical audit, and strategic interaction-model paths

> **Withdrawn on 1 January 2027 and superseded by [The settled direction](2027-01-01-settled-direction.md).** After two independent reviews the owner declined Path B. Nothing below is in force: the axioms, the 28-task basis as a gate and the choice of niri are not Alder's plan, and the words "accepted" and "resolved" in this text record 31 December only. **Kept from it:** its finding that most of Alder's code was in apps that exist elsewhere, which became the cuts of Editor, Monitor and the backup engine; and three of its rules, restated in plain words and built on KWin: a window's grove comes from its process ([#183](https://github.com/alderlinux/alder/issues/183)), a display change goes back unless kept ([#1553](https://github.com/alderlinux/alder/issues/1553)), and clipboard history never stores a secret ([#1557](https://github.com/alderlinux/alder/issues/1557)). The Alloy model written for it is tracked in [#1578](https://github.com/alderlinux/alder/issues/1578).

> **Decision status:** **ACCEPTED (31 December 2026).** Owner decision: **Path B (Familiar-First Hybrid on `niri` + 38px GTK 4 `gtk4-layer-shell` bottom bar + `desk pick` + `Nautilus` + `Chrome` + `Ghostty` + `strop` + `Collet` + `haft`)** is selected as the canonical AlderLinux 2.0 desktop interaction model, with $\mathcal{M}_{\text{alder}}$ Axioms `A1–A8` and the `28 / 28` Desktop Completeness Basis ($\mathcal{B}_{\text{alder}}$) adopted as a blocking CI contract. Tracking Epic: [#1568](https://github.com/alderlinux/alder/issues/1568). Admitted UX mockups: [`design/ux-mocks/`](https://github.com/alderlinux/alder/tree/3d41e168/design/ux-mocks). Verified Alloy 6.2.0 relational/temporal adversary model covering **`A1, A3, A4, A5, A7, A8`** (calibrated by `models/relational/calibrate.py`; `A2` integer ribbon layout & `A6` JSONL projection/latency budgets live in Lean 4 and CLI/VM gates): [`models/relational/AlderDesktop.als`](../../models/relational/AlderDesktop.als).

## Summary and motivation

Between 9 and 12 December 2026, Alder Linux was architected as a **mass-market Windows 11 / macOS replacement** for 50–200 outside users: floating overlapping windows on headless KWin, an app-grouped bottom taskbar, six custom GTK 4 apps (`Files`, `Terminal`, `Editor`, `Monitor`, `Groves`, `Settings`), and a custom Home Backup daemon. That shape reflected an intentional product instinct: avoid building an *"engineering marvel that fails to reach users or alienates people with an unfamiliar interaction model,"* and own the everyday apps to polish them end-to-end.

On 20 December 2026 ([`2026-12-22-one-machine-first.md`](2026-12-22-one-machine-first.md)), the direction shifted to a **personal distribution built for one person's own hardware and daily work**, where others are welcome to use it and file issues, but no work is justified solely by hypothetical strangers.

An empirical audit of `main` at `77c217f1` (**248,692 lines of Rust** across 50 workspace crates + 518-line `image/Containerfile` + 4 TLA+ specs, zero bare-metal runs) exposes the cost of keeping the original architecture after that pivot:

1. **~165,000+ LOC (66% of the monorepo)** is invested in unfinished commodity app clones (`Files` + `fileops` alone is 49,835 LOC — 20% of the OS — and still lacked a right-click menu on ISO 2; `Editor` carries a cognitive-complexity-127 event monolith; `alder-backupd` is unencrypted, single-snapshot, and rejects exFAT/NTFS; `Monitor` is GUI-only and unshipped; `Terminal` uses CPU VTE and VTE-private `OSC 666` while banning Ghostty).
2. **Headless KWin 6.8 without `plasmashell`** (`docs/kwin-findings.md`) imposes a two-ecosystem "Franken-DE" tax (`get_window` segfaulted KWin; zero `ext-*` cross-desktop protocols; zero JSON IPC; QML lock spoofing & DPMS wake key swallowing; focus stealing from `alder-launcher`), while zero lines of the planned C++ `KDecoration3` fork or QML effects exist.
3. **The Desktop Machine Plane is empty ($\mathcal{M}_{\text{desk}} = \varnothing$):** zero shell or desktop components emit `--jsonl`, `alder-notifyd` writes an opaque GVariant file (`notifications.gv`), `alder-kwin::clipboard` destroys foreign offers, and `shell/alder-taskbar/src/grove_pill.rs:50` (`grove_name_from_title`) splits human window titles on punctuation to guess which grove owns a window (spoofable by a browser tab).
4. **Honest baseline score:** Measured against a 28-task Desktop Completeness Basis ($\mathcal{B}_{\text{alder}}$ at $k \le 3$ stages under operational closures `C1–C5`), `main` at `77c217f1` passes **`4 / 28`** tasks (`T09`, `T19`, `T20`, `T24`).

This master proposal records three things in one reviewable decision package:
1. A **first-principles mathematical model** of a modern human + coding-agent Linux workstation ($\mathcal{M}_{\text{alder}}$, four physical substrates, host assumptions `H1–H6`, product state space $\Sigma$, coupled planes $\mathcal{H}_{\text{desk}} \leftrightarrows \mathcal{M}_{\text{desk}}$, 14 typed carriers, 6 desktop bridges, and 8 falsifiable axioms `A1–A8`).
2. A **28-task executable Desktop Completeness Basis** ($\mathcal{B}_{\text{alder}}$) with mechanical Tier-1 irredundancy verification (`tests/basis.rs`).
3. An explicit comparison of **three concrete strategic paths** — **Path A** (Pure Personal Power-Workstation), **Path B** (Familiar-First Hybrid proving clickable warmth and visual craft do *not* require KWin or 165k LOC of app clones), and **Path C** (Status Quo) — so the owner can decide deliberately before any code or issue changes occur.

Companion draft RFCs detail the two major technical pillars if Path A or Path B is chosen:
- [`2026-12-31-niri-compositor-and-desk-control-plane.md`](2026-12-31-niri-compositor-and-desk-control-plane.md) — `niri` + `alder-desk` (`desk`).
- [`2026-12-31-ownership-ladder-and-app-decommissioning.md`](2026-12-31-ownership-ladder-and-app-decommissioning.md) — Four-stratum persistence (`bootc` + `gripsack` + declarative headless `groves` + `rustic`), retiring the ~165k LOC of app clones, and bridging vetted giants.

## Observable behaviour

### Empirical inventory of current Alder (`77c217f1`)

| Subsystem | Crates / Paths | Rust LOC | Observed State on `main` |
|---|---|---:|---|
| File Manager & FileOps | `apps/files`, `alder-fileops*` | 49,835 | 20.0% of OS; no right-click menu on ISO 2 (`docs/evidence/first-boot/second-iso-gate.md:107`). |
| Groves (GUI + Daemon) | `apps/groves`, `groves-{core,client,kernel}` | 38,239 | GTK 4 card GUI + Unix-socket Podman client + static musl `groves-init`; no declarative package manifest. |
| System Monitor & `/proc` | `apps/monitor`, `alder-proc*` | 28,249 | GUI-only; zero CLI/`--jsonl`; not yet in release image (`image/check-apps.sh:81`). |
| Shell & KWin Adapter | `shell/*`, `alder-shell-model`, `alder-kwin`, `alder-kernel` | 19,603 | 7 GTK 4 layer-shell processes over `org_kde_plasma_window_management` v21; title-scraping `grove_pill.rs`. |
| Terminal | `apps/terminal` | 16,014 | CPU `vte4` + VTE-private `OSC 666`; Ghostty banned. |
| Text Editor & Root Helper | `apps/editor`, `alder-admin*` | 17,462 | GtkSourceView notepad; cognitive complexity `127` ratcheted in `tauten-structure-ratchet.toml:17`. |
| Settings | `apps/settings` | 12,658 | Draft RFC (`#1368`); shells out to `kcmshell6` for unwritten pages. |
| Home Backup | `alder-backup*` | 10,586 | Unencrypted single-generation (`current/`); zero history; rejects exFAT/NTFS. |
| Tokens, Config & Appearance | `alder-{config*,appearance*,theme-bridges,tokens}` | 14,799 | **Keep:** sparse TOML, symlink-safe (`CF5`), one-way `design/tokens.json` derivation. |
| OS Updates & Vendor Sync | `alder-update*`, `alder-vscode-sync` | 9,209 | **Keep:** signed `bootc` A/B + `OnTrial` auto-rollback + user-space VS Code sync. |
| Shared UI, Apps, Domain, Tools | `alder-{apps*,ui,domain,system,view,command,log}`, `apps/welcome`, `tools/*` | ~32,051 | Shared widgets, `Door` handoff, `xtask` gates, VM rehearsal harness. |

### Before vs. After (under Path A or Path B)

- **Before (`77c217f1`):** App-grouped bottom dock over floating KWin windows; zero CLI/JSONL desktop inspection; window-title scraping for grove pills; imperative mutable containers (`apt`/`dnf` wiped on `groves reset`); single-snapshot unencrypted backup; `4 / 28` tasks pass $\mathcal{B}_{\text{alder}}$.
- **After (Path A — Pure Personal Workstation, ~32k LOC owned):** Scrollable 1D column ribbons per task context on `niri`; keyboard-first `desk pick` ($\sigma_\pi$) overlay + minimal status bar; `desk --jsonl` machine plane across windows, contexts, notifications, clipboard, audio, displays, screenshots, and updates; `gripsack` for pinned host toolchains + dotfiles; declarative headless `groves` for foreign-distro containers; `rustic` encrypted multi-gen backups; `28 / 28` tasks pass $\mathcal{B}_{\text{alder}}$.
- **After (Path B — Familiar-First Hybrid, ~35k LOC owned):** Identical clean substrate (`bootc` + `niri` + `alder-desk` + `gripsack` + `collet`/`strop`/`rustic` + `28 / 28` basis), paired with a **warm, clickable, zero-cliff visual layer**: clickable context pills, clickable active-context app/window strip, clickable **Overview** button (zooming out to `niri`'s live visual map), clickable Quick Settings & Notification bell, per-window floating mode (`Super+V` or menu; dialogs/PiP auto-float), 3-finger trackpad panning, slim graphical `alder-settings`, and polished borrowed graphical apps (`Nautilus`, `Ghostty`, `Loupe`, `Papers`, `Chrome`, `Bazaar`, `VS Code`) all unified by `alder-theme-bridges`.

## Claims and acceptance tests

### Explicit Host Assumptions (`H1–H6`)

Every claim below is explicitly conditional on six host assumptions (never silent axioms):
- **H1 (`AtomicRename`):** Local filesystems (`ext4`, `btrfs`, `xfs`) execute `renameat2(NOREPLACE | EXCHANGE)` atomically after `fdatasync`/`syncfs`.
- **H2 (`PeerCred`):** Linux `SO_PEERCRED` + `pidfd_open` + `/proc/<pid>/{stat,cgroup}` uniquely identify a live process by `(pid, start_ticks)` and cgroup v2 path.
- **H3 (`BootcContract`):** `bootc` stages and switches OCI digests faithfully and preserves `/var` and `/home` across A/B deployments.
- **H4 (`CompositorLock`):** The Wayland compositor honors `ext-session-lock-v1` fail-closed blanking across all DRM outputs and hotplug events even if the lock client disconnects.
- **H5 (`PortalSandbox`):** Flatpak `bwrap` and Wayland security-context extensions isolate sandboxed clients from privileged compositor/host sockets.
- **H6 (`CryptoVerify`):** `cosign` signature verification and AEAD backup encryption (`rustic`/age/repo key) are computationally sound.

### Domain Axioms (`A1–A8`) & Verification Method

| ID | Axiom | Formal Invariant | How Established |
|---|---|---|---|
| **A1** | Kernel-Attested Provenance | $\text{Prov}(S).(\text{pid}, \text{start\_ticks}, \text{cgroup}, \text{origin})$ depends solely on `SO_PEERCRED`/`pidfd`/security-context, invariant under arbitrary mutations of `S.title` and `S.app_id`, with `xwayland-satellite` proxy clients explicitly isolated so XWayland windows never inherit proxy/host privilege badges. | Lean 4 theorem in `alder-desk-kernel` + Alloy 6.2 (`AlderDesktop.als`) + integration test with adversarial title `"rust: safe concurrency"` (`grove_pill.rs` deleted). |
| **A2** | Occlusion-Free Ribbon & Focus-Order Orthogonality | Visible tiled rectangles in $K_i$ are pairwise disjoint half-open integer boxes with $w_{i,j} \ge w_{\min}$, and $\text{cols}(\text{focus}(R_i, w)) = \text{cols}(R_i)$. | Lean 4 theorem over integer ribbon projection in `alder-desk-kernel` + `niri` VM integration test. |
| **A3** | Four-Stratum Orthogonal Persistence & Reconstructibility | Rollback of $\mathcal{I}_{\text{os}}$, rollback/GC of $\mathcal{O}_{\text{grip}}$, and reset of $\mathcal{C}_{\text{box}}$ commute without mutating $\mathcal{W}_{\text{home}}$; $\mathcal{O}_{\text{grip}}$ and $\mathcal{C}_{\text{box}}$ reconstruct deterministically from plain-text manifests. | Existing Gripsack Lean proofs + declarative `BoxSpec` round-trip drill in VM. |
| **A4** | Dead-Man's Switch Transactionality | Availability-critical transitions (OS deployment $d$, display mode $m$) enter `OnTrial(d, budget)` and monotonically revert unless witnessed within `budget` ($\le 2$ sign-ins; $15\text{ s}$ display timer), recording failed $d \in \text{rejected}$. | Lean 4 theorems over `alder-update-kernel` & `alder-desk-kernel` + calibrated TLA+ (`update-rollback.tla`, display-revert model). |
| **A5** | One-Way Config Monoid & Symlink Constant-Complement | $C_{\text{eff}} = C_{\text{defaults}} \triangleright C_{\text{/etc}} \triangleright \text{valid}(C_{\text{user}}, C_{\text{last\_good}})$; writes never unlink read-only store symlinks (`CF5`); $\text{dom}(\Delta) \cap \text{Inputs} = \varnothing$. | Property tests (`alder-config`) + Lean 4 theorem on merge/non-aliasing + `desk doctor` check. |
| **A6** | Order-Preserving Projected Selection Unity | `stride pick` (TTY) and `desk pick` (Wayland layer-shell) obey $L\text{-IVa}$ ($\sigma_\pi(xs) \subseteq_{\text{ord}} xs$ byte-for-byte on JSONL) and Pager Degeneracy ($\sigma_\pi(xs) = \varnothing \implies 0$ effects) under one prefix-free Key Canon ($\le 2$ keys, `0` timeouts). | Lean 4 theorem in `alder-desk-kernel` + headless `desk pick` round-trip tests. |
| **A7** | Secret-Tombstoned Recall, Incognito-Filtered Tab Bridge & Multi-Gen Encrypted Backup | Sensitive `ClipOffer` (`x-kde-passwordManagerHint=secret` / `text/x-alder-secret` / secret-portal tag) maps to $\bot$ in recall/disk/logs; `alder-tab-bridge` never indexes `incognito == true` browser tabs or URL query/fragment secrets (`origin_host` + `title` only); durable backups of $\mathcal{W}_{\text{home}}$ are AEAD-encrypted, deduplicated, crash-atomic, and retain $\ge 2$ immutable historical snapshots. | Lean 4 theorem on clipboard/tab filters + Alloy 6.2.0 (`AlderDesktop.als` `A7_SecretClipboardTombstonedAndMultiGenBackupIntact`, `A7_TabBridgeExcludesIncognitoAndFocusesOwner` + `calibrate.py` `m19`–`m24`) + `rustic` multi-snapshot corruption-recovery test (including exFAT loopback). |
| **A8** | Fail-Closed Lock & Target-Stamped Capability Permits | Under `SessionLock == Locked`, zero session surfaces/notifications paint even on locker crash or monitor hotplug; destructive $\mathcal{M}$ mutations require a permit bound to `(target_id, observed_stamp_or_start_ticks)`. | VM locker-kill & hotplug drill over `niri` `ext-session-lock-v1` + `xtask permit` + `pidfd` unit tests. |

### Executable Completeness Basis ($\mathcal{B}_{\text{alder}}$ — 28 Tasks at $k \le 3$)

Operational closures enforced mechanically on every edge: **C1** (Zero-Scraping), **C2** (Zero-Retyping), **C3** (Latency: $<2\text{ ms}$ key, $<16.6\text{ ms}$ frame, $<25\text{ ms}$ palette), **C4** (Coherence / Prefix-Free Key Canon), **C5** (Reified Effects).

| ID | Domain | Canonical Task | Current (`77c217f1`) | $\mathcal{B}_{\text{alder}}$ Witness ($k \le 3$, zero `jq`) |
|---|---|---|---|---|
| **T01** | D1 · Topology | Switch to a named task context | FAIL | `desk contexts --jsonl \| desk pick --jsonl --show name,cwd \| desk context switch --stdin-jsonl` ($k=3$; or `Super+2`/bar click) |
| **T02** | D1 · Topology | Fuzzy-pick any open window across contexts by provenance/title and focus it | FAIL | `desk windows --jsonl \| desk pick --jsonl --show ctx,origin,app_id,title \| desk focus --stdin-jsonl` ($k=3$) |
| **T03** | D1 · Topology | Pull a reference window from another context into the active ribbon | FAIL | `desk windows --jsonl \| desk pick --jsonl --show ctx,app_id,title \| desk move --here --stdin-jsonl` ($k=3$) |
| **T04** | D1 · Topology | Spawn a terminal or editor bound to active context `(cwd, env)` | FAIL | `desk spawn terminal` / `desk spawn editor` ($k=1$) |
| **T05** | D2 · Handoff | Jump from last terminal error straight into `$EDITOR` at `(path, line, col)` | FAIL | `reel locs --jsonl \| stride pick --jsonl --show path,line,text \| desk open --stdin-jsonl` ($k=3$) |
| **T06** | D2 · Handoff | Jump from a desktop notification carrying a location into `$EDITOR` | FAIL | `desk notices --locs --jsonl \| desk pick --jsonl --show app_id,path,line \| desk open --stdin-jsonl` ($k=3$) |
| **T07** | D2 · Handoff | Search project contents and open chosen match in `$EDITOR` | FAIL | `rg --json "pat" \| seam --locate=nul \| desk open --locate-nul` ($k=3$; or `strop`) |
| **T08** | D2 · Handoff | Navigate directory tree and hand selected file(s) to an app or context | FAIL | `yazi --chooser-file=/dev/stdout \| desk open --stdin-lines` ($k=2$; plus Nautilus GUI) |
| **T09** | D2 · Handoff | Open a path printed inside a Podman sandbox in host `$EDITOR`/browser | PASS | `desk open --from-box <id> <path:line:col>` ($k=1$) |
| **T10** | D3 · Recall | Pick a prior non-sensitive clipboard item and re-activate it for paste | FAIL | `desk clip list --jsonl \| desk pick --jsonl --show seq,mimes,preview \| desk clip select --stdin-jsonl` ($k=3$) |
| **T11** | D3 · Recall | Query/filter past notifications and invoke/dismiss an action | FAIL | `desk notices --jsonl \| desk pick --jsonl --show app_id,summary \| desk notices dismiss --stdin-jsonl` ($k=3$) |
| **T12** | D3 · Recall | Diff outputs of the last two terminal commands without re-running | FAIL | `seam <(reel out -2) <(reel out -1)` ($k=3$) |
| **T13** | D3 · Recall | Capture a lossless screenshot of a chosen window into clipboard + `Rec<frame>` | FAIL | `desk windows --jsonl \| desk pick --jsonl --show app_id,title \| desk shot --stdin-jsonl` ($k=3$) |
| **T14** | D4 · Observatory | Find process owning a listening TCP port and signal it via `pidfd` | FAIL | `gauge --ports --jsonl \| desk pick --jsonl --show command,local_port \| gauge signal --stdin-jsonl` ($k=3$) |
| **T15** | D4 · Observatory | Inspect live CPU/memory/PSI by context, cgroup, and sandbox | FAIL | `gauge` / `gauge --procs --jsonl` ($k=1$) |
| **T16** | D4 · Observatory | End a stuck graphical window's backing process safely (`pidfd`) | FAIL | `desk windows --jsonl \| desk pick --jsonl --show app_id,title \| desk kill-window --stdin-jsonl` ($k=3$) |
| **T17** | D4 · Observatory | Inspect disk capacity/hotspots and clean rebuildable caches | FAIL | `dust` / `grip gc` ($k=1$) |
| **T18** | D5 · Lifecycle | Add/upgrade pinned CLI/compiler toolchain and roll back in $<1\text{ s}$ | FAIL | `grip lock && grip apply` / `grip rollback` ($k \le 2$) |
| **T19** | D5 · Lifecycle | Enter an isolated foreign-distro sandbox with verified identity pin | PASS | `groves list --jsonl \| desk pick --jsonl --show name,state \| groves enter --stdin-jsonl` ($k=3$; or `groves enter`) |
| **T20** | D5 · Lifecycle | Edit plain-text config dotfiles and propagate live without breaking symlinks | PASS | `grip apply` $\to$ `alder-appearance` derives `niri` + GTK + Ghostty + Strop ($k=1$) |
| **T21** | D5 · Lifecycle | Run encrypted, deduplicated, multi-snapshot Home backup (incl. exFAT/NTFS) and restore a prior version | FAIL | `rustic backup` ($k=1$) / `rustic snapshots --json` + `rustic restore` ($k=2$) |
| **T22** | D6 · Hardware/OS | Switch audio sink without prose-scraping subprocesses | FAIL | `desk audio sinks --jsonl \| desk pick --jsonl --show name \| desk audio set-default --stdin-jsonl` ($k=3$) |
| **T23** | D6 · Hardware/OS | Change display scale/mode/layout with 15s automatic dead-man's revert | FAIL | `desk display apply --output eDP-1 --scale 2 --revert-s 15` + `desk display confirm` ($k=2$) |
| **T24** | D6 · Hardware/OS | Verify/stage signed OS update and auto-rollback on failed trial boot | PASS | `desk updates --jsonl` / `desk updates rollback` ($k=1$) |
| **T25** | D6 · Hardware/OS | Lock graphical session fail-closed (surviving locker crash & hotplug) | FAIL | `desk lock` ($k=1$, `ext-session-lock-v1` over `niri`) |
| **T26** | D7 · Agent Plane | Coding agent enumerates live windows, notifications, and terminal blocks as JSONL | FAIL | `desk windows --jsonl`, `desk notices --jsonl`, `reel list --jsonl` ($k=1$) |
| **T27** | D7 · Agent Plane | Coding agent captures a window by `WinRef` without disturbing focus | FAIL | `desk windows --jsonl \| desk shot --app <id> --jsonl` ($k=2$) |
| **T28** | D7 · Agent Plane | Coding agent requests a gated system mutation via human confirmation overlay returning a permit | FAIL | `desk confirm --patch-jsonl <req> \| desk apply --stdin-jsonl` ($k=2$) |

**Acceptance gate (`crates/alder-basis-tests/tests/basis.rs`, `effects = []`):**
1. BFS over `docs/basis/{tools,tasks}.toml` proves **`28 / 28`** tasks reachable at $k \le 3$ under `C1–C5`.
2. **Tier-1 irredundancy check:** Removing any single Tier-1 component (`alder-desk`, `alder-updated`, `alder-appearance`/`alder-config`, `gripsack`, `collet`, `groves`) causes $\ge 1$ named task to fail. Removing the five retired app clones breaks `0 / 28` tasks.

## Design and boundaries

### Four Physical Substrates & Product State Space ($\Sigma$)

1. **Substrates:** Display/Seat/Compositor ($\mathcal{P}_{\text{seat}}$), Four-Lifetime Persistence ($\mathcal{P}_{\text{store}}$: $\mathcal{I}_{\text{os}} \times \mathcal{O}_{\text{grip}} \times \mathcal{C}_{\text{box}} \times \mathcal{W}_{\text{home}}$), Cross-Surface Semantic Bus ($\mathcal{P}_{\text{bus}}$), and Human Cognitive/Spatial/Motor Channel ($\mathcal{P}_{\text{human}}$).
2. **State space:** $\Sigma = \Sigma_{\text{boot}} \times \Sigma_{\text{env}} \times \Sigma_{\text{cfg}} \times \Sigma_{\text{session}}$.
3. **Coupled planes:** Pure Mealy interactive reducers ($\mathcal{H}_{\text{desk}}$) in `effects = []` crates paired with `TAU-P001`-locked JSONL stream morphisms ($\mathcal{M}_{\text{desk}}$) over 14 typed carriers (Collet's 8 terminal carriers `Bytes | Lines | Rec<s> | Patch | Loc | Ref<d> | Styled | Block` plus Alder's 6 desktop carriers `WinRef | CtxRef | ClipOffer | Notice | Frame | SysPatch`) connected by 6 bridges ($\eta_{\text{desk}}, \sigma_\pi, \mu_{\text{desk}}, \rho_{\text{desk}}, \Omega_{\text{desk}}, \alpha_{\text{desk}}$).
4. **Zero-ratchet verification boundary:** Ring 0 decisions (`alder-update-kernel`, `alder-desk-kernel`, `alder-config-kernel`) proved in Lean 4 over Charon/Aeneas extraction (`proofs/`); cross-process crash/boot/display interleavings model-checked in TLA+ (`models/`); `tauten-structure-ratchet.toml` burned to zero as the 165k LOC of app clones are retired.

## Compatibility and reversibility

- **This RFC changes zero code, zero images, and zero issues while in `draft`.** Cost to reject or amend before acceptance: zero.
- **If Path A or Path B is accepted:** Existing standing decisions in `AGENTS.md` (KWin platform, six owned apps, VTE-only terminal, no host tool manager) would be explicitly superseded via companion RFC acceptance and a documented `AGENTS.md` update. Installed VMs using `bootc` can switch cleanly across signed OCI image tags with `/home` intact.

## Alternatives

This is the central strategic choice for the owner's review session:

| Dimension | Path A · Pure Personal Workstation | Path B · Familiar-First Hybrid | Path C · Keep Floating KWin + 6 Custom Apps |
|---|---|---|---|
| **Mental Model** | Keyboard-first `niri` scrollable ribbons + `desk pick` + TUI/CLI-first stack | **Warm clickable bar (Context pills + window strip + Overview + Quick Settings) + polished GUI apps (`Nautilus`, `Ghostty`, `Loupe`, `Papers`, `Chrome`, `Settings`)** *on top of* `niri` + `desk` + `grip`/`collet`/`strop`/`rustic` | Floating KWin + Windows-11 app-grouped dock + 6 custom GTK 4 clones + `alder-backupd` |
| **Owned Rust LOC** | **~32,000 LOC** | **~35,000 LOC** | **248,692+ LOC** (growing toward 300k+) |
| **Compositor Risk** | Low (`niri` Rust/Smithay, `ext-session-lock-v1`, `$NIRI_SOCKET`) | Low (`niri` Rust/Smithay, `ext-session-lock-v1`, `$NIRI_SOCKET`) | High (headless KWin 6.x private Wayland protocols, unwritten C++ `KDecoration3`, QML lock workarounds) |
| **Newcomer / Low-Cliff Discoverability** | Moderate | **High** (zero-cliff clicking, Mission-Control Overview, auto-floating dialogs, Nautilus, graphical Settings) | High |
| **Spatial Flow (A2) & Agent Plane ($\mathcal{M}_{\text{desk}}$)** | Optimal (`28 / 28`) | **Optimal (`28 / 28`)** | Weak (`4 / 28` today; expensive to retrofit on KWin) |
| **1-Person Sustainability** | Very High | **High** | Unsustainable (multi-team scope on 1 person) |

**Key takeaway of Path B:** Familiar clickable ergonomics and visual craft do *not* require KWin or 165k LOC of custom app clones. Path A and Path B share ~90% of the same clean substrate and differ primarily in ~3k LOC of clickable bar/Quick-Settings chrome and which borrowed GUI apps ship by default.

## Evidence and rollout

- **Checked directly on `main` (`77c217f1`):** Workspace LOC across all 50 crates; `docs/kwin-findings.md`; `docs/evidence/first-boot/second-iso-gate.md`; `tauten.v2.toml` and `tauten-structure-ratchet.toml`; `shell/alder-taskbar/src/grove_pill.rs`; `crates/alder-kwin/src/clipboard.rs`; `apps/groves/app/src/args.rs`; `image/Containerfile` and `image/check-apps.sh`; `models/*.tla`.
- **Not yet exercised:** Bare-metal boot on physical hardware; `niri` + `alder-desk` prototype; Lean 4 `proofs/` tree.
- **Proposed 5-phase rollout (only after owner acceptance):**
  1. Land `docs/basis/{tools,tasks}.toml` + `crates/alder-basis-tests/tests/basis.rs` + Lean 4 `proofs/`, and execute zero-leftover decommissioning of retired app clones.
  2. Cut `image/Containerfile` over from KDE/KWin to `niri` + `greetd` + `grip` + `collet` + `strop` + `ghostty` + `yazi`/`Nautilus` + `rustic`, extending `alder-theme-bridges`.
  3. Build `alder-desk-kernel` (Lean-proved) + `alder-desk` (`desk` CLI/daemon, bar, `desk pick`, JSONL `notifyd`, `tmpfs` clipboard ring, `ext-session-lock-v1` locker).
  4. Upgrade `groves` to declarative `BoxSpec` + `--jsonl`, and wire `rustic` encrypted multi-gen backup into `desk backup` and `alder-settings`.
  5. Qualify on bare-metal hardware against `28 / 28` basis + latency budgets + A/B rollback + fail-closed lock + coding-agent `desk --jsonl` drills.

## Unresolved questions

All three strategic questions were resolved by the owner on **31 December 2026**:

1. **Resolved (Owner):** **Path B (Familiar-First Hybrid)** is selected (`niri` + 38px GTK 4 `gtk4-layer-shell` bottom bar + `desk pick` incl. Clipboard & Browser-Tab Jump + `Nautilus` + `Chrome` + `Ghostty` + `strop` + `Collet` + `haft`). Grounded UX mockups admitted in [`design/ux-mocks/`](https://github.com/alderlinux/alder/tree/3d41e168/design/ux-mocks).
2. **Resolved (Owner):** `docs/basis/tasks.toml` (`28 / 28` + Tier-1 irredundancy) is adopted as a blocking `cargo xtask gate` lane ([#1554](https://github.com/alderlinux/alder/issues/1554)).
3. **Resolved (Owner):** `2026-12-10-kwin-platform`, `2026-12-11-monorepo-and-app-architecture`, `2026-12-12-alder-{files,monitor,terminal,editor}`, and `2026-12-12-home-backup` transition to `superseded`.

## Decision log

- **2026-12-31 (Draft):** Drafted as a proposed decision package from the first-principles mathematical model ($\mathcal{M}_{\text{alder}}$) and empirical audit of `main` (`77c217f1`).
- **2026-12-31 (Accepted — Path B Selected):** Owner accepted **Path B (Familiar-First Hybrid)**, admitted the grounded UX mockups at `design/ux-mocks/`, extended `A7` to cover `desk pick` Clipboard secret tombstoning and `alder-tab-bridge` Browser-Tab Jump (verified in `models/relational/AlderDesktop.als`), and opened Master Epic [#1568](https://github.com/alderlinux/alder/issues/1568) across Milestones `2.0-M1`..`2.0-M5`.

- **2027-01-01 (Withdrawn):** The owner declined Path B after two independent reviews. Superseded by [The settled direction](2027-01-01-settled-direction.md), which records what was kept.
