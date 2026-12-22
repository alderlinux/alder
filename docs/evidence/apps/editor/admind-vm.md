# The privileged helper in the dev VM

Evidence for [#763](https://github.com/alderlinux/alder/issues/763), 13 December 2026. The dev VM:
Fedora 45, kernel `7.3.8-300.fc45.x86_64`, systemd 262, **SELinux enforcing**, Plasma's
`polkit-kde-authentication-agent-1` as the session's agent. `alder-admind`, its unit, its D-Bus and polkit
files were installed into the VM's transient `/usr` overlay (`bootc usr-overlay`, as `deploy-bin.sh`
does) and `polkit` was restarted once to read the new policy (in the image it is there at boot). The
client is the `admin_cli` example of `alder-admin-client`.

**How the calls were made.** There is no app that calls the helper yet, so the client was started from a
shell and moved into the graphical session's scope (`session-1.scope`, which logind reports as `Active=yes`,
`Type=wayland`), which is where an app started from the desktop would be. The password was typed into
Plasma's dialog through the QEMU monitor. A call from the ssh session, which is not the active one, is T5.

| # | Call | What happened | Result |
| --- | --- | --- | --- |
| T1 | `WriteFile /etc/hosts` with the right hash and one line added | Plasma's dialog opened, titled **"Save /etc/hosts"**, "Authenticating as alder" ([screenshot](admind-save-hosts-dialog.png)); with the password the call returned the new hash | `written bb4b2e...` |
| | the file afterwards | `-rw-r--r--. 1 root root system_u:object_r:net_conf_t:s0`: owner, mode and **label** as before; `restorecon -n -v /etc/hosts` printed nothing | kept |
| T2 | the same, cancelled with Esc | the dialog opened (a pending call after 4 s); cancelled: `NotAuthorized`; the file's hash unchanged | nothing changed |
| T3 | the same call again, after T1 | the dialog opened **again**: polkit asks on every call (`auth_admin`, never `_keep`); with the password it wrote | `written 4804...` |
| T3b | the same call with the old hash | the dialog opened again (the helper asks before it looks at the file); then `Changed`; the file is T3's | nothing changed |
| T4a | a symbolic link at `/etc/alder-link-file` -> `/etc/hosts` | dialog, password, then `Refused(IsALink)`; `/etc/hosts` unchanged | refused |
| T4b | a link in the folder path: `/etc/alder-link-dir` -> `/etc/sysconfig`, write `.../x` | dialog, password, then `Refused(IsALink)`; nothing created in `/etc/sysconfig` | refused |
| T4c, T4d | `/usr/lib/x`, `/etc/../usr/x` | refused at once (`outside-etc`, `bad-path`) with **no dialog** | refused |
| T5 | `WriteFile /etc/hosts` from the ssh session (not active, not local) | no dialog; polkit answered no at once: `NotAuthorized` | refused |
| T6a | `SignalProcess` for a root-owned `sleep`, right pid, start time + 1 | `sent false`, no dialog (a reused pid is another process) | nothing sent |
| T6b | `SignalProcess` pid 1 | `Refused(ProtectedProcess)` at once, no dialog | refused |
| T6c | `SignalProcess` the root-owned `sleep` (pid and start time as named) | the dialog asked, with the password: `sent true`; the process was gone | ended |
| | idle | 40 seconds after the last call the unit was `inactive` ("Deactivated successfully") | exits |

Each call is in the journal with the caller's user id and pid, the path, both hashes (or `-` where nothing was
read) and the outcome (`ok`, `not authorised`, `the file is not what was opened`, `refused: is-a-link`, ...),
and the target pid and signal for `SignalProcess`. No file contents are logged.
`systemd-analyze security alder-admind.service` rates the unit **1.7 OK**.

## What turned out differently from the RFC's assumptions

1. **`RestrictSUIDSGID=yes` breaks `openat2`.** With it the unit's first call failed with `ENOSYS` ("Function
   not implemented") at the first `openat2`; found by running the helper's own test binary under one
   property at a time with `systemd-run` (every other property passed). The unit does not set it, with the
   reason in a comment. The RFC's wording ("the hardened unit can still write `/etc`") holds for the rest.
2. **The label is carried.** The replacement has `net_conf_t` like the file it replaced (a plain new file in
   `/etc` would be `etc_t`): it is copied with `fsetxattr(security.selinux)` before the rename, as the RFC
   assumed, and the unit runs under Fedora's policy for `bin_t` services without a denial.
3. **`Refused` has two more reasons for `SignalProcess`**, `protected-process` (pid 0, pid 1, a kernel thread, the
   helper itself) and `bad-signal`; the RFC's list was for `WriteFile`. The RFC's XML comment now says so.
4. **Polkit asks before the helper reads the file**, so a stale hash or a link is reported only after the
   password. This is the RFC's order (check the path, ask, then open); a refusal that needs no look at the file
   (outside `/etc`, `..`, pid 1, a stale start time) is made before asking, and shows no dialog.
5. Polkit's `CheckAuthorization` wants the `system-bus-name` subject's `name` as a plain string inside the
   `a{sv}`; a variant inside the variant is refused ("found but is of type v").

## Drill log

