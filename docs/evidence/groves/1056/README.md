# Keeping validation in view · #1056

15 December 2026. Real GTK, headless Sway, sample data. Follow the [New grove setup](../1051/README.md) at 420 × 720. Use Ctrl+N and wait for the dialog. No submissions.

- **DP-08M-1:** Tab to Name and replace the suggestion with `bad/name`. Compare [before](../1051/invalid.png) with [after](name.png). The explanation now fits above the pinned actions while the field retains focus. Replace it with `sample`: the [error clears and Create grove is enabled](corrected.png). With `GROVES_FIXTURE=1`, enter `work` for the [duplicate case](duplicate.png).
- **DP-08M-2:** From the initial Ubuntu choice, Down six times selects the custom entry. Clear it and enter `invalid image` for [the image error](image.png) at scale 2, then `example.org/dev:1` to clear the error. Checked both schemes at 1× and 2×, Tab through to the footer and Escape to dismiss. At 1440 × 840 the central 760 px of the initial sheet matched the [light](../1051/new-light.png) and [charcoal](../1051/new-dark.png) captures pixel for pixel. The approved [08m](../../../../design/mockups/08m-groves-new.png) layout is unchanged.

The opt-in `distribution_radios_keep_identity_name_and_custom_validation` test on a disposable display (`GTK_A11Y=test`) now waits for the focused field and reason to fit inside the viewport. It caught the original failure. This is not a screen-reader, consent, image retrieval or container test.
