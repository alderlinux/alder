---
rfc: "2026-12-10-repository-and-licensing"
title: "Repository layout, licences and governance"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/1
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Repository layout, licences and governance

## Summary and motivation

Alder needs a public home that one person can keep in their head. This RFC decides how many repositories there are, what each holds, how work and decisions are tracked, and what licence each kind of file carries. The repositories are prepared with this layout; the RFC records why, so it can be accepted or changed before outside contributions make it expensive to change.

## Observable behaviour

Four public repositories under the `alderlinux` organisation:

| Repository | Holds |
| --- | --- |
| [`alderlinux/alder`](https://github.com/alderlinux/alder) | The operating system: the Rust workspace (`crates/`), the KWin and session pieces (`kwin/`, `session/`), the image recipe (`image/`), the design tokens, mockups and assets (`design/`), the documents and every RFC (`docs/`), design tooling (`tools/`), and the issue tracker for the OS and the website. |
| [`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves) | Groves, the development-environment app: its own Rust workspace, Flatpak manifest, releases and issue tracker. It ships on Flathub for any distribution, ahead of the OS. |
| [`alderlinux/alderlinux.github.io`](https://github.com/alderlinux/alderlinux.github.io) | The website, published at alderlinux.dev by GitHub Pages. |
| [`alderlinux/.github`](https://github.com/alderlinux/.github) | The organisation profile. |

Work on the operating system is an issue in `alderlinux/alder`, in a milestone that matches a roadmap phase. Website work is tracked there too, under `Website: alderlinux.dev`. Groves has its own tracker and milestones, because its users are not all Alder's. Decisions are RFCs in `docs/rfcs/`. Who decides is in `GOVERNANCE.md`.

## Claims and acceptance tests

No decision logic. Acceptance tests:

- A fresh clone of `alder` builds and tests the workspace and builds the image with the commands in the README, with no other repository checked out.
- Changing a colour in `design/tokens.json` and running the generators changes the mockup CSS, the Rust theme and every generated theme file in one commit.
- `cargo deny check` passes with the licence list in `deny.toml`.
- Every third-party file in the tree sits beside its licence text.

## Design and boundaries

### One product repository

The shell, the design system, the KWin pieces, the update service and the image change together: a token change touches the theme crate, the mockups and the image's theme files; a new shell binary touches a crate and the `Containerfile`. One repository makes that one commit, one CI run and one review. Many small repositories would add version pinning between pieces that are never released separately.

The tokens and the design sit in the same repository as the code on purpose: the mockups are the contract ([design parity](../design-parity.md)), and a contract that lives elsewhere drifts.

The website is separate because it deploys on its own schedule, has no build dependency on the workspace, and GitHub Pages serves an organisation's site from the repository named `<org>.github.io`. It copies the tokens and the images it needs from `alder` at a recorded commit.

### Why Groves has its own repository

Flathub builds an app from a repository and a tag. Groves is released before the OS exists and on its own cadence, runs on any distribution, and will receive issues from people who have never heard of Alder. It shares the design tokens (copied in at a recorded commit, as the website does), the Tauten profile and this RFC registry. It can move to an organisation of its own later if it grows a separate community.

### What would justify another repository later

- A crate published for reuse outside Alder (the tokens or `alder-ui`), if it needs its own releases.
- Per-device or variant images, if they stop being a build argument.
- Packaging for another distribution.

None exists today, and none is created until there is a release that needs it.

### Tracking and governance

Adopted from the owner's other projects: issues are the only intake; labels separate triage (`needs-triage`, `accepted`, `declined`, `blocked`, `needs-owner`, `needs-rfc`, `rfc`) from type and area; milestones hold the pickup order in their descriptions; `Later` holds work with no phase; only the owner accepts an RFC. Added for a distribution: `gate`, `risk`, `spike`, `tracking`, `design-parity` and `upstream` ([GOVERNANCE.md](../../GOVERNANCE.md)).

### Licences

| What | Licence | Why |
| --- | --- | --- |
| Code: every crate except `alder-tokens`, the image recipe, scripts, tools | **GPL-3.0-only** | See below. |
| `design/tokens.json` and `crates/alder-tokens` | **MIT** | So the design language can be reused in other projects, including ones under permissive licences. |
| Alder's artwork: the mark, wallpapers, app icons, mockups, diagrams | **CC BY-SA 4.0** | Free to share and adapt with credit; adaptations stay free. |
| Inter, Fraunces, JetBrains Mono | SIL Open Font License 1.1 | Upstream's licence; the texts are in `design/fonts/`. |
| Symbolic icons from Lucide | ISC, with MIT for the icons derived from Feather | Upstream's licence; the text is in `design/assets/symbolic/`. |
| Documentation | CC BY-SA 4.0 | As artwork. |

**Why GPL-3.0-only for code.** What was checked on 10 December 2026 from each project's repository metadata and manifests: gtk4-rs is MIT; Relm4 is Apache-2.0 or MIT; gtk4-layer-shell and its Rust bindings are MIT; libadwaita is LGPL-2.1 (GTK is LGPL as well; its metadata was not machine-readable); Podman is Apache-2.0; KWin's licence directory holds GPL-2.0-or-later and KDE's accepted GPL versions, which include version 3; Distrobox's container-side scripts are `GPL-3.0-only`.

So nothing Alder links forces a licence on it: the toolkit is LGPL and its bindings are permissive. The reasons to choose GPL-3.0-only are practical. Groves ships Distrobox's GPL-3.0-only scripts beside its own code ([Groves engine](2026-12-10-groves-engine.md)), and the same licence makes that simple. Alder's KWin effects, scripts and lock-screen theme are adapted from KDE's GPL code and are loaded by GPL programs. It is the conventional licence for a desktop shell, and it keeps anyone from shipping a closed fork of the desktop.

**Why the tokens are MIT.** The owner may adopt the design language in another project. Tokens are data and a small parser; nothing is lost by letting anyone use them.

**Names and marks.** "Alder Linux" and the mark identify this project. The artwork licence covers copying and adapting the files; it does not grant the right to present another product as Alder. "Fedora", "KDE", "GNOME", "Chrome" and "Visual Studio Code" are other people's trademarks and do not appear in Alder's branding; a derived image removes Fedora's.

**Contributions** are licensed under the licence of the files they change (inbound equals outbound). There is no contributor licence agreement.

## Compatibility and reversibility

While the owner holds all the copyright, any of these licences can be changed by the owner alone. After the first outside contribution, relicensing needs every contributor's consent. That is why this is an RFC now.

Splitting a directory into its own repository later keeps its history (`git filter-repo`); merging repositories later is harder. Starting with one is the reversible choice.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| A repository per component (shell, ui, update, image, design) | Rejected: pieces that change together would need pinning and synchronised releases. |
| The website inside `alder` | Possible with a Pages workflow. Rejected: a site deploy would share CI and history with the product, and the organisation site wants the `<org>.github.io` name. |
| MIT or Apache-2.0 for everything, as the first spike's manifest said | Simplest for reuse. Rejected for code: Groves bundles GPL-3.0-only scripts, and the KWin pieces derive from GPL code. |
| A permissive licence for libraries, GPL for binaries | Finer-grained. Rejected for now as complexity without a user, with one open case: the Podman client crate in Groves, which others could use ([Groves](2026-12-10-groves.md), question 5). |
| GPL-3.0-or-later | The independent review's suggestion for Groves. Compatible with everything above and friendlier to a future GPL. "Only" matches Distrobox's scripts exactly and keeps the decision about any later version with the project. An owner question. |
| Issues in each repository | Rejected: two backlogs for one small team. |

## Evidence and rollout

Prepared locally on 10 December 2026 and not yet published: the four repositories with licence files, templates and CI for the workspace; the labels, milestones and issues as a script. Checked: upstream licences as listed above. Not checked by a lawyer.

Remaining: a `NOTICE`-style list of third-party files if the set grows.

## Unresolved questions

1. ~~**Owner:** confirm the three licences~~ Resolved 2026-12-20: see the decision log. The licence part of this RFC is accepted.
2. Should documentation be CC BY-SA 4.0 or follow the code?
3. Does the mark need a short written usage policy before the public beta?

## Decision log

2026-12-10: Owner: Groves lives in `alderlinux/groves`, separate from the OS monorepo, with its own release cadence and the Flathub app ID `dev.alderlinux.Groves`.

2026-12-10: Owner asked for a public home on GitHub with a sensible, small set of repositories, and for the licence reasoning to be checked. This draft and the repositories were created together. Not yet accepted.

2026-12-12: Owner: Groves lives only in this repository, under `apps/groves`; `alderlinux/groves` is deleted (#342). The decision of 2026-12-10 that it has its own repository is withdrawn.

2026-12-20: Owner: the licences are accepted as drafted. Code stays **GPL-3.0-only** (it matches the Distrobox scripts Groves bundles, and is already applied in `LICENSE`, `Cargo.toml`, the README, `CONTRIBUTING.md` and `deny.toml`); the tokens and `alder-tokens` stay MIT; the artwork stays CC BY-SA 4.0. The Podman client crate gets no separate permissive licence: everything is in this repository under GPL-3.0-only, and that can be revisited if someone asks. Only the licence part is accepted; the rest of the RFC stays a draft.
