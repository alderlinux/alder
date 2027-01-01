# AGENTS.md: working agreements for Alder Linux

Alder is a design-led Linux desktop on borrowed foundations: a Fedora `bootc`
image, KWin and Plasma's session services without Plasma's shell, GTK 4 as the
toolkit, and an Alder layer on top: the shell (taskbar, launcher,
notifications, quick settings), KWin effects and a window decoration, the lock
and login themes, the theme bridges, `alder-update`, Welcome, the installer's
front end, and Alder's own apps under `apps/`: Groves, Terminal, Settings and
Welcome. Files, the text editor and the system monitor are borrowed apps under
Alder's theme ([settled direction](docs/rfcs/2027-01-01-settled-direction.md),
1 January 2027). Groves, the app for development environments, lives in
[`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves) and ships first.
**Status: pre-alpha, Phase 0.** Built, installed, updated and rolled back in
virtual machines; a public pre-alpha ISO exists; nothing has run on real
hardware. Say so wherever it matters.

Read first: [README.md](README.md), [docs/architecture.md](docs/architecture.md),
[docs/roadmap.md](docs/roadmap.md), [docs/engineering.md](docs/engineering.md),
[GOVERNANCE.md](GOVERNANCE.md) and the [RFC registry](docs/rfcs/README.md).
The strictness profile for Rust code is [AGENTS.tauten.md](AGENTS.tauten.md);
it is generated and applies to every crate.

## Standing decisions (owner)

These are settled. Do not reopen them in a pull request; propose a change as
an RFC.

- **Alder owns what the user sees, touches and feels, and nothing underneath
  that it does not have to.** No compositor, no toolkit, no distribution
  build, no browser and no store of Alder's own.
- **Alder owns four apps: Groves, Terminal, Settings and Welcome**
  ([settled direction RFC](docs/rfcs/2027-01-01-settled-direction.md), accepted
  1 January 2027; built as the [monorepo and app architecture RFC](docs/rfcs/2026-12-11-monorepo-and-app-architecture.md)
  says, with an RFC for each app). Alder Editor, Alder Monitor and the backup
  copying engine are cut from the image and parked, with their history, in a
  separate repository; they are revisited after the first native install.
  GNOME Text Editor, a borrowed system monitor and rustic under Alder's own
  backup pages take their place. Which app fills a role is meant to be a
  small, reversible change: ask for a role, never for an app by name. Alder Files is
  frozen: in the tree, not in the image, revisited after M1; Nautilus is the
  file manager. Do not add features to a cut or frozen app. The apps live in this
  repository under `apps/` and share the crates under `crates/`. **One job,
  one app** (`design/v3.md`, principle 8): an app does its own job and hands
  the rest to the app that owns it. Calendar, Calculator, the image viewer
  and the players stay GNOME's.
- **Base:** Fedora `bootc`, tracked release by release. Fedora's kernel, Mesa
  and signed boot chain, unmodified.
- **Compositor: KWin, committed** (10 December 2026, after an independent
  review; settled again on 1 January 2027, when a proposal to move to niri was
  declined). Plasma's shell (`plasmashell`) is never started. Plasma's services
  (PowerDevil, KScreen, the portals, the polkit agent) stay. There is no second
  compositor and none is planned; no niri, no cosmic-comp. COSMIC and libcosmic
  are dropped entirely. One thing reopens this: KWin failing suspend, several
  monitors or the lock screen on the owner's own hardware at M1. Alder's own
  KWin effects and window decoration are parked (provisional, owner reviews
  later).
- **Shell: GTK 4 on gtk4-layer-shell, in Rust** (gtk4-rs and Relm4): the
  taskbar, the launcher, notifications and quick settings. The lock screen,
  the login screen and the window switcher use KWin's and Plasma's
  mechanisms, themed in QML. GPUI is only a later challenger for the taskbar.
- **Apps:** Alder's own apps are GTK 4 and libadwaita in Rust. The terminal
  is Alder Terminal, on VTE and nothing else: no Ghostty and no libghostty
  anywhere (12 December 2026). **Borrowed, themed:** the file manager is
  Nautilus, the text editor is GNOME Text Editor and the system monitor is a
  borrowed libadwaita one, each under Alder's colours, type and icons and
  nothing structural (1 January 2027; this replaces the "no stand-ins" rule of
  12 December). The store is Bazaar, the browser is Chrome and
  VS Code is offered for development, as far as their licences allow. Flatpak
  for other people's graphical apps. Proprietary software is never baked into
  the image.
- **Development happens in groves.** Groves lives in `apps/groves` (imported
  12 December 2026) and ships in the Alder image; Flathub is parked. Only
  Groves talks to Podman, through its API, and it never runs the `distrobox`
  command; everything else reaches groves through `groves-client`. A grove's home is
  `~/Groves/<name>`. There is no Homebrew and no package manager on the host.
- **Configuration is plain text** ([RFC](docs/rfcs/2026-12-12-config-in-dotfiles.md),
  12 December 2026). Every setting Alder owns, the desk's and each Alder
  app's, is a TOML file under `~/.config/alder/`, read and written through
  `alder-config`. No GSettings schema and no dconf key of Alder's own. The
  files KDE, KWin and GTK read are derived from it and never the source. State
  (window sizes, history, recents) is not configuration and stays under
  `~/.local/state`.
- **Names are `dev.alderlinux.*`:** application ids, D-Bus names and
  interfaces, desktop files and icons. Every bus name the workspace serves
  has one owning crate, listed under `[bus]` in `rings.toml`.
- **Logging is `tracing` to the journal, through `alder-log`**
  ([docs/engineering.md](docs/engineering.md), "Logging"). A binary calls
  `alder_log::init` first; rings 0 and 1 do not log. No `println!`,
  `eprintln!` or `dbg!` outside the listed command-line entry points.
- **Starting a process is listed.** Only the crates under `[spawn]` in
  `rings.toml` use `std::process::Command`, each with its reason.
- **Rust is a strong preference for what Alder writes**, not a rule about what
  it reuses. The pieces that live inside KWin and Plasma are QML and
  JavaScript, kept small and free of logic; the window decoration, if it is
  built (it is parked), is a fork of Breeze's in C++, because KWin offers no
  other way to round a corner. Design tooling under `tools/` is JavaScript and is not part of the
  product.
- **The mockups are the contract** ([design parity](docs/design-parity.md)).
  Whatever a milestone's mockups show must ship in that milestone. Design
  language v3 is in `design/`: `v3.md` (the language and its decisions),
  `milestones.md` (each milestone's images with their acceptance points) and
  `mockups/`. An issue that builds a surface links its image and carries the
  points it owes. What v3 does not draw (lock and login, the decorated frame,
  several monitors, most error states) is drawn before it is built.
- **Polish is planned work with budgets** ([polish programme](docs/rfcs/2026-12-10-polish-programme.md)):
  named reference machines, the text lab, latency and motion budgets. A
  milestone that misses a budget on reference hardware does not close.
- **Theming promises colours, fonts, icons and cursors for other people's
  apps, and nothing structural.** libadwaita, GTK 4 and GTK 3 are high
  priority; third-party Qt apps are a small, later item outside the MVP.

## Engineering

- **Tiers and layers** ([docs/engineering.md](docs/engineering.md)). Every
  crate declares a Tauten tier (`kernel`, `core` or `edge`) and a layer in
  `[package.metadata.tauten]`. A crate may depend on a workspace crate of its
  own or an earlier layer only. A new crate declares both in the change that
  adds it, and gets a row in the crate map.
- **Decisions are pure.** What the taskbar shows, whether an update may be
  staged, which notifications are visible: each
  is a total function in `alder-kernel` (`no_std`, no dependencies) or a
  sans-IO machine in a `core` crate (`step(state, event) -> (state, command)`).
  D-Bus, bootc, KWin's interfaces, the clock, the filesystem, GTK and Relm4
  live in `edge` crates and reach the core only as parameters and events.
- **Presentation presents.** A GTK component maps a view model to widgets
  and events to messages. It keeps no state it cannot rebuild and decides
  nothing. No gtk4-rs or Relm4 type appears in a `kernel` or `core` crate.
  QML in `kwin/` and `session/` holds no logic, and its constants are
  generated from the tokens.
- **Nominal types.** Identifiers and units are newtypes, never bare integers
  or strings: `WindowId`, `DesktopId`, `AppId`, `OutputId`,
  `NotificationId`, `ImageDigest`, `Logical<T>` and `Physical<T>` pixels,
  `Scale`. Parse at the edge, carry the type inward. A handle from KWin is
  valid only for the connection that issued it.
- **Proofs and properties first for decision logic.** New or changed decision
  logic states its claims before it is wired in: a Lean theorem over the
  Aeneas translation of the kernel function with a mutant that must break it,
  a TLA+ model with a calibrated negative for an interleaving, or at the very
  least a property test. The claims are listed in
  [docs/verification.md](docs/verification.md). Say exactly what was proved,
  what was tested and what was not run; never round up.
- **`cargo tauten check` passes before you report a task done.**
  `tauten.v2.toml` locks every pure crate to `effects = []` and bounds each
  crate's MIR effect footprint (enforced by Lean-proved `tauten-analyzer-kernel`
  in tauten 2.1.0). Fix the site; do not widen a pure crate's budget. No
  `unwrap` or `expect` in production code, and no unchecked indexing, lossy
  casts or unchecked arithmetic in `kernel` crates (`overflow-checks = true`
  stays on workspace-wide). Exceptions are `#[expect(lint, reason = "...")]` on
  the smallest item, and never in a kernel crate.
- **Supply chain.** `cargo deny check` passes. A new dependency, git source or
  licence is a reviewed change to `deny.toml` with the reason. rustls only.
- **Pinned upstreams.** The Plasma and GTK versions in the image move on a
  schedule, in a change of their own, after the session drills pass.
- **Measure, do not guess.** A claim about latency, frames, memory or power
  comes with a measurement on a reference machine, or says it is a proposal.

## Build and test

Run the unified local gate before pushing:

```sh
cargo xtask gate                    # fast parallel pre-push gate (fmt, xtask structural checks, release/asset checks, first-boot, notices, TLA+)
cargo xtask gate --full             # fast lanes + workspace tests, clippy, and Tauten
cargo xtask gate --list             # show every lane and its mode without running
image/vm/dev-build.sh test --locked --workspace  # run cargo in CI's Fedora 45 container (GTK 4 / libadwaita / VTE)
```

Individual checks and build commands:

```sh
cargo fmt --check
cargo test --workspace
cargo tauten check                  # tauten 2.1.0 (tauten.v2.toml; uses isolated target/tauten-v2 on nightly-2026-09-17)
cargo deny check
cargo xtask graph                   # the ring rules; any finding fails
cargo xtask spawn --deny            # only [spawn] crates start a process
cargo xtask logging --deny          # no println!/eprintln!/dbg! outside the entry points
cargo xtask refcell --deny          # no RefCell borrow held across a scrutinee body
cargo xtask taste tokens            # no literal colour, radius, duration or font
cargo xtask claims                  # the claim bookkeeping of docs/verification.md
cargo clippy --workspace --all-targets -- -D warnings
podman build -t alder:dev -f image/Containerfile .
node tools/build-tokens.mjs         # after editing design/tokens.json
```

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs these in
lanes chosen by what a change affects, and one check, `gate`, passes when
every lane passed or was skipped on purpose. All of them are blocking. CI builds the image on every change to it
and runs the update drill in a VM. Build output goes to ignored directories
(`target/`, `node_modules/`, `image/output/`). A debug build of the workspace
is large; prefer `-p <crate>` while iterating.

## The image

- [`image/Containerfile`](image/Containerfile) is the whole operating system.
  Once it builds, every change to it is a small diff against something that
  works, and must keep `bootc container lint` passing.
- `/usr` is the image; `/etc` is merged per deployment; `/var` and `/home`
  are machine state and are only populated from the image on first install.
  Ship defaults under `/usr`, never by writing into `/var` at build time.
- Packages come from Fedora's repositories. A third-party repository, a COPR
  or a build stage needs an RFC or an accepted issue that says why.
- Never bake in anything that may not be redistributed. Proprietary drivers, firmware and codecs whose licences allow redistribution are accepted, from Fedora, RPM Fusion and negativo17 only (see [docs/redistribution.md](docs/redistribution.md)). Software that cannot be redistributed is
  installed on the user's machine, by the user's choice, from its vendor.
- Fedora, KDE and GNOME are trademarks: none appears in Alder's branding.

## Design

- [`design/tokens.json`](design/tokens.json) is the single source of truth
  for colour, shape, type and motion. Never hard-code a value that a token
  holds. Every theme file Alder ships is generated from the tokens by
  `alder-theme-bridges`, so a colour changes in one place.
- An issue that builds a surface links its mockup and copies the mockup's
  parity points into its acceptance criteria. Label it `design-parity`.
- No structural theming of third-party widgets: it breaks apps.

## The project flow

Alder follows the flow of the tauten repository, from "why build it" to
checked code and back. The method and its skills live there, under `skills/`:
`project-flow`, `world-charter`, `objective-check`, `rust-architecture` and
`second-opinion` (on `main`; not in a release yet). `skills/project-flow` says
which step a piece of work is at: read it before new work.

- **Brief:** none of its own. Standing in: the
  [settled direction RFC](docs/rfcs/2027-01-01-settled-direction.md) (accepted)
  and [one machine first](docs/rfcs/2026-12-22-one-machine-first.md) (a draft).
- **Inventory:** [docs/world-inventory.md](docs/world-inventory.md), read at
  `4d985af0`.
- **Charter:** [docs/world-charter.md](docs/world-charter.md). Accepted by
  the owner on 1 January 2027, as proposed.
- An agent never records a proposal as the owner's answer.
- An agent never accepts an RFC.
- An agent never removes a feature on its own.

## Work, issues and RFCs

- All work is a GitHub issue in a milestone, Groves' included. A commit that does it names the
  issue (`Refs #N`, `Closes #N` on the last). Close an issue only when the
  outcome is on `main`; never close one to make a count.
- Decisions that are costly to reverse are RFCs in `docs/rfcs/`
  ([process](docs/rfcs/README.md)). Agents draft RFCs; **only the owner
  accepts or rejects one.** An `accepted` issue does not authorise
  implementing a draft RFC.
- A gate or a spike closes with a written answer and its evidence.
- **Upstream first.** A defect in KWin, Plasma, GTK, Fedora, bootc, Flatpak,
  Podman or VTE is reported and fixed there. Alder carries a patch only with an `upstream`
  issue that links the report and says when the patch is dropped.
- Update the affected documentation in the same change. The website may
  describe only what has been exercised; anything else is labelled planned.

## The apps work queue

Alder's own apps (Groves, Terminal, Settings and Welcome) and
the shared crates under them are built from a queue of issues that several
agents work at once: Alder's own agents and outside ones such as Astra. The
plan is the [monorepo and app architecture RFC](docs/rfcs/2026-12-11-monorepo-and-app-architecture.md),
accepted by the owner on 12 December 2026, and each app's own RFC in the
[registry](docs/rfcs/README.md): read the app's RFC before its issues. An
issue in this queue needs no `accepted` label. Everything else in this file
applies unchanged.

- **Where the work is.** The milestones, in order (rebuilt on 1 January 2027;
  the `Apps: ...` milestones are gone): `1 · Cut and consolidate`,
  `2 · M1: native install on the owner's machine`,
  `3 · Palette, shortcut guide and the adopted ideas`, `4 · Living in it`, then
  `Parked`. Each milestone's description holds the pickup order, and the
  start-here issue ([#1579](https://github.com/alderlinux/alder/issues/1579))
  names the first jobs. Every issue is one pull request and states its goal, mockups, crates
  and tier, acceptance, what is out of scope, and a line
  `Blocked by: #A, #B` or `Blocked by: nothing`.
- **Who builds what** (owner direction, 12 December 2026). The foundation is
  built by Alder's own agents: the shared crates under `crates/`, the
  `alder-ui` kit, `tools/` and `xtask`, the ring rules, tokens and theme,
  Groves and its port, the image and the shell. Outside agents build apps
  only, under `apps/`, so no foundation issue is `astra-ok`. Contract first:
  the part of a shared crate that apps build against (its types, ports and
  fakes) is its own issue and lands before the full implementation, and an
  app issue is blocked by the contract, not by the implementation, wherever
  that is sound. An app issue's "Builds against" section names the contracts
  and fixtures it uses. An outside agent that finds a contract missing does
  not build it: it files an issue and takes another app issue.
- **One job, one app** (`design/v3.md`, principle 8). An app does its own
  job and hands the rest to the app that owns it, through that app's command
  or D-Bus interface; logic two apps need goes in one shared crate. An issue
  that seems to need a second copy of another app's job gets a `needs-owner`
  issue, not the copy.
- **Labels.** `ready`: every blocker is closed. `astra-ok`: independent and
  safe for an outside agent. `claimed`: someone is on it. `foundation` and
  `app:<name>` say which part it belongs to.
- **Choosing.** Take an open issue that is `ready` and not `claimed`, earliest
  milestone first, then the order in the milestone's description. An outside
  agent takes only issues that are also `astra-ok`. Alder's own agents take
  the `ready` issues without `astra-ok` first, since nobody else can.

  ```sh
  gh issue list --label ready --label astra-ok --search "-label:claimed sort:created-asc" --json number,title,milestone
  ```
- **Claiming.** Every agent here acts through the same GitHub account, so an
  assignee says nothing. Before any work: add the `claimed` label and comment
  `Claimed by <agent name>. Branch: <issue>-<slug>`. Then read the issue's
  comments again. If an earlier claim is there, yours lost: comment
  `Withdrawn by <agent name>` and choose another issue. Never start, push to
  or "help with" an issue or a branch another agent has claimed.
- **Working.** One branch per issue, named `<issue>-<slug>` (for example
  `312-xtask-graph`), from the current `main`. One issue per pull request,
  with `Closes #N`. Stay inside the issue: what it lists as out of scope, and
  anything you find on the way, becomes a new issue, not more diff.
- **Merging.** For this queue the owner has authorised an agent to
  squash-merge its own pull request once CI is green and the template's "What
  was exercised" says what was and was not run. Never with `--admin`, and never
past a failing or missing `gate`. Do not merge anyone else's.
- **Afterwards.** Remove `claimed` if the issue did not close, and run
  `.github/scripts/ready-sweep.sh --apply`, which sets `ready` on every issue
  whose blockers are now closed.
- **Letting go.** If you stop without finishing, comment
  `Released by <agent name>` with the state of the branch, and remove
  `claimed`. A claim with no pushed branch after 24 hours may be released by
  anyone, with a comment.
- **When stuck.** A failure you cannot fix within the issue (a broken tool, a
  blocker that turned out not to be done, a mockup that cannot be built as
  drawn) is filed as a new issue with what you saw, linked from the one you
  were on; release the claim and move on. A question only the owner can
  settle gets `needs-owner`.
- **Not for outside agents, unless the issue itself is `astra-ok`:** the
  image and `image/`, KWin and the shell's crates, `groves-*` crates,
  `design/` (the design owner's), and whatever another agent's open pull
  request is changing. The label decides, not the path.
- The GTK crates need Fedora's libraries. `image/vm/dev-build.sh <cargo args>`
  runs cargo in the Fedora container CI uses, for example
  `image/vm/dev-build.sh test --locked --workspace`.

## This is a public repository

Never commit personal details, private paths, tokens or internal notes. Use
example data in fixtures and mockups. Do not put personal or project-private
details in requests to outside services.
