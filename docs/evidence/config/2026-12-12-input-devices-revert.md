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
