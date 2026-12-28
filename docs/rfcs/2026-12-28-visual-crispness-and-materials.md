---
rfc: "2026-12-28-visual-crispness-and-materials"
title: "Visual crispness and materials: typography pipeline, WCAG & dark-mode tokens, concentric geometry, and blur discipline"
status: accepted
implementation: not-started
authors:
  - Gemini
created: 2026-12-28
updated: 2026-12-28
issue: https://github.com/alderlinux/alder/issues/1542
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Visual crispness and materials: typography pipeline, WCAG & dark-mode tokens, concentric geometry, and blur discipline

This RFC closes the pixel-level craft gap between Alder's 2× design mockups (`design/v3.md`, `design/mockups/*.png`) and the running GTK 4 / Qt 6 / KWin 6.8 operating system, addressing the four pillars surfaced by the 28 December 2026 visual audit: **fonts & rendering**, **color contrast & dark-mode depth**, **concentric geometry & chrome alignment**, and **blur & frost materials**.

## Summary and motivation

Alder's v3 visual language—warm paper (`#F7F4ED`) + warm charcoal (`#201E1C`), single-role copper, opaque paper for apps, frost for system chrome—is sound. However, an end-to-end audit across `design/tokens.json`, `crates/alder-tokens`, `crates/alder-theme-bridges`, `crates/alder-appearance*`, `image/Containerfile`, `image/rootfs/`, and live 1× VM captures (`docs/evidence/desktop/*.png`, `docs/evidence/launcher-blur/*.png`) found concrete defects that make the live OS feel softer and less machined than macOS and Windows 11:

1. **Typography & font pipeline:**
   - **3-way `pt` vs. `px` size mismatch:** Terminal (`apps/terminal/app/src/backend/vte.rs:216`) passes `13.5` (authored as `13.5px`) into Pango `set_size()` (points), rendering Terminal at **`18.0px`** next to Editor's `13px`, without `set_cell_height_scale(1.15)`. Third-party GTK/Qt apps receive `"Inter 11"` (`14.67px`), while native Alder apps hardcode `* { font-size: 13px; }` (`9.75pt`) and ignore `fonts.interface`.
   - **Missing `fc-cache -rf` and missing `/etc/fonts/conf.d/`:** `image/Containerfile:404` copies `Fraunces-Variable.ttf` after `dnf` without running `fc-cache -rf` (so the lock screen clock falls back to sans-serif in `docs/evidence/desktop/lock.png`), zero system fontconfig policy exists in `image/rootfs/etc/fonts/`, and installing both monochrome `google-noto-emoji-fonts` and `google-noto-color-emoji-fonts` without priority renders `👨‍👩‍👧‍👦` black-and-white next to color `😀`.
   - **Dead config keys & missing OpenType features:** `fonts.scale`, `fonts.antialiasing = "rgba"`, and Terminal `text.ligatures` are unwired; AA/hinting never reaches `gtk-{3,4}.0/settings.ini` or Flatpak GSettings; production CSS drops Inter's `"cv11", "ss03", "calt"` features, display `"opsz"`, and `tnum` on battery/badges/lock clock; Fraunces lacks `variableAxes` (`opsz`, `SOFT`) in `LockScreenUi.qml` and Welcome; and 1× (96–110 PPI) panels suffer wispy greyscale stems without FreeType stem darkening or 1× metric hinting.
2. **Colors, WCAG contrast & Warm Charcoal surface hierarchy:**
   - Light `ink-3` (`#8B9189`, `2.94:1` on `paper`, `2.71:1` on `paper-sunken`), light `ochre` (`#A8751A`, `4.02:1`), light `info` pill (`4.29:1`, missing `info-text`), Monitor `.mark-hit` (`3.52:1`), and 3 of 6 grove monograms (`3.10`–`4.29:1`) fail WCAG AA.
   - Dark Warm Charcoal `paper-side` (`#1C1A18`) vs. `paper` (`#201E1C`) differs by only **4 RGB counts** (`1.044:1`); dark `fill-1` inputs (`4.3%` alpha) disappear into the canvas; `color.grove.*` reuses light hexes unchanged in dark mode (`heather` drops to `2.71:1`); and dark `.alder-app` windows lack macOS's inner `1px` specular light rim + outer `1px` dark keyline.
   - KWin does not enable EDID sRGB clamping by default on wide-gamut P3 laptop panels.