```
hash now bb4b2e5383a8526953233b68854a1652c8373dd7448b9c7876b20c3176bcb8ff
== T2 cancel (Esc)
dialog pending after 4s: 1
[t2] error: NotAuthorized
bb4b2e5383a8526953233b68854a1652c8373dd7448b9c7876b20c3176bcb8ff
== T3 asks again and succeeds
dialog pending after 4s: 1
[t3] written 4804094ee9874b46b05006f4cb6c253a27f1040522b66773d3a335a60643db51
== T3b stale hash: refused after the password (Changed)
dialog pending after 4s: 1
[t3b] error: Changed
4804094ee9874b46b05006f4cb6c253a27f1040522b66773d3a335a60643db51
lrwxrwxrwx. 1 root root 14 Dec 12 23:59 /etc/alder-link-dir -> /etc/sysconfig
lrwxrwxrwx. 1 root root 10 Dec 12 23:59 /etc/alder-link-file -> /etc/hosts
== T4a a link at the file
dialog pending after 4s: 1
[t4a] error: Refused(IsALink)
== T4b a link in the folder path
dialog pending after 4s: 1
[t4b] error: Refused(IsALink)
arptables
chronyd
ebtables-config
4804094ee9874b46b05006f4cb6c253a27f1040522b66773d3a335a60643db51
ls: cannot access '/etc/sysconfig/x': No such file or directory
== T4c outside /etc: refused before anyone is asked
dialog pending after 4s: 0
[t4c] error: Refused(OutsideEtc)
== T4d dot-dot: refused before anyone is asked
dialog pending after 4s: 0
[t4d] error: Refused(BadPath)
== T5 a call from a session that is not active (the ssh session), no dialog
error: NotAuthorized
rc=1
== journal
    
Stopping alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
alder-admind.service: Deactivated successfully.     
Stopped alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
Starting alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
logging started     
Started alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
owns dev.alderlinux.Admin1     
tree: Function not implemented (os error 38)     
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_OUTCOME=failed     F_PID=Some(3234)     
Stopping alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
alder-admind.service: Deactivated successfully.     
Stopped alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
Starting alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
logging started     
owns dev.alderlinux.Admin1     
Started alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
tree: Function not implemented (os error 38)     
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_OUTCOME=failed     F_PID=Some(3566)     
alder-admind.service: Deactivated successfully.     
Starting alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
logging started     
owns dev.alderlinux.Admin1     
Started alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
tree: open probe: Function not implemented (os error 38)     
tree: open file: Function not implemented (os error 38)     
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_OUTCOME=failed     F_PID=Some(3872)     
alder-admind.service: Deactivated successfully.     
Starting alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1)...     
logging started     
Started alder-admind.service - Alder administrator helper (dev.alderlinux.Admin1).     
owns dev.alderlinux.Admin1     
WriteFile     F_PATH=/etc/hosts     F_PID=Some(5606)     F_BEFORE=8c30e3d37cccf8e58c2fddb25100624bc6a1476591a2e2e07f579d0e58a49f29     F_AFTER=bb4b2e5383a8526953233b68854a1652c8373dd7448b9c7876b20c317
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_PID=Some(5804)     F_OUTCOME=not authorised     
WriteFile     F_PATH=/etc/hosts     F_OUTCOME=ok     F_PID=Some(5939)     F_BEFORE=bb4b2e5383a8526953233b68854a1652c8373dd7448b9c7876b20c3176bcb8ff     F_AFTER=4804094ee9874b46b05006f4cb6c253a27f10405
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_PID=Some(6047)     F_OUTCOME=the file is not what was opened     
WriteFile     F_BEFORE=-     F_AFTER=-     F_PID=Some(6288)     F_PATH=/etc/alder-link-file     F_OUTCOME=refused: is-a-link     
WriteFile     F_BEFORE=-     F_AFTER=-     F_OUTCOME=refused: is-a-link     F_PID=Some(6396)     F_PATH=/etc/alder-link-dir/x     
WriteFile     F_BEFORE=-     F_AFTER=-     F_PID=Some(6587)     F_PATH=/usr/lib/x     F_OUTCOME=refused: outside-etc     
WriteFile     F_BEFORE=-     F_AFTER=-     F_PID=Some(6676)     F_PATH=/etc/../usr/x     F_OUTCOME=refused: bad-path     
WriteFile     F_PATH=/etc/hosts     F_BEFORE=-     F_AFTER=-     F_OUTCOME=not authorised     F_PID=Some(6766)
== T6 root-owned sleep pid=6867 start=35718 owner=root
== T6a reused pid (wrong start): false, nobody asked
dialog pending after 4s: 0
[t6a] sent false
== T6b pid 1 refused
dialog pending after 4s: 0
[t6b] error: Refused(ProtectedProcess)
== T6c the real process, with the password
dialog pending after 4s: 1
[t6c] sent true
process-gone
    F_OUTCOME=ok     F_TARGET=6867     F_SIGNAL=terminate     F_TARGET=1     F_SIGNAL=kill     F_OUTCOME=refused: protected-process     F_OUTCOME=ok     F_TARGET=6867     F_SIGNAL=terminate
== idle exit
inactive
SignalProcess
alder-admind.service: Deactivated successfully.
```
