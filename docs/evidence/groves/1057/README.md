# Grove detail navigation · #1057

15 December 2026. Headless GTK using the [detail setup](../1050/README.md), `GROVES_FIXTURE=1` and `GROVES_SHOW=rust-dev`. No live containers.

- **DP-08L-1:** Compare 1440 × 840 [light](wide.png) and [charcoal](wide-dark.png) with [08l](../../../../design/mockups/08l-groves-detail.png) and [08l dark](../../../../design/mockups/08l-groves-detail-dark.png). Tab gives [a single focus ring](focus.png) for the arrow and All groves. Return opens the overview. The current name is text, not another action. At [810 × 804](compact.png) only the parent arrow and current name remain. A separate probe substituted a 63-character display label to check ellipsis, not a new fixture or engine identity.
- **DP-08L-2:** At [420 × 740](narrow.png), the native back arrow opens the sidebar; the adjacent grid opens All groves. Alt+Left, Tab, Up and Return selected `playground` from the sidebar. Checked both schemes at 420, 810 and 1440. Resized the same light window from 1440 to 810, 420, 800, 881 and back to 1440. The breadcrumb returns without changing the selected grove. No changes to the readings, actions or empty history described in [#1050](../1050/README.md).

Icon check: the packaged Library glyphs are more filled than the reference. Stop resolves to a square in Adwaita rather than a circled stop. Checked the development icon copy and fallback without Alder; no missing glyphs observed. This records the artwork difference, not a change to shared icons or proof on an installed desktop. No screen reader, Podman or lifecycle action was exercised.
