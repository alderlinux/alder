---
rfc: "2026-12-27-unified-system-updates"
title: "Unified system updates: silent background staging, clean next-reboot apply, and one Settings control plane"
status: accepted
implementation: not-started
authors:
  - Gemini
created: 2026-12-27
updated: 2026-12-28
issue: https://github.com/alderlinux/alder/issues/1517
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Unified system updates: silent background staging, clean next-reboot apply, and one Settings control plane

This RFC connects `alder-update-kernel`, `alder-update-core`, `fwupd`, Flatpak updates, native VS Code updates, and Settings → System Updates (`design/mockups/m2-1-system-updates.png`) into one calm, coherent update experience—retiring the temporary bash stopgap `alder-update-stage` and the static `notify-send` oneshot `alder-update-ready.service`.

## Summary and motivation

Right now Alder's updates are split across disconnected pieces:
1. `alder-update-kernel` (431 LOC, U1–U6 property-tested with mutants) and `alder-update-core` (862 LOC, driver, `bootc status` parser, persisted record) are built and tested on `main`, **but nothing calls them**.
2. The installed OS image still stages updates with a 29-line bash script (`image/rootfs/usr/libexec/alder-update-stage`) and notifies the user with a static `notify-send` oneshot (`alder-update-ready.service`) that cannot open Settings when clicked and causes `#1430` ("Update ready" still showing after the restart that already applied it).
3. Settings → System Updates (`#186`, `#1365`, `#1366`) and Settings → Firmware (`#588`) are not wired together into a single clear user mental model alongside background Flatpak (`alder-flatpak-update.timer`) and native VS Code (`alder-vscode-update.timer`) updates.

The right desktop UX is **silent background preparation + clean next-reboot apply + one Settings page when you want visibility or rollback**, with update policy tailored to each layer's blast radius:

