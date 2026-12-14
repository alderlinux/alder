---
rfc: "2026-12-14-groves-authority"
title: "Groves: one lifecycle writer for the command line and the cards"
status: draft
implementation: not-started
authors: [Alder-RFC]
created: 2026-12-14
updated: 2026-12-14
issue: https://github.com/alderlinux/alder/issues/956
milestone: "Apps: Groves"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: require the user bus even over SSH, with lazy graphical activation and one coordinated cutover?"
  - "Owner: keep the default commands after Terminal ships, amending its retirement plan?"
  - "Owner: approve the identity, image trust, adopted-box, consent and folder rules?"
---

# RFC: Groves: one lifecycle writer for the command line and the cards

**Draft for [#956](https://github.com/alderlinux/alder/issues/956), part of [#955](https://github.com/alderlinux/alder/issues/955).** The owner has asked for two first-class clients. Neither this contract nor its implementation is approved. Merging the draft does not unblock the work.

## Summary and motivation

Start `work` from its [card](../../design/mockups/08-groves.png) while someone runs `groves enter work`. There should be one start, one answer about whether it worked, and a shell only when `work` really is ready. Closing Groves must not interrupt a package upgrade. Opening it again should show the same job the CLI is waiting for.

Today the [windowless service](../../apps/groves/app/groves-ui/src/app.rs) still constructs a GTK window. [Entry](../../apps/groves/app/groves/src/enter.rs) starts containers independently by name; [default changes](../../apps/groves/app/groves/src/main.rs) write files directly. The [engine](../../crates/adapters/groves-engine/src/ops.rs) locks some Podman calls, not a whole operation. These gaps matter even before adding management commands. The [app architecture](2026-12-11-monorepo-and-app-architecture.md) requires one writer. This draft proposes how, not a new engine, general RPC framework, delivery channel or release gate.

## Claims and acceptance tests

Proposed properties, **not proved or tested**. Drive the proposed `groves_core::coordinator::step` around `groves_kernel::step`, plus the client reducer and entry planner, with generated event sequences and injected failures. Each negative control must break its property. Record the claims in [verification](../verification.md) before wiring in effects.

| Property | Required observation | Negative control |
| --- | --- | --- |
| `one_writer` | Only the owning coordinator issues lifecycle effects. A racing Start and entry issue at most one start for the same container. | Give entry its own start; activate two owners on separate buses against one store. |
| `late_is_inert` | A replaced owner, job, container or tab cannot receive a previous result or its continuation. | Reuse a name after removal and match by name alone. |
| `selection_survives_handoff` | Replace `work` under the same name before start or before forwarded activation: neither start nor enter the replacement. | Drop the selected container ID from the start step or door and resolve by name in Terminal. |
| `jobs_invalidate` | Every job transition advances the snapshot revision even if the grove row stays identical. | Suppress invalidation on progress, completion or cancellation when no row changes. |
| `observed_before_success` | Acceptance, optimistic state, timeout and missing exit status never establish success. | Complete on the Start reply, then fail inspection. |
| `restore_origin` | A stopped grove started for update is stopped again before success; package failure or bus loss still takes the restoration path under lock. Never stop a previously running grove. | Report success early, skip stop on package failure, or release the lock on bus loss mid-upgrade. |
| `adopted_update_is_explicit` | Only an explicit single-box request after disclosure can update an adopted box. | Queue a stopped adopted box with available updates in windowless Update all. |
| `keep_work` | Plans never delete Projects, shared roots or host Home. Only separate consent can Trash a managed private home. Cancellation cleans up only its own partial container. | Swap in a shared home, reuse a permit or clean up a name collision. |
| `entry_stays_in_place` | An explicit folder maps inside the chosen grove, falls back only when missing there, or is refused. | Substitute the current default, a sibling path or a host shell. |

Ownership and locking, Podman's target and exec semantics, mount and path checks, dialog wiring and PTY behaviour need **edge tests**. The properties concern Groves' commands, not arbitrary code run in a grove or an unrelated Podman user action.

## Observable behaviour

Parse before GTK or bus access. Bare `groves` and `groves --grove NAME` open or raise the native app through its existing door. An unknown valid name leaves the current page alone. Keep `--gapplication-service` for activation. `--help`/`-h` and `--version` work offline. Unknown commands, malformed names, missing operands and extra arguments are usage errors, never a window.

| After `groves` | Result |
| --- | --- |
| `list`, `show NAME`, `doctor` | An ordered list, one grove, or read-only diagnosis of bus, service, store and engine. No socket enablement, script installation, update check or repair as a side effect of a read. |
| `create NAME DISTRO` | A catalogue key listed in help, not an image argument. Use the card defaults: own home, Projects shared, no limit, not the default. Wait through first setup. |
| `start NAME`, `stop NAME`, `update NAME` | Wait for the observed outcome. Stop ends sessions; say so in help. Update runs the distribution's package upgrade, not an image replacement. |
| `enter NAME`, `run NAME -- PROGRAM [ARG…]` | Shell on a PTY or one program with separate output streams. Preserve the execution boundary below. |
| `default`, `default set NAME`, `default clear` | Keep the compatibility contract below, subject to owner decision. |

For the **new management commands** propose human output by default, or `--json` before the verb for one UTF-8 JSON result on stdout: `version: 1`, `command`, `result` and `error` (one of the last two is null). List returns an array of rows; show returns one row (`name`, `kind`, `state`, `default`); doctor returns component statuses; a completed mutation gives the final row. Errors carry a stable code and failed step, not translated prose. Add fields only within a version. Human results go to stdout; progress, diagnostics and suggested next actions to stderr, no terminal controls in pipes. Never dump environment, argv, credentials or raw engine logs in diagnosis, job signals or journal.

Exit 0 for a result (including ready-empty), 2 for usage, 3 for `NotFound`, 4 for unavailable bus/service, incompatible interface or startup deadline, 5 for refusal/conflict, 1 for engine, store or job failure or unknown outcome, 130 for cancellation or interrupted wait. Distinguish causes in the result. No JSON framing for help, usage errors, legacy commands or child streams.

## Design and boundaries

### One primary, two clients

Keep `groves` (edge/app) as the one owner of `dev.alderlinux.Groves` at `/dev/alderlinux/Groves`. Propose a GIO primary that registers the interface and application actions without initialising GTK. Attach `groves-ui` (edge/app) **only** on graphical activation, in that primary, not as another name owner. The native GTK/Relm4 cards subscribe to the same typed operations and snapshots locally that the CLI consumes through `groves-client` (edge/adapter). Neither client drives jobs, polls from GTK or parses the other client's output. This keeps dialog permits local. Preserve cold and forwarded activation, `show-grove`, `new-grove` and windowless `update-all` from the [desktop actions](../../apps/groves/data/dev.alderlinux.Groves.desktop). If display attachment fails, report it; do not displace a busy primary.

`groves-core` (core/domain) owns coordination, admission, the port, fake and outcomes. Keep lifecycle decisions in `groves-kernel` (kernel/kernel). Only the primary drives the closed `groves-engine` and `groves-podman` adapters (edge/adapter) for lifecycle, including starts for exports and handoffs, backup rebuilds, limits, default, definitions and history. Serialize store commits. Keep exec transport in Groves, never in Terminal. Tighten [rings](../../rings.toml) as responsibilities move; keep launch through `alder-apps` and its launcher.

- Use the user's existing session bus, including over SSH. No display needed for management or entry. Require exclusive name ownership **and** a lifetime exclusive lock in the user's canonical runtime directory to admit work and drive effects, so a second bus cannot create another writer. Missing bus, lock or runtime directory: fail with guidance to use the logged-in user's session. Never start a private bus, elevate, or fall back to local mutation.
- Hold through pending calls, jobs and cleanup. Exit after 30 seconds without a window, work or calls; a watch alone does not pin the service. On bus/name loss stop admission and drain in-flight effects under the lock, then exit. **Update restoration is the only new effect allowed during drain**: if this primary started a stopped grove for update, keep the lock, wait for any dispatched package process and restore as below. Never launch another package process or advance a queue after loss. A successor reconciles disk and Podman before accepting requests. A process crash can leave external work running: refuse conflicts until quiescence is verified. Do not infer success, replay work or blindly stop a container after restart.

### An additive Groves1 revision

Keep [Groves1](../../apps/groves/data/dev.alderlinux.Groves1.xml), propose `Version` 4. Retain all v3 signatures, signals and errors, including the ambiguous cold `List` (empty), dispatch-only Start/Stop, `OpenTerminal`, Monitor resources and Home backup's `Definitions`, `LeaveOut` and non-replacing `Rebuild`. Rebuild is **not** Create. Preserve `NotReady` where specified. No revival of `OpenEditor`. Incompatible changes require Groves2.

Extend the [port](../../crates/core/groves-core/src/port.rs), not each app. The proposed additions are:

- `Snapshot()` returns one revision with readiness, rows (including identity, kind and observed state), active jobs and recent outcomes. Every change to readiness, rows, default or jobs advances the revision and emits `Changed(revision)` while connected. This includes admission, phase and progress changes, cancellation requests, cancellation, success, failure and record expiry, even without a row change. Use that invalidation and a fresh snapshot for progress, not a second signal. `Starting` is not `Ready([])`; `Failed(cause)` is not absence of a service. Only a reconciled ready snapshot establishes an empty list or missing name.
- `CreateCurated(name, key)`, `StartJob(target)`, `StopJob(target)` and `UpdateJob(target)` return a job ID or typed refusal. `Cancel(job)` requests cancellation, not completion. `SetDefault(optional target)` replies after commit. No arbitrary command, permit, reset, removal or Trash method.

Subscribe to owner changes and invalidations **before** reading. Explicit requests may activate via the [shared client](../../crates/adapters/groves-client/src/lib.rs); preserve passive lookups. Read `Version` per unique owner. Use known members on compatible newer revisions, carry unknown states without acting on them. Missing, malformed or older support means unavailable for the new contract, not a legacy write. Pin calls to that owner. Ignore stale revisions and obsolete view requests; reread on concurrent invalidation, gaps or reconnect. Bound calls and waits off the UI thread. Propose 5 seconds per call, 45 seconds for cold readiness and 60 minutes for a management job, not latency claims or limits on child sessions. On deadline resync once and report still starting, still running or outcome unknown, not success.

### Jobs and races

The owner assigns a non-reused job serial. Clients scope it to their bus connection epoch and the service's unique owner. A new client can observe active jobs; it cannot match an old serial across an owner change. The record names the operation, pinned target, phase, measured counts and optional total, cancellability and one final outcome: success, failure with step and cause, or cancelled. Publish steps when totals are unknown ([pull evidence](../../apps/groves/docs/rfc-pull-progress.md)); never invent percentages. Keep completed records in memory for the idle interval after completion. An expired record or owner loss means unknown, not permission to retry.

Reserve the name before create; reject duplicate names, including unrelated containers. Serialize mutations per grove. Concurrent starts for the same identity join one job; an already satisfied start/stop still checks reality. Refuse other overlaps as busy. Unlike [today's queue](../../apps/groves/app/groves-ui/src/app.rs), Update all (including the windowless action) selects **managed groves only**, one at a time. Recheck the pinned identity and kind at dispatch. Match worker replies to the active job, target and step. Only complete after required writes and fresh inspection: running and ready for entry, stopped for stop, setup complete for create. The kernel's optimistic state and `Engine::wait_running` returning are insufficient.

Capture the actual pre-update state. If started for update, wait for the package process to finish even on client disconnect, then stop and verify the **same** container even on nonzero exit. Report package and restoration errors separately with observed state. If process completion or identity is uncertain, refuse a blind stop and show needs attention. After bus loss log the restoration result locally; the disconnected client's outcome stays unknown. Never interrupt a package manager ([#526](https://github.com/alderlinux/alder/issues/526)).

Closing a window or losing a client detaches it. Reopening reads the snapshot. Only creation is cancellable before commit: honour a request at a safe step, verify cleanup by the returned container ID before reporting cancelled; otherwise report failure or too late. Ctrl+C while waiting requests cancellation of one's cancellable create; otherwise detach and say the job may continue. Never automatically resend mutations on timeouts. Explicit retry rechecks identity, occupancy and current state and gets a fresh job; failed creation may resume only its own reserved definition. No durable queue or exactly-once claim across a restart.

### Identity, trust and consent

A name alone selects once from a ready snapshot. Legacy name-only commands, exports, doors and Groves1 calls cannot attest to an earlier selection. Pin a managed definition's `GroveId`, name and full Podman container ID. Require the matching Groves ID label and `manager=distrobox`, not [reconciliation's](../../crates/core/groves-core/src/reconcile.rs) name fallback. A missing container is not an invitation to recreate. An adopted box has the Distrobox label, no Groves claim and its own full container ID. Refuse ambiguous, conflicting, replaced or unverifiable targets. Reinspect before effects and use full IDs, not name lookups. A deliberate recreation preserves the managed ID but invalidates old container targets. For creation, reserve a fresh `GroveId` and bind the returned container ID before further effects.

[Definition format v1](../../crates/core/groves-core/src/definition.rs) stores the managed `GroveId`, not the container ID. A pinned request detects replacement **since selection**; a fresh lookup after restart cannot distinguish a replacement that copied the name and labels. Labels are not proof of provenance. Nor can v1 recover a lost job's pre-update state after a crash.

Only the service resolves a [catalogue](../../crates/core/groves-core/src/curated.rs) key to a reviewed registry reference. Verify the resolved image identity and use that exact image, not a second mutable tag lookup. A digest identifies content, not a trusted publisher. Show the source and sharing defaults in help and creation progress: a grove can access shared files and host integration, **not a sandbox**. No raw image, mount or export-management CLI. CLI creation refuses to reuse an existing private home; restore and an authorised retry are distinct plans. The existing custom-image GUI and restore flow do not extend CLI trust; catalogue approval and digest recording remain [#519](https://github.com/alderlinux/alder/issues/519).

- [Adoption, #528](https://github.com/alderlinux/alder/issues/528) mentions deletion but its status says never removed. Propose listing, start/stop, entry/run and explicit single-box package update with shared-home disclosure. Disclose before the request; if that is not possible, refuse the update. No automatic or bulk updates, adoption as managed, definition or mount edits, profile seeding, limits, reset, recreation, deletion or home handling. Resolve that discrepancy before changing the cards.
- Keep [Reset/Recreate](https://github.com/alderlinux/alder/issues/538) and [Delete](https://github.com/alderlinux/alder/issues/527) local to the GUI. Reset needs its dialog and keeps identity, home, Projects and options; Recreate requires verified absence and explicit action. Delete needs its own confirmation; keep home by default. Only a separate affirmative choice permits moving the verified private home to Trash, never permanent removal. Never traverse shared mounts or redirect through links. Bind consent to the displayed operation and identity; reject stale answers and ask again on retry. No `--yes`, forwarded confirmation bit or destructive CLI. The [current permits](../../crates/kernel/groves-kernel/src/lifecycle.rs) alone do not prove this binding.

### Entry and folders

Preserve `groves enter NAME` as [Terminal's](2026-12-12-alder-terminal.md) child and [exported desktop entries and wrappers](../../crates/core/groves-core/src/export.rs) as actual `groves run NAME -- …` invocations, including existing `sh -c` arguments. Check the selected target against the ready snapshot (select now for a bare name), join/start if needed, revalidate at delivery and exec only against that full container ID. Owner loss before delivery or refusal ends the request. Do not replay a child or switch to the host. Automatic **untargeted** tab fallback remains Terminal's TM2 decision.

The invoking Groves process uses only the exec side of the existing adapter after readiness, not `Engine::connect` with its installation side effects or a second start. Keep PTY input, resize, interrupts, terminal restoration and `TERM`/`VTE_VERSION` local. Pass argv after `--` unchanged; no extra shell or bus transport of program text. Preserve separate `run` stdout/stderr, no progress mixed into streams, child exit status (including nonzero), setup failure 1, usage 2. A lost status is failure, never assumed zero. An attached session does not depend on keeping the service alive.

[Handoff gap, #1008](https://github.com/alderlinux/alder/issues/1008): [Door::Terminal](../../crates/alder-apps/src/door.rs) carries a name and folder, but the [launcher](../../crates/alder-apps/src/open/launcher.rs) can already start by name and [Terminal](../../apps/terminal/app/src/groves.rs) watches by name. The [backend](../../apps/terminal/app/src/backend/mod.rs) passes only the name; `enter_spec` picks Projects or home. Neither checking identity only at spawn nor changing the host child's cwd fixes this.

Propose one typed Groves target captured from the selected row. Carry it through the `alder-apps` offer and [plan](../../crates/alder-apps/src/open/plan.rs), including `Step::StartGrove`. Any start uses `StartJob(target)` and waits for verified readiness, never legacy `Start(name)`. Preserve the same target through `Door::Terminal`, cold or forwarded activation, the pending tab's watch and the `groves enter` child. Refuse mismatches or unsupported handoffs; never downgrade a selection to a name.

Extend the shared door parser and formatter with `--expect GROVE_ID:CONTAINER_ID` (or `--expect adopted:CONTAINER_ID`) for selected groves. Groves' typed entry request formats `enter NAME` with the same expectation and optional `--folder PATH` as separate arguments. Use this formatter for Terminal and `RunInTerminal`. This additive door change needs owner approval alongside the Terminal contract; no private Terminal syntax. Plain entry keeps Projects then home. For an explicit **absolute in-grove directory**:

1. Verify the grove's actual home and bind mappings, not the port's inferred path. Allow only that home and descendants, including the `Projects` subtree mapped to the verified share when enabled. For shared-home or adopted boxes require an equally verified mapping; never assume the host's home on failed inspection. Reject another grove, relative paths, traversal, lossy conversion, link escapes, unexpected mounts or unresolved identity. [Lexical location](../../crates/core/groves-core/src/location.rs) alone is not verification.
2. Check in the target namespace at entry and set the exec working directory as data. Only a **missing** in-scope folder falls back to that grove's verified home with a visible notice on the tab's stderr before the shell. Ambiguity, permission errors or an unsafe race mean refusal. Never interpolate, `cd` by typing, create the folder or parse displayed text.

### The default and rollback

[Terminal's image plan](2026-12-12-alder-terminal.md#in-the-image) retires `groves default` with the [old helper](../../image/rootfs/usr/libexec/alder-terminal); [#377](https://github.com/alderlinux/alder/issues/377) qualifies removal if nothing else calls it. [#541](https://github.com/alderlinux/alder/issues/541) requires a live default, not a second Terminal preference. Recommend removing the helper at #377 but **retaining all three CLI forms** as a user interface. That departure needs explicit owner approval and a recorded Terminal amendment; until then retirement stands, not a promise of post-#377 compatibility.

Preserve the read-only, bus-free [store lookup](../../crates/adapters/groves-engine/src/store.rs): name plus newline and 0, nothing and 1 for absent or stale, as the [image check](../../image/check-apps.sh) expects. Set and clear require the writer, silent 0 on commit, diagnostic and 1 on failure, 2 for usage or missing HOME. Serialize with card changes and deletion. Store at most one defined ID, clear on deletion and never transfer by name. Terminal reads the port, not this helper. Keep `groves.json` v1, `default-grove`, history, exports and backup exclusions unchanged; no new persistent job format. Upgrade or roll back the whole `/usr` client/service set together after quiescing the old session; no mixed writer generations. Test A → B → A with existing data. Rollback cannot undo package changes.

## Alternatives

Leaving the worker in GTK still requires a display. A standalone offline CLI with a file lock cannot share live jobs with the cards. A separate GUI process would isolate GTK faults but require a reviewed consent channel. Revisit it if lazy graphical attachment cannot pass cold and forwarded activation. Podman supplies effects, not Groves' identities, defaults or consent policy.

## Evidence and rollout

Read at `b3fb05d`: sources linked above, [worker](../../apps/groves/app/groves-ui/src/worker.rs), [bridge](../../apps/groves/app/groves-ui/src/dbus.rs), [lifecycle properties](../../crates/kernel/groves-kernel/tests/lifecycle_props.rs), [port tests](../../crates/core/groves-core/tests/port.rs), [XML conformance](../../crates/adapters/groves-client/tests/interface.rs), [service](../../apps/groves/app/groves/tests/service.rs) and [CLI](../../apps/groves/app/groves/tests/cli.rs) tests. The service test uses a display; the CLI fixture creates a container directly. Neither demonstrates the proposed contract. No build, bus, GTK, Podman or VM run for this draft. Lazy display attachment, full-ID operations and safe working-directory resolution need real probes.

Only after owner acceptance, in [#955's delivery order](https://github.com/alderlinux/alder/issues/955). Stage the extraction and new mutations in tests until all existing writers switch together:

1. [#957](https://github.com/alderlinux/alder/issues/957): extract in place, retaining the cards. On disposable private buses race activation, remove display variables, test lock exclusion, idle expiry, work holds, loss and restart. Then attach the real window and forward a second launch.
2. [#958](https://github.com/alderlinux/alder/issues/958): land XML, port, fake and adapter together. Replay identical race, failure, version and reconnect traces; retest old callers, resources and backup. [#959](https://github.com/alderlinux/alder/issues/959): check command dispatch, pipes, redaction and output fixtures.
3. [#960](https://github.com/alderlinux/alder/issues/960): cut over all starts and default writes before exposing new mutations. Exercise stopped exported apps and real PTYs. Coordinate #1008 before [#479](https://github.com/alderlinux/alder/issues/479): test successful, absent, stale and disallowed folders, including spaces and non-ASCII, cold and forwarded. No intermediate dual-writer image.
4. [#961](https://github.com/alderlinux/alder/issues/961) and [#962](https://github.com/alderlinux/alder/issues/962): expose daily jobs and bind [card states](../../design/mockups/08h-groves-states.png), including reopen mid-job. [#963](https://github.com/alderlinux/alder/issues/963): in a disposable Alder VM create from CLI, enter via Alder Terminal, run, stop on the card, update from CLI, reverse initiators, inject interruption and compare outcomes and synthetic home/Projects markers. Check [#151](https://github.com/alderlinux/alder/issues/151) separately; a fake cannot pass the handoff.

## Unresolved questions for the owner

1. Require the user bus for management and entry (except the legacy default read), including SSH, and keep GTK local but lazy? Approve the coordinated migration and compatibility limits above?
2. Keep read/set/clear after #377 by amending the Terminal plan, or retire them together with the old helper?
3. Approve the catalogue trust boundary, identity checks through the extended Terminal door, adopted action set (especially update and deletion), local-only consent and explicit folder mapping? No destructive CLI is proposed under either answer.

## Decision log

2026-12-14: Drafted for #956. #955 records the direction: native cards and a first-class CLI sharing one lifecycle authority. The protocol, cutover, default exception and identity/consent rules are recommendations only. **Owner decision pending; keep #956 open.**
