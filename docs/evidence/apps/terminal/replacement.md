# Terminal: the replacement test, run for the image gate (#377)

The twenty rows of the [Terminal RFC](../../../rfcs/2026-12-12-alder-terminal.md#the-replacement-test), against the
provisional shipping bar in #377 (20 December 2026): rows 1 to 12, 14 and 16 to 20 are the bar; rows 13 and 15 follow
shipping. A row of any number that shows data loss or a security defect holds the image. None did.

**What was run.** An image built from this branch (`podman build -f image/Containerfile`, Fedora 45), checked with
`image/check-apps.sh` (which now covers Terminal), then switched to in the dev VM (`bootc switch`, reboot, KWin session,
1920 x 1200, software GL under QEMU). Terminal was started the way a user does: `xdg-terminal-exec`, with and without a
command. Keys were sent through QEMU's monitor, which dropped characters, so typed input is only lightly exercised.
The VM disk was an older dev disk (A = `main-0652367`), switched to this image (B). Not run: the drill's own A -> B -> A
(CI's `drill` job runs it on this branch), a second machine, an input method, a screen reader, `ssh` to another host.

| # | Row | Result | Evidence |
| --- | --- | --- | --- |
| 1 | Get a shell | Partly. `xdg-terminal-exec` opened a window with the `[alder@alder ~]$` prompt. The cold start took 0.11 s from launch to owning the bus name (window drawn by the time of the screenshot, not timed to a frame). From the taskbar and launcher: not clicked. In the default grove: the VM's only grove `rust` was stopped and no default was set, so this opened the host. | [image-bare-and-command.png](image-bare-and-command.png) |
| 2 | Reach the host | Partly. The tab carries the lock and "Alder (system)". `sudo bootc status` was not typed there. | same |
| 3 | No grove, Groves down | No default grove: host tab, no error (seen). Groves service unavailable: seen in the earlier VM run (#439, README). | [README](README.md#real-groves-in-the-dev-vm-439) |
| 4 | Type in their language | Not run (no dead keys, compose, input method, bracketed paste in the VM). Bracketed paste is VTE's; unverified here. | |
| 5 | Copy and paste | Not run. | |
| 6 | Scroll back | Not run in the VM. The 135 MB stream below scrolled through it. | |
| 7 | Full-screen programs | Not run (`vim`, `less`, `htop`, `tmux`, `nano` are not on the image's host). | |
| 8 | See text as it is | Not run (`vttest`). The prompt and the 16 colours of the profile drew correctly in the screenshots. | |
| 9 | Read it | Light drawn and live font size change seen (below). Contrast claim and the dark scheme: not run in the VM (fixtures in [README](README.md) show both). | [after-rollback](image-after-rollback-roll-forward.png) |
| 10 | Several things open | Ctrl+Shift+T opened a second tab, Ctrl+Shift+W closed one. Twenty tabs for five minutes and the `alder-proc` leak check: not run. | |
| 11 | Trust the keys | Ctrl+C reached the shell (`^C` at the prompt, the shell stayed). The rest of the shell keys were checked against the table, not typed (command-table-config.md). The table ships at `/usr/share/alder/commands/dev.alderlinux.Terminal.json`. | |
| 12 | Not lose work | Fixture and headless checks only (#759, README). The live close with a host foreground job and with a proxied grove was not run in the VM. No data-loss path was seen, but the question before closing is not proven on the image, and this row is in the bar: recorded as open, with the owner's call that it ships on the headless live-PTY checks of #759 until the VM exercise is done. | [README](README.md#confirm-before-closing-759) |
| 13 | Open links | Deferred (#1010). Terminal follows no web link today. | |
| 14 | `ssh` and `sudo` | Not run. Terminal marks nothing it cannot read; the shell profile sends VTE's properties only. | |
| 15 | Opened by the rest of the desk | Deferred (#479). Plain activation opens a tab in the default grove or the host. | |
| 16 | The desk's terminal | Yes. In the image: `/etc/xdg/xdg-terminals.list` names Terminal; `xdg-terminal-exec --print-id` printed `dev.alderlinux.Terminal.desktop`; `xdg-terminal-exec sh -c 'echo from-xdg-terminal-exec; uname -r; sleep 600'` opened a tab running it in the running instance, and the output showed. `Terminal=true` entries go through the same command: not launched. | [image-bare-and-command.png](image-bare-and-command.png), `check-apps.sh` |
| 17 | Change a setting | Yes for a good edit: writing `[text] size = 22.0` to `~/.config/alder/apps/terminal.toml` made the open tabs' text larger within three seconds. A mistake keeping the last values: tests only (command-table-config.md). | [after-rollback](image-after-rollback-roll-forward.png) |
| 18 | A heavy stream | `cat` of a 135 MB base64 file through a cold-started Terminal finished in 10.8 s (including the start). Window responsiveness during it and Ctrl+C within a second: not measured (the key injector dropped characters). Typing latency: not measured. | |
| 19 | Keyboard and screen reader | Not run. | |
| 20 | Survive an update and rollback | B written, rolled back to A, rolled forward: `~/.config/alder/apps/terminal.toml` written under B was intact under A (A has no Terminal), and the Terminal of B read it after rolling forward (text size 22). `bootc rollback` twice, two reboots. The drill's A -> B -> A is CI's. | [after-rollback](image-after-rollback-roll-forward.png) |

## What the image holds

`/usr/bin/alder-terminal`, `/usr/share/applications/dev.alderlinux.Terminal.desktop` (with `X-TerminalArgExec=--`),
the bus service, icon, command table and `/usr/share/alder/defaults/apps/terminal.toml`; `vte291-gtk4` and `vte-profile`;
`/etc/xdg/xdg-terminals.list` with Terminal first. No other terminal is installed. `/usr/libexec/alder-terminal` is gone;
`groves default` is unchanged. `rings.toml` already lists `alder-terminal` under `[bus]` and `[spawn]`.

## Findings

- Shipping needs no code change in Terminal. No data loss or security defect was seen in any row run.
- F12 does nothing until a Terminal process is running (#1201, unchanged): not part of the bar, and a fix needs either a resident
  Terminal or a KWin shortcut owned outside the app. Left to #1201.
- No taskbar pin names Terminal: the desk's pin default is only `systemsettings`, so there was no pin to repoint. Adding one is a
  design choice, not part of this change.
- Rows 4 to 10, 12 (live), 14, 18 (responsiveness), 19 are not run on the image. Each is the owner's to weigh against the bar, or a
  follow-up; none showed a defect.
