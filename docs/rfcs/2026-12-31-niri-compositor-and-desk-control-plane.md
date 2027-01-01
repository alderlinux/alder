---
rfc: "2026-12-31-niri-compositor-and-desk-control-plane"
title: "Replace headless KWin with niri and introduce alder-desk (the coupled H_desk / M_desk control plane)"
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

# RFC: Replace headless KWin with `niri` and introduce `alder-desk` (the coupled $\mathcal{H}_{\text{desk}} \leftrightarrows \mathcal{M}_{\text{desk}}$ control plane)

> **Withdrawn on 1 January 2027 and superseded by [The settled direction](2027-01-01-settled-direction.md).** The owner declined niri: headless KWin and Alder's GTK 4 shell stay. Nothing below is in force, and the words "accepted" and "resolved" in this text record 31 December only. This RFC no longer supersedes the [KWin platform RFC](2026-12-10-kwin-platform.md), and it amends neither the GTK shell RFC nor the notification model RFC (neither was edited). **Kept from it, all on KWin:** the unified picker, as the palette grown from the launcher ([#1556](https://github.com/alderlinux/alder/issues/1556)); a window's grove from its process and control group in place of title scraping ([#183](https://github.com/alderlinux/alder/issues/183)); the 15-second display revert ([#1553](https://github.com/alderlinux/alder/issues/1553)); clipboard history that never stores a secret ([#1557](https://github.com/alderlinux/alder/issues/1557)). The browser tab bridge is deferred ([#1558](https://github.com/alderlinux/alder/issues/1558)). **Not kept:** niri, `alder-desk` and its command line, the 38 px bar, `greetd` and a new greeter, and the removal of KWin from the image.

> **Decision status:** **ACCEPTED (31 December 2026) — Path B Familiar-First Hybrid Selected.** Supersedes [`2026-12-10-kwin-platform.md`](2026-12-10-kwin-platform.md) and amends [`2026-12-10-gtk-shell.md`](2026-12-10-gtk-shell.md) and [`2026-12-10-notification-model.md`](2026-12-10-notification-model.md). Canonical Path-B shell: **38px GTK 4 `gtk4-layer-shell` bottom bar** + **`desk pick`** (including **Clipboard** with Axiom `A7` secret tombstoning and **Browser-Tab Jump** via `alder-tab-bridge`). Tracking Epic: [#1568](https://github.com/alderlinux/alder/issues/1568). UX contract: [`design/ux-mocks/`](https://github.com/alderlinux/alder/tree/3d41e168/design/ux-mocks).

## Summary and motivation

Running `kwin_wayland` 6.8 + KDE Plasma session daemons without `plasmashell` underneath a GTK 4 / GNOME-services userland has accumulated a severe integration tax (`docs/kwin-findings.md`) before Alder has booted once on bare metal:

- `org_kde_plasma_window_management::get_window` had a missing `return` in C++ that **segfaulted KWin (`SIGSEGV`)** and terminated every app in the session (`kwin-findings.md:62`).
- KWin implements **none** of `ext-foreign-toplevel-list-v1`, `ext-workspace-v1`, or `ext-session-lock-v1`, and exposes **no structured JSON IPC socket**.
- `plasma-kscreen-osd.service` core-dumps on startup (`:107`); `org.kde.plasma.Notifications.service` hangs `notify-send` for 40s+ (`:111`); `kded6` squats on `StatusNotifierWatcher` (`:155`); `kscreenlocker_greet` requires spoofing a `Plasma/Shell` QML package `org.alder.shell`, pre-rasterizing SVGs in Podman, and swallows the first password keystroke under DPMS (`:182, :201`); `[ModifierOnlyShortcuts]` vanished silently in KWin 6.8 (`:141`); and newly mapped windows steal keyboard focus from `alder-launcher`'s `exclusive` overlay (`:142`).
- Zero lines of the planned C++ `KDecoration3` fork or QML window effects (`kwin/`, `session/`) exist.
- Because KWin exposes no kernel provenance or machine plane, `shell/alder-taskbar/src/grove_pill.rs:50` (`grove_name_from_title`) splits human window titles on punctuation to guess grove ownership (violating **Axiom A1**), `alder-notifyd` writes an opaque `notifications.gv` file, and `alder-kwin::clipboard` destroys foreign offers.

This RFC proposes replacing headless KWin with **`niri`** (a pure-Rust, Smithay-based scrollable-tiling Wayland compositor packaged in Fedora) and consolidating `shell/*` + `alder-kwin` + `alder-shell-model` (~19.6k LOC across 7 processes) into **`alder-desk` (`desk`)** (~10k–13k LOC): a unified, schema-locked `--jsonl` desktop control plane and GTK 4 layer-shell chrome supporting **both** keyboard-first scrollable ribbons (Path A) **and** warm, clickable, zero-cliff discoverability (Path B).

## Observable behaviour

### Window & Context Ergonomics (Supporting Both Path A and Path B)

1. **Task-Centric Scrollable Ribbons (Axiom A2):**
   - Each workspace is a **Context** $K_i$ binding `(name, cwd, env: HostGrip | Box)` and a 1D scrollable ribbon of full-width readable columns (never crushed into BSP slivers like i3/Sway, and never hidden under arbitrary $z$-order piles).
   - **Keyboard flow:** `Super+1..9` switches entire multi-window contexts in $O(1)$; `Super+h`/`Super+l` pans columns; `Super+Return` / `Super+e` spawns a terminal or editor already inside $K_i$'s `(cwd, env)`; `Super+O` opens `niri`'s live visual Overview; `Super+V` toggles any window between ribbon-tiled and **floating** (dialogs, Calculator, and PiP auto-float via generated `niri` rules).
   - **Familiar mouse/trackpad flow (Path B Hybrid):** 3-finger trackpad gestures and bar scroll-wheel pan the ribbon smoothly 1:1; windows keep normal clickable headerbars/close buttons; clicking the **Overview** button zooms out to a macOS Mission-Control-style live map where any window can be clicked or dragged between contexts; clicking **Context pills**, **active-context window buttons**, **Quick Settings** (Audio, Wi-Fi, BT, Brightness, Theme), or the **Notification bell** emits the exact same typed `desk` `SysPatch` that scripts invoke (`C5`).

2. **Kernel-Attested Provenance & `xwayland-satellite` Isolation (Kills `grove_pill.rs` Title Scraping — Axiom A1):**
   - Every window's origin (`Host`, `Flatpak(AppId)`, `Box(BoxId)`, `GripEnv(EnvId)`, `XWaylandUntrusted`) is derived exclusively from `$NIRI_SOCKET` client PID $\to$ `pidfd_open` + `/proc/<pid>/{stat,cgroup}` + Wayland security-context metadata.
   - **XWayland Proxy Isolation (Alloy finding):** Windows proxied through `xwayland-satellite` share the proxy's Wayland socket PID and **never** inherit a host or grove provenance badge from the proxy; `alder-desk-kernel` isolates them explicitly (cross-checking `_NET_WM_PID` or classifying as `XWaylandUntrusted`).
   - Opening a browser tab titled `"rust: safe concurrency"` displays `Host` (or `Flatpak(com.google.Chrome)`), never a spoofed `rust` grove badge.

3. **One Composable Picker Overlay (`desk pick`, $\sigma_\pi$ — Axiom A6) with Clipboard & Browser-Tab Jump:**
   - `Super` opens `desk pick` — a resident `720×440px` GTK 4 `gtk4-layer-shell` surface (wakeup $<25\text{ ms}$, opaque scrim `#0A0908 @ 48%`, zero full-screen backdrop blur) that accepts any `TAU-P001`-locked JSONL stream on `stdin` and writes selected input record(s) byte-for-byte in input order to `stdout`.
   - Unified modes (`Tab` cycles / `All` default): **Windows**, **Apps**, **Notices**, **Clipboard**, **Audio**, and **Tabs** (`design/ux-mocks/03-desk-pick-overlay.svg`):
     ```sh
     desk windows --jsonl | desk pick --jsonl --show ctx,origin,app_id,title | desk focus --stdin-jsonl
     desk tabs --jsonl | desk pick --jsonl --show origin_host,title | desk tabs focus --stdin-jsonl
     desk notices --locs --jsonl | desk pick --jsonl --show app_id,path,line | desk open --stdin-jsonl
     desk clip list --jsonl | desk pick --jsonl --show seq,mimes,preview | desk clip select --stdin-jsonl
     desk audio sinks --jsonl | desk pick --jsonl --show name,active | desk audio set-default --stdin-jsonl
     ```
   - **`desk pick` Clipboard Mode (`T10`, Axiom A7 Secret Tombstoning):**
     - Backed by Wayland `wl-data-control` / `ext-data-control-v1` storing bounded non-sensitive history strictly in `tmpfs` (`$XDG_RUNTIME_DIR/alder/clip/`), without destroying foreign clients' selection offers.
     - **Hard Privacy Law (`A7`, `DK-4`):** Any offer carrying `x-kde-passwordManagerHint=secret` or `text/x-alder-secret` (or secret-portal tag) is **tombstoned immediately** by `alder-desk-kernel::admit_clipboard_offer` — NEVER stored in clipboard history, NEVER persisted to disk/logs, and NEVER surfaced in `desk pick`.
   - **`desk pick` Jump to Opened Browser Tab ("as if `niri` is a browser", `alder-tab-bridge`):**
     - **Grounded, non-scraping protocol:** A tiny MV3 browser companion extension + Rust Native Messaging host (`alder-tab-bridge`) publishes open non-incognito tabs (`alder.tab.v1`: `{browser_window_id, tab_id, title, origin_host, active, last_accessed}`) to `alder-desk` over a `0600` `$XDG_RUNTIME_DIR/alder/tabs.sock` Unix socket, peer-verified via `SO_PEERCRED` under **Axiom A1**.
     - **Atomic Dual Activation:** Selecting a tab in `desk pick` (or via `desk tabs focus --stdin-jsonl`) atomically sends (a) `ActivateTab(browser_window_id, tab_id)` to `alder-tab-bridge` AND (b) `FocusWindow` to `niri` for that browser column — making every browser tab behave like a first-class window in the scrollable ribbon.
     - **Explicit Privacy/Security Law (`A7` Extension):** Incognito / private-browsing tabs (`incognito == true`) and URL query parameters / fragments are **never** emitted or indexed by the bridge (`incognito == false` strictly enforced; URL stripped to `origin_host` + `title` only). Verified relationally in `models/relational/AlderDesktop.als` (`A7_TabBridgeExcludesIncognitoAndFocusesOwner`, calibrated by `m22`–`m24` in `models/relational/calibrate.py`).

4. **Fail-Closed Lock & Login (`ext-session-lock-v1` + `greetd` — Axiom A8):**
   - `desk lock` locks via Wayland `ext-session-lock-v1` over `niri`. Even if the lock UI crashes or an external monitor hotplugs while locked, `niri` keeps every output fail-closed blanked and never reveals desktop surfaces or notifications.
   - First password keystroke after DPMS wake is never swallowed (`#1426` eliminated).
   - Login uses `greetd` + Alder's GTK 4 greeter (zero Qt/QML/`plasmalogin`/`kscreenlocker_greet`).

5. **Display Dead-Man's Revert (Axiom A4):**
   - `desk display apply --output eDP-1 --scale 2 --revert-s 15` (also called by `alder-settings`) applies the mode and starts a daemon-owned 15-second `OnTrial` timer; without `desk display confirm` (or clicking Keep), `alder-desk` automatically restores the last `Confirmed` output configuration.

6. **Agent Control Plane (`T26–T28`):**
   - `desk windows --jsonl`, `desk contexts --jsonl`, `desk notices --jsonl`, `desk events --jsonl`, `desk shot --app <id> --jsonl`, and `desk confirm --patch-jsonl <req>` let coding agents inspect, visually verify, and request user-confirmed mutations with zero UI scraping.

## Claims and acceptance tests

Decision logic lives in `crates/alder-desk-kernel` (`no_std`, `effects = []`, zero dependencies, proved in Lean 4 over Charon/Aeneas extraction):

| Claim | Kernel Function / Machine | Statement | Verification |
|---|---|---|---|
| **DK-1** | `classify_provenance(pid, ticks, cgroup, sec_ctx, is_xwayland_proxy)` | Output `Origin` is a pure function of kernel credentials; invariant under arbitrary `title` / `app_id` strings; `xwayland-satellite` proxy windows never inherit proxy/host privilege (**A1**). | Lean 4 theorem + Alloy 6.2 + adversarial title & XWayland unit/VM test. |
| **DK-2** | `ribbon_layout(cols, view_x, usable_rect)` & `focus_column(ribbon, idx)` | Visible column boxes are pairwise disjoint with $w \ge w_{\min}$, height sum equals $H_{\text{usable}}$, and `focus_column` preserves `cols` order (**A2**). | Lean 4 theorem + property tests. |
| **DK-3** | `project_selection(input_jsonl, chosen_indices)` | Preserves input order and exact byte payload ($L\text{-IVa}$); empty selection returns `0` effects (**A6**). | Lean 4 theorem + CLI pipe tests. |
| **DK-4** | `admit_clipboard_offer(offer)` & `admit_browser_tab(tab)` | Any `ClipOffer` tagged `sensitive = true` (`x-kde-passwordManagerHint=secret` / `text/x-alder-secret`) maps to `Tombstone` and never enters ring/disk; any `BrowserTab` with `incognito = true` is rejected and URLs are stripped to `origin_host` + `title` (**A7**). | Lean 4 theorem + Alloy 6.2 (`AlderDesktop.als`) + `ext-data-control` & `alder-tab-bridge` integration tests. |
| **DK-5** | `display_trial_step(state, event)` | Every `Apply` preserves `last_confirmed` separately from `active` (even across chained `Apply` calls while already `OnTrial`) and starts a 15s trial; timeout or disconnect monotonically reverts to `last_confirmed`; `Confirm` promotes `active` to `last_confirmed` (**A4**). | Lean 4 theorem + Alloy 6.2 (`AlderDesktop.als`) + calibrated TLA+ model + VM drill. |
| **DK-6** | `verify_mutation_permit(req, live_target)` | Destructive window/process/system mutations require matching `(target_id, observed_stamp_or_start_ticks)` and explicit user permit (**A8**). | Lean 4 theorem + `xtask permit` + `pidfd` stale-PID test. |

**Acceptance tests (VM + bare metal):**
- Killing the lock UI process (`kill -9`) while locked leaves every output solid blanked until unlocked (zero desktop frames leaked).
- Hotplugging a virtual second display while locked keeps both outputs locked.
- `desk pick` opens in $<25\text{ ms}$ p95 and cannot lose keyboard focus to a newly spawned background window.
- Every `desk * --jsonl` output schema is locked in `tauten-persisted.lock` (`TAU-P001`), contains zero JSON array envelopes, and uses integer `_px`/`_bps`/`_ms`/`_bytes` units.

## Design and boundaries

| Crate | Tauten Tier / Effects | Role |
|---|---|---|
| `crates/alder-desk-kernel` | Ring 0 (`kernel`, `effects = []`, `no_std`) | Pure decisions: provenance classification, ribbon/context projection, `desk pick` $L\text{-IVa}$ filter, clipboard secret tombstoning, notice ring conservation, 15s display `OnTrial` state machine, permit verification. |
| `crates/alder-desk-core` | Ring 1 (`core`, `effects = []`) | Schema-locked JSONL carriers (`alder.{win,ctx,clip,notice,frame,syspatch,tab}.v1`, `TAU-P001`), Mealy reducers for Path-B 38px bottom bar/Quick Settings/pick/notifyd, pure `niri` `config.kdl` generator (`Δ` in `alder-theme-bridges`). |
| `crates/alder-desk` | Ring 2 (`edge`) | Single daemon + CLI binary `desk`: `$NIRI_SOCKET` client, `pidfd`/cgroup inspector, `ext-data-control-v1` `tmpfs` clipboard ring, `0600` `SO_PEERCRED` `tabs.sock` server for `alder-tab-bridge`, `org.freedesktop.Notifications` JSONL daemon (`$XDG_STATE_HOME/alder/notices.jsonl`), PipeWire/NM/UPower socket adapters (zero `wpctl`/`pactl` scraping), GTK 4 `gtk4-layer-shell` 38px Path-B bottom bar + `desk pick` + `desk confirm` + `ext-session-lock-v1` locker + `greetd` greeter. |
| `tools/alder-tab-bridge` | Ring 2 (`edge`) + MV3 extension | Tiny MV3 browser companion + Rust Native Messaging host publishing open non-incognito browser tabs (`origin_host` + `title` only, **A7**) to `$XDG_RUNTIME_DIR/alder/tabs.sock` and executing `ActivateTab` on selection. |

**Reused from upstream:** `niri` (Fedora package, zero fork LOC), `greetd`, `xdg-desktop-portal-gtk` + `xdg-desktop-portal-gnome` (screencast/screenshot/file chooser), `xwayland-satellite`, `wlsunset` (gamma night-light), PipeWire, NetworkManager, BlueZ, UPower.  
**Removed from image (`/usr`):** `kwin`, `plasma-workspace`, `plasma-desktop`, `kscreenlocker`, `kded6`, `qt6-*`, `qml-*`, `plasmalogin`.

## Compatibility and reversibility

- **User configuration (`/etc`, `~/.config/alder/`):** Sparse plain-text TOML stays untouched; `alder-appearance` generates `~/.config/niri/config.kdl` one-way (`dom(Δ) ∩ Inputs = ∅`, **A5**).
- **Notifications state:** Old binary `$XDG_STATE_HOME/alder/notifications.gv` is retired cleanly in favor of bounded JSONL `$XDG_STATE_HOME/alder/notices.jsonl` (notifications are ephemeral state).
- **Reversibility:** Until `image/Containerfile` drops KWin, cost is zero. After cutover, `bootc` A/B deployments allow rebooting directly into the prior signed KWin deployment if a hardware regression is discovered.

## Alternatives

- **Keep headless KWin 6.8:** Leaves Alder maintaining a two-ecosystem Qt+GTK image, writing an unwritten C++ `KDecoration3` fork and QML effects, working around KWin private protocol regressions, and building an ad-hoc IPC plane without `ext-session-lock-v1`.
- **Write a custom Smithay compositor:** Requires 25k–40k LOC of DRM/KMS, multi-GPU DMA-BUF, explicit sync, IME, and XWayland engineering just to reach parity with `niri`. Contributing upstream to `niri`/Smithay in pure Rust is strictly cheaper.
- **Sway / Hyprland / `cosmic-comp`:** Sway's BSP tiling violates minimum readable column width (`A2`); Hyprland has high C++ 0.x churn; `cosmic-comp` pulls `libcosmic`/`iced` and lacks clean external JSON IPC.
- **Honest trade-off on `niri`:** `niri` 26.04 does not yet ship full HDR/ICC color management (`docs/landscape.md:64`). Under `docs/scope-and-risks.md:69` (*"HDR on by default: deliberately out"*) and `one-machine-first`, sRGB + gamma night-light covers daily workstation work while `wp-color-management-v1` lands upstream in Smithay/`niri`.

## Evidence and rollout

- **Checked:** `docs/kwin-findings.md` (all 11+ KWin/Plasma headless failures), `shell/alder-taskbar/src/grove_pill.rs:50-73`, `crates/alder-kwin/src/clipboard.rs:161-164`, `docs/landscape.md`, `docs/scope-and-risks.md`.
- **Not yet verified on target image:** `niri` + `ext-session-lock-v1` + `greetd` Fedora 45 VM boot rehearsal; `ext-background-effect-v1` blur rendering inside `niri` on target hardware.
- **Rollout (only if accepted):**
  1. Prototype `alder-desk-kernel` (Lean-proved) + `desk` CLI over `$NIRI_SOCKET` in a Fedora 45 `niri` VM.
  2. Cut `image/Containerfile` over to `niri` + `greetd` and extend `alder-theme-bridges` with `config.kdl` generation.
  3. Ship `desk` bar (Path A or Path B per owner decision), `desk pick`, JSONL `notifyd`, `tmpfs` clipboard ring, `ext-session-lock-v1` locker, and delete `shell/*` + `alder-kwin` + `LockScreen.qml`.

## Unresolved questions

All questions resolved by the owner on **31 December 2026**:

1. **Resolved (Owner):** `alder-desk` targets **Path B (Familiar-First Hybrid)** — 38px GTK 4 `gtk4-layer-shell` clickable bottom bar (Overview + Context pills + active-column strip + Quick Settings + Notices/Clock) paired with unified `desk pick` (Windows, Apps, Notices, Clipboard w/ A7 secret tombstoning, Browser-Tab Jump via `alder-tab-bridge`, Audio).
2. **Resolved (Owner):** Default bar placement is **bottom (38px)**, configurable in `~/.config/alder/desk.toml`.
3. **Resolved (Owner):** sRGB + gamma night-light (`wlsunset`) on `niri` is accepted while `wp-color-management-v1` matures upstream.

## Decision log

- **2026-12-31 (Draft):** Drafted as companion proposal to `2026-12-31-world-model-and-desktop-completeness-basis`.
- **2026-12-31 (Accepted — Path B Selected):** Owner accepted replacing headless KWin with `niri` + `alder-desk` (Path B 38px GTK 4 bottom bar), added `desk pick` Clipboard (`A7` secret tombstoning) and Browser-Tab Jump (`alder-tab-bridge` over `0600` `SO_PEERCRED` `tabs.sock`, `A7` incognito & URL secret stripping), tightened `DK-5` (`last_confirmed`) and `DK-1` (`xwayland-satellite` isolation), superseded `2026-12-10-kwin-platform`, and scheduled delivery under `2.0-M1` / `2.0-M2` (Master Epic [#1568](https://github.com/alderlinux/alder/issues/1568)).

- **2027-01-01 (Withdrawn):** The owner declined niri. Superseded by [The settled direction](2027-01-01-settled-direction.md), which gives the evidence and records what was kept. The compositor question reopens only if KWin fails suspend, several monitors or the lock screen on the owner's hardware at M1.
