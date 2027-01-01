# Contributing to Alder Linux

**Found a fault?** This is a personal project with one maintainer and user. Report any fault, including one that breaks a stated guarantee, as an ordinary issue with the input that triggers it. Never paste a real secret into an issue; use an invented value.

Who decides what is in [GOVERNANCE.md](GOVERNANCE.md). This page is the how-to.

## Start in the right place

| I want to… | Go to |
| --- | --- |
| Report something broken, wrong or regressed | a [bug report](https://github.com/alderlinux/alder/issues/new?template=bug_report.yml) |
| Propose a capability or a change in behaviour | a [feature or design proposal](https://github.com/alderlinux/alder/issues/new?template=feature_request.yml) |
| Implement something | a pull request that links an `accepted` issue or an accepted [RFC](docs/rfcs/README.md) |
| Pick up work on Alder's own apps as an agent | the [apps work queue](AGENTS.md#the-apps-work-queue): how to choose, claim and merge |
| Report a problem in KWin, Plasma, GTK, Fedora or an app | that project's tracker. Alder fixes upstream first; open an issue here only if Alder's image, defaults or theme are involved. |

## Before writing code

1. Search the [issues](https://github.com/alderlinux/alder/issues) and the [RFC registry](docs/rfcs/README.md). Issues are the only intake channel; new ones get `needs-triage`.
2. Describe a concrete outcome. Wait for `accepted` before starting substantial work. A typo, a broken link or a similarly obvious correction with no change in behaviour may go straight to a pull request. If you cannot tell whether it is trivial, it is not.
3. If the issue is labelled `needs-rfc`, the design is written and accepted first: copy the [template](docs/rfcs/0000-template.md), link the tracking issue both ways and add the registry row. Anyone may draft; only the owner accepts.

## Repository map

- `crates/`: the Rust workspace. Today: `alder-tokens` (design tokens as typed values), `alder-shell-model` (what the taskbar and pager show, with no toolkit and no compositor), `alder-kwin` (KWin's window and desktop protocols as model events) and `alder-taskbar` (the GTK 4 bar). The Rust crates that link GTK need Fedora's `gtk4-devel` and `gtk4-layer-shell-devel`, and the app crates also `libadwaita-devel`, `gtksourceview5-devel` and `vte291-gtk4-devel`; `image/vm/dev-build.sh` runs cargo in a Fedora container that has them. The planned crates and their tiers are in [docs/engineering.md](docs/engineering.md).
- `design/`: `tokens.json`, diagrams, icons, wallpapers and fonts; the mockups when design v3 lands. `tools/` regenerates them.
- `image/`: the `Containerfile` and the files the image ships.
- `docs/`: architecture, roadmap, scope and risks, landscape, engineering, verification, design parity, and `rfcs/`.

## Implement and check

Read [AGENTS.md](AGENTS.md) for the working agreements and [AGENTS.tauten.md](AGENTS.tauten.md) for the Rust strictness profile. The short version:

- Every crate declares a Tauten tier (`kernel`, `core`, `edge`) and a layer. Decisions live in pure code; effects live at the edge and arrive in the core as parameters.
- Identifiers and units are newtypes.
- New decision logic states its claims first: a proof, a model or a property test ([docs/verification.md](docs/verification.md)).
- A surface with a mockup meets the mockup's parity points ([docs/design-parity.md](docs/design-parity.md)).

With the toolchain that `rust-toolchain.toml` pins (Rust 1.98.0):

```sh
cargo fmt --check
cargo test --workspace
cargo tauten check      # tauten 2.1.0 (prebuilt release tarball or ghcr.io/tauten-dev/tauten-cli:v2.1.0)
cargo deny check        # cargo install --locked cargo-deny
```

`cargo tauten check` extracts MIR Fact Graphs into `target/tauten-v2` and checks every crate's effect budget and protocol/boundary rules against `tauten.v2.toml`. Never widen a pure (`effects = []`) crate's budget to make a check pass; shrink budgets as code moves to the edge.

For the image:

```sh
podman build -t alder:dev -f image/Containerfile .   # ends with `bootc container lint`
```

Booting it in a VM and the A → B → A drill are described in [image/README.md](image/README.md). Until Phase 0 lands those scripts, say in the pull request what you booted and what you did not.

## Send the pull request

- Name the accepted issue and any governing RFC. Use `Refs #N` in partial commits or pull requests and `Closes #N` only in the one that satisfies the issue. Do not close an implementation issue because its RFC was merged.
- Show what you exercised and what happened: a test name, a command and its output, a screenshot next to the mockup, a VM run. Distinguish observed results from checks you did not run. Do not commit logs as evidence.
- Update the documentation the change affects. For RFC work, update the RFC's `implementation` field and its registry row to match what actually landed.
- Keep build output out of the tree (`target/`, `node_modules/`, `image/output/` are ignored). Do not commit personal details or private paths.

## Licences

By contributing you agree that your contribution is licensed under the licence of the files you change: GPL-3.0-only for code, MIT for `design/tokens.json` and `crates/alder-tokens`, CC BY-SA 4.0 for artwork ([README](README.md#licences)). Do not add third-party files without their licence text.
