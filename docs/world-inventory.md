# World inventory: Alder

Status: draft, not signed. Evidence only. Chooses nothing, puts nothing forward.

```
Read at:        alderlinux/alder, main, 4d985af0, clean checkout, 1 January 2027
Binary used:    none
Same as code?   not applicable: no image and no binary was used
Ran:            nothing. No row is marked [run]
Kernel proofs:  none. Nothing in this repository is proved in Lean (docs/verification.md:3-16)
Not looked at:  see "Left out"
Written by:     an agent, from a survey of the same commit; about thirty rows were followed
                back to the code while re-cutting it (see "Corrections")
```

**Scope.** Only what the [settled direction](rfcs/2027-01-01-settled-direction.md) keeps. The Editor, the Monitor with its admin helper, the backup engine and Alder Files are still built into the image at this commit (`image/Containerfile:60-68`), but they are cut, parked or frozen, so they have no rows.

**Left out.** Terminal and the text and file machinery under it; the kit, icons and theming detail; Groves beyond its lifecycle and command line; networking, printing, sharing and GPU support; the installer's internals and release tooling; KWin's own shortcuts.

**Held back.** Two readings that touch the update path and the lock path are not written here. They were not run, and [CONTRIBUTING](../CONTRIBUTING.md) keeps security details out of public issues and pull requests. They go by the route in [SECURITY](../SECURITY.md).

**Marks.** `[read]`: read in the code at the commit above. `[doc]`: a document or an issue says so. `[inferred]`: concluded from the two. A cited test exists; it was not seen to pass.

**Paths.** `UK` = `crates/alder-update-kernel/src/lib.rs`; `UC` = `crates/alder-update-core/src`; `UD` = `services/alder-updated/src`; `AC` = `crates/alder-config/src`; `AA` = `services/alder-appearance/src`; `SM` = `apps/settings/model/src`; `SA` = `apps/settings/app/src`; `GL` = `crates/groves-kernel/src/lifecycle.rs`; `SSM` = `crates/alder-shell-model/src`; `LIBEXEC` = `image/rootfs/usr/libexec`; `UNITS` = `image/rootfs/usr/lib/systemd`; `VER` = `docs/verification.md`; `KF` = `docs/kwin-findings.md`; `SET` = the settled direction RFC; `BH` = the draft [boot health RFC](rfcs/2026-12-22-boot-health-and-rollback.md).

## A. Entities

| id | Entity | Definition | Code | Prose | In | Mark |
| --- | --- | --- | --- | --- | --- | --- |
| N1 | System image | A signed OCI image named by digest; the whole of `/usr` | `Digest`, `UK:28` | `docs/architecture.md:16` | both | [read] |
| N2 | Deployment slots | The booted, staged and rollback images on disk, kept by bootc | `Status`, `UK:71` | `docs/architecture.md:16` | both | [read] |
| N3 | Update record | What outlives a restart: rejected, notified, asked, health, confirmed, pending notice | `Record`, `UK:178-194`; `UC/record.rs:16` | `VER` "Updates" | both | [read] |
| N4 | Image health | On trial (digest, failed sign-ins) or confirmed (digest) | `Health`, `UK:38-45` | `BH` | both | [read] |
| N5 | Update phase | Where the update machine is | `Phase`, `UK:146-174` | `VER` "Updates" | both | [read] |
| N6 | Download conditions | Offline, metered, battery below 40 % | `UK:50-67`; `UD/conditions.rs:47-96` | `rfcs/2026-12-27-unified-system-updates.md` | both | [read] |
| N7 | Signature policy | Files saying which key must have signed an Alder image | read at `UK:441`; `UD/bootc.rs:217-225` | `image/README.md:189-199` | both | [read] |
| N8 | Ready notice | The one notification for a staged image | `UD/notify.rs:38-47` | `VER` U5, U8 | both | [read] |
| N9 | Update preferences | Channel, policy, pause on metered | `SM/updates.rs:120-142`; `SA/updates.rs:38-67` | `rfcs/2026-12-22-alder-settings.md` | both | [read] |
| N10 | Graphical session | KWin, Alder's user units and Plasma's services | `LIBEXEC/alder-session`; `UNITS/user/alder-workspace.target` | `docs/architecture.md` | both | [read] |
| N11 | Session lock | Locked, unlocked or unknown; kept by KWin's locker and logind | `Lock` in `SSM/screenshot.rs` | `KF:235-246` | both | [read] |
| N12 | Lock request | logind's `Lock` signal for this session, carried to KWin | `shell/alder-lockd/src/main.rs:1-23` | `KF:141` | both | [read] |
| N13 | Window | App id, title, state and desktops, as KWin reports them | `crates/alder-kernel/src/windows.rs:47-58` | `VER` "Windows and the taskbar" | both | [read] |
| N14 | Window process id | The process KWin says owns a window; not in the shell's window type | `crates/alder-kwin/src/lib.rs:204-205,362-363` | `SET` "The evidence" | both | [read] |
| N15 | Window provenance | Whether a window is the host's, a grove's or a Flatpak's | only an active grove, `shell/alder-taskbar/src/grove_pill.rs:50-104` | `SET` "Claims and acceptance tests" | both, differently (X4) | [read] |
| N16 | Virtual desktop | A workspace KWin keeps | `crates/alder-kwin/src/lib.rs:395-498` | `docs/architecture.md` | both | [read] |
| N17 | Notification | One message: on screen, waiting, or in history | `SSM/notify.rs:20-27`; `shell/alder-notifyd/src/store.rs` | `rfcs/2026-12-10-notification-model.md` | both | [read] |
| N18 | Clipboard offer | What an app put on the clipboard; others' offers are dropped unread | `crates/alder-kwin/src/clipboard.rs:159-163` | #1557 | both | [read] |
| N19 | Clipboard history | A bounded list of copied items without secrets | none | `SET` "Observable behaviour"; #1557 | prose only | [doc] |
| N20 | Screenshot | A picture held until the lock state has been read twice | `SSM/screenshot.rs:188-209` | `VER` SC1, SC2 | both | [read] |
| N21 | Display arrangement | Mode, scale, rotation and position of each display; KScreen's | hand-off only, `SA/displays_page.rs:98-121` | `docs/reference/configuration.md` "What is not here" | both | [read] |
| N22 | Display trial | A changed arrangement waiting for Keep | none | `SET` "Display revert"; #1553 | prose only | [doc] |
| N23 | Configuration file | `<area>.toml` in the user's, `/etc`'s or the image's layer | `AC/store.rs`, `AC/areas/` | `docs/reference/configuration.md:9` | both | [read] |
| N24 | Effective configuration | The value of every key after layering and last-good | `AC/reload.rs:94-150` | `VER` CF1, CF2 | both | [read] |
| N25 | Derived file or key | What GTK, KDE and KWin read, generated from N24 | `AA/lib.rs:71-99`; `AA/service.rs:136-163,225-248` | `docs/reference/configuration.md` "Derived files" | both | [read] |
| N26 | Night light schedule | `[NightColor]` in `~/.config/kwinrc` | `SA/displays.rs:79-147` | none found | code only | [read] |
| N27 | Configuration link | A symbolic link from the configuration folder into a dotfiles store | `AC/write.rs:30-71` | `VER` CF5 | both | [read] |
| N28 | Grove | A named container with its own home and definition | `State`, `GL:38-55` | `rfcs/2026-12-10-groves.md` | both | [read] |
| N29 | Grove home and shared folders | Files that outlive the container | `trash_home`, `GL:62-66` | `VER` P1, GA8 | both | [read] |
| N30 | Confirmation permit | A value only a confirming dialog makes, needed by a destructive command | `GL:57-82`; `rings.toml:69-104` | `docs/engineering.md` | both | [read] |
| N31 | Home | The person's files, on the machine and across reinstalls | the image writes none of it after the first install | `AGENTS.md` "The image"; `image/README.md:137-139` | both | [doc] |
| N32 | Secret store | The login keyring, opened at sign-in | `UNITS/user/alder-keyring.service`; `image/rootfs/etc/xdg/kwalletrc` | `image/README.md` "The secret store" | both | [read] |
| N33 | Default-apps stamp | Hash of the preinstall lists that were fully handled | `LIBEXEC/alder-flatpak-preinstall` | #1432 | code only | [read] |
| N34 | VS Code install | The person's own copy under `~/.local/share/vscode` | `services/alder-vscode-sync/src/sync.rs` | `rfcs/2026-12-27-native-vscode.md` | both | [read] |
| N35 | Installation medium | The signed ISO holding an image and Anaconda | `tools/first-boot/runtime/` | `docs/installer-anaconda.md` | both | [read] |

