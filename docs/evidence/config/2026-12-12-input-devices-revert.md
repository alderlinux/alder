# Input devices: a removed key reverts (#669 follow-up)

Probe (dev VM, KWin 6.8.4, `GetAll` on `org.kde.KWin.InputDevice/eventN`): there is no `defaultLeftHanded`.
The defaults KWin reports are `leftHandedEnabledByDefault`, `defaultPointerAcceleration`,
`defaultPointerAccelerationProfileFlat`, `tapToClickEnabledByDefault`, `naturalScrollEnabledByDefault`
and `disableWhileTypingEnabledByDefault`. There is no reset call, so a revert writes the default value.

Design: `devices(input, previous, devices)` takes `previous`, the keys Alder set last time
(`managed(&Config)`). A key in `previous` that `input` no longer sets is written back to the device's
default; a key Alder never set is never written. The service keeps `previous` in
`$XDG_STATE_HOME/alder/input-applied`, so a key removed while the service was off reverts at the next start.

Tests: `removing_every_key_reverts_what_alder_set` (apply A, then empty, equals empty on a fresh desk),
`keys_alder_never_set_are_left_alone`, and the shared conformance suite, which also runs against the
KWin adapter through the stub bus.
Not run: a live apply in the VM (the dev VM was in use by another lane).

## Live check, dev VM (12 December 2026)

KWin 6.8.4 in the dev VM, `alder-appearance serve` started by hand, a hot-plugged `usb-mouse` (`event5`) and the USB tablet (`event4`). Baseline: every device at its defaults (`leftHanded` false, `pointerAcceleration` 0.0, flat profile false). `input.toml` held `left_handed = true`, `speed = 0.5`, `acceleration = "flat"`.

| Step | Result |
| --- | --- |
| Service starts | `event5`: left-handed, 0.5, flat. `event4` (supports left-handed only): left-handed. `input-applied` lists the three keys. |
| `input.toml` cut to `speed = 0.5` while the service runs | `event5`: left-handed false, flat false, speed 0.5 stays. `input-applied` is `pointer.speed`. |
| File emptied while the service runs | `input-applied` is empty. |
| Keys restored, service stopped, file emptied while it is off, service started | Both devices back at defaults (`pointerAcceleration` 0.0, not left-handed): the remembered key set reverted what was set before the restart. |
| `leftHanded` set by hand on `event5` with an empty `input.toml`, service restarted | Still true: a key Alder never set is left alone. |

Not exercised: a touchpad (the VM has none), so the touchpad keys are covered by the conformance suite and the stub bus only.

Clean up afterwards: delete `~/.config/alder/input.toml` in the guest. Its home persists across refreshes, and `left_handed = true` swaps left and right for every later click check (#841). `image/vm/click.sh` warns when it finds it.
