---
rfc: "2026-12-27-groves-init"
title: "groves-init: a static Rust container init for curated groves, removing the Distrobox runtime dependency"
status: accepted
implementation: not-started
authors:
  - Gemini
created: 2026-12-27
updated: 2026-12-28
issue: https://github.com/alderlinux/alder/issues/1518
milestone: "Apps: Groves"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: groves-init: a static Rust container init for curated groves, removing the Distrobox runtime dependency

This RFC designs Option B from the draft [Groves engine RFC](2026-12-10-groves-engine.md): replacing Distrobox's 3,867 lines of bundled POSIX shell scripts (`distrobox-init`, `distrobox-export`, `distrobox-host-exec`) with a small, statically linked Rust binary (`groves-init`) for Alder's curated groves, while keeping clean coexistence with adopted Distrobox boxes and arbitrary user images.

## Summary and motivation

Groves already beats Distrobox 2.0 on the host side: Distrobox 2.0 rewrote its host CLI in Go, yet still shells out to the `podman` CLI and still embeds POSIX shell scripts (`distrobox-init`, `distrobox-export`, `distrobox-host-exec`) to run inside the container. Groves talks directly to Podman's libpod Unix socket in Rust (`groves-podman`) and performs app/command export entirely from the host side (`crates/adapters/groves-engine/src/export.rs`).

Yet on the container side, Groves still bundles and bind-mounts 3,867 lines of Distrobox 1.8.2.6 shell scripts (`apps/groves/data/distrobox/1.8.2.6/`):

1. **Most of those scripts are dead weight or unwanted side effects.**
   - `distrobox-export` (711 lines) is **unused**—Groves exports from the host.
   - `distrobox-host-exec` (234 lines) is only triggered indirectly—and worse, `distrobox-init` runs it to **download `host-spawn` v1.6.0 from GitHub over the network at first start**.
   - Roughly 1,200 lines of `distrobox-init` (2,922 lines total) are per-distro package installation (`apt`/`dnf`/`pacman`/`apk`/etc.), which **5 of Alder's 6 curated images don't need** because they are already pre-baked Toolbx/Distrobox images (`ubuntu-toolbox`, `fedora-toolbox`, `arch-toolbox`, `debian-toolbox`, `opensuse/distrobox`).
2. **Slow start and slow stop.** First-start shell provisioning takes far longer than necessary (requiring a 30-minute timeout in `crates/adapters/groves-engine/src/ops.rs`), and `distrobox-init`'s keepalive loop (`sleep 15`) ignores `SIGTERM` and does not reap zombies—so every `groves stop` hits Podman's 10-second `SIGKILL` timeout.
3. **Fragile upstream contract.** `distrobox-init`'s CLI arguments and log markers (`container_setup_done`) are internal to Distrobox, not a versioned interface.

Taking the key lesson from **Toolbx (`toolbox init-container`)** rather than Distrobox 2.0's embedded shell scripts: a **statically linked compiled binary** (`*-unknown-linux-musl` in Rust using direct Linux syscalls via `rustix`) bind-mounted read-only as `/usr/bin/entrypoint` runs inside *any* guest rootfs (Ubuntu, Fedora, Arch, Debian, openSUSE, Alpine) with zero glibc mismatch, zero dependency on `findmnt`/`useradd`/`chpasswd`, sub-second setup, structured progress, and real PID 1 signal handling.

Outside this RFC: running systemd/OpenRC (`--init 1`) inside a grove, rootful groves, and rewriting Distrobox's arbitrary-distro package bootstrapper (arbitrary "Use another image…" containers keep falling back to `distrobox-init` unless they meet curated prerequisites).

## Observable behaviour

- **Sub-second curated grove creation.** Once the curated image is pulled, first start finishes in seconds rather than minutes, reporting structured progress phases on the card and CLI.
- **Instant stop.** Stopping a curated grove exits cleanly on `SIGTERM` in well under a second instead of stalling for Podman's 10-second kill timeout.
- **No surprise network downloads.** Creating or starting a curated grove never fetches binaries from GitHub (`host-spawn`) during container init; offline creation from a cached image works completely offline.
- **Identical user experience inside the grove.** Same user/UID/GID, passwordless `sudo`, own home `~/Groves/<name>` with shared `~/Projects`, host Wayland/PipeWire/D-Bus sockets, host themes/icons/fonts, Alder prompt (`zz-alder-prompt.sh`), and working `groves update` (package upgrades never fail with `EBUSY` on bind-mounted `/etc/localtime` or `/var/log/journal`).
- **Seamless coexistence.** Existing groves built with `distrobox-init` continue running untouched until reset (resetting a curated grove upgrades it to `groves-init`). Adopted Distrobox boxes remain untouched. Arbitrary non-curated images continue using the bundled `distrobox-init` fallback.

