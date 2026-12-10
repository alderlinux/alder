---
rfc: "2026-12-10-cosmic-platform"
title: "COSMIC as the platform: compositor, toolkit and the shell's process model"
status: rejected
implementation: n/a
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: null
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: COSMIC as the platform: compositor, toolkit and the shell's process model

**Rejected on 10 December 2026, before any implementation.** The decision that replaces it is [KWin as the platform](2026-12-10-kwin-platform.md), with the shell and Alder's apps on GTK 4 ([GTK shell](2026-12-10-gtk-shell.md)). This record is kept so the question "why not COSMIC?" has a written answer.

## What was proposed

Build on System76's COSMIC: `cosmic-comp` as the compositor, COSMIC's session, settings daemon and portal backend, `libcosmic` (an iced fork) as the toolkit for Alder's shell and apps, and COSMIC Files, Text Editor and Settings restyled as the default apps. The reason given was that COSMIC is the only complete desktop platform written in Rust, and Rust was then a requirement for everything Alder ships.

## Why it was rejected

An independent review of the plan asked what the person at the keyboard would get, with Rust as a preference and no longer a requirement.

- **COSMIC was the weakest candidate on the screen.** As read from its roadmap and source in December 2026: no HDR, no colour management, no night light, no session restore, and desktop-wide animation still planned. Alder would have waited on another company's schedule for the things that make a desktop feel finished.
- **A shell on an unmodified compositor controls little of what a user feels.** Window open and close, workspace switching, the overview, latency, colour and scaling are the compositor's. `cosmic-comp` cannot be extended without forking it.
- **`libcosmic` matched nothing else on the default desk.** Ghostty, Bazaar and the everyday apps people install are GTK 4 and libadwaita. An offscreen spike of the earlier design in plain iced also listed six fidelity gaps (letter-spacing, font features, weight snapping, one shadow per container, rectangular clipping, squircles).
- **Accessibility and input methods** in libcosmic were experimental or new; in GTK they are mature.

What stays true: COSMIC is free software, well made and improving quickly. It was the wrong base for a product whose point is finish.

## Decision log

2026-12-09: Owner adopted the founding plan: reuse COSMIC's platform, write the shell in Rust on libcosmic.

2026-12-10: Owner committed to COSMIC and dropped niri as a second backend.

2026-12-10: After an independent review, the owner overturned the choice: KWin as the compositor with Alder's own effects, scripts and decoration theme; the shell and Alder's apps in GTK 4 through gtk4-rs and Relm4; COSMIC and libcosmic dropped entirely. This RFC is rejected. There is still no second compositor and no niri.