3. **Shapes, concentricity, clipping & 1× icons:**
   - Nested radii break `R_outer = R_inner + padding` across Quick Settings (`16` vs `10+16=26`), Notification Centre (`16` vs `12+8=20`), Taskbar Previews (`16` vs `12+8=20`), Settings style cards (`12` vs `8+8=16`), and sidebar bottom rows (`14` vs `9+8=17`).
   - `.lpanel` (`crates/alder-launcher/src/ui.rs:177`) never calls `set_overflow(Overflow::Hidden)`, so square `.lfoot` triangles bleed past its `24px` bottom corners; Quick Settings' 100% brightness knob protrudes `9px` into the right margin (`shell.rs:190`); `.alder-app` keeps `14px` rounded corners when maximized against the `0px` square taskbar (`widgets.rs:251`); and Files traps copper folder SVGs inside a grey `26×26` box while misaligning list-view column headers.
   - Scaling `24×24` (`1.75px` stroke) Lucide SVGs down to `13px` (`0.542×`) blurs `- □ ×` window buttons at 1×; `elevation.*` in `tokens.json` is unparsed by Rust; and `Welcome` draws a white `adw::HeaderBar` over its dark hero split.
4. **Blur, vibrancy & materials:**
   - `tray-pop`, `task-menu`, `qs-menu`, and `preview-pop` (`shell.rs:451-485`) paint translucent `88%` `frost-panel` **without `backdrop-filter: blur(24px)`** (translucent unblurred glass!).
   - `LockScreenUi.qml:185,369` paints translucent `88%` `frostPanel` with no blur, bleeding trees through the password card.
   - `.lveil` (`shell.rs:367`) blurs 100% of the monitor at `sigma = 24px` behind the already-frosted `.lpanel`, destroying figure-ground contrast, hiding reference text behind the search box, and burning GPU fill-rate on `Super` (neither macOS Spotlight nor Windows 11 Search blurs the desktop behind a floating bar).
   - `kwinrc` sets `NoiseStrength=0` (8-bit gradient banding on warm skies); opaque fallback (`blur == false`) still draws white `@alder-frost-edge` borders instead of `@alder-hairline-strong`; frosted light panels lack an outer `1px` dark hairline against bright skies; dark `frost-bar` (`80%` alpha) drops `ink-2` to `3.83:1` over white windows; and `blur_enabled()` probes blur only once at process startup.

## Observable behaviour

- **Crisp, consistent text everywhere:** Native Alder apps, third-party GTK/Qt/Flatpak apps, Terminal (`10.1pt` / `13.5px` @ `1.55×`), and Editor share one harmonious typographic density; Inter renders with `cv11`/`ss03`/`calt`, proper display `opsz`, and rock-steady `tnum` figures; Fraunces renders on the lock screen clock (`opsz 144`, `SOFT 60`, `tnum`) and Welcome; emoji are consistently color; and `fonts.scale` / `fonts.antialiasing` / `text.ligatures` actually take effect live across host and Flatpaks.
- **Readable colors & unmistakable dark depth:** Every light/dark token, accent, info pill, and grove monogram passes WCAG AA; Warm Charcoal clearly separates sidebar (`#171614`), canvas (`#201E1C`), raised cards (`#2C2A27`), and interactive fields; and dark windows carry a crisp `1px` inner specular rim + `1px` outer black keyline.
- **Machined geometry:** Quick Settings, Notification Centre, Previews, Launcher, and Settings cards follow concentric `R_outer = R_inner + padding`; Launcher clips `.lfoot` cleanly; Quick Settings' 100% brightness knob aligns flush with the tiles; maximized windows meet the docked taskbar with a clean `0px` seam; and `- □ ×` window buttons use pixel-snapped `16×16` integer glyphs.
- **Purposeful blur & frost:** Pressing `Super` dims the desktop subtly while keeping background reference text legible and letting the frosted Launcher pop with subtle micro-grain (`NoiseStrength=2–3`), inner white catch-light, and `1px` outer keyline; popovers and hover previews actually blur; the full-screen app grid (`.fsveil`) keeps full-screen blur; the lock screen card uses opaque `paperRaised` until real locker blur is wired; and dark `frost-bar` (`88%` alpha) stays AA-legible over white windows.

