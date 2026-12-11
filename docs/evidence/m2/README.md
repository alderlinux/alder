# M2 evidence

Screenshots taken in the QEMU dev VM (virtio-vga, no GL, so no blur; 1920x1200) from a build of
this repository. Every notification in them was sent to the running service with `notify-send`;
nothing is fixture data. Dates and ages are the VM's clock.

| File | Mockup beside it | Data |
|---|---|---|
| `notification-centre.png` | `06-notifications.png` | Live: five real notifications sent over D-Bus, grouped by app (two from Files grouped, one with an inline reply field, one with two actions, one low-priority quiet row), the real date and a Monday-first month grid computed from the VM's clock. The agenda is absent on purpose (calendar source undecided, #236). |
| `notification-count.png` | `03-taskbar.png` | Live: three toasts timed out unopened; the copper count beside the clock is the service's `count` state. |
| `notification-dnd-moon.png` | `03-taskbar.png` | Live: do not disturb turned on from the panel's button; a notification sent afterwards did not appear as a toast, and the moon replaced the count. |
