# Second ISO gate: rehearsal and the f08347b6 walk (draft)

**22 December 2026 · private KVM VMs.** Receipt for [#1354](https://github.com/alderlinux/alder/issues/1354). Synthetic credentials and data, throwaway disks, no real hardware. Secure Boot not qualified (#1147). This is an observation, not an approval.

**This is not yet the candidate walk.** The ISO walked here does not contain the fix for [#1452](https://github.com/alderlinux/alder/issues/1452) (the notification service aborts when a toast goes away under the pointer), so it must not be published. The candidate is the first build that contains it. It could not be built when this was written: a package repository the image build needs was unreachable.

## The image walked

| | |
|---|---|
| ISO | `alder-testing-f08347b66c17-x86_64.iso`, 4,628,260,864 bytes |
| SHA-256 | `4340daae5dc05d1939479953527a6d2ebf203a074e8e2754905d5e92f8cb25fd` |
| Built by | `iso.yml` run 51115411995 |
| Payload | `ghcr.io/alderlinux/alder@sha256:d32fbcd55db4eeb9713797ae8182f41fc22f46483b8569815b34735054d8b6fc`, commit `f08347b66c17` |
| First public ISO, for updates | `alder-testing-04ba7cc9f4b4-x86_64.iso` ([rc1](rc1-gate.md)) |

An installed system reports the digest `sha256:bc06f078...`, the image manifest under that payload digest; `bootc upgrade --check` reports no change.

## Artifacts

`sha256sum -c` OK. `cosign verify-blob` of `SHA256SUMS` and `manifest.json` with the `iso.yml` identity: Verified OK; the `publish.yml` identity is rejected. The ISO's SPDX attestation verifies. The payload verifies keyless and with `alder-release.pub`, and its SLSA and SPDX attestations verify. `image/check-access.sh`: `ok: access defaults`.

## Results on f08347b6

### Install and first sign-in

- Two disks, no network, encryption ticked (it is off by default). The [destination list](second-iso/destination.png) shows both disks by WWN with nothing preselected; the [review](second-iso/review.png) names only the target.
- Cancelling at the review left the other disk byte-identical and the target empty. After installing, the other disk (ext4 `PRECIOUS`) was still byte-identical (SHA-256 of the whole image).
- The [greeter](second-iso/greeter.png) preselects the Alder session.
- Offline, Welcome shows the default apps as waiting for the network. After the network was connected, with no restart, they installed at the service's next retry (#1432).
- Firewall active (zone `public`), SELinux enforcing, root locked, both update timers active, image signature policy in force. One failed unit, `systemd-remount-fs` (#1110).

### Updates, rollback, boot menu

- **From the first public ISO** (installed, then `sudo bootc upgrade`): test files unchanged including a 0600 one; the saved Wi-Fi network reconnected without a prompt; a saved secret was still readable after [one "Unlock Keyring" prompt](second-iso/keyring-prompt.png); firewall and update timers active; SELinux enforcing. That system keeps its 1-second boot menu, and the old [menu entry](second-iso/boot-menu-first-iso.png) does not name its build. Choosing it reached the old desktop with home intact.
- **On the fresh encrypted install**, to another signed build (`26d62ff6`, which is older: no newer build existed): the [menu](second-iso/boot-menu-after-update.png) shows two entries with their commits, the passphrase prompt appeared, home was intact, Wi-Fi reconnected, and Welcome stayed closed as chosen.
- **Unsigned image** (`:sha-1e343059...`): refused with "A signature was required, but no signature exists".
- **Rollback** to f08347b6: home hashes unchanged, Wi-Fi reconnected, timers and firewall active.
- **Power cut during finalisation** (the VM process killed, so the host's cache survived; not a real power loss): cuts 0.3 to 3.55 seconds after finalisation started, all booted with home intact, into the old system before the bootloader swap and the new one after it.
- **Warm restarts**: ten with the serial console recorded, no hang at GRUB.

### Lock

[Ten locks](second-iso/lock-ten.png): the lock screen was up in under 0.4 seconds each time and one Enter unlocked. A wrong password is refused with a message. A lock a few minutes after first boot, offline, also needed one Enter. The session also locks by itself after five idle minutes. The 67-second start seen once during the fix was not seen.

### Apps

- Groves opened from the launcher stayed open for more than a minute; Files, Groves and Terminal started over D-Bus did too. An Ubuntu grove was created, [showed its update count](second-iso/grove.png), and Open terminal landed inside it.
- Files: a [USB stick](second-iso/files-usb.png) (emulated) appears and ejects; no eject or unmount for home, root, `/boot` or the EFI partition. A 200 MB copy finished, with a matching hash, after its window was closed (#975). Bookmarks: add with Ctrl+D, their menu, and they survive a restart. Cut and paste, drag and drop, and Trash restore, delete and empty passed in the rehearsal and were not repeated.
- Terminal: bracketed paste holds a pasted two-line command at the prompt. Twenty tabs for five minutes: resident memory 329, 333, then 329 MB, and closing the window left no shells.
- Wi-Fi: a protected network joined through Quick Settings (which opens System Settings) is stored system-wide and reconnected after two restarts with no prompt.
- Dark style from Quick Settings changes the shell and the colour scheme. Welcome's "Make it yours" opens System Settings at Colors.
- Welcome: turning it off holds after a restart; turning it on brings it back.
- A file chooser opened by an app is grouped under that app in the taskbar.
- Print saves the screen and says so.
- The Flatpak update service runs and succeeds.
- Desk, launcher, Quick Settings and Files were looked at by eye: no Adwaita glyph or missing-image mark seen. Not a pixel comparison with the mockups. `cargo xtask icons` passes in CI with an empty allow-list.

## Problems found

None of the open ones is judged to block on its own, apart from #1452.

| Issue | What | State |
|---|---|---|
| #1452 | Notification service aborts when a toast is removed under the pointer | **Blocks**, fix waiting for CI |
| #1426, #1432 | Lock screen ignored the first Enter; default apps never arrived after an offline install | Fixed, confirmed here |
| #1430 | "Update ready" still shown after the restart that applied it | Open |
| #1470 | Alt+Print saved nothing with keys injected into the VM; it works with human key timing. The flaw found behind it (keys can stay dead after a slow session start) is fixed in #1484 | Blocks the candidate |
| #1471 | App grid hard to read over a window when there is no blur ([picture](second-iso/app-grid.png)) | Open |
| #1472 | Dead keys type the bare letter in GTK apps | In the release notes, with a workaround |
| #1477 | An app's file chooser still offers to eject the system volume; it is [refused as busy](second-iso/chooser-eject.png) | Open |
| #1110 | `systemd-remount-fs` fails on an offline install | Open |

Seen and not filed: a restart with a grove running waits up to about 45 seconds for the container to stop; Files says "1 item could not be done." without the reason when the destination is not writable.

In the rehearsal one first boot under heavy host load dropped to emergency mode. It is a real fault (#1479), reproduced on the f08347b6 install and fixed in #1487; the candidate must carry the fix.

## Rehearsal (ISO `testing-34d7bff64c3d`)

Artifacts verified; update from the first public ISO, onwards to the next signed build, unsigned image refused and rollback, with home intact; two-disk install with the other disk byte-identical; Welcome opt-out across a cold boot, with a second account still seeing Welcome (on a later build). It found #1426, #1430 and #1432. These results are not candidate results.

## Not run

Real hardware, a GPU, Secure Boot, NVMe. Input methods and a screen reader: neither is in the image. A forward update from f08347b6 to a newer build (none existed). Notifications (#1452). The portal hang of #1443. Power loss at the disk level.

## Draft release notes

**Before you install**
- Back up first. "Use entire disk" erases home. To reinstall and keep home, use "Mount point assignment" and do not reformat `/home` ([steps](reinstall.md)).
- Disk encryption is not ticked by default.
- Secure Boot is not supported yet; NVIDIA and Broadcom `wl` drivers need it off.

**If you installed the first ISO**
- On a very slow computer or disk, a first boot could end in emergency mode. The second ISO fixes this. If you are installing from the first ISO on such a machine: at the boot menu press `e`, add `systemd.default_device_timeout_sec=300` to the end of the line that starts with `linux`, then press Ctrl+X. The menu waits only 1 second, so press a key at once.
- It does not update by itself. Run `sudo bootc upgrade` once, then restart.
- You may be asked once to unlock "Default keyring". Tick "Automatically unlock".
- Passwords kept only in KWallet are not read any more. A fresh first-ISO install made no KWallet by default.
- Your boot menu keeps its 1-second wait.

**Known not to work**
- No input method (so no Chinese, Japanese or Korean typing) and no screen reader.
- Dead keys type the bare letter (#1472). If your keyboard layout has dead keys, run `mkdir -p ~/.config/environment.d && echo GTK_IM_MODULE=simple > ~/.config/environment.d/90-dead-keys.conf`, then sign out and in. Remove the file before using an input method such as Fcitx or IBus.
- Files has no right-click menu on a file or folder yet.
- When the lock screen has gone dark, the first key only wakes it. Wake it, then type your password.
- If an app asks for a permission, answer the question: other requests wait until you do.
- "Update ready" can still show after the restart that applied it.
- Without graphics blur (for example in a VM), the app grid is hard to read over an open window.
- An app's Open or Save window lists system drives with an eject button. Leave them alone.