## Claims and acceptance tests

Decision and pure formatting logic (passwd/group/shadow entry synthesis, `/proc/self/mountinfo` flag decoding, package-manager exclusion generation) lives in a `core` crate (`groves-init-core` or a module in `groves-core`) so it can be property-tested without root or containers; syscall execution lives in the static musl `groves-init` edge binary.

| Claim | Statement | How |
| --- | --- | --- |
| GI1 `user_records_valid` | Updating `/etc/passwd`, `/etc/group`, `/etc/shadow`, and `/etc/gshadow` preserves all unrelated entries, creates no duplicate UID/username collisions, writes valid colon-delimited records, and replaces each file atomically. | Property-tested over arbitrary valid/malformed existing files |
| GI2 `mount_flags_preserved` | Parsing `/proc/self/mountinfo` and computing bind-mount flags preserves every kernel-locked mount flag (`MS_NOSUID`, `MS_NODEV`, `MS_NOEXEC`, `MS_RDONLY`) so rootless `MS_REMOUNT` never fails with `EPERM`. | Property-tested + tested on real rootless Podman |
| GI3 `clean_sigterm_exit` | Sending `SIGTERM` to PID 1 (`groves-init`) exits cleanly with status 0 within 1 second (no 10-second Podman `SIGKILL` timeout) and reaps orphaned child processes while running. | Integration test on real rootless Podman |
| GI4 `offline_init_no_network` | Curated grove first-start makes zero outbound network connections (no GitHub download of `host-spawn` or package-manager fetches). | Tested with `--network none` or isolated namespace on a pre-pulled curated image |
| GI5 `update_mounts_safe` | Running `groves update` (including packages touching `/etc/localtime` or `/var/log/journal`) inside Ubuntu, Fedora, Arch, and Debian curated groves succeeds without `EBUSY` mount errors. | E2E test on real rootless Podman across curated distros |
| GI6 `restart_idempotent` | Starting, stopping, and restarting a `groves-init` grove leaves `/etc/passwd`, `/etc/sudoers.d/groves`, `/etc/skel` files in `~/Groves/<name>`, and user-modified files intact without duplicating lines or overwriting user edits. | Tested on real rootless Podman |

Acceptance tests on an installed Alder image:
1. Create an Ubuntu, Fedora, Arch, and Debian grove from pre-pulled curated images; measure first-start readiness (target: < 3 seconds per grove).
2. Enter each grove via Alder Terminal: verify user/UID/GID, passwordless `sudo`, `~/Projects` shared mount, `WAYLAND_DISPLAY` / `XDG_RUNTIME_DIR` access, Alder shell prompt, and clean package install + `groves update`.
3. Stop each grove from the card and CLI: verify stop completes in < 1 second without hitting Podman's kill timeout.
4. Adopt a box created by `distrobox create` alongside `groves-init` groves: verify both appear, stream events/stats, start, stop, and enter without interference.
5. Reset an existing `distrobox-init` curated grove: verify it transitions to `groves-init` while keeping `~/Groves/<name>` and `~/Projects` intact.

## Design and boundaries

### Crate layout & build

- **`crates/adapters/groves-init`** (edge, ring 2, standalone static binary):
  - Compiled for `x86_64-unknown-linux-musl` (and `aarch64-unknown-linux-musl` when supported) with `target-feature=+crt-static`, producing a single zero-dependency ELF binary (~1–2 MB stripped).
  - Uses `rustix` for Linux syscalls (`mount`, `umount`, `sethostname`, `chown`, `chmod`, `waitpid`, `inotify`). No libc dynamic linking, no shell invocation during core setup.
  - Installed in `/usr/libexec/alder/groves-init` on the Alder image (and copied by `groves-engine` to a versioned path `$XDG_DATA_HOME/groves/init/<version>/groves-init`—mirroring `scripts.rs`—so OS updates never break bind-mount paths of existing containers).
- **`crates/core/groves-core/src/spec.rs`** (core, ring 1):
  - Adds an `InitKind` (`GrovesInit { version, binary_path }` vs `DistroboxScripts { version, scripts_dir }`) selected from the definition/image.
  - For `GrovesInit`, mounts only `<init_dir>/groves-init -> /usr/bin/entrypoint` (`ro`) (and optionally the small host-exec helper if question 2 selects it)—no `distrobox-init`, `distrobox-export`, or `distrobox-host-exec`.
  - Sets labels: keeps `manager=distrobox` (see coexistence below), `dev.alderlinux.groves.id = <GroveId>`, `dev.alderlinux.groves.format = "1"`, and sets `dev.alderlinux.groves.init = "<version>"` (instead of `dev.alderlinux.groves.scripts`).