## Claims and acceptance tests

Token contrast and radius invariants are checked mechanically in `alder-tokens` / `alder-theme-bridges` unit tests (preventing regressions):

| Claim | Statement | How |
| --- | --- | --- |
| VC1 `tokens_wcag_aa` | Every foreground/background text pair in `design/tokens.json` (light and dark, all 7 accents, semantic `*-text` on `*-soft`, and all 6 `color.grove` tiles) meets `>= 4.5:1` (and `ink-3` meets `>= 3.8:1` on `paper`). | Unit-tested directly over parsed `Tokens` in `alder-tokens` |
| VC2 `radii_concentric` | Shell and app nested containers (Quick Settings, Notification Centre, Previews, Launcher, Settings style cards) satisfy `R_inner <= R_outer - pad` (within 1px). | Unit-tested in `alder-theme-bridges` |
| VC3 `frost_has_backdrop` | When `blur == true`, every CSS selector emitted by `alder-theme-bridges` that sets `frost-panel` or `frost-bar` also emits `backdrop-filter: blur(...)`; when `blur == false`, no panel uses white `frost-edge` as its sole outer border. | Unit-tested over generated CSS in `alder-theme-bridges` |
| VC4 `fonts_propagated` | `alder-appearance-core` writes font family, size, `text-scaling-factor`, AA (`grayscale`/`rgba`), and hinting to GTK 3/4 `settings.ini`, `kdeglobals`, and `org.gnome.desktop.interface` GSettings from one source. | Property/unit-tested in `alder-appearance-core` |

Acceptance tests in a booted Alder VM (1× and 2×) and on the owner's machine:
1. Lock screen clock renders in Fraunces (`opsz 144`, `SOFT 60`, `tnum`) over an opaque `paperRaised` password card with zero tree bleed.
2. Terminal (`10.1pt`, `1.15×` height) and Editor sit side by side at matching visual density; third-party GTK/Qt apps match `"Inter 10"`; `👨‍👩‍👧‍👦` renders in color; changing `fonts.scale` or `fonts.antialiasing` updates native apps and Flatpaks live.
3. Launcher shows zero corner bleed at `.lfoot`, crisp background text behind `.lveil` dim scrim, and vibrant frosted `.lpanel`; Quick Settings' 100% brightness knob aligns with the right tile edge; maximized Files has `0px` corners flush with the taskbar; right-click menus and hover previews blur behind `frost-panel`.
4. Dark-mode Files/Settings shows clear sidebar (`#171614`) vs. canvas (`#201E1C`) vs. card (`#2C2A27`) separation and crisp `1px` specular rims on overlapping windows; dark `frost-bar` over a full-screen white browser page keeps `ink-2` legible (`>= 4.5:1`).

## Design and boundaries

