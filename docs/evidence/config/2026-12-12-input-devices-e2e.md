# End to end: `input.toml` reaches pointers live (#669)

Dev VM, KWin 6.8.4, `alder-appearance serve` started by hand. `input.toml` written by hand:

```toml
[pointer]
left_handed = true
speed = 0.5
acceleration = "flat"
```

| Step | Result |
|---|---|
| Before: no `input.toml` | PS/2 mouse and USB mouse untouched (`leftHanded` false, speed 0 and 1.0 as KWin had them) |
| After writing the file (4 s) | both mice and the tablet: `leftHanded` true; both mice `pointerAcceleration` 0.5 and flat profile; the tablet's acceleration unchanged (it does not support it). Service log: `set 7 input device properties` |
| `device_del` then `device_add usb-mouse` (with its stored group removed from `kcminputrc` first) | the new device had `leftHanded` true and `pointerAcceleration` 0.5 within 6 s |
| Restart of the service | nothing rewritten (values already match); no GLib warnings after a fix to the manager property read, found in this run |

Not run: a touchpad (none in the VM): its keys are covered by the property tests and the
conformance suite, not by hardware.
