# New grove: distribution cards (#1001)

14 December 2026. These are full, unedited `grim` captures of the GTK debug app, not renders of [08c](../../../../design/mockups/08c-grove-create.png). Each run used a disposable Fedora build container with headless Sway, Cairo, a fresh home, a private session bus without service activation directories, no network and no engine socket. No Enter, Create, pull, consent prompt, real grove, KWin session or VM.

| Output | Light | Warm charcoal | Keyboard check after Ctrl+N |
| --- | --- | --- | --- |
| 1440×900, 1× | [Normal](normal-light.png) | [Normal](normal-dark.png) | Right selects Fedora. Tab to Name, type `rust`. Checked border and tick remain; the full registry reference is beside the actions. Esc dismissed the sheet after capture. |
| 810×804, 1× | [Narrow](narrow-light.png) | [Narrow](narrow-dark.png) | Right, Down, Down reaches Alpine in the second column. Outer focus ring, tick, existing `work` name, duplicate warning and disabled Create. Lower options scroll; the footer stays visible. |
| 1920×1680, 2× (960×840 logical) | [Scaled](scaled-light.png) | [Scaled](scaled-dark.png) | Same keys as Normal through `rust`. Three columns; all six titles, captions and the selected image fit. |

At normal width the sheet has two rows of three 60-pixel cards, 34-pixel kit monograms and 8-pixel gaps, as in 08c. The native sheet requests 776 rather than 760 logical pixels to reserve check space even for openSUSE. It keeps the close control, plain kit dyes, a labelled entry, the app's explanation and name rules, the custom radio and the existing option order, defaults and spin rows. The image line shows the actual reference, not an estimated download. The first five captions follow [08c's source](../../../../design/mockups/src/08c-grove-create.html); [the catalogue](../../../../crates/core/groves-core/src/curated.rs) has Alpine, not Rocky, so its caption is just [apk](../../../../crates/core/groves-core/src/update.rs). These are distribution descriptions, not probes of image contents. At 560 pixels the existing overview window extended off the test output; this sheet change does not resize the host window.

## Checks and reproduction

- Fedora build environment, `CARGO_HOME=/src/target/cargo-home`, `CARGO_BUILD_JOBS=2`, cached dependencies. `cargo fmt --check -p groves-ui`, `cargo build --locked --offline -p groves`, `cargo test --locked --offline -p groves-ui` (18 passed, one display test run separately), `cargo clippy --locked --offline -p groves-ui --all-targets -- -D warnings` and `git diff --check` passed.
- In the isolated Sway session with `GTK_A11Y=test`, run the test binary printed by Cargo with `--ignored distribution_radios --test-threads 1` (one passed). It checks preset, single selection, radio roles, label and description properties, full image tooltip and footer, name retention and validation. Switching sources now refreshes the same validation without a text edit: invalid custom → curated → custom disables, enables and disables Create again, preserving the invalid draft. No submission. The test also verifies that dropping the sheet releases both the dialog and the custom draft entry. A screen reader was not tested.
- Independent recapture: both narrow views and scaled light matched byte for byte. Only the blinking name caret differed in the other three (1×16 pixels at 1×, 2×32 at 2×).
- Use the [#985 Groves fixture](../../shell/2026-12-14-985-context.md#reproduce) with the output resolutions above and `scale 1` or `scale 2` in the Sway output line. Set `GROVES_DARK=1` only for dark. With `GTK_A11Y=none`, after `GROVES_FIXTURE=1 target/debug/groves &`, replace the sleep and crop with the following, setting `size` to `normal`, `narrow` or `scaled`. Checked separately: Right, Down, Down at normal width focused the custom entry; typing `docker.io/library/debian:13` and tabbing to Name worked. Up from the empty custom entry returned through the radio group. GTK also logged its existing interface-color-scheme warning.

```bash
sleep 1.5
wtype -s 30000 &
sleep .3
wtype -M ctrl -k n -m ctrl
sleep .9
wtype -k Right
sleep .3
if [[ $size == narrow ]]; then
  wtype -k Down; sleep .3; wtype -k Down
else
  wtype -k Tab; sleep .3; wtype rust
fi
sleep .3
grim "/out/$size-$style.png"
```
