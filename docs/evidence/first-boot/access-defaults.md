# Access defaults of the release image (#1118)

**21 December 2026 · release recipe at `origin/main` b69f5d4, built locally (`ALDER_BUILD=access-review`, target `release`, `bootc container lint` passed with three warnings) and inspected without a network.** Pre-alpha, for the public ISO of [#158](https://github.com/alderlinux/alder/issues/158). The installed-state half is the [ISO 1 gate](iso1-gate.md) observation of 20 December; it was not repeated. Owner review of this outcome is deferred (the issue's provisional re-scope), and the retest after an upgrade is [#158's connected update check](https://github.com/alderlinux/alder/issues/158). No credential, key or account identifier appears below, and none was needed.

## How it was done, and what it does not show

- The release image was built from this tree and read in containers started with `--network=none`: package and unit state, `/etc` and `/usr/share` files. Nothing was probed over a network.
- Listening sockets come from booting the same image as a **systemd container with no network** (`podman run --systemd=always --network=none`, then `ss -tuln`). That shows which units open which sockets with the image's own configuration. It is **not** a boot of the installed system: no NetworkManager connection, no real hardware, no installer-created account, no udev-started services. The installed machine's listener list was seen only for sshd (iso1-gate).
- Not exercised: an installed system's `ss`, the effective `sshd_config` there, the Quick Settings lock, a real LAN, any service that a udev rule or a link starts later.

## Findings

| Area | Release image | Installed (iso1-gate) | Verdict |
|---|---|---|---|
| Development material | No dev account, key, autologin, registry or guest agent; `image/check-release.sh` and the new `image/check-access.sh` agree. `qemu-guest-agent`, `spice-vdagent`, `open-vm-tools`, `cloud-init` are not installed. No `10.0.2.2` or insecure registry under `/etc/containers`. | No `alder` account, no `~/.ssh`; first login through the installer's account | Pass |
| Accounts | `/etc/passwd` holds `root` and service accounts only (no uid >= 1000); every service account has a locked password; **root is locked** (`*`). No `authorized_keys`, private key or baked SSH host key anywhere in the image. | uid 1000 in `wheel`, created by the installer; root disabled in the plan | Pass |
| sudo and wheel | `%wheel ALL=(ALL) ALL`: a password is asked; no `NOPASSWD`, no `sudoers.d` file | `sudo` asked for a password | Pass |
| polkit | **Alder adds no rule and no `.pkla`.** Twelve rule files come from Fedora's packages (all read; the list is pinned in `check-access.sh`). For an active local `wheel` member they allow, without a password: Flatpak system install and repo changes, NetworkManager system connection edits, fwupd internal update, the clock KCM, gvfs file-operations helper. That is Fedora's admin-account behaviour, and the installer account is the admin. `empower` (Fedora's allow-everything group) exists and is empty. | not looked at | Pass, noted |
| SELinux | `SELINUX=enforcing`, `targeted`; no `enforcing=0` or `selinux=0` in `kargs.d` (none exist) | Enforcing; command line without `enforcing=0` (it appears only on the live installer's command line) | Pass |
| Autologin | Plasma Login Manager's `[Autologin]` section is the packaged commented-out default; no getty autologin | The greeter was shown at both cold boots | Pass |
| SSH | `sshd.service` **enabled**, listening on `0.0.0.0:22` and `[::]:22`; `PasswordAuthentication` is not set, so it is on (OpenSSH's default); `PermitRootLogin` is the default `prohibit-password` and root has no password; `KbdInteractiveAuthentication no`, `X11Forwarding yes`. | Listening on `0.0.0.0:22` | **Fail, [#1248](https://github.com/alderlinux/alder/issues/1248)** (blocks #158; another agent is fixing it, not duplicated here) |
| Remote desktop | None installed: no `krfb`, `krdp`, `xrdp`, VNC server or `gnome-remote-desktop`; Plasma's KDE Connect is not in the image | not looked at | Pass |
| File sharing | `smb`, `nmb`, `wsdd`, `rpcbind` and `nfs-server` are **disabled**. `alder-sharing` starts Samba (445) and wsdd only while a usershare exists. Guests are allowed on a share the person creates (`map to guest = Bad User`, `usershare allow guests`). | not looked at | Pass as designed; the missing firewall below makes it reach any network |
| Avahi and mDNS | `avahi-daemon` enabled, socket-activated; listens on UDP 5353 on all addresses; `publish-workstation=no`; nothing is published while no service file or share exists. `nss-mdns` is in `nsswitch.conf`. | not looked at | Pass (browsing only) |
| Printing | `cups` listens on `127.0.0.1:631` and `::1:631` and `/run/cups/cups.sock` only; `cups-browsed` is enabled with `BrowseRemoteProtocols none`, so it opens no network port. | not looked at | Pass |
| Other listeners | systemd-resolved: stub on `127.0.0.53`/`127.0.0.54:53`, and **LLMNR on TCP and UDP 5355 on all addresses** with the global setting `LLMNR=resolve` (resolve only, responder off unless a connection turns it on). `chronyd` is a client. | not looked at | Noted: the 5355 socket exists but answers nothing under the global setting; not verified per connection on a real boot |
| Firewall | **None.** `firewalld` is not installed (stated in `alder-sharing-sync`), `nftables` is installed and not enabled: every listener above is reachable on every network. | not looked at | Open decision, filed as [#1257](https://github.com/alderlinux/alder/issues/1257), not blocking |
| systemd-homed, PAM | `systemd-homed` is enabled (Fedora's preset) and `pam_unix` has `nullok` (Fedora's); the installer sets a password. | not looked at | Noted, no Alder change |

Listening sockets in the image booted as a container (no NIC): TCP 22 (sshd), 631 loopback (cupsd), 53 loopback (resolved), 5355 all; UDP 5353 all (avahi), 5355 all, 53 loopback. Removing sshd (#1248) leaves 5353 and 5355 as the only sockets on a network address.

## The repeatable check

[`image/check-access.sh`](../../../image/check-access.sh) reads the image's files and fails on: an enabled remote-access, sharing, guest-agent or development unit; any account other than root with a login shell or uid >= 1000, or any usable or empty password hash; `authorized_keys`, private keys, baked SSH host keys; `NOPASSWD` sudo; a polkit rule file not on the reviewed list, a `.pkla`, or a member of `empower`; autologin in Plasma Login Manager, SDDM or a getty; SELinux not enforcing or weakened on the kernel command line; a guest agent binary; an insecure or `10.0.2.2` registry. It prints, and does not fail on, the missing firewall.

- `image/check-access.sh --selftest` runs it on a synthetic clean root (passes) and on 21 copies that each add one accidental developer default (all must fail). CI runs it in `release-image-clean`.
- `image/check-access.sh <image>` runs it inside the image with `--network=none`. On this build it fails only on `sshd.service`, which is #1248; it passes once that lands. Wiring it into the drill and running it on the candidate is [#1258](https://github.com/alderlinux/alder/issues/1258).
- It reads files, so a unit started by a udev rule, a D-Bus activation or at first boot is outside it; the installed-state walk covers that.
