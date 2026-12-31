# AlderLinux 2.0 — Grounded Path-B Hybrid UX Mockups

**Status:** Admitted canonical UX reference (**Path B Familiar-First Hybrid selected by the owner on 31 December 2026**).

Open [`index.html`](index.html) locally in any browser (offline, zero external CDN dependencies) to inspect all six 1920×1080 SVG scenes alongside the *"How Every Pixel Is Built"* grounding panel, or inspect the SVGs directly:

| Scene | File | What It Grounds |
|---|---|---|
| **01** | [`01-coding-ribbon-dark.svg`](01-coding-ribbon-dark.svg) | **Daily Coding Ribbon (Dark, `#201E1C`)** — `niri` 1D scrollable ribbon (`Ghostty` + `strop`, `Ghostty` + Collet `seam`/`stride`, `Chrome` peeking 96px on the right) above the **38px GTK 4 `gtk4-layer-shell` bottom bar** with kernel-attested `grip:rust` provenance (**A1**). |
| **02** | [`02-everyday-gui-light.svg`](02-everyday-gui-light.svg) | **Everyday Desktop (Light, Warm Paper `#F7F4ED`)** — GNOME `Nautilus` + `Chrome` + GNOME `Papers` visually unified via one-way `alder-theme-bridges` (**A5**) over the light Path-B bottom bar. |
| **03** | [`03-desk-pick-overlay.svg`](03-desk-pick-overlay.svg) | **Unified `Super` Palette (`desk pick`, $\sigma_\pi$)** — 720×440px resident GTK 4 layer-shell overlay (`<25 ms`) unifying `All`, `Windows`, `Apps`, `Notices`, **`Clipboard`** (with **A7** secret tombstoning over `ext-data-control-v1`), **`Audio`**, and **`Tabs`** (Jump to Opened Browser Tab via `alder-tab-bridge` over `0600` `SO_PEERCRED` `tabs.sock`, non-incognito only, URL stripped to `origin_host` + `title`). |
| **04** | [`04-niri-overview.svg`](04-niri-overview.svg) | **`niri` Spatial Overview (`Super+O` / bar Overview click)** — native multi-context zoomed-out map across light and dark task ribbons with mouse/trackpad drag and `h/j/k/l` navigation. |
| **05** | [`05-agent-and-observatory.svg`](05-agent-and-observatory.svg) | **Agent + Observatory + Permit** — `haft` (Obsidian Graphite) + Collet `gauge` telemetry + `desk confirm` GTK 4 layer-shell permit modal (**DK-6**) gating a display scale `SysPatch` with 15s dead-man's revert (**DK-5 / A4**). |
| **06** | [`06-path-a-vs-b-and-lock.svg`](06-path-a-vs-b-and-lock.svg) | **Path B Selected (vs. A) & Fail-Closed Lock Screen** — 1:1 scale bar comparison recording the Path-B **38px bottom bar** decision, plus the Rust/GTK 4 `ext-session-lock-v1` fail-closed lock screen (**A8**, Fraunces brand serif clock, zero Qt/QML). |

## Accepted Specification Contracts

- [RFC `2026-12-31-world-model-and-desktop-completeness-basis.md`](../../docs/rfcs/2026-12-31-world-model-and-desktop-completeness-basis.md) — $\mathcal{M}_{\text{alder}}$, Axioms `A1–A8`, $\mathcal{B}_{\text{alder}}$ (`28 / 28`), Path B selected.
- [RFC `2026-12-31-niri-compositor-and-desk-control-plane.md`](../../docs/rfcs/2026-12-31-niri-compositor-and-desk-control-plane.md) — `niri` + `alder-desk` (`desk`), 38px Path-B bottom bar, `desk pick` Clipboard & Browser-Tab Jump (`alder-tab-bridge`), `DK-1..DK-6`.
- [RFC `2026-12-31-ownership-ladder-and-app-decommissioning.md`](../../docs/rfcs/2026-12-31-ownership-ladder-and-app-decommissioning.md) — Four-stratum persistence (`bootc` + `gripsack` + declarative `groves` + `rustic`), borrowed giants & theme bridges, ~165k LOC clone decommissioning.
- [Relational Adversary Model (`models/relational/AlderDesktop.als`)](../../models/relational/AlderDesktop.als) — Executable Alloy 6.2 verification of `A1`, `A3`, `A4`, `A5`, `A7` (clipboard tombstoning, `alder-tab-bridge` incognito/URL-secret exclusion, multi-gen encrypted backup), and `A8` (fail-closed lock).
