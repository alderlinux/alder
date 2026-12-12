# Probe: KWin's input devices on the session bus (#669)

2026-12-12, dev VM, KWin 6.8.4, `gdbus` against `org.kde.KWin`. The VM has a PS/2 mouse, a USB
tablet, a keyboard and a power button; a USB mouse was hot-plugged with the QEMU monitor
(`device_add usb-mouse,id=m1`, `device_del m1`). **No touchpad exists in the VM**, so touchpad
properties were read from their declarations and the capability flags, not exercised on hardware.

| Question | Seen |
|---|---|
| Where are the devices? | `/org/kde/KWin/InputDevice` (`org.kde.KWin.InputDeviceManager`): read-only `devicesSysNames` (`['event4', 'event0', ...]`), methods `ListPointers`, `ListKeyboards`, `ListTouch`, signals `deviceAdded(s)` and `deviceRemoved(s)`. Each device is `/org/kde/KWin/InputDevice/eventN` (`org.kde.KWin.InputDevice`). |
| Which properties, which are writable? | Read-write: `leftHanded` (b), `pointerAcceleration` (d), `pointerAccelerationProfileFlat` (b), `pointerAccelerationProfileAdaptive` (b), `tapToClick` (b), `naturalScroll` (b), `disableWhileTyping` (b), and others (scroll, click method, tablet). Read-only: `name`, `pointer`, `touchpad`, `keyboard`, every `supports...`, `tapFingerCount` (i; 0 means no tapping), the `...EnabledByDefault` and `default...` values. |
| Does a write persist? | Yes, and KWin does it itself: after `Set leftHanded true` on the tablet, `kcminputrc` held `[Libinput][1575][1][QEMU QEMU USB Tablet] LeftHanded=true`; a mouse got `PointerAcceleration=1.000` and `PointerAccelerationProfile=1`. So KWin's own page and Alder's agree; Alder writes nothing in the file. |
| A write to a property the device does not support? | Accepted without error, no effect (`pointerAcceleration` on the tablet, `supportsPointerAcceleration=false`). |
| A value out of range? | Clamped (`pointerAcceleration` 2.0 read back as 1.0). |
| Profiles | Setting `pointerAccelerationProfileFlat` true read back `pointerAccelerationProfileAdaptive` false: two flags for one choice. |
| A write to a device that is gone? | The object does not exist: D-Bus `UnknownObject`. |
| A hot-plugged device? | `deviceAdded` arrived on the manager and the new `eventN` appeared with its properties; its own settings came from `kcminputrc` if it had a group there, otherwise the device's defaults. |
| What a device reports | A touchpad has `pointer` and `touchpad` both true (as in KWin's code); a mouse has only `pointer`. The tablet reports `pointer` true. |

## What the design takes from it

- Set properties on the bus, per device; nothing is written to `kcminputrc` by Alder.
- Only keys the person has set are applied, so a desk with no `input.toml` leaves each device's
  own settings (and whatever KWin's page stored) alone.
- A capability flag decides whether a write is made (`supportsLeftHanded`,
  `supportsPointerAcceleration`, `supportsPointerAccelerationProfileFlat`,
  `supportsNaturalScroll`, `supportsDisableWhileTyping`, `tapFingerCount > 0`), though KWin would
  ignore the rest anyway.
- Re-apply on `deviceAdded` (after a moment, for the properties to appear) and on a change of
  `input.toml`.
- A key removed from the file does not undo what was written until the device is set again; that
  is the cost of leaving unset keys alone.