### 1. Typography pipeline (`image/`, `alder-config`, `alder-appearance-core`, `alder-theme-bridges`, `apps/terminal`, `apps/welcome`, `LockScreenUi.qml`)
- `image/Containerfile`: run `fc-cache -rf` after copying `/usr/share/fonts/alder/`; ensure `Inter-Variable.ttf` (with `opsz` axis) is available alongside `Fraunces-Variable.ttf` and `JetBrainsMono-Variable.ttf`.
- `image/rootfs/etc/fonts/conf.d/50-alder-fonts.conf`: map `sans-serif`/`system-ui` → `Inter`, `monospace` → `JetBrains Mono`, prioritize `Noto Color Emoji` over monochrome `Noto Emoji`, set slight hinting + greyscale AA defaults.
- `image/rootfs/usr/libexec/alder-session`: export `FREETYPE_PROPERTIES="cff:no-stem-darkening=0 autofitter:no-stem-darkening=0"` (for crisp 1×/2× stem weight matching CoreText).
- `alder-config` (`appearance.rs`): default `fonts.interface = "Inter 10"`, `fonts.monospace = "JetBrains Mono 10"`.
- `alder-theme-bridges` (`shell.rs`, `widgets.rs`): add `font-feature-settings: "cv11", "ss03", "calt";`, emit `font-variation-settings: "opsz" 28;` on display/heading sizes, scale sizes from base font so `fonts.interface` and `fonts.scale` work, add missing `tnum` on `.status label`, `.qs-foot .pct`, `.tb-count`, `.clock-btn .count`, and `.alder-usage .alder-fig`.
- `alder-appearance-core`: wire `TEXT_SCALE`, `XftSubPixel`, `gtk-{3,4}.0/settings.ini` (`gtk-xft-*`, `gtk-hint-font-metrics`), and GSettings (`org.gnome.desktop.interface`).
- `apps/terminal`: change default `text.size` to `10.1` pt (or convert `px` properly via `set_absolute_size`), call `set_cell_height_scale(1.15)`, and wire `text.ligatures`.
- `LockScreenUi.qml` & `apps/welcome`: set Fraunces `opsz` + `SOFT 60` + `tnum`; remove unauthorized Fraunces from `apps/editor/app/src/chrome.rs:384`.

### 2. Color & elevation tokens (`design/tokens.json`, `crates/alder-tokens`, `crates/alder-theme-bridges`, `image/rootfs/etc/xdg/kwinrc`)
- Parse `elevation` in `crates/alder-tokens/src/lib.rs`.
- Light token updates: `ink-3` `#8B9189` → `#767D75`; `ochre` `#A8751A` → `#946514`; add `info-text` `#2B5875` (light) / `#93C0DE` (dark); fix Monitor `.mark-hit` to use `@alder-accent-text`; darken light grove `ochre` (`#9A6E18`), `moss` (`#3A7355`), `fen` (`#3C6E91`) to `>= 4.5:1`.
- Dark token updates: `paper-sunken` `#181715` → `#131210`; `paper-side` `#1C1A18` → `#171614`; `paper-raised` `#2A2826` → `#2C2A27`; `fill-1` alpha `0x0B` → `0x12`; `frost-bar` `#1C1A18CC` → `#1C1A18E0` (88%); add dedicated dark-mode `color.grove.*` tokens (lifting `heather` to `#8E79C4` with dark ink, etc.); add `inset 0 0 0 1px rgba(255,255,255,0.08)` + `0 0 0 1px rgba(0,0,0,0.58)` to dark `.alder-app`.
- Enable KWin EDID sRGB color management defaults in `kwinrc` for wide-gamut panels.

### 3. Geometry, clipping & icons (`crates/alder-launcher`, `crates/alder-theme-bridges`, `crates/alder-ui`, `apps/files`, `apps/welcome`)
- `crates/alder-launcher/src/ui.rs:177`: call `panel.set_overflow(gtk::Overflow::Hidden)`.
- `crates/alder-theme-bridges/src/shell.rs`: Quick Settings `20px` outer / `12px` pad / `8px` tiles + `margin-right: 9px` on brightness scale; Notification Centre `8px` inner card (or `20px` outer); Taskbar Previews `6px` pad + `10px` card + `6px` thumb; Settings style preview `5px`.
- `crates/alder-theme-bridges/src/widgets.rs:251`: add `window.maximized .alder-app, window.tiled .alder-app, window.fullscreen .alder-app { border-radius: 0; }`.
- Window controls (`crates/alder-ui/src/widgets/header.rs`): replace `13px`-scaled `24×24` Lucide glyphs with dedicated pixel-snapped `16×16` integer SVGs, and obey `desk.toml` button layout.
- `apps/files/app/src/style.rs`: remove grey `.files-entry-icon` square behind copper folder SVGs and align list-view column headers with cell columns.
- `apps/welcome/app/src/window.rs`: remove top white `adw::HeaderBar` over the dark left hero split (matching `m2-2-welcome.png`).