### What `groves-init` executes inside the container

1. **PTY & mount propagation (every start):**
   - Ensure `tty` group exists in `/etc/group`.
   - Mount `devpts` (`newinstance,noexec,nosuid,ptmxmode=0666,mode=0620,gid=<tty>`) at `/dev/pts`, bind `/dev/pts/ptmx` → `/dev/ptmx`, and make `/` `MS_SHARED | MS_REC`.
2. **Host mounts & runtime sockets (every start):**
   - Read `/proc/self/mountinfo` to collect locked mount flags.
   - Bind-mount RO (falling back to copy if mount fails): `/etc/localtime`, `/var/lib/systemd/coredump`, `/var/log/journal`.
   - Bind-mount RW (`rbind` + `rslave`, resolving host symlinks under `/run/host`): `/etc/host.conf`, `/etc/machine-id`, `/media`, `/mnt`, `/run/libvirt`, `/run/media`, `/run/netconfig`, `/run/systemd/{journal,resolve,seats,sessions,users}`, `/run/udev`, `/var/lib/libvirt`, `/var/mnt`, and ostree `/run/host/var/home/<user>` → `/home/<user>` when applicable.
   - Mount host desktop assets: `/run/host/usr/share/{themes,icons,fonts}` → `/usr/local/share/{themes,icons,fonts}`.
   - Walk `/run/host/run` (single filesystem, pruning `media`, `timeshift`, `user`, `bees`, `nscd`, `schroot`, `system_bus_socket`, `io.systemd.*`) and symlink discovered Unix sockets into `/run/...`.
3. **User, group, `sudo`, PAM & `/etc/skel` (first start, guarded by `/etc/.groves-user-ready`):**
   - Resolve target shell: use host `$SHELL` if present in the guest; otherwise fall back cleanly to `/bin/bash`, then `/bin/sh`.
   - Update `/etc/group`, `/etc/passwd`, `/etc/shadow`, `/etc/gshadow` directly in Rust (atomic write + rename, `0o400` on shadow files for rootless `fuse-overlayfs` compatibility, adding user to `sudo`/`wheel`/`root` as present).
   - Write `/etc/sudoers.d/groves` (`<user> ALL=(root) NOPASSWD:ALL`, mode `0o440`) and `/etc/doas.conf` if `doas` is installed.
   - Ensure `/etc/pam.d/su` has `-session optional pam_systemd.so`, and link Kerberos KCM config if `/run/host/var/kerberos` exists.
   - If `own_home` is enabled, copy missing files from `/etc/skel` into the grove home and `chown` to `uid:gid`.
