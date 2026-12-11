# M2 evidence

Screenshots taken in the QEMU dev VM (virtio-vga, no GL, so no blur; 1920x1200) from a build of
this repository. Notifications were sent to the running service with `notify-send` and the previews use real
Files and Calculator windows; nothing is fixture data. Dates and ages are the VM's clock.

| File | Mockup beside it | Data |
|---|---|---|
| `notification-centre.png` | `06-notifications.png` | Live: five real notifications sent over D-Bus, grouped by app (two from Files grouped, one with an inline reply field, one with two actions, one low-priority quiet row), the real date and a Monday-first month grid computed from the VM's clock. The agenda is absent on purpose (calendar source undecided, #236). |
| `notification-count.png` | `03-taskbar.png` | Live: three toasts timed out unopened; the copper count beside the clock is the service's `count` state. |
| `notification-dnd-moon.png` | `03-taskbar.png` | Live: do not disturb turned on from the panel's button; a notification sent afterwards did not appear as a toast, and the moon replaced the count. |
| `taskbar-previews.png` | `03-taskbar.png` (hover preview) | **Live.** Two real Files windows: each card's picture is a still taken from KWin's `ScreenShot2.CaptureWindow` when the cards opened (refreshed every second while they stay). Title from `org_kde_plasma_window_management`, workspace from the virtual-desktop protocol. |
| `taskbar-previews-minimised.png` | `03-taskbar.png` | **Live.** A minimised Calculator: KWin still renders it, so its card has a picture, and says "Minimised". |
| `lock-screen.png` | none: the lock screen is not drawn yet (#242) | Live: KWin's real locker (`kscreenlocker_greet`) running the Alder screen, brought up with `org.freedesktop.ScreenSaver.Lock` and woken with a key. Real time and user name, the desktop's own wallpaper, the Fraunces clock. |
| `lock-wrong-password.png` | none | Live: "wrong" then "abc" typed and sent to PAM; the failure is the real `pam_unix` rejection (journal: `authentication failure`). |
| `lock-caps-lock.png` | none | Live: Caps Lock toggled on the VM keyboard; the line is driven by the locker's own key-state indicator. Typing "alder" and Enter then unlocked the session. |

