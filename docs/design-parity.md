# Design parity: the mockups are the contract

Whatever a milestone's mockups show must ship in that milestone. This page is the process that makes that true, and the way drift is caught.

## The rule

1. **Every milestone carries mockups** of what it builds, listed in the milestone description under "Design". The sources live in [`design/mockups/`](../design/mockups/).

   Design language v3 was approved on 10 December 2026 and is in the repository: [the language](../design/v3.md), [what each milestone looks like](../design/milestones.md) and 100 images. A few things are not drawn yet (the lock and login screens, the frame of a KDE or X11 window, several monitors, most error states); each is drawn, by an issue of its own, before it is built.
2. **Every mockup has parity points**: short, checkable statements of what must be true of the running software for it to match. The points for an image are listed under it in [`design/milestones.md`](../design/milestones.md); the points that hold everywhere, and how every point is named, are in [`design/parity.md`](../design/parity.md). Each has a stable ID (`DP-M1-1-3`) and a milestone that owes it. Points are of two kinds: **S**, structure, which must hold exactly; and **L**, look, which must match the tokens.
3. **An issue that builds or changes a surface** is labelled `design-parity`, links its mockup and copies the parity points it owes into its acceptance criteria. It is not done until a real screenshot sits next to the mockup in the pull request and each point is ticked or explicitly deferred by the owner.
4. **A milestone cannot close** until its parity review is done: every parity point it owes is met, or has a recorded owner decision (changed in the mockup, moved to a later milestone with a reason, or dropped).

If the software and the mockup disagree, one of them changes on purpose. A surface that "mostly matches" is not finished. A mockup that turns out to be wrong is fixed in `design/` first, by the design owner, and the parity points follow.

## What a parity point looks like

A point names something a reviewer can check without taste:

- a metric that comes from a token: "the taskbar is as tall as its token says, at scale 1 and scale 2";
- a behaviour the mockup depicts: "a running app's icon carries a mark; the focused one carries a stronger mark";
- a rule from the design language: "accent appears only on selection, focus and the primary action".

It does not restate the whole picture. Typical surfaces have five to ten points. Anything not covered by a point is judged by eye in the review, against the mockup.

An image also says what is **not** a point. Software that is not Alder's (Chrome, VS Code, KDE System Settings) is drawn as a stand-in, and its own frame and content are never checked. Phase 0's images are drawn as Phase 0 will really look, which is rough, and nothing in them is to be polished towards the later ones.

## Catching drift in CI

Shell surfaces are rendered offscreen from the same tokens, fonts and icons as the mockups, and compared. How to render a GTK surface offscreen in CI (a headless compositor with a software renderer, or GTK's own render-node tools) is a Phase 0 spike; an earlier offscreen renderer written for another toolkit was removed.

| Check | What it catches | State |
| --- | --- | --- |
| **Renders are produced on every push** and uploaded as artefacts | A surface that no longer renders | Planned: Phase 0, with the first GTK surface |
| **Token conformance**: metrics read back from the widget tree (sizes, radii, gaps, colours) equal the token values | A hard-coded value; a token change that did not propagate | Planned |
| **Reference comparison**: each render against its committed reference image, with a small tolerance | An unintended visual change to a surface | Planned |
| **Mockup comparison**: each render against the mockup PNG, as a reviewed difference report, not a pass/fail | Drift from the design intent. Known, named gaps (blur, letter-spacing) are masked | Planned |
| **Generated files are current**: theme files and token CSS regenerate byte for byte | A theme file edited by hand | Planned |

The reference comparison blocks a merge; the mockup comparison informs the parity review. A render that changes on purpose updates its reference in the same pull request, with the before and after in the description.

## Beyond a still picture

A mockup fixes how a surface looks at rest. Three more things are part of the contract, and each has its own evidence ([polish programme](rfcs/2026-12-10-polish-programme.md)):

- **Motion.** Each transition has a specification: curve, duration, what moves. The shell and the KWin effects take their constants from the same tokens. The evidence is a screen capture stepped through frame by frame on a reference machine.
- **Measurements.** A surface that matches its mockup and appears late is not finished. The latency and frame budgets are measured on reference hardware at each milestone.
- **Error and waiting states.** Every surface's empty, loading, failed and offline states are drawn, and owe parity points like any other state.

What CI cannot see is everything outside Alder's own surfaces: other people's apps are checked by the "looks right" matrix in the [theming RFC](rfcs/2026-12-10-theming-tiers.md); KWin's effects, the decoration, the lock and login screens are checked on a real session on reference hardware.

## Roles

- **The design owner** owns `design/`, the mockups and the parity points, and signs off the parity review.
- **Whoever builds a surface** owns the screenshot-next-to-mockup evidence and raises a disagreement with the mockup as soon as they find it, instead of quietly shipping something else.
- **Whoever closes a milestone** runs the parity review and records it on the milestone's tracking issue.
