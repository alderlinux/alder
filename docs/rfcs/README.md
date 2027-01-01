# Alder RFCs

Start with a [GitHub issue](https://github.com/alderlinux/alder/issues). Issues track the problem, the work and closure; [milestones](https://github.com/alderlinux/alder/milestones) group accepted work in the order of the [roadmap](../roadmap.md), or `Parked` when it waits. An RFC records a design and why it was chosen. Neither an issue nor an RFC is a release receipt.

## When to write an RFC

Use an RFC for:

- what goes into the image and where it comes from: the base, a third-party repository, a default app, anything proprietary;
- a contract a user or an installed machine can notice: the update and rollback flow, signing and channels, a file format Alder persists, an action in Groves, a default;
- new or changed decision logic: what is shown, allowed, staged, deleted or refused. Its claims come first;
- a platform choice that would be costly to undo: the compositor, the toolkit, a protocol, a dependency that limits future design;
- a budget or a default that a milestone can fail on: latency, frame pacing, what a reference machine must do;
- a promise about what Alder controls in other people's apps;
- an exception to a rule in [AGENTS.md](../../AGENTS.md).

A bug fix that restores the existing contract, a refactor that keeps behaviour, dependency upkeep, a documentation correction and CI plumbing need only an issue and a commit that names it. See [Contributing](../../CONTRIBUTING.md) and [Governance](../../GOVERNANCE.md), including the [private security reporting route](../../SECURITY.md).

## Propose and decide

1. Find or open the issue. The owner triages it; `needs-rfc` means the design must be reviewed before implementation.
2. Copy [0000-template.md](0000-template.md) to `YYYY-MM-DD-kebab-title.md`. Use the drafting date, not a serial number; keep the filename on retitle. Link the issue both ways, apply `rfc` and add a registry row below.
3. Put claims **before** the design for decision logic: the kernel function, the theorem or property, the mutant that should break it, and what is merely assumed or tested at the edge. An RFC cannot waive the [engineering rules](../../AGENTS.md).
4. Cite what you rely on. A fact about another project, a licence or a tool says how it was checked: fetched and read, probed, or not verified. An RFC that rests on an unverified fact says so and names the check.
5. Only the owner accepts or rejects a proposal. Merging a draft is not acceptance. Record the decision and rationale in the dated decision log. Keep rejected and superseded records; link replacements in both directions.
6. Implementation pull requests use `Refs #N`, or `Closes #N` for the final delivered scope. Update the RFC's implementation state, as-built notes and registry row in that pull request. Split independent work into linked issues; do not keep a second backlog here.

## Frontmatter

| Field | Meaning |
| --- | --- |
| `rfc`, `title` | Filename stem and heading text (`# RFC: Title`). |
| `status` | `draft`, `accepted`, `rejected` or `superseded`. A replacement must be accepted before it supersedes a decision. |
| `implementation` | `not-started`, `in-progress`, `partial`, `complete`, `removed` or `n/a`. Describes the agreed scope, not whether the document was merged. |
| `authors`, `created`, `updated` | Authors, drafting date and last material revision (`YYYY-MM-DD`). |
| `issue`, `milestone` | Tracking issue URL and its milestone title; `null` when no milestone is assigned. |
| `supersedes`, `superseded_by`, `blocked_on` | Lists of RFC IDs, or for blockers, issue URLs or specific owner questions. |

Frontmatter is authoritative for RFC status and implementation. GitHub is authoritative for issue state and scheduling.

## History

This workflow follows the one used in the owner's other projects (issues and milestones for work, dated RFC files with frontmatter for decisions, owner-only acceptance), adapted for a distribution: "proof obligations" became "claims and acceptance tests", and RFCs cite how each outside fact was checked.

The first RFCs were drafted together on 10 December 2026 from the project's founding plan and the owner's decisions of 9 and 10 December. Later the same day an independent review of the plan changed the desktop platform and the toolkit; the owner approved it, one RFC was rejected ([COSMIC as the platform](2026-12-10-cosmic-platform.md)) and four were added. Each RFC records, in its decision log, which parts the owner has already decided as direction and which are the drafter's proposal. **The original proposals other than COSMIC remain drafts.** Later accepted RFCs change parts of the original plan without accepting the other proposals. The registry records each decision separately ([owner questions, #15](https://github.com/alderlinux/alder/issues/15)).

On 31 December 2026 three RFCs proposing a change of compositor and the removal of most of Alder's apps were marked accepted and seven earlier ones marked superseded. After two independent reviews the owner withdrew that direction the next day. [The settled direction](2027-01-01-settled-direction.md) records what was decided, restores four of the seven and supersedes the other three together with the three of 31 December.

RFCs for Groves live here too, so the project has one registry; Groves' work is tracked here, under the [`app:groves` label](https://github.com/alderlinux/alder/issues?q=is%3Aissue+label%3Aapp%3Agroves).

## Registry

Creation order. For the [public ISO path](../roadmap.md#from-private-installation-to-a-public-download), compare [installed evidence](../evidence/first-boot/deployment.md) with the base, KWin, GTK, app defaults and release drafts. A VM boot does not accept a draft or establish a signed release.

| RFC | Decision | Implementation | Tracking issue |
| --- | --- | --- | --- |
| [Repository layout, licences and governance](2026-12-10-repository-and-licensing.md) | draft | in-progress | [#1](https://github.com/alderlinux/alder/issues/1) |
| [Engineering discipline and crate layering](2026-12-10-engineering-discipline.md) | draft | in-progress | [#2](https://github.com/alderlinux/alder/issues/2) |
| [Fedora bootc base image and the update model](2026-12-10-base-image-and-updates.md) | draft | in-progress | [#3](https://github.com/alderlinux/alder/issues/3) |
| [COSMIC as the platform: compositor, toolkit and the shell's process model](2026-12-10-cosmic-platform.md) | rejected | n/a | none |
| [KWin as the platform: compositor, session services and what Alder writes inside them](2026-12-10-kwin-platform.md) | draft | in-progress | [#4](https://github.com/alderlinux/alder/issues/4) |
| [The shell and Alder's apps in GTK 4, in Rust](2026-12-10-gtk-shell.md) | draft | in-progress | [#5](https://github.com/alderlinux/alder/issues/5) |
| [Theming tiers and theme bridges: one look across toolkits](2026-12-10-theming-tiers.md) | draft | in-progress | [#6](https://github.com/alderlinux/alder/issues/6) |
| [Default apps: packaging and first-session choices](2026-12-10-default-apps.md) | draft | partial | [#7](https://github.com/alderlinux/alder/issues/7) |
| [Default browser: Google Chrome without redistributing it](2026-12-10-default-browser.md) | draft | in-progress | [#8](https://github.com/alderlinux/alder/issues/8) |
| [VS Code by default, attached to groves](2026-12-10-vscode.md) | draft | in-progress | [#9](https://github.com/alderlinux/alder/issues/9) |
| [Groves: development environments as a product, shipped first](2026-12-10-groves.md) | draft | in-progress | [#10](https://github.com/alderlinux/alder/issues/10) |
| [Groves engine: Podman's API, Distrobox's container scripts and the Flatpak sandbox](2026-12-10-groves-engine.md) | draft | in-progress | [#11](https://github.com/alderlinux/alder/issues/11) |
| [Notification model: a service that remembers, a presenter that can restart](2026-12-10-notification-model.md) | draft | partial | [#12](https://github.com/alderlinux/alder/issues/12) |
| [Releases, channels and signing](2026-12-10-releases-and-signing.md) | draft | in-progress | [#13](https://github.com/alderlinux/alder/issues/13) |
| [The polish programme: finish, measured on named hardware](2026-12-10-polish-programme.md) | draft | not-started | [#14](https://github.com/alderlinux/alder/issues/14) |
| [Back up and restore a grove: one file in a folder you choose](2026-12-11-grove-backup.md) | superseded by [Home backup](2026-12-12-home-backup.md) | n/a | none |
| [One monorepo: rings, shared crates and how an Alder app is built](2026-12-11-monorepo-and-app-architecture.md) | accepted | in-progress | [#292](https://github.com/alderlinux/alder/issues/292) |
| [Home backup: a plain copy of Home on a drive you choose, and your groves rebuilt on restore](2026-12-12-home-backup.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | partial | [#305](https://github.com/alderlinux/alder/issues/305) |
| [Configuration is plain text in ~/.config/alder](2026-12-12-config-in-dotfiles.md) | accepted | in-progress | [#592](https://github.com/alderlinux/alder/issues/592) |
| [Alder Monitor: a grove is never a black box](2026-12-12-alder-monitor.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | partial | [#288](https://github.com/alderlinux/alder/issues/288) |
| [Alder Terminal: VTE with Alder's skin, groves first](2026-12-12-alder-terminal.md) | accepted | in-progress | [#297](https://github.com/alderlinux/alder/issues/297) |
| [Alder Editor: the everyday editor, where no edit is lost](2026-12-12-alder-editor.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | partial | [#296](https://github.com/alderlinux/alder/issues/296) |
| [Alder Files: calm, and it knows what a developer's folders are](2026-12-12-alder-files.md) | accepted (frozen by [The settled direction](2027-01-01-settled-direction.md)) | partial | [#298](https://github.com/alderlinux/alder/issues/298) |
| [Groves: one lifecycle writer for the command line and the cards](2026-12-14-groves-authority.md) | accepted | in-progress | [#956](https://github.com/alderlinux/alder/issues/956) |
| [Alder Settings: one place, what it owns and what it only shows](2026-12-22-alder-settings.md) | draft | in-progress | [#1368](https://github.com/alderlinux/alder/issues/1368) |
| [Boot health: an update that cannot reach the desk goes back by itself](2026-12-22-boot-health-and-rollback.md) | draft | in-progress | [#1369](https://github.com/alderlinux/alder/issues/1369) |
| [One machine first: outcome milestones, the owner's machine as the reference, and exits without strangers](2026-12-22-one-machine-first.md) | draft | in-progress | [#1370](https://github.com/alderlinux/alder/issues/1370) |
| [Native VS Code in user space, without Flatpak or a Podman shim](2026-12-27-native-vscode.md) | accepted | complete | [#1520](https://github.com/alderlinux/alder/issues/1520) |
| [groves-init: a static Rust container init for curated groves, removing the Distrobox runtime dependency](2026-12-27-groves-init.md) | accepted | complete | [#1518](https://github.com/alderlinux/alder/issues/1518) |
| [Targeted formal verification for data-safety kernels, and pragmatic fileops and backup hardening](2026-12-27-core-verification-and-fileops-hardening.md) | accepted | partial | [#1516](https://github.com/alderlinux/alder/issues/1516) |
| [Monorepo consolidation and alder-ui parity for the fixed core app suite](2026-12-27-monorepo-consolidation-and-ui-parity.md) | accepted | complete | [#1515](https://github.com/alderlinux/alder/issues/1515) |
| [Shoulders of giants: pragmatic adapter upgrades, bug fixes and dead-code removal](2026-12-27-shoulders-of-giants-adapter-upgrades.md) | accepted | complete | [#1514](https://github.com/alderlinux/alder/issues/1514) |
| [Unified system updates: silent background staging, clean next-reboot apply, and one Settings control plane](2026-12-27-unified-system-updates.md) | accepted | complete | [#1517](https://github.com/alderlinux/alder/issues/1517) |
| [Visual crispness and materials: typography pipeline, WCAG & dark-mode tokens, concentric geometry, and blur discipline](2026-12-28-visual-crispness-and-materials.md) | accepted | complete | [#1542](https://github.com/alderlinux/alder/issues/1542) |
| [World model (M_alder), desktop completeness basis (B_alder), empirical audit, and strategic interaction-model paths](2026-12-31-world-model-and-desktop-completeness-basis.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | n/a | [#1568](https://github.com/alderlinux/alder/issues/1568) |
| [Replace headless KWin with niri and introduce alder-desk (the coupled H_desk / M_desk control plane)](2026-12-31-niri-compositor-and-desk-control-plane.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | n/a | [#1568](https://github.com/alderlinux/alder/issues/1568) |
| [Four-stratum persistence (bootc + gripsack + declarative groves + rustic), ownership ladder, and commodity app decommissioning](2026-12-31-ownership-ladder-and-app-decommissioning.md) | superseded by [The settled direction](2027-01-01-settled-direction.md) | n/a | [#1568](https://github.com/alderlinux/alder/issues/1568) |
| [The settled direction: KWin and the GTK shell stay, three apps are borrowed and their own versions parked, Files is frozen, five ideas are adopted](2027-01-01-settled-direction.md) | accepted | not-started | [#1570](https://github.com/alderlinux/alder/issues/1570) |