4. **Profile & package-manager exclusions (first start):**
   - Create `/run/.toolboxenv` and `/etc/profile.d/groves.sh` (setting `USER`, `UID`, `EUID`, `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, and preserving Alder's `zz-alder-prompt.sh` hook).
   - Write minimal mount-exclusion rules when the corresponding package manager directory exists:
     - `/etc/dpkg/dpkg.cfg.d/99-groves-exclusions` (exclude `/etc/localtime`, `/var/log/journal`)
     - `/etc/pacman.d/hooks/99-groves-pre.hook` / `post.hook` (or `NoExtract` drop-in)
     - `/etc/rpm/macros.groves` (`%_netsharedpath`)
5. **Readiness & PID 1 event loop:**
   - Emit structured progress lines (`groves-init: phase=<name>`) followed by `container_setup_done` (keeping `ops.rs::wait_ready` compatible across both init flavors).
   - Register signal handlers (`SIGTERM`, `SIGINT`, `SIGCHLD`).
   - Run an event loop (`poll`/`inotify` with 15s fallback) that:
     - Reaps any exited children (`waitpid(-1, WNOHANG)`).
     - Syncs `/etc/hostname` (+ `sethostname`), `/etc/hosts`, `/etc/localtime`, and `/etc/resolv.conf` when `/run/host/...` changes.
     - Exits cleanly with code 0 immediately on `SIGTERM`/`SIGINT`.

### Coexistence with Distrobox adoption & existing containers

- **Keep `manager=distrobox` on `groves-init` containers.** Podman's `filters={"label":[...]}` is conjunction (AND), not disjunction (OR). Keeping `manager=distrobox` means `groves-podman`'s `list_containers`, `watch_events`, `watch_stats`, and `ops.rs::remove` continue catching both `groves-init` containers and adopted Distrobox boxes in a single query—and `distrobox enter` remains interoperable if anyone ever uses it.
- **Distinguish init flavor via labels:** `dev.alderlinux.groves.init` vs `dev.alderlinux.groves.scripts`. `ops.rs::start` and `groves-host` only call `prepare_scripts()` when a container uses `distrobox-init`.
- **Fallback for arbitrary images:** "Use another image…" (and bare base images without `sudo`/shell if not switched) continues using the pinned `distrobox-init` scripts behind `Engine`.

## Compatibility and reversibility

- **Existing groves:** Untouched. Containers created before this change keep mounting `$XDG_DATA_HOME/groves/distrobox/1.8.2.6/` until the user resets them.
- **OS rollback (`bootc rollback`):** Because `groves-init` is copied to a versioned path under `$XDG_DATA_HOME/groves/init/<version>/`, rolling back `/usr` never breaks an already-created container's bind mount.
- **Reversibility:** `InitKind` sits cleanly behind `groves-core::spec::container_spec`. Reverting curated images back to `DistroboxScripts` is a single flag flip.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Keep `distrobox-init` for everything (and track Distrobox 2.0)** | Rejected for curated images. Distrobox 2.0 still embeds the same POSIX shell scripts for container init, still downloads `host-spawn` from GitHub, still takes 10s on `SIGTERM`, and keeps ~1,200 lines of unused package bootstrapping on curated Toolbx images. |
| **Rewrite full arbitrary-distro package bootstrapping in Rust** | Rejected. High maintenance for zero value; keep `distrobox-init` as the fallback for arbitrary base images. |
| **Use `toolbox` binary directly inside containers** | Rejected. Adds Go toolchain / Toolbx CLI coupling and Toolbx's assumptions (shared host home, Fedora-centric image conventions) conflict with Groves' isolated homes and multi-distro curated list. |
| **Static musl Rust `groves-init` for curated images + `distrobox-init` fallback (this RFC)** | **Proposed.** Fast, offline-safe, clean PID 1, zero glibc coupling, and full coexistence with Distrobox adoption. |

## Evidence and rollout

Checked (read in tree on 2026-12-27):
- `docs/rfcs/2026-12-10-groves-engine.md`, `crates/core/groves-core/src/spec.rs`, `crates/core/groves-core/src/curated.rs`, `crates/adapters/groves-engine/src/{scripts,ops,export}.rs`, `apps/groves/data/distrobox/1.8.2.6/{distrobox-init,distrobox-export,distrobox-host-exec}`.
- Checked externally (2026-12-27): Distrobox 2.0 Go rewrite architecture (host CLI rewritten in Go; `distrobox-init`/`export`/`host-exec` retained as embedded POSIX shell scripts) and Toolbx `init-container` static-binary pattern.
- Not yet run: compiling a static musl Rust `groves-init` in `image/Containerfile` and exercising it across all 6 curated images on rootless Podman.

Rollout steps:
1. Build pure `groves-init` parsing/synthesis modules (`passwd`/`group`/`shadow`, `mountinfo`, package exclusions) with property tests (GI1–GI2).
2. Build static musl `groves-init` binary and wire its musl target build in `image/Containerfile` and CI.
3. Add `InitKind` to `groves-core::spec` and versioned install to `groves-engine`; keep behind a feature/env flag for initial testing.
4. Run real Podman E2E suite (GI3–GI6) across Ubuntu, Fedora, Arch, Debian, openSUSE (and decided Alpine path).
5. Enable `groves-init` as the default for curated images; keep `distrobox-init` for arbitrary images and existing boxes.

## Unresolved questions

1. **Owner:** `alpine:3.21` in `crates/core/groves-core/src/curated.rs` is the only curated image that is a bare base image (no `bash`, `sudo`/`doas`, or `tzdata`) rather than a pre-baked Toolbx/Distrobox image. Should Alpine switch to a pre-baked Alpine toolbox/distrobox image, stay on the `distrobox-init` fallback, or have `groves-init` keep `doas`/BusyBox `ash` working out of the box?
2. **Owner:** Inside curated groves, should `xdg-open` and host-command execution be provided by a tiny bundled Rust helper talking to `org.freedesktop.Flatpak.Development.HostCommand` over the already-mounted host session D-Bus socket (replacing `distrobox-host-exec` + GitHub `host-spawn`), or omitted until a concrete workflow needs it?
3. Should `groves-init` also be built and bundled for `aarch64-unknown-linux-musl` from day one, or `x86_64-unknown-linux-musl` first matching the current ISO target?

## Decision log

- 2026-12-27: Owner approved removing the `distrobox-init` runtime dependency for curated groves and incorporating learnings from Distrobox 2.0 and Toolbx. Drafted for owner review and acceptance.
- 2026-12-28: **Accepted by owner.** Start with `x86_64-unknown-linux-musl` matching the current ISO target; keep Alpine on `distrobox-init` fallback (or BusyBox/doas support) until a pre-baked Alpine image is chosen, and ship host-exec helper via `org.freedesktop.Flatpak.Development.HostCommand` when needed.
