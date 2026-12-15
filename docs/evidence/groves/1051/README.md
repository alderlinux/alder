# New grove · #1051

15 December 2026. Native GTK with sample data, not an installation. Follow the [first-run capture setup](../1047/README.md#reproduce), with `GROVES_FIXTURE=empty`. Press Ctrl+N after startup and wait for the sheet to settle. No submissions.

| | Approved 08m | Running GTK at 1440 × 840 |
| --- | --- | --- |
| Light | [Design](../../../../design/mockups/08m-groves-new.png) | [New grove](new-light.png) |
| Charcoal | [Design](../../../../design/mockups/08m-groves-new-dark.png) | [New grove](new-dark.png) |

- **DP-08M-1:** Six real catalog entries, custom image, name, options and the actual source. Right then Tab moves [focus to Name](selected.png). The check stays on Fedora and the footer shows its registry reference. Escape returns to first run. The separate-home preview follows valid input only. The GTK test `distribution_radios_keep_identity_name_and_custom_validation` passed with `GTK_A11Y=test`, including radio roles, accessible properties, duplicate and invalid names, custom validation, switching Home and releasing the sheet. Not a screen-reader test.
- **DP-08M-2:** The 760 px sheet has three columns of choices at full width, two at [810 × 804](narrow.png) and one at 420 × 720. [Charcoal at 2×](scaled.png) uses a 960 × 840 logical output. At 420 × 720, Tab through Name and options to the [footer](footer.png); the body scrolls while the source and buttons stay visible. On [invalid input](invalid.png) Create grove is disabled, but the explanation can fall below the fold; [#1056](https://github.com/alderlinux/alder/issues/1056) tracks that gap.

These are layout, focus and local validation checks. No image pull, container, consent decision or lifecycle proof. See [#525](https://github.com/alderlinux/alder/issues/525) for the wider creation flow.
