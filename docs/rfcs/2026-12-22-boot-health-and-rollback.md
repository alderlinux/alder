---
rfc: "2026-12-22-boot-health-and-rollback"
title: "Boot health: an update that cannot reach the desk goes back by itself"
status: draft
implementation: in-progress
authors: [Alder-RFC]
created: 2026-12-22
updated: 2026-12-29
issue: https://github.com/alderlinux/alder/issues/1369
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: may the machine restart itself once, to go back, when a new image cannot start the desk twice? (question 1)"
  - "greenboot on Alder's installed layout is not verified (Evidence)"
---

# RFC: Boot health: an update that cannot reach the desk goes back by itself

## Summary and motivation

This amends the [update model](2026-12-10-base-image-and-updates.md). That RFC says that after the first boot into a new image "a health check (the session reached the desk and stayed up) marks it known-good; an image that fails to reach the greeter falls back through the bootloader's retained entry", and lists the check as an unresolved question. Nothing implements either half.

It matters now. Since [#1312](https://github.com/alderlinux/alder/issues/1312) an installed machine stages the newest `:testing` image by itself, and `:testing` moves on every merge that passes the drill. The drill boots a development VM; it does not sign in on the owner's hardware. The likeliest bad image is one that boots and shows the greeter but whose shell does not start, and the only way back today is `sudo bootc rollback`, typed into a desk that works. bootc itself has no automatic rollback: `bootc rollback` only reorders the two deployments.

There is a second hole. The staging stopgap stages whenever a newer image exists, whether or not the running one has ever been seen to work. bootc keeps the booted deployment and one rollback. Boot a bad B, let the timer stage C, restart: A, the last image known to work, is gone.

The decision: what counts as a healthy boot, who may roll back without being asked, and what the user is told. It is costly to reverse because it changes what an installed machine does at boot without anyone watching.

Outside this RFC: the channel a machine follows and promotion to `:stable` ([releases](2026-12-10-releases-and-signing.md), [#157](https://github.com/alderlinux/alder/issues/157)); the Settings page ([#1365](https://github.com/alderlinux/alder/issues/1365)).

## Observable behaviour

A newly booted image is **on trial** until it is **confirmed**.

**Confirmed.** A user signs in, Alder's session reaches the desk (`alder-workspace.target` is active with the taskbar, the launcher, quick settings and the notification service running) and stays up for 60 seconds. The user sees nothing. From then on this image is the one to go back to.

**While on trial** nothing newer is staged. The image that was running before stays on disk as the rollback.

**The machine cannot reach the greeter** (the kernel, the initrd, the unlock or the login manager fails). After two failed starts in a row the bootloader starts the previous image by itself. Nobody has to find a key.

**The greeter appears but the desk does not come up.** The user restarts, as people do. If two sign-ins on the trial image end without the session being confirmed, the next start goes back to the previous image before the greeter is shown: one extra restart, done by the machine.

**Afterwards**, on the first healthy sign-in: one notification. "The update to 26.12.4 did not start properly. This computer went back to 26.12.3. Nothing in your home folder changed." Its action opens System Updates. That image is not staged again; the next different image is.

**What the user can always do.** Choose the previous system in the boot menu ([#1352](https://github.com/alderlinux/alder/issues/1352)), or Roll back in Settings ([#1366](https://github.com/alderlinux/alder/issues/1366)). A rollback the user asked for is never undone by the machine.

**What is never done.** A confirmed image is never left automatically. Home, `/var`, Flatpak apps and groves are not touched by any of this. A sign-in that fails for a reason of the user's own (a broken file in `~/.config`) can cost one update: the machine goes back, the older image fails the same way, and it stays there, because that image was confirmed once and is never left automatically.

## Claims and acceptance tests

The decisions are in `alder_update_kernel::step` ([#153](https://github.com/alderlinux/alder/issues/153), [#1503](https://github.com/alderlinux/alder/issues/1503)), which has the health states `Health::OnTrial(d, failed_sign_ins)` and `Health::Confirmed(d)` and the events `Booted(d)`, `SignInEnded(d, confirmed: bool)` and `SessionConfirmed(d)`. These join U1 to U10 in [verification.md](../verification.md) (taking free claim numbers **U11** and **U12** since U7–U10 are already assigned).

| Claim | Statement | How |
| --- | --- | --- |
| U2, sharpened | The machine emits `Stage` only when the booted deployment is `Confirmed`. So the rollback slot always holds a confirmed deployment while one exists. | Property-tested (`u2_known_good_retained`, `u2_the_property_catches_staging_while_on_trial`); Lean 4 proof planned with [#187](https://github.com/alderlinux/alder/issues/187) |
| U11 `trial_ends` | From `OnTrial(d, _)`, every sequence of events reaches `Confirmed(d)` or emits `RollBack` after at most two `SignInEnded(d, false)`. No image stays on trial for ever. | Property-tested (`u11_trial_ends`), with a mutant that never counts (`u11_the_property_catches_a_machine_that_never_counts_failed_sign_ins`) |
| U12 `confirmed_is_kept` | No reachable state emits an automatic `RollBack` away from a `Confirmed` deployment, and none undoes a rollback the user asked for. | Property-tested (`u12_confirmed_is_kept`, `u12_the_property_catches_auto_rollback_from_confirmed`); a candidate for proof with U2 |
| U4, widened | A digest rolled back from automatically is not offered again, exactly as one the user rolled back from. | Property-tested (`u4_rollback_not_reoffered`, `u4_auto_rollback_is_not_reoffered`) |
| U5, widened | Each automatic rollback raises at most one notification, on the first confirmed session after it. | Property-tested (`u5_one_notification`, `u5_the_property_catches_duplicate_rollback_notification`) |

Assumed, not proved: that the bootloader counts failed starts and falls back as configured; that bootc swaps the deployments when asked; that systemd reports the session's units truthfully.

Acceptance tests, each a drill step in a disposable UEFI VM, from A (confirmed) with B published:

1. **A healthy B.** B is staged and booted; before sign-in `bootc status` shows A as the rollback and nothing staged; 60 seconds after sign-in B is confirmed; publish C and it is staged.
2. **B's shell is broken** (the taskbar exits at start). Sign in twice, restarting between. The third start is A, without touching a key. One notification after sign-in. B is not staged again; C is.
3. **B cannot reach the greeter** (its login manager is masked). After two starts the machine is on A.
4. **B is on trial and C is published.** C is not staged until B is confirmed.
5. **The user rolls back from a healthy B.** The machine stays on A and never goes forward to B by itself.
6. **The session is broken by the user's own file.** After the automatic rollback the machine stays on A and does not loop.

## Design and boundaries

Two layers, because the bootloader can see only the first kind of failure.

**Reaching the greeter: borrowed.** Fedora's `greenboot` runs health checks after boot, and when required checks keep failing it has the bootloader fall back to the previous deployment, using GRUB's `boot_counter` and `boot_success` variables. Alder ships one required check: the system reached `graphical.target` and the login manager is active. (greenboot's README names `/etc/greenboot/check/required.d`; whether it also reads a directory under `/usr`, where an image's defaults belong, is part of the check below.) Two attempts (`GREENBOOT_MAX_BOOT_ATTEMPTS=2`). Alder writes no boot-counting code.

**Reaching the desk: Alder's.** The update service ([#154](https://github.com/alderlinux/alder/issues/154)) owns the trial record under `/var/lib/alder/update/` (which digest is on trial, how many sign-ins ended unconfirmed), written atomically.

- A user unit, part of `alder-workspace.target`, waits 60 seconds, checks the session's units and tells the service "confirmed" over the system bus. It carries no decision.
- logind's session-removed signal on a trial image without a confirmation is `SignInEnded(d, false)`.
- An early system unit, ordered before the login manager, feeds `Booted(d)` to the machine. If the machine answers `RollBack`, the unit runs `bootc rollback` and restarts, and records why for the notification.

The machine decides; the units carry events and run commands (`crates`: the kernel function, `alder-update-core` for the record and the ports, `alder-update` for the units). Until `alder-update` exists, one rule is added to the stopgap script and nothing else: do not stage while the trial record names the booted digest.

In the image: Alder's units under `/usr`; the check script and greenboot's configuration under `/usr` if greenboot reads them there, otherwise shipped as `/etc` defaults; the record in `/var`.

## Compatibility and reversibility

A machine installed before this has no trial record: its booted image is taken as confirmed, so nothing rolls back on the update that brings this in. A rollback to an image older than this leaves a record that nothing reads.

Undoing the decision is an image change (remove the units and the check). What cannot be undone is an automatic rollback that already happened, which is why it is limited to an image that never once reached the desk, and why it is announced.

## Alternatives

- **Leave it manual** (the boot menu and `bootc rollback`). Honest, and already what the website says. It asks the user to know a key at the moment the screen is black, and it leaves the second hole (staging over an unconfirmed image) open.
- **Bootloader counting only.** Catches an image that does not boot. Misses the failure Alder is most likely to ship: a shell that does not start.
- **Session check only.** Catches the shell, not the kernel or the initrd, and needs the machine to reach a system unit.
- **Roll back on the first failed sign-in.** Faster, and one typo in a user's file costs an update every time. Two is the smallest number that separates "it failed" from "it keeps failing".
- **Never restart by itself; show a rescue screen instead.** Needs a surface that works when the shell does not, drawn and built. Worth revisiting once the login screen is Alder's ([#121](https://github.com/alderlinux/alder/issues/121)): the greeter could say "the last update did not start; go back?".
- **Follow a promoted `:stable` instead of `:testing`.** It reduces how often a bad image arrives and does nothing once one has. Both are wanted; this RFC is the second.

## Evidence and rollout

Checked: `bootc rollback` reorders the deployments, discards a staged one, and bootc documents no health check or automatic rollback (bootc's manual page for `bootc-rollback`, fetched and read 22 December 2026). greenboot-rs describes itself as for bootc systems, with `required.d` and `wanted.d` checks, `GREENBOOT_MAX_BOOT_ATTEMPTS`, the GRUB variables `boot_counter` and `boot_success`, and a rollback to the previous deployment (its README, fetched and read the same day). The stopgap's rules were read in `image/rootfs/usr/libexec/alder-update-stage`: it skips when a rollback is queued and when the newest image is the one rolled back from; it has no notion of a confirmed image.

**Not verified:** that a greenboot package for bootc is in Fedora 45's repositories; that it works on Alder's installed layout (GRUB, a separate ext4 `/boot`, LUKS) and with the composefs root. What the boot menu shows was not known when this was drafted; step 1 has since shown it (below). The check: acceptance test 3 in a VM, before anything is enabled in the image. If greenboot does not fit, the fallback is the first alternative for that layer, with the session layer unchanged.

Steps, each safe alone:

1. The manual way back, seen and written down ([#1352](https://github.com/alderlinux/alder/issues/1352)). No RFC needed.
2. The machine with U2 sharpened, U7 and U8 as property tests ([#153](https://github.com/alderlinux/alder/issues/153)). No behaviour changes.
3. After acceptance: the trial record and the "do not stage while on trial" rule (closes the second hole).
4. The session confirmation and the two-sign-in rollback, with acceptance tests 1, 2, 5 and 6 in the drill.
5. greenboot, after acceptance test 3 passes in a VM.

**As built, 29 December 2026.** This draft is not accepted; what follows is what `main` holds of the two steps that needed no decision.

- Step 1 is on `main` ([#1352](https://github.com/alderlinux/alder/issues/1352)): the boot menu waits five seconds and lists the previous system with its build's day and name, and the drill picks that line by hand from an image whose session cannot start ([image notes](../../image/README.md#getting-back-the-previous-system)). Seen in a VM; it is in the second public ISO.
- Step 2 is complete ([#153](https://github.com/alderlinux/alder/issues/153), [#1362](https://github.com/alderlinux/alder/issues/1362), [#1503](https://github.com/alderlinux/alder/issues/1503)). `alder_update_kernel::step` tracks `Health::OnTrial(d, failed_sign_ins)` and `Health::Confirmed(d)` and handles `Booted(d)`, `SignInEnded(d, confirmed)` and `SessionConfirmed(d)` behind the existing version-1 record format (pre-trial records read as `Confirmed`). U2 is sharpened, U4 and U5 are widened to cover automatic rollbacks, and `trial_ends` (**U11**) and `confirmed_is_kept` (**U12**) are property-tested with mutants in `alder-update-kernel` and exercised over fakes in `alder-update-core`. No systemd unit or boot-time behaviour is enabled yet.
- Steps 3 to 5 are not started and wait for the decision.
- A related fault is outside this RFC: on a very slow disk the first start of a fresh install can freeze before any health check could run ([#1496](https://github.com/alderlinux/alder/issues/1496)). The bootloader's counting (step 5) would not see it as a failed update, since there is no previous image to go back to.

## Unresolved questions

1. **Owner:** may the machine restart itself once, to go back, after a new image failed to start the desk twice? The alternative is to wait at the greeter on the bad image until the user picks the old one.
2. **Owner:** does the owner's machine keep following `:testing` (every green merge) once this exists, or wait for `:stable` ([#157](https://github.com/alderlinux/alder/issues/157))? Proposed: `:testing`, because the owner is the tester and this is the net.
3. Is "the session's units are active for 60 seconds" enough, or must the check also see a frame on screen? Proposed: enough for now; a compositor that runs and draws nothing is rarer than a shell that exits.
4. Should a sign-in into the Plasma session (still offered at the greeter) count as confirming? Proposed: no; only Alder's session confirms an Alder image.

## Decision log

2026-12-09: Owner adopted the update model's plan (a Fedora bootc image, the previous image kept, going back is one click).

2026-12-22: This text drafted in a grooming pass, after background staging landed ([#1312](https://github.com/alderlinux/alder/issues/1312)). Not accepted. Steps 1 and 2 proceed; nothing that changes what a machine does at boot is built before the owner decides.

2026-12-23: As-built notes added after step 1 and the first half of step 2 landed; the implementation field now reads in-progress for those two steps only. Still a draft, still not accepted.

2026-12-29: Step 2 completed (#1503): `OnTrial`/`Confirmed` states, `Booted`/`SignInEnded`/`SessionConfirmed` events, sharpened U2, widened U4/U5, and property-tested U11 (`trial_ends`) and U12 (`confirmed_is_kept`) with mutants landed in `alder-update-kernel` and `alder-update-core`. Still a draft; steps 3 to 5 wait for owner decision.
