# Governance

The owner decides Alder's scope, accepts or declines work, sets milestones and decides what ships. Contributors and agents may report problems, draft RFCs, review proposals and implement accepted work. **Only the owner can accept or reject an RFC.** Merging a draft, putting an issue in a milestone or passing CI does not accept a design.

## Triage

A [GitHub issue](https://github.com/alderlinux/alder/issues) tracks a problem, the agreed outcome and the work left to do. Open one before substantial work; for exceptions and private security reporting, see [Contributing](CONTRIBUTING.md).

| Label | How to use it |
| --- | --- |
| `needs-triage` | New issue awaiting an owner decision. Remove on acceptance or decline. |
| `accepted` | The owner wants this outcome. If it needs an RFC, implementation still waits for the owner to accept the design. |
| `declined` | The owner decided not to pursue the issue. Record why and close as not planned, not completed. |
| `blocked` | Work cannot proceed. Link the dependency or state what would unblock it. |
| `needs-owner` | State the specific question only the owner can settle. Remove when the answer is recorded. |
| `needs-rfc` | A design decision is required before implementation. |
| `rfc` | The issue tracks a specific RFC; link the file from the issue and the issue from the RFC. Its frontmatter records the decision. |
| `needs-proof` | Decision logic that belongs in a kernel crate with a claim: a Lean theorem over its translation, or a model with calibrated negatives. Remove when the obligation is discharged, not when a test passes. |
| `tracking` | An epic. Its body lists the issues that make it up, in order. It closes when they do. |
| `gate` | A go or no-go question from the roadmap. It closes with a recorded answer and its evidence, not with a merge. |
| `risk` | A standing risk with a named mitigation. Reviewed at each milestone close. |
| `spike` | An investigation. The deliverable is a written answer in the issue or a document, not shipped code. |
| `design-parity` | Builds or changes a surface that has a mockup. Its acceptance criteria include the mockup's parity points ([process](docs/design-parity.md)). |
| `upstream` | Needs a change, a release or an answer from another project (KWin, Plasma, GTK, Fedora, bootc, Flathub, Podman, VTE). Link the upstream issue. |
| `papercut` | A small defect found by using Alder. One fifth of each cycle goes to these; the owner picks from the list. |
| `priority/first` | Pick these up first within the milestone, in the order its description gives. |

Use a type label (`bug`, `enhancement` or `documentation`). Add an area when it helps route work: `area/image`, `area/update`, `area/shell`, `area/kwin` (the session, effects, decoration, lock and login), `area/ui`, `area/theme`, `area/groves`, `area/apps`, `area/settings`, `area/installer`, `area/release`, `area/kernel` (pure decisions and proofs), `area/polish` (reference hardware, text, latency, motion, sound, input, seams), `area/design` or `area/website`. Size labels (`size/S`, `size/M`, `size/L`) are estimates, not commitments. A blocker, an area or a size is not a triage decision.

## Scheduling and closure

The owner assigns accepted work to a [milestone](https://github.com/alderlinux/alder/milestones). Milestones follow the [roadmap](docs/roadmap.md). Since 1 January 2027 they are, in order: `1 · Cut and consolidate`, `2 · M1: native install on the owner's machine`, `3 · Palette, shortcut guide and the adopted ideas` and `4 · Living in it`, plus `Parked` for work that waits. Issues labelled `rfc`, `risk` or `tracking` span milestones and have none. Each milestone description holds the pickup order, the exit test, its mockups and its polish budgets. An unassigned issue has no commitment. Do not invent a release or a due date.

A milestone closes when its exit test has been run and recorded, its gates are answered, its [design parity review](docs/design-parity.md) is done and its budgets are met on reference hardware ([polish programme](docs/rfcs/2026-12-10-polish-programme.md)). When it closes, move unfinished issues to the agreed milestone or `Parked` and note why on each.

Use `Refs #N` for partial work and `Closes #N` only when the agreed outcome is on `main`. RFC acceptance is a decision, not evidence of delivery. Design decisions, implementation state and supersession links live in the [RFC registry](docs/rfcs/README.md).

## What Alder does not own

Alder reuses KWin, Plasma's services, GTK, Fedora, bootc, Flatpak and others unmodified wherever it can. A defect in one of them is reported and fixed upstream; Alder carries a patch only with an `upstream` issue that links the upstream report and says when the patch can be dropped.

## Groves

Groves lives in this repository, under [`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves) (imported with its history on 12 December 2026; the standalone `alderlinux/groves` repository is gone). Its issues carry `app:groves` and `area/groves` and sit in the milestones `Groves 0.1: first release (in Alder)`, `Groves 1.0` and `Later`, under the same rules and the same owner. Its RFCs are in this repository's registry. Work that puts Groves on Alder (preinstalling it, the launcher and taskbar integration) is tracked here under `area/groves`.
