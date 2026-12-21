# ISO 2 gate: use the installed desktop

**21 December 2026 (walk run late on 20 December) · private VM, not release media.** Receipt for [#1105](https://github.com/alderlinux/alder/issues/1105) under #998. Built from `4959d2a` (origin/main at the start; `ALDER_BUILD=private-4959d2a`). Everything was done in disposable guests with synthetic credentials. This is an observation of a private build, not release qualification. It says nothing about Secure Boot, signing, updates, rollback, real hardware, the network or redistribution.

Changes that landed on main during the run were not chased: the sshd default ([#1248](https://github.com/alderlinux/alder/issues/1248)) and the signature policy ([#74](https://github.com/alderlinux/alder/issues/74)).

## Build

Followed the [ISO 1 procedure](iso1-gate.md) in a disposable KVM Fedora Cloud 45 guest (image checksum signature verified against Fedora's key), from a `git archive` of `4959d2a`. Payload `localhost/alder:private-8198625` (the tag the checked-in kickstart expects): 93 layers, 8.3 GB, local manifest digest `4ec29773...`, image ID `4233c3ed...`. ISO: **4,617,908,224 bytes**, SHA-256 `9210b9da9795ba34ff624eaaa0516d266672e6f2b02225b9510c8eea5c14e76e`, identical in builder and host. Assembly ran with `--network=none`.

Deviations from the documented procedure:

- The documented archive path list omitted `image/notices` and other files the Containerfile now copies; the first payload build failed at stage 8/9. I added them to the guest tree and re-ran with the layer cache. Filed as [#1272](https://github.com/alderlinux/alder/issues/1272).
- The payload was therefore not rebuilt with `--no-cache` end to end.
- `tools/first-boot/embedded.py` rejects the real medium (the known [#1151](https://github.com/alderlinux/alder/issues/1151) defect), so I checked the embedded store by hand: one image, ID matches the builder's, 93 layers, additional store empty.
- The host lacks mtools and grub-mkimage, so the helper's bystander prepare and cancel rehearsal were **not run** for this gate (they were for ISO 1). The target was a 64 GiB virtio-SCSI disk (WWN ending 1234) with a blank 16 GiB "bystander" (WWN ending 9876) beside it. Its SHA-256 was unchanged after the install and after the whole walk.
- No NIC in any guest. The CI `iso.yml` workflow could not be used (private ghcr package, [#1241](https://github.com/alderlinux/alder/issues/1241)).

## Installer and first boot

Fresh encrypted offline install: whole disk, LUKS, local account, root disabled. Every installer screen read "Alder Linux 26.12 (development) installation" ([welcome](iso2/inst-1-welcome.png), [destination](iso2/inst-2-destination.png), [account](iso2/inst-3-account.png), [review](iso2/inst-4-review.png)): the [#1043](https://github.com/alderlinux/alder/issues/1043) title problem was not seen. The review named only the target: 629 MB EFI, 2.15 GB ext4 `/boot`, 65.9 GB encrypted Btrfs (`/`, `/home`). "Layers already present: 0, needed: 93 (8.3 GB)"; Successfully installed in about 18 minutes.

- The [success screen](iso2/inst-5-success.png) still has a QR code and a link to Fedora's discussion forum ([#1271](https://github.com/alderlinux/alder/issues/1270)). The language list on the first page showed tofu boxes for one entry.
- No Fedora logo anywhere from power-on to the desktop: firmware, text-mode LUKS prompt ([screenshot](iso2/boot-luks-prompt.png); the known dracut "systemd-cryptsetup ... not found" line is still there and unlock worked), greeter, the black frames and the desktop. The boot entry reads "Alder Linux 26.12 (development)". There is no splash at all, which is a gap against the mockups rather than a leak.
- The short name `al` appears in storage: the Btrfs label is `al_alder`. Harmless, but visible in `lsblk` and Files' device list.
- [Greeter](iso2/greeter.png) uses Plasma's default wallpaper and avatar; Alder is remembered after the first choice ([#1111](https://github.com/alderlinux/alder/issues/1111) known, [#1273](https://github.com/alderlinux/alder/issues/1273)). Fixed in #1273: [after](iso2/greeter-1273-after.png).

## Desktop and system state

![desktop](iso2/desktop.png)

- [#1226](https://github.com/alderlinux/alder/issues/1226): default taskbar pins are Files, Terminal, Editor, Settings.
- uid 1000 in `wheel`, `sudo` asks for a password, SELinux Enforcing, no extra account, hostname `alder`. `/etc/os-release` says Alder Linux with `LOGO=alder-logo`. `plasmashell` is not running. `systemd-remount-fs.service` failed ([#1110](https://github.com/alderlinux/alder/issues/1110)); no other failed system or user unit this time (`plasma-kscreen-osd` did not fail). sshd is active on 0.0.0.0:22 (#1248, in flight).
- Killing `alder-taskbar` and `alder-launcher` restarted both within 4 s (NRestarts 1). `kwin_wayland` unaffected.
- Journal at error level on first login: `pam_kwallet5` cannot create `~/.local/share/kwalletd` ([#1274](https://github.com/alderlinux/alder/issues/1274)).
- Reboot: a home file with known hashes and a folder of 3,000 files survived, Trash survived, SELinux Enforcing, `bootc status` shows the booted image `ghcr.io/alderlinux/alder:testing`. See [identity and storage](iso2/identity-storage.png).

## Groves ([#150](https://github.com/alderlinux/alder/issues/150)), offline

cgroup controllers delegated to `user@1000` (cpuset cpu io memory pids), `/etc/subuid` and `/etc/subgid` hold `tester:524288:65536`, `podman.socket` active, rootless Podman 6.2.1 on cgroup v2 ([prerequisites](iso2/groves-prereqs.png)). Groves launches. Creating an Ubuntu 26.04 grove fails gracefully with Podman's pull error and Try again / Dismiss ([screenshot](iso2/groves-offline-failure.png)). **A grove was never created or entered**: that needs the network and #1118 clearance. "Open in Terminal" ([#151](https://github.com/alderlinux/alder/issues/151)) was not exercised.

## Session

- Launcher opens with Super ([screenshot](iso2/launcher.png)). Alt+Tab switched windows.
- Quick Settings ([screenshot](iso2/quick-settings.png)) has a working power menu. **Lock** shows the Alder lock screen ([screenshot](iso2/lock-screen.png)); a wrong password is refused with "That password is not right"; the right one returned to the same windows. The gear opens KDE System Settings in Breeze ([#213](https://github.com/alderlinux/alder/issues/213)), not an Alder Settings.
- **Log out** returns to the [greeter](iso2/logout-greeter.png) with Alder preselected; signing in again works.
- **Welcome opt-out failed** ([#1143](https://github.com/alderlinux/alder/issues/1143)): switch off, Done, log out, sign in: [Welcome opened again with the switch on](iso2/welcome-after-logout.png). The cold-boot case was not separately recorded and there is nothing to re-enable manually. "Make it yours" opened nothing ([#1273](https://github.com/alderlinux/alder/issues/1273)).

## Terminal ([#377](https://github.com/alderlinux/alder/issues/377))

| Row | Result |
|---|---|
| 4 dead keys, IME, bracketed paste | not run |
| 5 copy and paste | **fail**: Ctrl+Shift+C reaches the program as Ctrl+C, Ctrl+Shift+V as Ctrl+V, no menu; selection by double-click works ([#1268](https://github.com/alderlinux/alder/issues/1268), [screenshot](iso2/terminal-copy-paste-unbound.png)) |
| 6 scrollback | pass (5,000 lines, Shift+PgUp) |
| 7 full-screen programs | pass for less, top, nano, vi (vim, tmux, htop are not in the image) |
| 8 rendering | pass: 16 colours, bold/underline/reverse, truecolor, CJK, emoji, combining marks, Hebrew RTL ([screenshot](iso2/terminal-render.png)); colour 7 is very light on the light background |
| 10 tab churn | about 13 tabs opened and closed, no crash; **no RSS/leak measurement taken** |
| 12 close with running work | pass: [confirmation](iso2/terminal-close-confirm.png) names the foreground work; **fail on focus**: focus stays on the Close button after Cancel ([#1269](https://github.com/alderlinux/alder/issues/1269)) |
| 14 sudo prompt | pass |
| 18 Ctrl+C on a 150 MB stream | pass, coarse (about 1.3 s including screenshot latency; not a latency budget measurement) |
| 19 screen reader | not run; keyboard-only use worked for the rows above |

## Editor ([#394](https://github.com/alderlinux/alder/issues/394))

Row 1: a text file opened from Files ([screenshot](iso2/editor-via-files.png)) and `xdg-open` opened files in tabs. Save works, and Files updated the size live. Row 12: Hebrew, Arabic, CJK, Korean, emoji sequences and combining marks render with correct direction ([screenshot](iso2/editor-intl.png)); typing was ASCII, so IBus composition was not tested. A Latin-1 file opens read-only with a clear banner ([screenshot](iso2/editor-latin1.png)). Row 15: opens in about 5 s or less by eye; no timing measurement.

## Files ([#410](https://github.com/alderlinux/alder/issues/410))

Opening a folder of 3,000 files and scrolling worked ([home](iso2/files-home.png)). New folder with inline rename, F2 rename with Undo and the taken-name check, delete to Trash with Undo, Shift+Delete with a permanent-delete confirmation (Cancel default), copy with a name conflict ([question and Keep both / Replace / Skip](iso2/files-conflict.png)), Trash with Restore (put back to the original folder) and Empty Trash: worked. After Keep both the SHA-256s matched the originals (old file kept, new copy as `a (2).txt`). The Editor, Loupe and Papers are the default handlers for text, images and PDF; `FileManager1.ShowItems` opened a window with the item selected.

Defects: the status bar free-space figure is wrong, the Devices list shows plumbing mounts, and the job history time is epoch zero ([#1270](https://github.com/alderlinux/alder/issues/1270), [screenshot](iso2/files-statusbar-free-space.png)). One slip of mine renamed a folder in the wrong row; I renamed it back, no data was lost.

**Not exercised:** cut and move, drag and drop, bookmarks and the Open dialog, idle CPU, and the cases moved from #785 and #975 (a question surviving the last window closing; forwarded `--folder` and `--show` requests not answering it).

## Verdict against the gate

Stop conditions (data loss, lockout, trust failure): none hit. Encrypted offline install, boot, sign-in, lock, logout, reboot and the three apps work on private-4959d2a. The walk is **not complete**: Ubuntu grove creation, Terminal rows 4 and 19, the row 10 measurement, Files cut/move/drag/bookmarks/#785/#975, Welcome cold-boot opt-out, IBus and the connected Groves phase were not run. Defects filed: #1268, #1269, #1270, #1271, #1272, #1273, #1274; #1143 reproduced. None is data loss, security, unbootable or an unusable desktop, so none is marked a blocker of #158, though the missing Terminal copy and paste is the one I would fix first. [Issue #1105](https://github.com/alderlinux/alder/issues/1105) stays open for the unrun rows.

Disks, firmware variables, ISO, builder and credentials were deleted afterwards. The stale 15 December rehearsal directory in `/var/tmp` was not mine and was left alone.
