---
rfc: "YYYY-MM-DD-kebab-title"
title: "Short descriptive title"
status: draft
implementation: not-started
authors:
  - handle
created: YYYY-MM-DD
updated: YYYY-MM-DD
issue: null
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Short descriptive title

Copy this file to `YYYY-MM-DD-kebab-title.md`, fill in the tracking issue URL and other metadata, and add the draft to the [registry](README.md). Use the registry's lifecycle and field meanings. Replace the prompts with answers; leave the milestone `null` unless one has been assigned.

## Summary and motivation

State the decision, the problem it solves, the evidence that the problem exists, and what is outside the decision. Why is an issue alone not enough?

## Observable behaviour

Show it from the point of view of someone using the desktop, or of someone maintaining the image: what they do, what they see, what is refused, how they undo it. Link the mockup if a surface is involved. Distinguish before from after.

## Claims and acceptance tests

For decision logic (what is shown, allowed, staged, deleted or refused), name the kernel functions or machines and state each claim, with how it will be established: proved, modelled, property-tested or tested ([verification](../verification.md)). For everything else, give the acceptance tests in the form the roadmap uses: an action, and what must be observed. If no decision logic changes, say why.

## Design and boundaries

Name the owning crates with their tiers and layers, the direction of dependencies, the data that crosses each boundary and who can cause effects. Say what is reused from KWin, GTK, Fedora or another upstream and what Alder writes. For the image, say what lands in `/usr`, `/etc` and `/var`.

## Compatibility and reversibility

What does an installed machine, an existing grove, a stored setting or a retained deployment observe? Cover upgrade and rollback. Explain the cost of undoing this decision.

## Alternatives

Compare the strongest alternatives, including leaving things as they are and doing the work upstream instead. What evidence would change the choice?

## Evidence and rollout

List what has been checked and how (fetched and read, probed, run), and what has not. Describe independently safe steps, their dependencies and the observable finish line. Link the issues for split work; do not guess a date.

## Unresolved questions

List the questions that must be answered before acceptance. Identify the owner decision needed and reflect blockers in `blocked_on`.

## Decision log

Record dated owner decisions, rationale and material amendments. On implementation, note any differences from the accepted design and update the frontmatter and registry. A merged draft is not owner acceptance.