### 4. Blur & frost discipline (`crates/alder-theme-bridges/src/shell.rs`, `crates/alder-ui/src/frost.rs`, `image/rootfs/etc/xdg/kwinrc`, `LockScreenUi.qml`)
- Emit `{backdrop}` (`backdrop-filter: blur(24px);`) on `popover.tray-pop > contents`, `popover.task-menu > contents`, `.qs-menu contents`, and `popover.preview-pop > contents`.
- Remove `backdrop-filter` from `.lveil` (keep subtle dim scrim `rgba(15,26,20,0.14)` so `.lpanel` pops like Spotlight/Win11 Search); keep full-screen blur exclusively on `.fsveil`.
- Switch `LockScreenUi.qml` card/chips from translucent `frostPanel` to opaque `paperRaised` until locker blur is active, and replace text `"→"` with the Lucide `arrow-right` SVG.
- Pair frosted surfaces' inner `@alder-frost-edge` highlight with a `1px` outer dark hairline; swap `@alder-frost-edge` for `@alder-hairline-strong` when `blur == false`.
- Set `NoiseStrength=2` under `[Effect-blur]` in `image/rootfs/etc/xdg/kwinrc` and make `alder-ui::frost` react dynamically to compositor blur capability changes.

### 5. v4 Visual craft & copper discipline (`design/mockups/v4/`, `alder-tokens`, `alder-ui`, Shell, Groves, Files, Settings)
Approved via the five 2× reference scenes in `design/mockups/v4/`:
- **Copper restraint (`--accent-border`):** Add `--accent-border` (`#B85C2A4D` light / `#E08A5257` dark). Quick Settings active tiles switch from solid-fill orange blocks to tinted copper (`rgba(224,138,82,0.13)`) + `1px` copper hairline + `2px` top copper bar, paired with a thin `2px` copper media progress rail (`01-desktop-dark.png`). Hero/focused status cards (Settings → System Updates ready card, Groves cards) use `2px` top accent/grove-dye rules rather than full perimeter glow outlines (`03-groves-dark.png`, `05-settings-updates-dark.png`).
- **Standardized Strop selection rail:** Across all Alder app sidebars and selected list rows (`Files`, `Groves`, `Settings`, `Monitor`, `Editor`), use a `2.5–3px` copper left selection rail + `--accent-soft` wash instead of dull grey active pills or glowing box outlines.
- **Warm linen folders (`--folder-back`, `--folder-front`):** Replace orange-copper folder icons in Files with warm linen/parchment stone (`#D5CCB9`/`#B8AE9A` light, `#746B5E`/`#5A5349` dark) so copper strictly signifies *"here / selected / primary action"* while moss Groves and grove chips carry color cleanly (`02-desktop-light.png`, `04-files-light.png`).
- **Borderless editorial hierarchy:**
  - **Groves (`03-groves-dark.png`):** Drop nested dark-grey metric sub-boxes inside cards; present `DISK / CPU / MEMORY / UPDATES` as borderless hairline-separated tabular telemetry with inline SVG CPU sparklines, thin memory bars, a proportional storage ribbon in the sidebar footer, and a single copper `Open terminal` CTA on the focused card.
  - **Files (`04-files-light.png`):** Merge the tab strip into the top window header chrome (~40px vertical space reclaimed), flatten the Git project bar into a top-ruled strip, and drop inter-row horizontal gridlines in the file table.
  - **Settings → System Updates (`05-settings-updates-dark.png`):** Top-ruled copper reboot-ready hero card, hairline release highlights with monospace tags, bootc A/B deployments table (`Next` / `Running` / `Roll back…`), and machined segmented controls.