| Layer | Policy | User experience |
| --- | --- | --- |
| **Core OS (`bootc`)** | **Auto-download, verify, and stage silently** in the background (respecting `alder-download-rules`: never offline, metered, or low battery). Never auto-reboot. | One calm notification when a signed image is staged. Clicking it opens **Settings → System Updates** (showing Running, Next, Previous + one-click **Restart and update** / **Roll back…**). Ignoring it simply applies cleanly on the next normal reboot. |
| **Flatpak apps (Bazaar)** | **Silent background auto-update** (`alder-flatpak-update.timer`). | Zero notification spam; one quiet status line under Settings → System Updates ("14 apps, all up to date"). Applies on next app launch. |
| **Native VS Code** | **Silent background auto-update** (`alder-vscode-update.timer`, see [native VS Code RFC](2026-12-27-native-vscode.md)). | Zero notification spam; swaps only when VS Code isn't running or on next login. Shown alongside Apps in Settings → System Updates. |
| **Firmware (`fwupd`)** | **Background metadata refresh, explicit user click to apply.** | Shown as an actionable row/card in Settings → System Updates (and Settings → Firmware) when updates exist, requiring AC power and explicit confirmation—never flashed silently on a random reboot. |
| **Groves (dev environments)** | **Manual only** (inside Groves' *Update* / *Update all*). | Never silently bumps `gcc`, Python, or `glibc` inside an active development container. |

## Observable behaviour

**Day-to-day (normal path):** The user does nothing. While the laptop is online, unmetered, and above battery threshold, `alder-updated` stages and verifies the next signed `bootc` image, Flatpaks and VS Code update quietly in the background, and `fwupd` refreshes metadata. When a new OS image is staged, **one** notification appears: *"Alder <version> is ready — Applies the next time you restart."*

**Clicking the notification (or opening Settings → System Updates):** Opens Alder Settings directly at the System Updates page (`design/mockups/m2-1-system-updates.png`), showing:
- **Top card:** Staged OS image ready with **Restart and update** (and optional schedule / dismiss), or "Up to date" with a **Check now** button.
- **Versions on this computer:** Staged (`Next`), Running (`Running`), and Previous (`Roll back…` with confirmation dialog stating system + `/etc` revert while `/home`, Flatpaks, and groves stay intact).
- **Firmware section (or jump link):** Shows pending `fwupd` updates with an explicit **Update firmware…** action when available.
- **Automatic section:** Toggle for background OS staging, plus quiet status rows for Flatpak apps (Bazaar) and native VS Code.

**After rebooting into the new image:** The "Update ready" notification for that digest is automatically cleared and never shown again (`#1430` closed by claim U5 + `alder-updated` reconciling against `booted` digest).

## Claims and acceptance tests

Reuses claims **U1–U6** already property-tested (with mutants) in `alder-update-kernel` and `alder-update-core`, plus:

| Claim | Statement | How |
| --- | --- | --- |
| U8 `no_stale_ready_notice` | Once the machine boots into digest `d`, no "Update ready" notification for `d` is raised or left unread (fixes `#1430`). | Property-tested in `alder-update-core` + VM reboot drill |
| U9 `firmware_never_auto_flashed` | Background update ticks refresh `fwupd` metadata and report available updates, but never invoke `fwupd` install without an explicit user action. | Unit-tested in `alder-updated` / Settings model |
| U10 `groves_never_auto_updated` | System update services never invoke package upgrades inside any grove. | Architectural boundary (`alder-updated` has no `groves-client` dependency) |

Acceptance tests in a booted Alder VM:
1. New signed `:testing` image is published → `alder-updated` stages it silently in the background → exactly one clickable notification appears → clicking it opens Alder Settings directly at System Updates (`Door::Settings`).
2. Reboot into the staged image → sign in → **no** stale "Update ready" notification appears (`#1430`).
3. Click **Roll back…** in Settings → System Updates → confirm + Polkit prompt → restart → machine boots previous image with `/home`, Flatpaks, and groves intact, and `alder-updated` does not re-stage the rolled-back digest (U4).
4. Unsigned image on registry is refused with no notification and no staged deployment (U1).
5. `alder-update-stage` bash script and `alder-update-ready.{path,service}` oneshot are retired and absent from the image.

## Design and boundaries

- **`services/alder-updated`** (edge, ring 4, system service owning `dev.alderlinux.Update1` on the system bus, with Polkit actions for `CheckNow`, `Stage`, `RollBack`, `CancelRollback`, and read-only unprivileged `Status` / `PropertiesChanged`):
  - Drives `alder-update-core` (`bootc status --format=json`, signature policy verification, `bootc upgrade`, `bootc rollback`, persisted record in `/var/lib/alder-update/record.json`).
  - Integrates with boot-health confirmation ([boot health RFC](2026-12-22-boot-health-and-rollback.md), `#1503`) once accepted.
  - Triggered by `alder-update.timer` (replacing `alder-update-stage.timer`) and on network-online events, honoring `alder-download-rules` conditions (`Conditions` struct in `alder-update-kernel`).
- **User session notifier (small watcher in `alder-notifyd` or `alder-update-notifier`):**
  - Watches `dev.alderlinux.Update1` `Status` on the system bus.
  - When `staged` holds a new digest `d != booted` not yet notified in the persisted record, raises a notification via `org.freedesktop.Notifications` with default action opening `Door::Settings(Page::SystemUpdates)`.
  - On session start (after reboot), reconciles against `booted` and dismisses any stale ready notification for the now-booted digest (`#1430`).
- **Settings → System Updates (`apps/settings`):**
  - Reads `dev.alderlinux.Update1` for Core OS versions/staging/rollback (`#1365`, `#1366`).
  - Reads `org.freedesktop.fwupd` for pending firmware updates (`#588`) and surfaces a banner/link on System Updates when firmware is waiting.
  - Reads Flatpak update timestamp (`alder-flatpak-update.timer`) and native VS Code status (`~/.local/share/vscode/.alder-commit`) for quiet summary rows—no separate daemon needed for those two.

## Compatibility and reversibility

- **Upgrade from ISO 1/2:** `alder-updated` reads the live `bootc status --format=json` on first start even with no prior `/var/lib/alder-update/record.json`, so an already-staged update or pending rollback from `alder-update-stage` is handled seamlessly.
- **Rollback:** Retiring `alder-update-stage.timer` and enabling `alder-update.timer` lives entirely in `/usr`; rolling back to an older ISO cleanly restores the prior timer.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Keep bash `alder-update-stage` + `notify-send` oneshot permanently** | Rejected. Cannot open Settings on click, cannot drive Settings → System Updates or rollback UI, leaves `#1430` fragile, and orphans 2,784 LOC of already-tested `alder-update-kernel` + `alder-update-core`. |
| **Manual-only OS updates (only download when user clicks Update in Settings)** | Rejected. Forces users to babysit routine updates and wait on downloads before restarting, defeating the biggest advantage of atomic `bootc` A/B images. |
| **Auto-flash firmware and auto-update groves on a timer** | Rejected. Unattended firmware flashes risk hardware/TPM issues; unattended grove upgrades break active developer toolchains. |

## Evidence and rollout

Checked (read in tree on 2026-12-27):
- `design/mockups/m2-1-system-updates.png`
- `crates/kernel/alder-update-kernel/` (431 src / 807 test LOC, U1–U6 with mutants)
- `crates/alder-update-core/` (862 src / 696 test LOC)
- `image/rootfs/usr/libexec/alder-update-stage`, `image/rootfs/usr/lib/systemd/user/alder-update-ready.service`
- Open issues `#154`, `#186`, `#588`, `#1362`, `#1365`, `#1366`, `#1430`, `#1503`.

Rollout steps (connects existing issues cleanly):
1. Build `alder-updated` (`dev.alderlinux.Update1`) wiring `alder-update-core` to `bootc`, Polkit, and `alder-update.timer`, retiring `alder-update-stage` (`#154`).
2. Replace `alder-update-ready.service` with the `dev.alderlinux.Update1` session notifier that opens Settings → System Updates on click and clears stale notices on boot (`#1430`).
3. Land Settings → System Updates read-only view (`#1365`), one-click Roll back (`#1366`), Firmware (`#588`) integration, and quiet Flatpak/VS Code status rows (`#186`).
4. Layer boot-health trial/confirmation (`#1503`, `2026-12-22-boot-health-and-rollback.md`) on top of `alder-updated`.

## Unresolved questions

1. **Owner:** Confirm the per-layer policy table above (Core OS auto-stage + reboot; Flatpak & VS Code silent auto-update; Firmware background check + explicit click; Groves manual).
2. Should "Tonight at 02:00" scheduled restart (drawn in `m2-1-system-updates.png`) stay in M2, keeping M1 focused on *Restart and update* + *Applies on next restart*? Proposed: yes, defer scheduled restart to M2.

## Decision log

- 2026-12-27: Owner asked to unify background systemd staging, clickable notifications, and Settings → System Updates (including firmware and background app status) so updates stay clean and silent until reboot. Drafted for owner review and acceptance.
- 2026-12-28: **Accepted by owner** together with the approved v4 Settings → System Updates mockup (`design/mockups/v4/05-settings-updates-dark.png`). Per-layer update policy confirmed; scheduled "Tonight at 02:00" restart stays in M2.
