# GioDevices and GioServers in the dev VM (#784 follow-up)

What ran: `crates/alder-fileops-gio/examples/vm_proof.rs`, a driver that reads commands from a FIFO
inside the dev VM and prints what `GioDevices`, `GioServers` and the job machine did, against
throwaway things only: a 128 MB disk-image file hot-plugged as a QEMU USB stick through the monitor
(`drive_add` and `device_add usb-storage`, `device_del` to pull it), and Samba, OpenSSH (SFTP) and
WebDAV (TLS, self-signed) containers from `image/vm/proof-servers/compose.yaml`, bound to the host's
loopback and reached from the guest at 10.0.2.2. The passwords in the logs are made up for this.
No physical disk and no real share was touched.

- `drives.log`: plug, mount, copy 33 files, eject refused while a file is held open, eject to
  `SafeToRemove` and gone, the stick pulled in the middle of a copy (deterministic: paused after
  15 effects, guest synced, stick pulled; and racing: 2500 files, pulled while running), then
  replugged and checked (`VERIFY` compares every destination file with its source).
- `servers.log`: an untrusted certificate, then for each of SMB, SFTP and WebDAV: wrong password
  three times, the right one, a listing, the container stopped (`Lost`, then `Disconnected` below
  the place), and `Unreachable` against a silent address.
- `trust.log` (#850): the trust question. An SFTP host key seen for the first time asks
  (`NeedsTrust`, answered `Once` or `Always`, then the password); a host key that changed (the
  server recreated) is not asked about at all, since ssh refuses it and GVfs reports only "Host key
  verification failed", which the adapter maps to `NotTrusted`; a self-signed certificate asks
  with its SHA1 fingerprint and expiry (`No` ends as `NotTrusted` and nothing is mounted, `Once` is
  asked again next time, `Always` is kept in Files' state and not asked again); with no subscriber
  (`mute`) the certificate is declined without a question and the first-seen host key is accepted
  (`known_hosts` gains it). GVfs shows the host key's identity as "???", so a host key question has
  no fingerprint to compare yet.

What the run found and fixed (all in this PR): the volume monitor was freed after `subscribe`, so
no device event ever came; mount sizes were read with a mistyped attribute (`filesystem:size`) and
came back 0; the ask-password handler let GIO's default answer fail the mount before the person
could answer; a share's root, named "/", could not be listed; GVfs keeps a mount whose server
went away, so `Lost` needed a probe; SMB's "Connection timed out" came as `Failed`, shown as
refused; the 20-second timer let the failure arrive at 20.5 s; an SSH host key seen for the first
time and a WebDAV certificate the system does not trust were not handled (the first is now
accepted, the second declined as `NotTrusted`; an aborted certificate question made GVfs mount the
share anyway); an ejected stick showed an empty "Drive" for a moment; a pulled stick refuses
writes before it answers `NotFound` (#803, five failures in a row).

Not run: NFS and FTP, a phone, a disc, a locked volume, `reconnect` of SFTP and WebDAV (SMB was
reconnected by hand), a password in the keyring.
