# Open in Terminal on a stopped grove, in the dev VM (#687, #626)

Image: current main (`image/vm/refresh.sh`). Pointer is left-handed in this guest (`input.toml`), so the menu opens on the "left" uinput button and rows are chosen with "right".

1. The pinned grove app (`rust`, stopped). Opening its jump list asked Groves without autostart, so a cold Groves never answered ("Destination does not exist") and the menu had only "Unpin from taskbar". Fixed here: the taskbar asks with `with_autostart(6 s)`, on its worker. Shot: `2026-12-12-jump-list-cold-groves-offers-vm.png` (Open in Terminal, Open in VS Code, Unpin).
2. The image ships no terminal emulator yet (#377), so `xdg-terminal-exec` finds none. For the check a stand-in terminal was installed in the guest (a desktop entry with `TerminalEmulator` and a script running its arguments on a pty), removed afterwards.
3. Open in Terminal on the stopped grove: Groves started the grove, `xdg-terminal-exec` ran `groves enter rust` in `~/Groves/rust` on a real terminal, and a shell in the grove answered (`INSIDE-rust`). No `conmon: Runtime did not set up terminal`; that message came from the stale disk, before #459 and #581.

Not covered: a real terminal window (the image has none until #377), recents, the 08i side-by-side.
