# Second ISO gate: the candidate walk

**22 and 23 December 2026, private KVM VMs.** Receipt for [#1354](https://github.com/alderlinux/alder/issues/1354). Synthetic credentials and data, throwaway disks, no real hardware. Secure Boot not qualified (#1147). This is an observation, not an approval. The walk itself published nothing.

## The candidate

| | |
|---|---|
| ISO | `alder-testing-0ffdf5a601c6-x86_64.iso` |
| SHA-256 | `a3a8d234bdb1326dc89198424817ed2e8768811a6be0f4b00a5b17946cede86c` |
| Built by | `iso.yml` run 51220858928 |
| Payload | `ghcr.io/alderlinux/alder@sha256:78952e47b36491547320df217f18d06601234d9422ee8ba097181cb06d1c62b3`, commit `0ffdf5a601c6` |
| First public ISO, for updates | `alder-testing-04ba7cc9f4b4-x86_64.iso` ([rc1](rc1-gate.md)) |

An installed system reports `sha256:fe53ef3f...`, the image manifest under that payload digest; its config and layer count are the same.

## Results on the candidate

### Artifacts and media

The ISO's SHA-256 matches and `sha256sum -c` is OK. `cosign verify-blob` of `SHA256SUMS` and `manifest.json` with the `iso.yml` identity is Verified OK, the `publish.yml` identity is rejected, and the manifest names the payload, commit and run above. The payload verifies keyless and with `alder-release.pub` (legacy signature format), and its SLSA and SPDX attestations verify. The ISO file has no GitHub attestation of its own, only the cosign bundles. Volume label `Alder-26.12`; the boot menu has one entry, "Install Alder", on the USB-style disk and on the CD. Both reached the installer; the install was made from the USB-style one.

### Install, first sign-in, network

- Offline, encrypted. The stick is not offered as a destination and the review named only the target. The second disk was byte-identical afterwards (SHA-256 of the whole image). The warm restart reached the menu.
- On a copy of that disk: passphrase, then a greeter that preselects Alder, then Welcome with the default apps waiting for the network. After the network was connected all of them installed, with no restart. No core dumps. SELinux enforcing, firewall zone `public`, root locked, both update timers, image signature policy in force.
- Wi-Fi (simulated radios): a WPA2 network joined from System Settings, stored system-wide, reconnected after a restart.
- A lock and one unlock with the password.

### Updates

- **From the first public ISO** (`sudo bootc upgrade`, to this payload): test files unchanged, the Wi-Fi profile and its password still stored, a saved secret readable after one "Default keyring" unlock, 18 Flatpaks, SELinux enforcing, the old image kept as the rollback entry.
- **Onwards to a newer signed build** (the same system, `bootc upgrade` to `:testing`, then restart): `sha256:da0198ac...`, commit `dd868fea`, which contains #1465 (`fce60ecd`; `:testing` had moved past that build when the row ran). The NVIDIA packages and six kernel modules are still there (driver 620.85.02, kernel 7.3.10-300.fc45; no GPU to load them on). Test files, the Wi-Fi profile, the saved secret and 18 Flatpaks intact, SELinux enforcing.
- **Rollback** to the candidate payload: test files, Wi-Fi profile and secret intact, enforcing, firewall and both timers active.
- **Unsigned image** (`:sha-1e343059...`): refused with "A signature was required, but no signature exists".

### Desktop and apps

- Notifications (#1452): more than 50 clicks on toast buttons and X over several stacks of six, and five rounds of closing a toast under the pointer. `alder-notifyd` kept its PID, no core dump, one action per click.
- Editor from Files (#1480): repeated opens kept one process and one tab per file. An already running Editor is not raised (#1499).
- Keys after a slow sign-in (#1470): the guest at 15% CPU and 25 IOPS while the session started. Registration timed out, was retried, and Super, F12, Print and Alt+Print all worked. Print was pressed by the VM; Alt+Print needs a keyboard with real key timing and was pressed on a virtual `uinput` keyboard. The wallpaper stayed blank after that sign-in (#1498).
- Groves: one Ubuntu grove created from the app, Open terminal landed in it.
- Print saved the screen. Terminal: tabs, a grove tab and the F12 drop-down opened.

## The slow first boot row: FAILED, released by the owner's decision

The slow-setup row was run as ten real first boots of the candidate's installed disk (serial logging added, SELinux enforcing): a 15% CPU quota shared by four vCPUs after the switch to the installed system, 25 IOPS, on a host at load 35 to 80 from other work. **Boot 8 failed**: PID 1 stopped with `Failed to start up manager.` and `Freezing execution.` The other nine reached the local filesystems with `/boot` mounted. The CPU the VM really got was not recorded in that run; on a host that loaded it was less than 15%.

**Cause, inferred from source and timing, not captured in a log.** systemd runs all generators under one time limit, 45 seconds in Fedora's build, and going over it is fatal to PID 1 (#1496). Generators started about 80 seconds into the boot and the freeze was logged by 130 seconds.

**Is it ours?** #1479 added a generator. It costs 15 to 17 ms of CPU of about 130 to 140 ms for all 25 (#1495). At a 5% quota (3.2 to 5.0% real), with eight boots per side fixed beforehand and alternating, the candidate froze 2 of 8 times and the same disk with our generator masked froze 4 of 8 times. The freeze is systemd's own limit on a starved machine. At a real 6 to 14% with two or four vCPUs the generator phase took 10 to 21 seconds and nothing froze.

**The row again, at a real 15%: failed too.** The quota was raised as needed to hold the measured CPU near 15%. The row was stopped after six boots, when the owner decided to release. Boots 1, 2, 4, 5 and 6 reached the local filesystems (measured CPU 13 to 16%). **Boot 3 froze** the same way. It had 21 to 90% of a CPU on offer, waited 0 s for it and used 5.8%: it was waiting on the disk (25 IOPS, 12 MB/s). So a very slow disk alone can reach the 45 seconds, and the 5% comparison above, which was limited by CPU, does not speak for that case.

| Boot | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| Result | ok | ok | **froze** | ok | ok | ok |
| CPU used | 15.3% | 13.4% | 5.8% | 14.6% | 15.5% | 13.1% |
| Waited for CPU | 28 s | 7 s | 0 s | 25 s | 21 s | 15 s |

**The row is not passed.** The candidate is released with it failed, by the owner's decision. Not measured: a disk like an old laptop's (about 80 IOPS), ours against masked with the disk as the limit, and whether switching off and on after a freeze gets a start. The plan and its rules are on #1496.

## Earlier: the rehearsal and the walk of f08347b6

These are not candidate results. The rehearsal ran on `testing-34d7bff64c3d`, then `f08347b66c17` was walked from its ISO (SHA-256 `4340daae5dc05d1939479953527a6d2ebf203a074e8e2754905d5e92f8cb25fd`). They found #1426, #1430, #1432, #1452, #1470, #1471, #1472, #1477 and #1479. Pictures from that walk: [destination list](second-iso/destination.png), [review](second-iso/review.png), [greeter](second-iso/greeter.png), [keyring prompt](second-iso/keyring-prompt.png), [first ISO's menu entry](second-iso/boot-menu-first-iso.png), [menu after update](second-iso/boot-menu-after-update.png), [Wi-Fi joined](second-iso/wifi-joined.png), [lock](second-iso/lock-ten.png), [grove](second-iso/grove.png), [USB stick](second-iso/files-usb.png), [app grid](second-iso/app-grid.png), [chooser eject](second-iso/chooser-eject.png).

## Open problems

None is judged to block on its own. The failed row above is released by the owner's decision.

| Issue | What |
|---|---|
| #1496 | Generators over 45 s freeze PID 1 on a very slow machine: the failed row |
| #1495 | Our generator can be cheaper |
| #1497 | A slow first boot has no compressed swap |
| #1498 | Blank wallpaper after a slow sign-in |
| #1499 | A running Editor is not raised from Files |
| #1430 | "Update ready" can show after the restart that applied it |
| #1470 | Alt+Print is not yet tried on a physical keyboard |
| #1471 | App grid hard to read without blur |
| #1472 | Dead keys type the bare letter (release notes) |
| #1477 | An app's file chooser offers to eject the system volume (refused as busy) |
| #1110 | `systemd-remount-fs` fails |

## Not run

Not run on this ISO (the rehearsal and f08347b6 walks passed most of them): repeated lock timings (one lock and unlock was done), power cuts, the boot menu's two entries after an update, an install from the CD, Files' USB eject, system volumes, bookmarks and large copy, Terminal paste and tab soak.

Not run at all: real hardware, a GPU, Secure Boot, NVMe, a physical keyboard. Input methods and a screen reader: neither is in the image. The portal hang of #1443. Power loss at the disk level.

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
- On a very slow disk or a heavily loaded VM, the first start can freeze with "Failed to start up manager" (#1496). Whether switching off and on again helps has not been tested.
- After a very slow sign-in the wallpaper can stay blank (#1498).
- "Update ready" can still show after the restart that applied it.
- Without graphics blur (for example in a VM), the app grid is hard to read over an open window.
- An app's Open or Save window lists system drives with an eject button. Leave them alone.