- **Quieter chrome & ambient grove context:** Replace filled grey circular blobs behind `- □ ×` with quiet borderless pixel-snapped `16×16` integer glyphs (`1.25px` stroke, subtle hover fill only); add a whisper-quiet active-grove pill (`[F] rust ●`) separated by a hairline beside the taskbar workspace pager when focus is inside a grove (`01-desktop-dark.png`); and render faint vertical indent guides in Editor.

## Compatibility and reversibility

- All changes are strictly additive or visual refinements to tokens, CSS, fontconfig, `kwinrc`, and widget properties; no user data formats, D-Bus contracts, or CLI flags break.
- Every pillar ships independently as its own PR with before/after visual verification.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Keep current tokens & CSS and only tune on bare metal later** | Rejected. Most defects found (`fc-cache`, `18px` Terminal, `.lpanel` overflow bleed, unblurred popovers, WCAG fails, 4-RGB dark sidebar) are objective bugs that degrade every monitor regardless of hardware. |
| **Add live blur behind app sidebars / windows (Windows 7 Aero / KDE glass rice)** | Rejected. Hurts text legibility and GPU power; keeping app windows opaque paper and reserving blur for transient system chrome matches macOS and Windows 11 best practice. |
| **Keep full-screen `.lveil` blur behind centred Launcher** | Rejected (pending question 1). Blurring the whole desktop behind an already-frosted card removes figure-ground separation and hides reference text users are reading while typing. |

## Evidence and rollout

Checked (Carbon visual & systems audit on 2026-12-28 across tokens, Rust theme/appearance crates, `image/Containerfile`, `image/rootfs/`, `LockScreenUi.qml`, `docs/evidence/desktop/*.png`, and `docs/evidence/launcher-blur/*.png`). Side-by-side 2× comparison boards generated for all four pillars (`alder-critique-01` through `alder-critique-04`).

Rollout (four independent, parallelizable PRs):
1. **Pillar 1 (Typography):** `fc-cache -rf`, `50-alder-fonts.conf`, `10pt` alignment + Terminal `10.1pt`/`1.15×`, Inter `cv11`/`opsz`/`tnum`, Fraunces axes, wire `fonts.scale`/`antialiasing`/`ligatures` & Flatpak GSettings.
2. **Pillar 2 (Colors & Dark Depth):** `tokens.json` WCAG & Warm Charcoal updates, dark-mode `color.grove.*`, `alder-tokens` `elevation` parsing, dark `.alder-app` specular rim, KWin EDID sRGB clamping.
3. **Pillar 3 (Geometry & Chrome):** `.lpanel` `Overflow::Hidden`, QS brightness knob alignment, maximized `.alder-app` `border-radius: 0`, concentric radii across shell & Settings, pixel-snapped `16×16` window buttons, Files icon/header alignment, Welcome full-bleed split.
4. **Pillar 4 (Blur & Materials):** popover/preview `{backdrop}`, `.lveil` dim scrim, `LockScreenUi.qml` opaque card, outer `1px` keyline + opaque fallback border fix, `kwinrc` `NoiseStrength=2`, dynamic `frost.rs` watcher.

## Unresolved questions

None — all questions resolved and v4 visual craft mockups (`design/mockups/v4/*.png`) approved by the owner on 2026-12-28:
1. **Resolved:** Centred Launcher uses a subtle dim scrim (`rgba(15,26,20,0.14)`); full-screen blur remains exclusively on `.fsveil`.
2. **Resolved:** 1× panels default to FreeType stem darkening + `gtk-hint-font-metrics=1` with greyscale AA, with `rgba` subpixel AA exposed as an explicit opt-in setting.

## Decision log

- 2026-12-28: Carbon typography, color, geometry, and blur audit completed with 2× comparison mocks reviewed by owner. Drafted for owner review and acceptance.
- 2026-12-28: **Accepted by owner** together with the five approved 2× v4 visual craft mockups committed under `design/mockups/v4/`. Pillar 5 craft rules folded in and tracked via linked implementation issues.
