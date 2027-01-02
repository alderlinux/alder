# Step 1: Decision Brief — 2027 Reset (`alder`)

> **Status:** Draft awaiting owner sign-off. No production crates or shipped services are mutated by this RFC.

## 1. Problem

Alder is a personal bootc-based Linux desktop image with two safety-critical host control planes:

1. **System image updates & boot-health rollback** — fetching, verifying, staging, confirming, and rolling back immutable OCI OS deployments without ever booting an unverified digest or stranding the machine on a broken or pre-greeter dark image.
2. **Session lock, blanking & display/input gating** — ensuring that a locked, blanked, pre-greeter dark, or helper-crashed session exposes no session content and delivers no unauthenticated keystrokes, while faithfully reporting any unreadable or unapplied display/setting state as degraded.

Prior modeling bundled the entire OS into monolithic specs (`AlderDesktop.als`, then uncalibrated `UpdateLife.als` and vacuous `SessionLock.als`), left a live-tag TOCTOU in image staging, assumed lock request delivery despite a user-killable bridge, omitted pre-greeter dark images and display/setting fidelity, and conflated machine-local host state with user home configuration.

## 2. Clean Two-Daemon Boundary Cleave

This reset cleaves Alder's safety-critical host responsibilities into **two orthogonal single-boundary daemons**, keeping user `$HOME` completely disjoint:

| Boundary Plane | Daemon | Authority Boundary | Durable Store(s) | Responsibility |
|---|---|---|---|---|
| **OS Update & Rollback Plane** | `alder-updated` | `system-image-updates` | `/ostree/deploy/alder`, `/var/lib/alder-update/record.json` | Digest-pinned `bootc` staging (`@sha256:...`), post-stage digest + signature verification, boot-health trial/confirmation, automatic rollback to last known-good deployment, and durable update record. |
| **Session Lock & Display/Input Gate Plane** | `alder-lockd` | `session-lock-and-input-gate` | `/run/alder-lockd/lock-state.json`, `/run/alder-lockd/display-state.json` | Fail-closed session locking, screen blanking, pre-greeter `Dark` input blocking, per-step key gating, lock coverage across hotplugged displays, and degraded display/setting state reporting. |
| **User Home Generations (External, Sibling Tool)** | `gripsack` | `user-home-generations` | `~`, `~/.local/share/gripsack/generations` | Sole owner of managed user dotfiles and `$HOME` generations. **Zero overlap:** neither `alder-updated` nor `alder-lockd` writes to `~` or `~/.config/`. |

## 3. Ephemeral-Host vs. Portable State Boundary

Because the owner works across more than one machine (including short-lived or re-imaged hosts):

- **Machine-local OS state** (`/ostree/deploy/alder`, `/var/lib/alder-update/record.json`) belongs strictly to one installed machine and is discarded on host replacement.
- **Session runtime gate state** (`/run/alder-lockd/*.json`) lives in tmpfs per boot/session so it survives `alder-lockd` crash/restart (`SIGKILL`) while resetting cleanly on fresh reboot.
- **Portable user configuration** (`~/.config/...`, shell environment, dotfiles) belongs exclusively to `gripsack`'s Git-backed home generation plane. Any host daemon needing user-configured display/setting preferences reads them read-only or receives them via explicit IPC, surfacing unreadable/unapplied state as `degraded` rather than silently overwriting user symlinks.

## 4. Non-Goals & Parked Scope

- No rewrite of KWin, `bootc`, `systemd-logind`, or PAM; they remain external actors/dependencies under stated assumptions.
- No re-introduction of parked apps (Alder Editor, Alder Monitor, Home Backup engine, Alder Files) or withdrawn `niri`/`alder-desk` plans.
- No production code changes under `services/`, `shell/`, or `crates/` in this RFC branch; Steps 1–4 land first as verified design + executable model artifacts while the repository remains parked for owner pickup.

## 5. Effort Gate & Cancellation Criteria

- **Effort gate before Step 5 implementation:** Owner signs this brief, signs the charter amendment (`docs/reset-2027/charter-amendment.md`) including open decisions `D1`–`D6`, and decides to unpark Alder.
- **Cancellation / stop condition:** If the owner decides not to resume native Alder hardware installation, this PR remains an archived reference without imposing maintenance cost on `main`.

## Owner Acceptance Record

- **Decision:** _pending_
- **Signed by:** _pending_
- **Date / link:** _pending_
