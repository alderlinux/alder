---
rfc: "2026-12-10-engineering-discipline"
title: "Engineering discipline and crate layering"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/2
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Engineering discipline and crate layering

## Summary and motivation

Alder adopts [Tauten](https://github.com/tauten-dev/tauten), the strictness and hardening profile used by the owner's other Rust projects, from the first commit. Every crate declares a tier (`kernel`, `core` or `edge`) and a layer; decisions are pure functions and sans-IO machines; effects live at the edge; identifiers and units are nominal types; decision logic carries claims that are proved, modelled or property-tested; `cargo tauten check` and `cargo deny check` gate every change.

The motivation is specific to what Alder is. A desktop shell is mostly glue around other people's daemons, and glue is where state bugs hide: a taskbar that shows a closed window after a restart, an updater that re-offers the image the user just rolled back from, a "reset" that deletes a home directory. Alder is also built by very few people, some of them agents. Rules that a tool checks, and decisions that are written as types and theorems instead of remembered, are how a small team keeps a system like this correct as it grows.

An issue is not enough because this fixes the shape of every crate that will be written.

## Observable behaviour

For a contributor:

- A new crate's manifest declares `[package.metadata.tauten]` with `tier` and `layer`, and the crate gets a row in the [crate map](../engineering.md#crate-map). Without them CI fails.
- `cargo tauten check` passes locally before a task is reported done. A finding is fixed, or carries `#[expect(lint, reason = "...")]` on the smallest item. `tauten-baseline.json` only shrinks.
- A dependency a `core` crate did not have before is a visible change to its `allowed-deps`. A new git source or licence is a visible change to `deny.toml`.
- A change to decision logic comes with its claim: the theorem and its mutant, the model and its negative, or the property test.

For a reader of the code: to know what the taskbar shows, read one function in `alder-kernel`. To know everything Alder says to Podman, read one adapter.

## Claims and acceptance tests

This RFC defines where claims go; the claims themselves are listed in [verification.md](../verification.md) and repeated in the RFC of each component. Acceptance tests for the discipline:

- CI job `tauten` fails a pull request that adds an `unwrap` to a `core` crate, an upward dependency between layers, or a crate without a tier.
- CI job `deny` fails a pull request that adds a dependency under a licence outside the list or from an unlisted git source.
- `alder-kernel` builds with `#![no_std]` and no dependencies.
- The proof gate records the first claim (`windows::rebuild_equals_history`) as `proved`, and a planted mutant makes it fail.
- For every machine, a recorded tape replays to the same commands.

## Design and boundaries

### Tiers

| Tier | In Alder | Examples |
| --- | --- | --- |
| `kernel` | Pure, `no_std`, dependency-free decisions over plain data; proved | `alder-kernel` |
| `core` | Libraries whose effects arrive as parameters | `alder-domain`, `alder-tokens`, `alder-theme-bridges`, `alder-shell-model`, `alder-update-core`; in Groves, `groves-core` |
| `edge` | Startup and IO; the only tier that creates authority | `alder-kwin`, `alder-system`, `alder-ui`, every binary; in Groves, `groves-podman` and the app |

### Layers and dependency direction

```
kernel → domain → model → adapter → ui → app → tools
```

A crate depends only on workspace crates of its own or an earlier layer (TAU-T004). The full map, with what each crate holds, is in [engineering.md](../engineering.md#crate-map) and is the normative copy.

What the order means in practice:

- `model` crates (the shell model, the update machine, the theme generators; in Groves, the lifecycle and reconciliation) cannot see an adapter, a toolkit or a bus. They are tested with no display, no Podman and no network.
- `adapter` crates translate; they do not decide.
- `ui` is presentation: GTK widgets, Relm4 components and the stylesheet. GObject and Relm4 types cannot satisfy the profile's rules, so `alder-ui` is `edge`, and it is held to one rule of its own: a component maps a view model to widgets and events to messages, keeps no state it cannot rebuild, and decides nothing.
- `app` crates wire adapters to models and are kept thin.

### Where the named pieces go

| Piece | Tier | Why |
| --- | --- | --- |
| Window model, launcher ranking, notification grouping and expiry | kernel for the decisions, core for the surrounding model | Pure functions of events and state |
| Update state machine | kernel `step`, core driver | A → B → A must never strand a machine; this is the claim most worth proving |
| Groves lifecycle and plans, the container specification, reconciliation | kernel `step`, core driver, in the Groves repository | It decides what gets deleted |
| Token parsing, theme generation, contrast checks | core | Pure text and arithmetic; floats keep it out of the kernel |
| D-Bus, Podman's API, bootc, Flatpak, KWin's window list | edge adapters | They are the world |
| GTK views and Relm4 components | edge, layer `ui` | Presentation only |
| QML for KWin effects, the lock and login screens | outside the profile | Kept small, with no logic of their own; constants generated from the tokens |
| Binaries | edge, layer `app` | Startup |

### Nominal types

`AppId`, `WindowId`, `WorkspaceId`, `OutputId`, `SpaceId`, `SpaceName`, `NotificationId`, `ImageDigest`, `ImageRef`, `Logical<T>`, `Physical<T>`, `Scale`, `Bytes`, `CpuCount`, `Millis`. Parsed at the edge, carried inward. Compositor handles carry the connection epoch that issued them, so a stale handle cannot become a request. The table of rules is in [engineering.md](../engineering.md#nominal-types).

### Machines and capabilities

Protocols are machines: `step(state, event) -> (state, command)` (Tauten's `Machine`), with a driver at the edge. Core code that needs time, files or a service takes a capability or a port trait as a parameter. Ports are defined beside the machine that needs them.

### Verification tiers

- **Proved:** `alder-kernel` functions, with Lean 4 theorems over their Charon/Aeneas translation, an axiom audit and mutants (`cargo tauten proofs`).
- **Modelled:** interleavings that a step function cannot express on its own, in TLA+ with calibrated negatives: update with reboot and power loss; presenter and service restarts.
- **Property-tested:** core models and generators (proptest), and differential tests where a kernel function replaces older code.
- **Fuzzed:** parsers of bytes Alder did not write.
- **Tested on the real thing:** adapters, in CI against real Podman, a real image in a VM, and later a real compositor.

### Where Tauten does not fit, and what Alder does instead

- **Presentation code.** GTK, Relm4 and QML sit at the edge or outside the profile. They are checked by offscreen renders against the mockups, by measurements on reference hardware and by hand, not by proofs.
- **Bindings.** gtk4-rs and Relm4 types stay out of every `kernel`, `domain` and `model` crate. Exceptions in the presentation crates are local `#[expect]`s with reasons.
- **Floats.** Colour and layout arithmetic uses floats and stays in `core`. Pixel conversion that must be exact uses integers in the kernel.

## Compatibility and reversibility

The profile was adopted with a baseline of 16 findings in the two seeded crates (15 since `alder-tokens` was changed to read the v3.1 tokens), so nothing had to be rewritten to start. Tiers can be changed crate by crate. Dropping Tauten would mean deleting metadata and a CI job; the layering and the types would remain and are worth having without the tool. The proofs are the expensive part: each claim is real work, which is why they are limited to the decisions listed.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Clippy with `-D warnings` and conventions | What most Rust projects do. It does not sort rules by authority, cannot keep IO out of a library, and has no ratchet. |
| Adopt the lints later, once there is more code | The baseline grows with every week of waiting. Day one is the cheap moment. |
| Proofs for everything | Not affordable and not meaningful for view code. Proofs are for decisions; the list is short on purpose. |
| A hand-written dependency allowlist | Tauten's layers do it with a proved check. |
| Property tests only, no Lean | Cheaper. Chosen as the first step for every claim; the proof follows for the claims marked "Proved". |

## Evidence and rollout

Done on 10 December 2026 and observed: `cargo tauten init --write` on the seeded workspace; tiers and layers declared for `alder-tokens` (core, domain) and `alder-shell-model` (core, model); `cargo tauten check` with cargo-tauten 0.9.1 reported 16 findings, recorded in `tauten-baseline.json`, and passed against it (after the token crate was changed for design v3 the same day: 15, with the baseline tightened by `cargo tauten baseline`); `cargo deny check` passes with no ignored advisory; CI runs both.

Phase 0 steps, each an issue under the [verification epic, #26](https://github.com/alderlinux/alder/issues/26):

1. Clear the baseline in `alder-tokens` and `alder-shell-model`.
2. Create `alder-kernel` and `alder-domain`; move the window model's decisions inward; keep the existing property test as a differential test.
3. Set up the proof toolchain (`cargo tauten init --proofs alder-kernel --write`) and record the first claim.
4. Write the machines for updates and notifications, and in Groves the lifecycle, against their claims before their adapters exist. Groves is where the method is proved first, on something small.

Not yet done: no proof exists; the proof toolchain has not been run for Alder.

## Unresolved questions

1. Where does the proof gate run? Its toolchain image is large; the owner's other projects run it locally or on a dedicated job. Proposed: nightly and before a release, with `cargo tauten proofs --check-record` in CI.
2. One kernel crate (proposed) or one per domain? One keeps a single proof project; it can be split if it grows past what one translation handles well.
3. How much of a view's behaviour can be pushed into plain-data view models, so that the untested presentation layer stays thin?

## Decision log

2026-12-10: Owner, after the independent review: Tauten applies to the toolkit-free core crates; GTK, QML and KWin glue sit at the edge.

2026-12-10: Owner: Alder adopts Tauten as the owner's other Rust projects do: a tier for every crate with clear layer boundaries, nominal types for identifiers and units, formal verification and property tests where the house style uses them, `cargo tauten check` and `deny.toml` in CI from day one, and an AGENTS.md and CONTRIBUTING that state it. This draft is the crate map and the rollout. Not yet accepted.

2026-12-12: Owner, with the [monorepo and app architecture RFC](2026-12-11-monorepo-and-app-architecture.md) (question 6): one kernel crate per domain (`alder-kernel` for the shell, `alder-update-kernel`, `groves-kernel`, `alder-fileops-kernel`), not one kernel crate for everything. Where this text says the update machine's `step` lives in `alder-kernel`, that RFC is the decision.

2026-12-27: Verification scope narrowed to high-stakes data-safety and boot-safety kernels (Lean 4 / Aeneas on `alder-update-kernel`, `groves-kernel`, `alder-fileops-kernel`; TLA+ on crash-consistency; Kani on bounded Rust invariants; Loom on concurrency seams) in draft [Targeted formal verification and fileops hardening](2026-12-27-core-verification-and-fileops-hardening.md).
