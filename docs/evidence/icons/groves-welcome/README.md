# Groves and Welcome glyphs (#1309)

22 December 2026. Debug builds with fixtures (no Podman, no backup service) in the Fedora build container under headless sway, with the Alder theme of the source tree. Welcome: Terminal's desktop entry and icon are present, VS Code and Chrome are not, so they show `app-window`. Not run: the built image or a VM session.

| Surface | Light | Warm charcoal | Mockup |
|---|---|---|---|
| Overview | ![](groves-overview-light.png) | ![](groves-overview-dark.png) | ![](../../../../design/mockups/08j-groves-overview.png) |
| A grove's detail | ![](groves-detail-light.png) | ![](groves-detail-dark.png) | ![](../../../../design/mockups/08l-groves-detail.png) |
| New grove | ![](groves-new-light.png) | ![](groves-new-dark.png) | ![](../../../../design/mockups/08m-groves-new.png) |
| Welcome | ![](welcome-light.png) | ![](welcome-dark.png) | ![](../../../../design/mockups/m2-2-welcome.png) |
| Restore, step 2 | ![](welcome-restore-light.png) | | ![](../../../../design/mockups/m2-2b-welcome-restore.png) |

## The real app, without Adwaita

Run of `alder-welcome` with no fixture, headless, with the image's theme folder and Adwaita's hidden. All five "Start here" rows draw, as in the mockup. Before this change three of them (grove, more apps, appearance) asked for names that only Adwaita has.

| Real app | Mockup |
|---|---|
| ![](welcome-real.png) | ![](../../../../design/mockups/m2-2-welcome.png) |