Counts: 35 entities; 31 in both, 2 in code only, 2 in prose only.

## B. Outside actors

| id | Actor | What it can change, and when | What the code does about it | Mark |
| --- | --- | --- | --- | --- |
| A1 | The person, as root | N2 with `bootc upgrade` or `bootc rollback`; N2 from the boot menu | status is read again before staging (`UK:250-253,447-459`); a queued rollback it did not ask for is treated as one (`UK:434-437`) | [read] |
| A2 | Crash, power loss, a slow or full disk | N2 while staging or finalising; N3 during a save | atomic save, and the command is dropped when it fails (`UC/driver.rs:177-194`); #502 (staged update dropped), #1479 (slow `/boot`), both closed | [read] |
| A3 | Publisher, registry, network | N1, and which digest a tag names | refuses to check when the policy is not enforced (`UK:441,448,510`); the policy comes with the image itself (`image/README.md:191`) | [read] |
| A4 | Network, charger, carrier | N6 | a missing service is not a reason to wait (`UD/conditions.rs:55-76`) | [read] |
| A5 | Another program of the same user | N11 by asking logind; the locker's process by ending it; N13 title and app id; N17, N18, N23, N25, N26 | KWin keeps the session locked when its greeter is ended twice (`KF:242`); titles are taken as sent (`crates/alder-kwin/src/lib.rs:337-341`); notifications are bounded (`SSM/notify.rs:20-27`) | [doc] |
| A6 | Idle time, lid, sleep, someone at the machine | N11, N12 | PowerDevil and KWin decide when; the bridge holds no policy (`shell/alder-lockd/src/main.rs:6-7`) | [read] |
| A7 | A display plugged in or out | N21; what N11 covers | nobody has checked plugging one in while locked (`SET` "The evidence"; #1576) | [doc] |
| A8 | KWin restarting | N10, N13 to N16 | handles carry a connection epoch (`crates/alder-kwin/src/lib.rs:198-200`); the workspace target stops with KWin | [read] |
| A9 | The person's editor, a dotfiles manager, an administrator | N23, N25, N27 | folders and link targets are watched; a link that cannot be written is left alone (`AC/write.rs:47-71`) | [read] |
| A10 | KDE's own modules and GTK tools | N21, N25, N26 | named keys are written one by one (`AA/service.rs:225-248`); a file that is not Alder's is moved to `.alder-backup` first (`AA/lib.rs:83-91`) | [read] |
| A11 | Podman or Distrobox in a terminal; code inside a grove | N28, N29 | observed states (`GL:101-119`); "These claims cover Groves' commands, not other Podman users" (`VER` "Groves: one lifecycle writer") | [read] |
| A12 | A running VS Code; its vendor's server | N34 | deferred while it runs; hash checked (`VER` VS1, VS2) | [doc] |
| A13 | An older or later Alder image | N3, N23 | a later record is read for the fields known (`UC/record.rs:20-29`) | [read] |
| A14 | The installer's operator | N31, N35 | the review page; no guard of Alder's (#1385, #1152, both open) | [doc] |

No threat model document was found. `SECURITY.md` says which parts are in scope for a report, the lock screen and "a hostile local process" among them. [read]

## C. Verbs

### C1. As shipped

Kind: C changes, O observes, B both.

**Updates, boot and background installs**

| id | Verb | Reads | Writes | Emits or shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V1 | Background check: `alder-updated --tick`, 5 min after boot, then every 6 h | N2, N3, N6, N7, registry | download, staged slot, N3 | journal line; signal `Changed` | bad conditions (`UK:409-418`); policy not enforced, or booted image not confirmed (`UK:441`); image rejected or in the rollback slot (`UK:524-533`) | B | [read] |
| V2 | `dev.alderlinux.Update1.Status` | N2, N3 | N3: a reading can change health (`UK:430-438`) | JSON, nine fields (`UD/service.rs:57-78`); health and rejection are not among them | never gated (`UD/service.rs:372-374`) | O, with the write named | [read] |
| V3 | `CheckNow`, "Check now" in Settings (`UD/service.rs:376-396`) | as V1 | as V1 | the same JSON; under bad conditions it succeeds and says why in `detail` | polkit | B | [read] |
| V4 | `Stage`, on the bus only (`UD/service.rs:398-415`) | as V1 | as V1 | the same JSON | polkit; bad conditions | B | [read] |
| V5 | `Rollback`, "Roll back…" with a dialog (`UD/service.rs:417-445`) | N2, N3 | queues `bootc rollback`; booted image added to rejected (`UK:461-465`) | the same JSON | polkit; no previous system | C | [read] |
| V6 | `CancelRollback` (`UD/service.rs:447-477`) | N2 | a second `bootc rollback`, outside the machine (`:458`); the rejected mark stays | the same JSON | polkit; nothing queued returns unchanged (`:455-457`) | C | [read] |
| V7 | Ready notice: `alder-updated --notify` | V2's JSON | N8 | "Applies the next time you restart." (`UD/notify.rs:40-47`); opens V41 | already announced, or already booted | B | [read] |
| V8 | "Restart now" (`SA/updates.rs:263-279`) | page state | logind `Reboot` | nothing on success | nothing staged or queued (`SM/updates.rs:491-496`) | C | [read] |
| V9 | Choose channel, policy, pause on metered (`SM/updates.rs:584-604`) | N9 | `~/.config/alder/updates.toml` by plain `fs::write` (`SA/updates.rs:54-67`) | the selected button | never; a failed write is only logged | C | [read] |
| V10 | "Update firmware" (`SA/updates.rs:282-297`) | `fwupdmgr` | `pkexec fwupdmgr update` | a result sentence | nothing pending; not confirmed (`SM/updates.rs:605-637`) | C | [read] |
| V11 | Pick the previous system in the boot menu, 5 s (`image/rootfs/usr/lib/bootupd/grub2-static/configs.d/12_alder-timeout.cfg:4`) | boot entries | nothing lasting; one start | each entry's build day and name | no previous entry | C | [read] |
| V12 | Default apps at first boot (`LIBEXEC/alder-flatpak-preinstall`) | lists, N33, N6 | Flatpak installs, N33 | a journal line; exit 75 when incomplete | bad conditions | C | [read] |
| V13 | Flatpak updates (`LIBEXEC/alder-flatpak-update:11-14`) | N6 | Flatpak installs | journal | bad conditions | C | [read] |
| V14 | `alder-vscode-sync [--force]` and its timer | the vendor's service, N34 | N34, desktop files, a link | one of five outcomes | VS Code running; bad conditions unless `--force`; hash mismatch | C | [read] |
| V15 | `alder-machine-report [OUTPUT_PATH]` | hardware and health | one text file | its path | bad usage | O | [read] |

**Installation**

| id | Verb | Reads | Writes | Shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V16 | Install from the ISO (`docs/installer-anaconda.md`) | N35 | the chosen disk, account, update origin | Anaconda's pages | cancelled at review | C | [doc] |
| V17 | Reinstall keeping home, by assigning mount points by hand (`image/README.md:137-139`) | the disk's layout | everything outside N31 | the review must show home as "mount" | no guard by Alder: another choice erases N31 (#1385) | C | [doc] |

**Session, lock, screenshots**

| id | Verb | Reads | Writes | Shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V18 | Lock: launcher (`shell/alder-launcher/src/ui.rs:1116`), power menu (`shell/alder-quick-settings/src/ui.rs:937-943`), `loginctl lock-session` | session id | N11 through N12 | the lock screen | none stated | C | [read] |
| V19 | Unlock with the password (`LockScreenUi.qml:45-85`) | PAM | N11 | "That password is not right" | wrong password; Enter is held until PAM asks (`KF:244`) | C | [read] |
| V20 | Sleep, restart, sign out, shut down (the same two places) | none | logind calls | nothing; neither place asks first | logind unreachable: a log line | C | [read] |
| V21 | Screenshot: Print, Alt+Print (`shell/alder-screenshot/src/main.rs:1-8`) | N11 twice, N13 | a PNG, the clipboard | a toast | locked, lock state unknown, or a run in progress (`SSM/screenshot.rs:190-209`) | C | [read] |

logind also has an unlock request. `KF:242` uses it (`loginctl unlock-session`, `unlock-sessions`) as the way to open a session whose locker is broken; it is not a verb of Alder's. Who logind lets ask, and whether it wants a password, was not read. [doc]

**Shell**

| id | Verb | Reads | Writes | Shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V22 | Taskbar click: launch, focus, minimise or next window (`crates/alder-kernel/src/windows.rs:449-465`) | N13 | window state | bar | unknown handle does nothing (`crates/alder-kwin/src/lib.rs:615-620`) | C | [read] |
| V23 | Hover previews; close a window (`crates/alder-kwin/src/lib.rs:657-663`) | N13, captures | a close request | window cards | window cannot be captured: an icon instead | B | [read] |
| V24 | Pager: show a desktop (`crates/alder-kwin/src/lib.rs:630-635`) | N16 | current desktop | names or dots | unknown handle | C | [read] |
| V25 | Pin and unpin (`shell/alder-taskbar/src/pinning.rs:53-68`) | `desk.toml` | `desk.toml` | the button says why on refusal | managed link or unwritable file | C | [read] |
| V26 | Active-grove pill (`grove_pill.rs:50-104`) | focused window's app id, then its title; grove list | none | grove name | no match: no pill | O | [read] |
| V27 | Launcher search and open; `Toggle`, `ToggleGrid`; Super | apps, files, windows, groves, settings | starts or focuses | grouped rows | nothing matches | B | [read] |
| V28 | Launcher `=` sum and `>` line (`SSM/launcher.rs:374-409`) | query | clipboard, or a shell in Terminal | the result | not a sum, or empty | C | [read] |
| V29 | `org.freedesktop.Notifications` (`shell/alder-notifyd/src/bus.rs:19-43`) | message | N17's history file after every change (`store.rs:46-81`) | at most 3 toasts; signals | bounds (`SSM/notify.rs:20-27`) | B | [read] |
| V30 | Notification centre and do not disturb | N17 | N17 | list, count, mode | daemon absent: no change | B | [read] |
| V31 | Quick settings tiles, volume, brightness, media (`shell/alder-quick-settings/src/session.rs`) | system services | the service behind each tile; night light is paused by an inhibition that ends with the process (`:132-158`) | tile states | service absent | B | [read] |

**Settings and applying them**

| id | Verb | Reads | Writes | Emits or shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V32 | Edit a file in `~/.config/alder` by hand | none | N23, then N24 and N25 | the desk changes; diagnostics in Settings or logs | a broken text or value keeps the old one (`AC/reload.rs:108-135`) | C | [read] |
| V33 | `alder-config check` (`services/alder-config-cli/src/lib.rs:51-91`) | N23 | none | `path:line:column: severity: reason`; exit 0 or 1 | usage: exit 2 | O | [read] |
| V34 | `alder-config show` | N23, N24 | none | TOML, with origins | usage | O | [read] |
| V35 | `alder-config path`, `derived` | schemas | none | paths; the derived-files table | usage | O | [read] |
| V36 | `alder-appearance sync`, `serve`, `generate <dir>` (`AA/main.rs:3-47`) | N24, devices, sun time | N25 (`generate`: the folder only) | exit status | errors collected, first returned | C | [read] |
| V37 | `alder-appearance set`; `Appearance1.SetStyle`, `SetAccent` | N23 | `appearance.toml`, then N25 | properties; signal `Changed` | `Managed`, `Invalid`, `Failed` (`AA/service.rs:586-628`) | C | [read] |
| V38 | Settings pages Alder writes: Appearance, Power, Sound, About, System Updates, Displays (`SM/pages.rs:114-147`) | N23, services | their files or services | page | managed file: a notice | B | [read] |
| V39 | Night light in Displays (`SA/displays.rs:79-97,137-147`) | N26 | N26, then KWin `reconfigure` | page follows KWin | home or file unwritable | C | [read] |
| V40 | Pages that open KDE's modules, display arrangement included (`SM/pages.rs:118-138`; `SA/displays_page.rs:98-121`) | none | KDE's own files | KDE's window | "could not be started" | C | [read] |
| V41 | `alder-settings --page <id>` (`SM/door.rs:31-40`) | page names | none | that page | unknown page: window unchanged | O | [read] |
| V42 | Welcome and its sign-in switch (`apps/welcome/app/src/main.rs:34-112`) | `apps/welcome.toml`, installs | the switch | app states, rows | a switch that cannot be saved goes back | B | [read] |

**Groves**

| id | Verb | Reads | Writes | Emits or shows | Refuses when | Kind | Mark |
| --- | --- | --- | --- | --- | --- | --- | --- |
| V43 | `groves [--json] list`, `show`, `doctor` (`apps/groves/app/src/args.rs:11-23`) | N28, Podman | none | table or JSON; status 0 to 5 | usage, not found, unavailable | O | [read] |
| V44 | `groves enter`, `run` | N28 | starts a stopped grove | the program's terminal | changed id, folder outside the grove, failed start | C | [read] |
| V45 | `groves default`, `default set`, `default clear` | default file | default choice | name, or exit 1 | unknown grove | B | [read] |
| V46 | Create a grove; cancel | image, name | container, home | progress | name taken, bad name | C | [read] |
| V47 | Start, stop | N28 | container | card; signals | state does not accept it (`GL:199-441`) | C | [read] |
| V48 | Update packages (window only) | N28 | packages in the container | completion notice | not stopped or running | C | [read] |
| V49 | Reset, recreate, delete (window) | N28, N30 | container; home to Trash only if asked | dialogs | no permit; state does not accept it | C | [read] |
| V50 | Change limits (window) | memory in use | cgroup limits | "The limits are changed" | limit below use needs a second confirmation (`VER` GL1) | C | [read] |

Counts: 50 shipped verbs.

### C2. In prose, not shipped; shipped, not in prose

In prose, not shipped:

- Confirm an image when the desk is reached; go back by itself after two failed sign-ins, or when the greeter is not reached (`BH`, steps 3 to 5, "not started and wait for the decision"). [doc]
- A notice after an automatic rollback: `rolled_back` only logs (`UD/bootc.rs:336-342`). [read]
- Ask for a rejected image again: `Input::Ask` has no sender outside tests (`UC/driver.rs:27,110`). [read]
- Keep or revert a display change within 15 s (#1553). [doc]
- Clipboard history without secrets (#1557); the palette (#1556); the shortcut guide (#1577). [doc]
- Provenance from the process (#183). [doc]
- Backup pages in Settings over a borrowed engine (#1574). The page says "Alder hasn't written this page yet" (`SM/pages.rs:139-141,320-327`). [read]
- Groves command line: create, start, stop, update (#961, open). A declarative grove file (#1561, open). [doc]
- Writing settings with `alder-config` (`docs/reference/configuration.md:13`). [read]
- A reinstall choice that keeps home (#1385, open). [doc]

Shipped, not found in prose: `Stage` as a call apart from `CheckNow`; night light in `kwinrc` (V39); `updates.toml` (V9); `alder-appearance generate`; the exit statuses of `groves doctor`; `ToggleGrid`. [read]

### C3. Where prose and code disagree

None is filed yet: the tracker is being groomed separately, and the last column is filled then.

| id | Prose says | Code does | Reproduced? | Filed as |
| --- | --- | --- | --- | --- |
| X1 | "No image stays on trial forever" (`VER:50`) | Nothing outside tests sends the events that confirm an image or count failures (`UC/driver.rs:29-39,110-115`). A newly booted image goes on trial (`UK:399-400`) and the machine neither checks nor stages until it is confirmed (`UK:441,449,512`) | [read] | not filed |
| X2 | Every setting Alder owns is read and written through `alder-config`, and KDE's files are "never the source" (`AGENTS.md:76-82`) | Night light's only store is `kwinrc` (`SA/displays.rs:125-147`); `updates.toml` has its own reader and writer (`SM/updates.rs:142`, `SA/updates.rs:38-67`) | [read] | not filed |
| X3 | Settings: "Only check for updates when you click Check now", channel Stable or Testing (`SM/updates.rs:51-107`) | Nothing outside Settings reads `updates.toml`; the timer and the daemon do not look at it | [read] | not filed |
| X4 | A window's grove is known from its process and control group (`SET`, adopted, not built) | App id of exported apps, then the title split on punctuation (`grove_pill.rs:50-104`) | [read] | #183, open |
| X5 | "`alder-config` reads and writes these files from a terminal" (`docs/reference/configuration.md:13`) | "It never changes one" (`services/alder-config-cli/src/lib.rs:52`) | [read] | not filed |
| X6 | The update core is one "which nothing runs yet"; its tests are under `crates/kernel/` (`VER:36`) | A live daemon runs it (`VER:12`, `UD`); there is no `crates/kernel/` | [read] | not filed |
| X7 | The delete confirmation is "for that `GroveId`" (`VER:62`) | `DeletePermit` holds only `trash_home` (`GL:61-82`) | [read] | not filed |
| X8 | "a state machine with proved claims", "a proved claim" (`docs/architecture.md:16,112`) | Nothing is proved (`VER:11-12`) | [read] | not filed |
| X9 | Groves claims P1 to P8 name their tests (`VER:61-68`) | Several names describe another claim: P5 cites `p5_deleting_needs_permit`, P7 cites `p7_observation_idempotent` | [read] | not filed |
| X10 | "Nothing on this page has been run … in a real Wayland session yet" (`docs/architecture.md:7`) | "Built, installed, updated and rolled back in virtual machines" (`AGENTS.md:13-14`); both are prose | [read] | not filed |
| X11 | The base image is "pinned by digest in the `Containerfile`" (`docs/rfcs/2026-12-10-base-image-and-updates.md:61`) | `FROM quay.io/fedora/fedora-bootc:${FEDORA}`, a tag (`image/Containerfile:20,29`) | [read] | not filed |

## D. Composition

| id | Producer | Consumer | Documented at | Tried? | Mark |
| --- | --- | --- | --- | --- | --- |
| P1 | A published signed image | V1 | `image/README.md:189-199` | not run; `image/vm/drill.sh`, `image/check-sigpolicy.sh` | [read] |
| P2 | V1's staged slot | a restart | `UD/notify.rs:45` | not run; drill step 3 | [read] |
| P3 | V2's JSON | V7 and the Updates page | `UD/service.rs:54-57` | not run; `services/alder-updated/tests/integration.rs:248` | [read] |
| P4 | V5 | a restart, then V1 skipping that image | `VER` U4 | not run; drill step 4; `integration.rs:353` | [read] |
| P5 | V5, then V6 | the queue as it was | `image/README.md:127` | not run; fake only, `integration.rs:632` | [read] |
| P6 | V11 | `sudo bootc rollback`, to stay there | `image/README.md:125-129` | not run; drill step 6 | [read] |
| P7 | V1 on image B, booted, then V1 for image C | the next update from an updated machine | `VER` "Updates" | not run; no test found. The drill takes its second update from the first image again (`image/vm/drill.sh:900-950`) | [read] |
| P8 | V9 | V1 | the page's own words | no consumer (X3) | [read] |
| P9 | V25, V32, V37 | V36 | `docs/reference/configuration.md` | not run; CF6 | [read] |
| P10 | N23's folder | a dotfiles manager | `docs/reference/configuration.md:7` | not run; CF5 | [read] |
| P11 | V39 | V31's night-light tile | `SA/displays.rs:79-101` | not run | [read] |
| P12 | V18 | V21 | `VER` SC1 | not run; `SSM/screenshot/tests.rs:157` | [read] |
| P13 | `groves --json list` ids | V44's `--expect` | `VER` GA3 | not run | [read] |
| P14 | V49 reset | the packages installed in the grove: none carried | `rfcs/2026-12-10-groves.md` | not run | [doc] |
| P15 | N14 | N15 | #183 | not connected | [read] |

## E. Refusing states

| id | State | How it is reached | Way out the system offers | Way out by hand | Issue, with state | Mark |
| --- | --- | --- | --- | --- | --- | --- |
| R1 | Booted image on trial: no check, no staging | booting an image not in the confirmed list, so the first start after every update the machine staged itself | V5 to a confirmed image; the next update leads back here | `sudo bootc upgrade` gives another image on trial | #1369 (RFC), open; the state itself is not filed | [read] |
| R2 | Image rejected | V5, or a rollback queued from outside (`UK:434-437`) | a different published image; V6 does not clear the mark | `sudo bootc upgrade`, while the tag still names it | none | [inferred] |
| R3 | Image is in the rollback slot: not offered | normal keeping of two systems (`UK:523-533`) | a newer image | not needed | none | [read] |
| R4 | Signature policy not enforced: nothing is checked | an old image, or an origin recorded without enforcement | the next image brings the policy, for a machine updated by hand | `sudo bootc upgrade` | #1154, closed: fixed by #1261; an installed run was left to #158 | [doc] |
| R5 | Offline, metered or low battery | surroundings | the timer tries again | no override for system updates | none | [read] |
| R6 | Rollback queued: nothing is staged | V5 | a restart, or V6 | `bootc rollback` again | none | [read] |
| R7 | No previous system | a fresh install | the first update | none | none | [read] |
| R8 | Update record cannot be read or saved | a disk fault | unreadable: the service does not start; damaged: counts as empty, which also forgets what was rejected and takes the booted image as confirmed (`UC/record.rs:20-29`, `UK:386-391`) | delete the file as root | none | [read] |
| R9 | Screen locked | V18, idle, lid, sleep | V19. The first key into a dark screen is lost (`KF:245`) | none needed | #1576, open | [doc] |
| R10 | Locker judged broken: "unlocking is not possible anymore" | its greeter ended twice (`KF:242`) | none on the screen | `loginctl unlock-session N` from a text console or ssh; sshd is off in the release image | #1248, closed, fixed | [doc] |
| R11 | Screenshot refused | locked, or lock state unknown | unlock and press again | none needed | none | [read] |
| R12 | Setting managed by a link, or its file unwritable | dotfiles store, permissions | Settings and the pin menu say so | edit at the source | none | [read] |
| R13 | A file with a mistake: the old values stay | a hand edit | V33 names the line. After the reading process restarts, the old value is gone and the lower layer applies (`AC/reload.rs:94-135`) | mend the file | none | [read] |
| R14 | Polkit refuses, or the prompt is cancelled | the person, or a caller outside an active session | ask again from the session | `sudo bootc` | none | [read] |
| R15 | Grove in `Error` | a failed operation | try again, dismiss, reset, delete (`GL:337-390`) | Podman | none | [read] |
| R16 | Grove `ImageMissing` | container removed outside Groves | recreate or delete (`GL:392-418`) | none | none | [read] |
| R17 | Grove `Updating` or `Deleting` | V48, V49 | only the operation's own end or failure (`GL:318-335,420-441`) | Podman; not read | none | [read] |
| R18 | Grove `Creating` | V46 | created, failed or cancelled | none | none | [read] |
| R19 | Entry refused: id changed, folder outside, service unavailable | `--expect`, `--folder`, bus | list again; `groves doctor` names the part | none | none | [read] |
| R20 | Firmware update not offered | nothing pending, or not confirmed | confirm the dialog | `fwupdmgr` | none | [read] |
| R21 | VS Code update deferred | the editor is running | close it; the timer tries again | `--force` | none | [read] |
| R22 | Default apps incomplete | network, conditions | retried until done | none | #1432, closed, fixed | [doc] |
| R23 | Settings page not written | Sharing, Printers, Desk & Taskbar, Backup, Firmware (`SM/pages.rs:120-145`) | the sentence on the page names another way | the same | none | [read] |
| R24 | Boot stops: generators frozen, or GRUB's line | a very slow disk; once in a VM | V11 is reached only if the menu comes up | power off and on | #1496, open; #1461, open | [doc] |
| R25 | Display arrangement the person cannot see or use | V40, KDE's module, a cable | none of Alder's (N22 is not built); what KDE's module does was not read | a text console | #1553, open | [inferred] |
| R26 | The new image does not reach the desk | an update that boots and shows no session | V11, then `sudo bootc rollback` to stay (`image/README.md:121-127`); nothing falls back by itself | the same | #1369, open; #1352, closed, seen in a VM | [doc] |

Counts: 26 refusing or degraded states.

## F. Converging verbs

| id | Verb | Claims | Where claimed | Mark |
| --- | --- | --- | --- | --- |
| C1 | V1, V3, V4 with the same published image | staged once, announced once | `VER` U5; `UK:549-557` | [read] |
| C2 | V36 | the same configuration and tokens give the same bytes; an unchanged plan does no work (`AA/service.rs:346-349`). A generated file that was a link is replaced by a plain file: the link is kept as `.alder-backup` when what it led to was not generated, and is not kept when it was, or when it led nowhere (`AA/lib.rs:73-99`) | `VER` CF6 | [read] |
| C3 | V5 repeated | a second request while one is queued does nothing | `UK:272-279` | [read] |
| C4 | `bootc rollback` by hand | does not converge: a second run undoes the first | `image/README.md:127` | [doc] |
| C5 | Setting a key to the value it has | text unchanged | `VER` CF3 | [doc] |
| C6 | Reading N23 again | last-good makes the result depend on history; after a restart the same file can give another value (R13) | `VER` CF2 | [read] |
| C7 | V12 | nothing runs after success until the lists change | `LIBEXEC/alder-flatpak-preinstall` | [read] |
| C8 | V14 | up to date on a second run | `VER` VS1, VS2 | [doc] |
| C9 | The window model rebuilt | equals the model that watched, except the last active window | `VER` S1 | [read] |
| C10 | Groves reconcile | twice equals once | `VER` E3 | [doc] |
| C11 | V22 on an app's icon | does not converge, by design | `crates/alder-kernel/src/windows.rs:449-465` | [read] |
| C12 | Building the image | no claim found. The base is a tag and packages are installed without versions (`image/Containerfile:20,29,39`) | X11 | [read] |

## G. Evidence for each menu entry

#### Safety

Ingredient present: yes (N2, N3, N11, N23, N25, N28, N31; A2, A3, A5, A6, A7).

Failures in the history it would have caught:

- Nothing falls back by itself from an image that does not reach the desk (R26). Open, #1369. [doc]
- `loginctl lock-session` did nothing: the request reached nobody until a bridge was written (`KF:141`). Fixed in the tree by `shell/alder-lockd`. [doc]
- The installer recorded an origin that did not enforce the policy. #1154, closed: fixed by #1261. [doc]
- A staged update was lost at shutdown. #502, closed. [doc]
- A browser tab is taken for a grove's window (X4). #183, open. [read]
- Saving night light reads `kwinrc`, treats a file it cannot read as empty, and writes the whole file back in place (`SA/displays.rs:137-147`); the appearance service does the first two for KDE's shared files (`AA/service.rs:231-246`). Not filed. [read]

Evidence that exists:

- Updates, the decision only: property-tested, over a fake bootc, with mutants: `u1_verify_before_stage`, `u2_known_good_retained`, `u11_trial_ends`, `u12_confirmed_is_kept` (`crates/alder-update-kernel/tests/claims.rs:467-752`); again through the driver (`crates/alder-update-core/tests/claims.rs:305`). Not proved. [read]
- Updates, the adapter: that bootc does what it is told is an assumption (`VER:53`). [read]
- Updates, the whole: example test in a VM, `image/vm/drill.sh`: update, refusal of an unsigned image, rollback, boot menu. [read]
- Updates, a model: `models/update-rollback.tla`, with a negative configuration. No CI lane that runs it was found. [read]
- Lock, one drill: locks, then unlocks with the password (`image/vm/drill.sh:199-221`). One example test of the bridge's filter (`shell/alder-lockd/src/main.rs:156`). None with another program acting. [read]
- Screenshots while locked: property-tested, `sc1_nothing_from_a_locked_screen` (`SSM/screenshot/tests.rs:157`). [read]

#### Controllability

Ingredient present: yes (R1 to R26).

Failures in the history it would have caught:

- R1: after an update it staged itself, the machine stops checking for updates, and no shipped verb confirms the image. Not filed. [read]
- R2: no way to ask for a rejected image. Not filed. [read]
- R10: the only way out is a text console or ssh. [doc]
- R24: #1496 and #1461, open. [doc]
- #1426 (right password ignored), #1498 (wallpaper never retried), #1432 (default apps never retried): all closed, fixed. [doc]

Evidence that exists:

- From R26: example test in a VM, drill step 6. [read]
- From R1: `u11_trial_ends` feeds the events that no shipped code sends. [read]
- From R15 to R18: property-tested, `p6_open_actions` (`VER:66`). [doc]
- From the rest: none found.

#### Faithfulness

Ingredient present: yes (V2, V26, V33, V34, V38, V43; A9, A10).

Failures in the history it would have caught: X3, choices shown with no effect [read]; health and rejection absent from V2's output [read]; the Flatpak row says "all up to date" from a count of folders (`SA/updates.rs:83-95`) [read]; a derived file changed by hand is not noticed while the plan is unchanged (`AA/service.rs:346-349`) [read]; #1430 (stale notice) and #1441 (Welcome says "Installing"), both closed, fixed [doc].

Evidence that exists: example tests and golden files for `alder-config`; none found for two states that differ.

#### Closure

Ingredient present: yes (P1 to P15).

Failures in the history it would have caught: P7 and P8 [read]; #1350 (Terminal refused what a grove's card sent) and #1213 (a running service ignored `default set`), both closed, fixed [doc].

Evidence that exists: example tests, named in section D.

#### Idempotence and determinism

Ingredient present: yes (C1 to C12).

Failures in the history it would have caught: #862 (a removed key left the old value on an unplugged device) and #1406 (a volume change centred the balance), both closed, fixed [doc]; C6 and C12 [read].

Evidence that exists: property-tested for CF2, CF3, CF6, S1 and E3 (`VER`). None for the image build.

#### Coverage

Ingredient present: partly. Closed classes exist in code: settings areas (`AC/areas/`), derived files, grove states (`GL`), Settings pages (`SM/pages.rs`).

Failures in the history it would have caught: five Settings pages with nothing behind them (R23) [read]; two settings with no key in the reference (X2) [read]; #1331, closed, fixed [doc].

Evidence that exists: property-tested for the totality of each machine (`VER` U6, CF1).

#### Minimality

Ingredient present: no. No verb is being added or removed by a model's argument.

Overlaps seen: V3 and V4; V37, its bus call, its page, its tile and a hand edit; V5 and `bootc rollback`; V18 and V20 in two places; the lock settings in Alder's Power page and in KDE's `kcm_screenlocker`. [read]

## H. Recurring concerns that fit no entry

| id | Concern | Where it shows in the history | Mark |
| --- | --- | --- | --- |
| H1 | Interruption halfway | U3, VS2, `crates/alder-update-core/tests/record.rs:123`; #502; toasts on screen are dropped by a restart by design (`shell/alder-notifyd/src/store.rs:1-4`) | [read] |
| H2 | Slow machines and time limits | #1479, #1496, #1497, #1498, #1470 | [doc] |
| H3 | Data kept past sign-out | #1557 puts clipboard history in the runtime directory and says "gone at sign-out"; the session script says that lingering keeps the user's manager alive after sign-out (`LIBEXEC/alder-session:20-25`; #1492, closed, fixed for the session's units). Not built, so nothing is kept today | [inferred] |
| H4 | A countdown that outlives its process | #1553 asks for the arrangement to go back "if the asking process dies"; it does not say what a restart of the machine does | [doc] |
| H5 | Re-entrancy in the shell | #1452; `KF` "Findings from window previews" | [doc] |
| H6 | Idle cost | #1474, #1459; budgets are "never measured" (`VER` "Status") | [doc] |
| H7 | Restart without loss | `docs/architecture.md:112`; S1 | [read] |
| H8 | Assumptions about other projects' programs | bootc, Podman, Distrobox, KWin: `VER:53` | [read] |
| H9 | Never run on real hardware | `AGENTS.md:13-15`; suspend, several monitors and the lock screen wait for #1576 | [doc] |
| H10 | Choices the project cannot undo | `SET` "Keeping doors two-way"; #1582 | [doc] |

## I. Strong statements in the project's own documents

| id | Statement, quoted | Where | What backs it | Mark |
| --- | --- | --- | --- | --- |
| S1 | "A → B → A never strands the machine" | `VER:34` | property-tested for the decision; example test in a VM. See R1 | [read] |
| S2 | "No image stays on trial forever" | `VER:50` | property-tested with events nothing ships to send (X1) | [read] |
| S3 | "no command removes or unpins a deployment" | `UK:121` | checked by the compiler, for the kernel's `Command` type | [read] |
| S4 | "an image is never staged before its signature is verified" | `docs/architecture.md:72` | property-tested for the decision; example test in the drill | [read] |
| S5 | "a state machine with proved claims" | `docs/architecture.md:16` | none as worded (X8) | [read] |
| S6 | "kill any Alder shell process and every window stays open … within a second" | `docs/architecture.md:112` | property-tested for the model (S1 in `VER`); timing: none | [read] |
| S7 | "a restart loses nothing" | `VER:22` | the same, with the exception it states | [read] |
| S8 | "resetting a grove never deletes your work" | `VER:55` | property-tested for the home; GA8 "Not written"; packages in the grove are lost (P14) | [read] |
| S9 | "none lost, none early" | `VER:108` | example test of a killed presenter (`KF:215`); toasts on screen are not saved | [doc] |
| S10 | "nothing from a locked screen" | `VER:226` | property-tested | [read] |
| S11 | "Changes apply live … nothing needs a restart" | `docs/reference/configuration.md:12` | example tests; not per key | [doc] |
| S12 | "the desk keeps the last good value" | `docs/reference/configuration.md:11` | property-tested; holds while the process lives (R13) | [read] |
| S13 | "Alder's whole desktop is configured in plain text files" | `docs/reference/configuration.md:7` | none as worded (X2) | [read] |
| S14 | "U1 … Proved" | `docs/rfcs/2026-12-10-base-image-and-updates.md:40` | a plan column; nothing is proved | [read] |

## J. Earlier verdicts, recorded as claims only

Not used as evidence in A to I.

- `models/relational/AlderDesktop.als` and `calibrate.py`, 31 December 2026: a model of the withdrawn direction. #1578 says its passing checks "say nothing about" the desk being built.
- The [withdrawn world-model RFC](rfcs/2026-12-31-world-model-and-desktop-completeness-basis.md): axioms A1 to A8, and "4 of 28 tasks pass", one of them naming an automatic rollback that is not wired (R26).
- The [withdrawn niri RFC](rfcs/2026-12-31-niri-compositor-and-desk-control-plane.md): that KWin gives the shell no provenance. `SET` records that it does (N14).
- The [withdrawn ownership RFC](rfcs/2026-12-31-ownership-ladder-and-app-decommissioning.md): that a grove's reset and the backup engine break axioms.

## K. Not confirmed

1. X1, R1, R2, R8 and every other `[read]` row about behaviour: read only, never seen on a machine.
2. R25: what KDE's display module does by itself after a change.
3. Who may ask logind to unlock, and whether it wants a password.
4. R10: that a text console can be reached while the locker is broken.
5. Whether toasts are drawn over or under the lock screen; the toasts' code does not read the lock state.
6. What KWin does with a locked session when KWin itself is restarted.
7. A7: a display plugged in while locked.
8. H3: whether anything on an Alder machine turns lingering on.

## Corrections

1 January 2027. Made while re-cutting the earlier survey:

- R1 was described as left by a rollback. The rollback leads to a confirmed image, and the next update returns to the same state.
- R8 said that a damaged record counts as empty. It also forgets rejected images and a trial.
- A10 and C2: the survey said a person's own file is always moved to `.alder-backup` first. A link whose target was generated, or leads nowhere, is replaced without one.
- The survey listed night light as written directly. It did not say that an unreadable `kwinrc` is treated as empty and then written over.
- Added: X11, C12, R25, R26, N12, H3, H4.
- The display countdown and the clipboard history are not in the code. What the survey's later notes said of them is about the text of #1553 and #1557.
- Dropped as out of scope: the Editor, the Monitor and process ending, the backup engine, Files, browser tabs and host tool strata.
