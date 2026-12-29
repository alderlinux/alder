# The desktop, as the website shows it (#1396, #1500, v4 visual craft)

29 December 2026. The development VM booted in QEMU/KVM (`-device virtio-vga,xres=2560,yres=1600`) at **2560×1600 (2× HiDPI, 1280×800 logical)** with KWin blur enabled (`image/vm/vmctl.sh blur on`), running `main-3f557105` with the development overlay. Captured reproducibly with [`image/vm/capture-desktop.sh`](../../../image/vm/capture-desktop.sh) via QEMU `screendump`, not retouched or composed.

| Picture | What was done |
| --- | --- |
| [desk.png](desk.png) | Files on `~/Projects/alder` and Terminal, placed with KWin scripting over Fen Dawn (light style, frost on) |
| [desk-dark.png](desk-dark.png) | Files on `~/Projects/alder` and Terminal over Fen Dusk (Warm Charcoal dark style, frost on) |
| [launcher.png](launcher.png) | `alder-launcher` over the blurred dark desktop with pinned apps and open windows |
| [quick-settings.png](quick-settings.png) | `alder-quick-settings` above the frosted taskbar with tinted-copper active tile and flush sliders |
| [lock.png](lock.png) | `loginctl lock-sessions` with Fraunces clock and opaque password card over Fen Dawn |
| [welcome.png](welcome.png) | `alder-welcome` after `alder-vscode-sync` installed native user-space VS Code, showing Terminal, VS Code, and Google Chrome Ready |

Not run: bare-metal GPU, installer-made disk, or the release image without the dev overlay.
