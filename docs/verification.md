# Verification: what is proved, what is tested, what is not run

Alder states exactly how strong each guarantee is. **Proved** means a Lean 4 theorem over the Aeneas translation of the Rust that ships, audited for axioms, with a source mutant that must break it. **Modelled** means a TLA+ model checked by TLC, with a negative configuration that must fail. **Property-tested** means a generated-input test. **Tested** means examples. **Not run** means exactly that. A weaker word is never rounded up to a stronger one.

The method is the one in [engineering.md](engineering.md): decisions live in `alder-kernel` as total functions; protocols are machines; theorems are about the shipped code, never a hand-written copy. Work on these claims is tracked by the verification epic and issues labelled `needs-proof`.

## Status

| Area | Today |
| --- | --- |
| Window model and taskbar | Property-tested in `alder-shell-model` (21 tests, 7 properties: partition, single focus, stable titles, click targets and cycling, determinism, rebuilt-equals-watched, pin invariants). Not yet in the kernel; nothing proved. |
| Updates, Groves, notifications, units | Not written. |
| Budgets (latency, frames, idle) | Proposed, never measured. |
| Proof toolchain | Not set up. A Phase 0 issue. |

## Claims

Each claim names the function it is about, what it says in plain words, and how it will be established. Names are provisional until the code exists.

### Windows and the taskbar: a restart loses nothing

`alder_kernel::windows::{apply, rebuild, view}`

| Claim | Statement | How |
| --- | --- | --- |
| S1 `rebuild_equals_history` | For every sequence of valid window events, the view of the model that applied them all equals the view of a model rebuilt from KWin's final snapshot. This is the restart rule as a theorem. | Proved. Property-tested today. |
| S2 `stale_handle_inert` | After a connection reset, no action the model returns names a window handle from the old connection. | Proved |
| S3 `apply_total` | `apply` returns for every state and event, including events naming unknown windows; it never panics. | Proved (totality; subsumes the arithmetic and indexing findings) |
| S4 `focus_unique` | At most one app is shown focused, and it owns the focused window. | Proved |
| S5 `pinned_order_stable` | Opening and closing windows never reorders pinned apps. | Property-tested (`s5_pinned_order_stable`) |

### Updates: A → B → A never strands the machine

`alder_kernel::update::step`, driven by `alder-update-core`

| Claim | Statement | How |
| --- | --- | --- |
| U1 `verify_before_stage` | The machine emits `Stage(d)` only after it has received `Verified(d)` for the same digest `d`. | Proved |
| U2 `known_good_retained` | In every reachable state there is a deployment that has booted successfully, and no command the machine emits removes or unpins it. Staging B never costs the ability to boot A. | Proved as a step invariant; modelled with reboot and power loss between any two steps |
| U3 `interrupt_is_safe` | From any downloading or verifying state, `Interrupted` leads to a state whose booted deployment and rollback target are unchanged. | Proved |
| U4 `rollback_not_reoffered` | After a user rollback from `d`, the machine does not offer `d` again until a different, newer digest is published or the user asks explicitly. | Proved |
| U5 `one_notification` | Each staged digest raises at most one "ready" notification. | Proved |
| U6 `step_total` | `step` returns for every state and event. | Proved |
| U7 the drill | A → B → A in a VM with a file surviving both transitions and an interrupted download leaving A usable. | Tested on a real image (the Phase 0 drill, then CI) |

What is assumed, not proved: that bootc does what its commands say, that the registry serves the bytes the digest names, and that cosign verification is sound. These are named conditions on the claims.

### Groves: resetting a grove never deletes your work

`groves_kernel::{step, reconcile}`, plans and the container specification in `groves-core`, in [`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves). The claims are stated in the [Groves](rfcs/2026-12-10-groves.md) and [Groves engine](rfcs/2026-12-10-groves-engine.md) RFCs and tracked in Groves' own repository.

| Claim | Statement | How |
| --- | --- | --- |
| P1 `reset_keeps_home` | No plan for Reset, Recreate, Update or a limits change contains a request that removes or replaces the grove's home or a shared folder. | Proved |
| P2 `delete_needs_permit` | A request that removes a container is emitted only for a Delete event carrying a confirmation for that `GroveId`; moving the home to Trash needs a second, separate confirmation. The confirmations are types only the dialog can construct. | Proved |
| P3 `home_is_confined` | A grove's own home is under the groves root, is never the user's host home, and is not shared by two groves. | Proved for the path decision; the filesystem is tested |
| P4 `identity_preserved` | Reset and Recreate yield the same `GroveId`, name, home and shared folders with a new container. | Proved |
| P5 `default_is_live` | The default grove is an existing grove or none; deleting the default clears it. | Proved |
| P6 `lifecycle_closed` | Every state has a defined result for every event, and the card offers exactly the actions the machine accepts in that state. | Proved; the interface derives its buttons from the machine |
| P7 `requests_are_typed` | Every engine request is built from typed values. A name, an image reference and a path are never interpolated into a shell string. | Compiler-enforced by the request type; property-tested |
| P8 `adopted_is_untouched` | No plan changes the definition, mounts or home of a container Groves did not create. | Proved |
| P9 `location_in_grove_iff_under_root` | `groves_core::locate` is total (it reads no filesystem and never fails), and a path is in a grove exactly when, after `.` and `..` are resolved, it lies under `<groves root>/<name>` for a valid grove name; every other path is in no grove. | Property-tested against an independent model (`tests/port.rs`, `p9_`); not proved. The RFC calls this claim P3, which this table already uses for `home_is_confined`. |
| GL3 `memory_current_reads_back_exactly` | The Limits sheet judges a new limit by the grove's cgroup `memory.current`, read inside the grove through the Podman API; the text of that file reads back as exactly the number written, and an empty, signed, non-numeric or overflowing text is unknown (`None`, and the sheet then warns and asks), never zero. | Property-tested (`gl3_memory_current_reads_back_exactly`); the figure against the host's own `memory.current` of the container is checked by the e2e round trip on both Podmans. Not proved. |
| GL1 `warns_whenever_limit_is_below_use` | The Limits sheet reaches `change_limits` only when its memory limit is no limit, is at or above the grove's use, or the grove is stopped, or the person has confirmed the warning "This grove is using 1.2 GB. A 512 MB limit will stop it."; a running grove whose use is unknown is warned too, never assumed safe. | Property-tested over all sizes (`gl1_warns_whenever_limit_is_below_use`, `gl1_the_boundary_is_the_use_itself`, `gl1_apply_reaches_the_engine_only_when_unwarned_or_confirmed`), with the boundary at `limit == used` caught by a mutant. The GTK sheet calls `limits::submit`, which the tests drive with a counting closure; the dialog itself is checked by the gallery shot (`design/shots/groves-limits-warning-*.png`), not by a test. Not proved. |
| GL2 `no_limit_is_never_a_throttle` | Removing a grove's CPU limit sends a quota of every core the computer has, never -1 or 0; a limit of n cores is n periods and never more than the removal. (Podman 5.7 with systemd cgroups turns -1 into `1000 100000` on the container's scope, #672.) | Property-tested (`gl2_no_limit_is_never_a_throttle`); the real cgroups are checked by the e2e round trip on the runner's Podman. Not proved. |
| GB1 `rebuild_never_replaces` | `groves_core::record::rebuild` (the plan is `groves_kernel::rebuild::plan`) returns a definition whose name and identity no existing grove has, that is not adopted and not the default for new tabs, or refuses: with `NameTaken` exactly when the name is in use, `IdInUse` for an identity that is, `TooNew` for a record newer than Groves reads, `BadName` for a name that is not a single path component. It returns a definition to create, never a removal or a write into a home: the Create it ends in keeps a home that is there. | Property-tested (`gb1_rebuild_never_replaces` in `crates/core/groves-core/tests/record.rs`), with a mutant that replaces a grove of the same name (`the_mutant_that_replaces_is_caught_by_gb1`); not proved. |
| GB2 `definitions_round_trip` | `Rebuild(Definitions()[i])` on a machine without that grove gives a grove with the same name, image and settings (but not the default-for-tabs choice), and recording it again gives the same record. An adopted Distrobox box has no record. | Property-tested (`gb2_definitions_round_trip`, `an_adopted_box_has_no_record`); not proved. |
| P3b `inside_round_trips` | For every location in a grove `g`, `from_inside(g, inside(l)) == l`; and a path named from inside a grove is that grove's folder or the system realm, never a host location of another realm. (The RFC's P3 for location; named P3b here because P3 is `home_is_confined`.) | Property-tested (`tests/port.rs`, `p3b_`); not proved. It depends on a grove mounting its home at the same path as the host, which `spec::container_spec` states and the podman drill has not checked here. |
| P3c `inside_resolves_to_the_same_file` | For a grove from the definitions the caller holds, whenever `inside_paths::resolve_inside` offers a host location for a path named inside the grove, the host reads the file the grove read there: shared Projects resolves to `~/Projects/...`, never the grove's shadow `~/Groves/<name>/Projects`. An unknown or renamed session, roots that disagree with the specification's layout, and (for `present_inside`) a location the grove does not see at that place are `Unavailable`. | Unit-tested over all four option shapes (`inside_paths::tests`), with distinct synthetic files at the shared directory and the shadow, read through the mounts of the real `container_spec`, and a mutant (the text-only `from_inside`) that reads the shadow. Lexical: no symbolic link is followed and the podman drill has not checked the mount; not proved. `from_inside` alone is right only for a grove whose Projects is not shared. |
| E1 `spec_is_total` | Every valid grove definition maps to exactly one container specification, and the mapping never fails. | Proved |
| E2 `spec_matches_reference` | For the same options, the specification Groves sends equals what Distrobox's `create` would pass to Podman, for the fields in the contract list. | Not written. Planned: a differential test against a recorded reference. |
| E3 `reconcile_is_idempotent` | Reconciling definitions with Podman's report twice gives the same result as once, and never emits a destructive request. | Proved |
| E4 `events_converge` | A model that missed events and then reconciles equals one that saw them all. | Proved, as S1 |
| The round trip | Create, enter, update, reset and delete against real Podman, on each supported distribution, checking the home and a project file survive. | Tested in CI |

What is assumed, not proved: that Podman does what its API says, and that Distrobox's container-side scripts keep the contract Groves records.

### Groves: one lifecycle writer for the command line and the cards

Planned under #955, from the [accepted Groves authority RFC](rfcs/2026-12-14-groves-authority.md#claims-and-acceptance-tests) (#956). Generate event sequences and inject failures into `groves_core::coordinator::step` around `groves_kernel::step`, the client reducer and the entry planner. Each negative control must break its property. These claims cover Groves' commands, not other Podman users or code running inside a grove. None is tested or proved.

| Claim | Statement | Negative control | How |
| --- | --- | --- | --- |
| GA1 `one_writer` | Only the owning coordinator issues lifecycle effects. A racing Start and entry issue at most one start for the same container. | Let entry start independently. | Not written. |
| GA2 `late_is_inert` | A replacement owner, job, container or tab never receives an earlier result or its continuation. | Reuse a removed grove's name and match a late reply by name alone. | Not written. |
| GA3 `selection_survives_handoff` | A same-name replacement before start or forwarded activation is neither started nor entered for the original selection. | Drop the container ID from the start step or Terminal door and resolve by name. | Not written. |
| GA4 `jobs_invalidate` | Every job transition advances the snapshot revision, even when the grove row is unchanged. | Suppress invalidation for progress, cancellation or completion on an unchanged row. | Not written. |
| GA5 `observed_before_success` | Acceptance, optimistic state, timeout and missing exit status never establish success. | Complete on the Start reply, then fail inspection. | Not written. |
| GA6 `restore_origin` | A grove started for update must be verified stopped again before success. Package failure or bus loss still takes the restoration path under lock. Never stop a previously running grove. | Skip the stop on package failure or release the lock on bus loss mid-upgrade. | Not written. |
| GA7 `adopted_update_is_explicit` | Updating an adopted box requires an explicit single-box request after shared-home disclosure. | Queue a stopped adopted box with available updates in windowless Update all. | Not written. |
| GA8 `keep_work` | Plans never delete Projects, shared roots or host Home. Moving a managed private home to Trash requires separate consent. Cancellation cleans up only its own partial container. | Substitute a shared home, reuse a permit or clean up a name collision. | Not written. |
| GA9 `entry_stays_in_place` | An explicit folder maps inside the selected grove or is refused. Only a missing in-scope folder permits fallback to that grove's verified home. | Substitute the current default, a sibling path or a host shell. | Not written. |

Separate [rollout checks](rfcs/2026-12-14-groves-authority.md#evidence-and-rollout), not run:

- **Edge:** race two private buses against one store to check ownership and lock exclusion, then exercise loss, restart and GTK activation (#957). Check wire compatibility and CLI output (#958, #959), real Podman targets and exec, PTYs, mount and path checks through cold and forwarded Terminal handoffs (#960, #1008, #479), and job and consent dialog wiring (#961, #962).
- **Disposable Alder VM (#963):** alternate CLI and card initiators, enter through Alder Terminal, interrupt jobs and compare outcomes and synthetic home and Projects markers. Check #151 separately; a fake cannot establish the handoff.

### Notifications: none lost, none early

`alder_kernel::notify::{receive, expire, present}`

| Claim | Statement | How |
| --- | --- | --- |
| N1 `conservation` | Every notification received and not dismissed is in exactly one place: a visible toast, the collapsed count, or history. Visible toasts never exceed three. | Proved |
| N2 `do_not_disturb_collects` | With do not disturb on, no toast is shown and history still grows by one per notification. | Proved |
| N3 `expiry_sound` | A toast leaves no earlier than its timeout and exactly once; a toast with no timeout never expires on its own. | Proved over a logical clock |
| N4 `replace_in_place` | A notification that replaces another keeps its ID and its position in its group. | Proved |
| N5 `grouping_stable` | Groups are by app, newest first; receiving a notification never reorders notifications inside another app's group. | Proved |
| N6 `presenter_restart` | A presenter rebuilt from the service's state shows what one that watched every signal shows. | Proved, as S1 |
| N7 `ids_fresh` | An allocated ID is never 0 and never one still in use. | Proved |

### Processes (`alder-proc`)

`alder_proc::{attribute, ProcSnapshot::lookup}`; the End machine is `alder_proc::end::step`.

| Claim | Statement | How |
| --- | --- | --- |
| PS1 `attribution_partitions` | Every process is attributed to exactly one app, one grove or the system, and the groups' totals sum to the whole. A grove is never one opaque number and never counted twice. | Property-tested (`ps1_attribution_partitions`: generated snapshots and scopes; also checks the deepest matching cgroup wins) |
| PS2 `stale_pid_inert` | A process is named by PID and start time; a PID that was reused names nothing. | Property-tested (`ps2_stale_pid_inert_for_any_start_time`) for the lookup; at the edge, tested: `alder-procfs` opens a `pidfd`, reads the start time while it is held, checks the handle still names the pid and signals only through it, for Terminate and Kill; fails closed (error, nothing sent) when the handle or identity cannot be established, with no signal by raw pid. Scripted-fake unit tests cover the order and each failure (`delivery_is_open_then_verify_then_signal_through_the_handle`, `a_start_time_that_changed_sends_nothing`, `a_handle_that_no_longer_names_the_pid_sends_nothing`, `what_cannot_be_established_fails_closed_without_a_signal`), and real disposable children under a fixture `/proc` show a reused start time and a reaped child receive nothing and a live one is ended (`signals_check_the_start_time_first`, `a_reaped_child_is_gone_and_receives_nothing_through_any_signal`). Assumed, not run: kernel support for the pidfd calls, `fdinfo` `Pid:` of -1 after reaping, no run on a booted session |
| PS3 `force_quit_is_gated` | `Kill` is emitted only after `Terminate` for the same process, ten seconds on the logical clock, the process still present, and a permit from the dialog (`14e`). | Property-tested (`ps3_force_quit_is_gated` over generated event sequences; `ps3_offered_is_what_step_accepts`) |
| PS4 `stop_grove_is_lifecycle` | Stopping a grove is an event to Groves' machine, never a signal. | By construction: `EndCommand` has only `Terminate` and `Kill`, each naming one `ProcessRef`; `ps4_stop_grove_is_lifecycle` matches it exhaustively, so a new command breaks the build there |
| `Machine` (#750): absent is not zero | A source that gave nothing is `None` or an empty list in `MachineReading`; no type has a "zero means unknown" value; a temperature outside -40 to 150 degrees cannot be constructed. | Property-tested: `millidegrees_only_in_range`; the types make the rest structural (`an_absent_source_is_none_not_zero`, `pressure_none_and_not_read_differ`) |
| `Machine`: rates from two readings | Per-core and whole-machine use, and network and disk rates, come from two readings; a counter that went backwards yields no rate, never a negative or huge one. | Property-tested: `use_is_a_share_and_backwards_is_none`, `use_of_a_busy_half`, `rates_are_none_when_a_counter_went_backwards` |
| `Machine`: conformance | Counters do not decrease between two readings in order, a reading's time does not go backwards, every temperature is in range, and graphics clients never name a pid with another start time than the same instant's `Procs` snapshot. | `alder_proc::conformance::machine`, run on `MemMachine` and, with #751, on the `/proc` and `/sys` reader; rejected cases tested (`conformance_accepts_a_good_script_and_rejects_bad_ones`, `graphics_clients_never_name_a_reused_pid`) |
| `Machine` at the edge (#751): absent is not zero | `MachineFs` over `/proc` and `/sys` gives `None` or an empty list for any optional source that is missing or unreadable, never zero; a sensor outside -40 to 150 degrees is no reading; each graphics client is counted once. | Tested over fixture trees: `each_optional_file_removed_in_turn_leaves_its_reading_absent_not_zero` removes each optional file in turn; `no_driver_means_no_graphics_and_a_vm_has_no_sensors`; `a_sensor_out_of_range_is_not_a_reading`; the conformance suite (`it_passes_the_conformance_suite`). Run for real on the dev VM and WSL2 (`docs/evidence/apps/monitor/sources.md`) |
| `Machine` at the edge: parsers are total | Every parser of a whole-machine source returns a value or an error on any text and never panics. | Property-tested over arbitrary text and over numeric noise (`no_machine_parser_panics_on_text`, `numeric_noise_never_panics`, `a_temperature_the_parser_returns_is_in_range`) |
| `Machine` at the edge: a failing source is logged once | A source that fails is reported once through `tracing` with its path, and again only after it has succeeded and failed again. | Tested with a counting subscriber (`a_failing_source_warns_once_until_it_recovers`) |

### Monitor: what is absent is never shown as zero, and a grove's limits are Groves' own

`alder-monitor-model` and, for GR, the Groves port (`groves_core::port::GroveResources`), its fake, `groves-client` and Groves' D-Bus bridge. Stated in the [Alder Monitor RFC](rfcs/2026-12-12-alder-monitor.md); GR1 to GR5 (#349), MN1 (#351) and MN3 (#355) are written. MN2 and MN4 to MN10 are not written or run. PS1 to PS4 above are the claims Monitor carries from `alder-proc`. Tracked in #349 (GR) and the issues of the `Apps: Monitor` milestone (MN).

| Claim | Statement | How |
| --- | --- | --- |
| GR1 `resources_cover_list` | `Resources` names exactly the groves `List` names, in the same order, each once. | `conformance::resources` against the fake (`groves-core/tests/port.rs`), over the wire against a service on a private connection (`groves-client/tests/resources.rs`) and against the real service (`groves-e2e`). |
| GR2 `cgroup_means_running` | A grove has a cgroup only while its container runs, and a cgroup is an absolute cgroup v2 path with no empty segment. | `conformance::resources` as GR1; `ContainerCgroup::parse` property-tested. |
| GR3 `cgroup_holds_the_grove` | Every process started inside a running grove is at or below the cgroup `Resources` reports, and no process outside the grove is. | `groves-engine/tests/e2e.rs`, `gr3_a_groves_processes_are_at_or_below_the_cgroup_resources_reports`, in `groves-e2e` on Podman 4.9 and 5.7 (run by hand on 5.7); a named assumption against the fake. |
| GR4 `limits_are_groves_own` | The limits reported are the ones Groves' Limits sheet shows; no limit is `0`, never the computer's size. | `wire_resources` (`groves-core/src/limits.rs`) tested for a grove Groves made and for an adopted box; the encoding (zero is none, never the computer's size) in the conformance suite and a property test. |
| GR5 `changes_are_announced` | Whenever a grove's cgroup or limits differ from what `Resources` last returned, `ResourcesChanged` is emitted with the new values. | The fake's script (`groves-core/tests/port.rs`) and the bridge's `announcements` (`apps/groves/app/groves-ui/src/dbus.rs`); the client reading the signal's row is tested in `groves-client`. |
| Live Overview (#354) | An interval needs two ordered readings. A gap or counter reset cannot fabricate a rate or join the traces across the gap. Distinct scopes of one desktop id share one row. | Tested by `replay_recorded_machine_snapshots`, synthetic scopes with a fake app catalogue, hotplug and late polls; property-tested with `interrupted_traces_restart_without_an_invented_point`. Not a claim of sensor coverage or an installed session. |
| Overview memory meter (#353) | For reconciled readings, the three segments sum to the used share of capacity, in permille. | Property-tested (`memory_segments_account_for_the_whole_used_share` over generated byte counts and free capacity, plus both fixtures). Not a pixel claim: GTK draws whole-percent columns. |
| MN1 `one_headline` | For every reading there is exactly one headline. | Property-tested (`mn1_one_headline`: generated grove limits and counters, missing readings and quiet evidence; a saturated grove takes priority). Not proved. |
| MN2 `absent_is_not_zero` | A quantity whose source gave nothing produces no figure, no chart point and no row that reads as zero; a page whose defining source is absent is not in the sidebar. | Not written. Planned: property-tested. |
| MN3 `limit_only_from_groves` | A limit is shown for a grove only if `Resources` reported it; use against a memory limit is the cgroup's `memory.current`. | Property-tested (`mn3_limit_only_from_groves`: generated quotas and memory counters, reordered fake Resources; scripted tests for unavailable and inconsistent snapshots and PS1 membership with `MemProcs`). Not proved or run with a real grove. |
| MN4 `groves_down_counts_all` | With Groves unreachable, every process is still in exactly one group, container processes are in "Other", and the groups sum to the whole. | Not written. Planned: property-tested. |
| MN5 `end_route_is_by_owner` | End for a process the user owns goes to the unprivileged signal port; for any other owner, to the privileged port only. PS3 applies to both. | Not written. Planned: property-tested. |
| MN6 `mode_needs_a_click` | The command that changes the power mode is produced only by the event of the person choosing it. | Not written. Planned: by construction, with a property test. |
| MN7 `history_reads_anything` | `history::read` is total over arbitrary bytes, ignores what it does not know, returns `Newer` for a later shape, and never causes a file to be deleted or rewritten. | Not written. Planned: property-tested and fuzzed. |
| MN8 `asleep_is_a_gap` | A suspension is one `Asleep` span; no sample is invented inside it and none reads as zero. | Not written. Planned: property-tested. |
| MN9 `history_is_bounded` | `prune` removes every file older than seven days and none newer. | Not written. Planned: property-tested. |
| MN10 `estimates_never_exceed` | The power attributed to apps and groves sums to no more than the measured draw, and exists only when a draw was measured. | Not written. Planned: property-tested. |

Monitor door (#480): `app_door_ignores_labels_positions_and_filters` property-tests exact app selection with identical generated names, a filter and different sort orders. `cold_door_waits_for_the_first_partition_and_the_latest_request_wins` checks deferred selection, expansion and repeats; `stopped_missing_and_lookalike_targets_leave_no_selection_or_future_request` checks misses and removal. Only parsed `MonitorDoor` values enter the model. `only_shared_door_arguments_are_forwarded` tests the parser boundary, including invalid bytes. [Private-session checks](evidence/apps/monitor/README.md#open-in-monitor--480) exercised GTK and GApplication, not a real grove.

Processor (#358): `stack_top_is_machine_use_at_every_tick` property-tests generated group rates against the host total through minute-ring rollover. `processor_building_has_the_minute_five_figures_and_six_marks` checks the rendered series data point by point. `only_a_nonempty_effective_subset_can_mark_a_core` property-tests effective sets; `quota_is_not_affinity_and_missing_or_full_sets_do_not_mark_cores` checks the quota-only path. `unrestricted_quota_requires_both_effective_sets` checks that either missing set prevents marks and unrestricted claims, and `missing_affinity_describes_cpu_time_only` checks the two quota captions. `processor_rates_are_per_core_and_detail_needs_the_original_process` exercises sparse IDs, reset and missing counters, processor vs graphics sensors and a reused PID in thread details. `overlapping_scopes_or_rates_above_the_machine_do_not_get_a_split` checks the fallback. Synthetic data, not a proof, a real grove or the full MN2 claim.

Assumed, not shown: that Podman names a container's cgroup `libpod-<id>` (which is how "Other" is recognised when Groves cannot be reached), and each kernel file the RFC marks as not probed (#751 probes them).

### Editor: no edit is lost, and a system file is written only as it was shown

`alder-editor-model`, and for AD the privileged helper (`alder-admin`, `alder-admind`). Stated in the [Alder Editor RFC](rfcs/2026-12-12-alder-editor.md). Editor also relies on F9 and KB1 to KB3 as stated on this page. Tracked in the issues of the `Apps: Editor` milestone (ED) and #763 (AD).

The Markdown outline (#384) has two additional model properties: `outline_is_ordered_and_current_is_last_at_or_before_caret` checks source order, levels and the current heading against a reverse scan on arbitrary strings; `fenced_headings_are_not_listed` checks generated ATX headings around backtick and tilde fences. These now exercise the top-level ATX outline from the tree-sitter Markdown block grammar (#387), not inline or preview rendering. `symbol_ranges_are_ordered_and_point_into_the_snapshot` checks generated Rust functions and TOML sections. Examples cover nesting, Unicode columns and the recorded grove-folder request, not a live VS Code launch (#441). The separate GTK test `live_rows_follow_only_the_latest_revision_of_the_front_buffer` requires a disposable display.

The Markdown preview (#385) uses a separate parser. `preview_spans_are_disjoint_and_track_the_caret` checks nonempty, disjoint source-line ranges and compares marker lookup with a linear scan. Examples check Lisbon section boundaries, headingless text, unsupported structures and link labels. On a disposable GTK display, the revision test above also exercises the preview toggle, and `labels_are_literal_links_are_inert_and_tasks_are_read_only` checks native widgets and marker movement. These tests do not measure large-document responsiveness.

| Claim | Statement | How |
| --- | --- | --- |
| ED1 `no_edit_closed_away` | A document with edits that are in no file is removed only by a command that keeps its text or by the person discarding it; exactly one document is current when any is open. | Property-tested in `alder-editor-model` (`ed1_no_edit_closed_away`) across all document events, including stale completions. Checks the matching Keep acknowledgement, not draft durability (#386). |
| ED2 `loss_is_bounded` | Whenever Editor is killed, the text recovered is the text as it was no more than ten seconds before. | Not written. Planned: fault-tested on `MemFs`, cut after every effect (#386). |
| ED3 `drafts_read_anything` | `drafts::read` is total over arbitrary bytes, refuses what it does not understand with a typed value, and never causes a draft to be deleted or rewritten. | Not written. Planned: property-tested and fuzzed. |
| ED4 `draft_goes_only_when_safe` | A draft is removed only after its text is in its file with a stamp the save returned, or after the person discarded the document. | Not written. Planned: property-tested. |
| ED5 `merge_only_disjoint` | The comparison merges by itself only when no change on disk overlaps a change in Editor, and the result holds every change of both sides. | Not written. Planned: property-tested (#388). |
| ED6 `route_is_total` | `write_route` gives every path exactly one route; nothing at or below `/usr` is writable by any route; `Administrator` is only a regular file strictly below `/etc`. | Not written. Planned: property-tested. |
| ED7 `confirmed_is_written` | A save as administrator is commanded only with the dialog's permit, which names the path and the hashes of the bytes opened and the bytes shown; an edit after the dialog voids it. | Not written. Planned: property-tested. |
| ED8 `system_file_not_autosaved` | No event sequence without the dialog's permit produces a write to a path whose route is `Administrator`. | Not written. Planned: property-tested. |
| ED9 `bytes_round_trip` | Decoding a file and encoding it again with no edit gives the same bytes, for every encoding offered; a file that cannot be reproduced opens read-only. | Not written. Planned: property-tested for the codecs; tested at the edge (#382). |
| ED10 `kind_is_total` | `classify` gives every file exactly one kind: text, large or binary; large and binary are never editable without an explicit choice. | Not written. Planned: property-tested. |
| ED11 `override_is_exact` | `override_place` maps a path under `/usr` to at most one override path, from a closed table, never under `/usr`. | Not written. Planned: property-tested. |
| AD1 `only_below_etc` | `admit(path)` accepts only an absolute, normalised path strictly below `/etc`, with no empty, `.` or `..` component and no NUL, and is total. | Property-tested over generated paths against an oracle written without sharing code (`ad1_only_below_etc`; `ad1_admit_is_total_and_round_trips`), with the mutant that admits `/etc/../usr` (`ad1_the_property_catches_a_mutant_that_admits_dotdot`: the property must fail it) |
| AD2 `no_link_followed` | A write never passes through a symbolic link, in the folder path or at the file: it is refused (`is-a-link`) and nothing changes. | Tested with a link planted at every depth, for a replace and a create, over `MemTree` (`ad2_no_link_followed`) and over real files and real links with `openat2` (`RESOLVE_NO_SYMLINKS`, `RESOLVE_BENEATH`, `RESOLVE_NO_MAGICLINKS`) (`ad2_no_link_followed_on_real_files`: the file the link points at is unchanged). In the dev VM, with SELinux enforcing: a link at `/etc/hosts` is refused (`docs/evidence/apps/editor/admind-vm.md`) |
| AD3 `nothing_without_authority` | No file is opened for writing and no signal is sent before polkit has said yes for this call. | By construction: every effect of `Tree` and the process effects `open` and `send` take a `Granted<_>`, which only `authorise` makes, and `Action` is sealed. Tested with an authority that says no and one that fails: no call reaches the tree, no process is opened (`ad3_nothing_without_authority`); polkit is asked on every call (`polkit_is_asked_each_time_and_names_the_file_or_process`) |
| AD4 `stale_is_refused` | A write whose expected hash is not the hash on disk is refused (`Changed`), and nothing changes. A hash for a file that is not there, `""` for one that is, and text that is not a hash are all `Changed`. | Tested (`ad4_stale_is_refused`), and at the edge on real files (`a_replace_keeps_mode_owner_and_group_and_leaves_nothing`) |
| AD5 `old_or_new` | Cut at any effect, the file holds the old bytes or the new bytes, with the owner, group, mode and label it had (`root:root`, `0644` for a new file); at most 8 MiB are read from the descriptor. | Fault-tested on `MemTree` cut after every call, for a replace, a create and a create with a new folder, the crash view dropping data that was not synced (`ad5_old_or_new`), with two mutants the check must catch: a write in place (`ad5_the_property_catches_writing_in_place`) and a rename before the sync (`ad5_the_property_catches_a_rename_before_the_sync`). The bound is tested with a reader that never ends (`at_most_8_mib_are_read_from_the_descriptor`) and through a real descriptor over a bus (`at_most_8_mib_cross_through_the_descriptor`). Also property-tested over generated sequences of writes: no node ever disappears and one call adds at most a file and a folder (`writes_create_and_replace_but_never_delete`); `only_one_missing_folder_is_made`; the `Tree` port has no delete of anything but the temporary file (creating and replacing, never deleting, at most one folder). |
| AD6 `one_process_only` | A signal goes only to the process whose pid and start time were named, never to pid 0 or 1, a kernel thread or the helper itself; the start time is read again through the opened handle. | Tested with a reused pid, also reused between the look and the open (`ad6_one_process_only`), and with a real child through a `pidfd` (`ad6_a_real_child_is_ended_through_its_handle_and_a_reused_pid_is_not`, `pid_1_the_helper_and_kernel_threads_are_never_signalled`) |
| AD7 `two_methods` | The service exposes `WriteFile`, `SignalProcess` and the `Version` property, and nothing else; the client calls only those, with the signatures the XML gives. | A private bus: the introspected interface equals the XML and has exactly those (`ad7_two_methods`), and the client's calls are the XML's (`ad7_the_client_calls_what_the_xml_says`) |

Assumed, not proved: that `openat2` refuses a link at every depth on the kernels Alder ships (5.6 or later; tested on the dev VM's and the CI's); that polkit's `CheckAuthorization` for a `system-bus-name` subject answers for the process that sent the call (the method's own known race, shared with every polkit service); that `rename` is atomic and `fsync` does what it says. A temporary file named `.alder-admin.*` can remain in a folder if the helper is killed between creating it and renaming it.

### Commands and keys

`alder-command`

| Claim | Statement | How |
| --- | --- | --- |
| KB1 `no_ambiguous_chord` | In one context, at most one enabled command answers a chord. A table or keymap that violates it cannot be built, and an override that would is refused with an error naming the command in the way. | Property-tested (`kb1_no_ambiguous_chord`: random tables and override sequences). Not proved. |
| KB2 `palette_is_complete` | Every enabled command is in the palette, and the chord shown beside it is the chord that runs it. | Property-tested (`kb2_palette_is_complete`). Editor checks its own table against the `>` provider and keyboard dispatch (`editor_palette_is_complete`), and tests that only file queries search under home and running grove roots (`only_file_queries_start_searches`, `home_and_running_groves_only`). Editor tests that file queries never select a command by default while search or Recents is pending (`implicit_commands_wait_for_both_file_sources`) and property-tests refusal lifetime (`refusal_follows_the_same_query_and_choice`). Not proved. |
| KB3 `rank_is_a_function` | The same query over the same entries gives the same order, in whatever order they are given; an exact prefix ranks above a subsequence. | Property-tested (`kb3_rank_is_a_function`, `kb3_order_follows_score`) and a golden corpus of queries and orders. Not proved. |

### Launcher: a refresh does not redirect Enter

`alder-shell-model::launcher` (#954). `refresh_keeps_only_the_same_result_target`
property-tests an existing selection across reordering, insertion, changed detail
and removal. The result must have the same kind and key, or be unselected.
This assumes stable keys within a kind; it does not verify the external target
behind a desktop ID. Grid reorder and badge changes, loss of a filter with no
matches, keyboard recovery and traversal of visible chips have example tests.
The adapter tests exercise stale, failed and successful empty replies. Not proved.

### Terminal: groves first, and what is not marked is not shown

`alder-terminal-model` ([RFC](rfcs/2026-12-12-alder-terminal.md)). The machine's decisions; none is proved. Each row becomes "Property-tested" in the pull request whose test carries its ID.

| Claim | Statement | How |
| --- | --- | --- |
| TM1 `tree_is_valid` | Whenever a tab exists exactly one pane is focused; closing any pane leaves a valid tree; closing the last pane closes its tab; closing the last tab asks the window to close. | Property-tested in `alder-terminal-model` (`tm1_tree_is_valid`): mixed tab and pane events, including selection in the promoted sibling subtree on close or exit. Unit tests check which edge of that subtree takes focus (#870). |
| TM2 `grove_first` | A new tab that names no place opens in the default grove when Groves reports one, and on the host only when the person chose it, there is no grove, or Groves does not answer; no sequence of port answers gives an error state or no tab. | Property-tested for **usable** defaults in `alder-terminal-model` (`tm2_grove_first`) against `FakeGroves` (#367). Qualification: a reported but broken, missing, deleting or unstartable default also falls back to the marked host. Unit tests cover late replies, deadlines, spawn failure and child exit. No real service exercised (#439). |
| TM3 `host_is_marked` | A session on the host is shown as "Alder (system)" with the lock in every tab, pane label and menu row; a session in a grove never is. | Not written. Planned: property-tested over `view()`. |
| TM4 `targets_ordered` | The new-tab menu lists the default grove first, the other groves by name and the host last, each once. | Property-tested in `alder-terminal-model` (`tm4_targets_ordered`) against `FakeGroves`, including empty lists, duplicate names, conflicting default flags and shortcut positions. A unit test checks that filtering preserves assignments (#368). |
| TM5 `blocks_are_what_was_marked` | For every sequence of marks, well formed or not, a block has a status only if an end mark carried one and a duration only if its start and end were both seen; an end with no start makes no block; no marks, no blocks. | Property-tested in `alder-terminal-model` (`tm5_blocks_are_what_was_marked`) against prior mark sequences including lost and duplicate edges, missing status, coalesced batches and reversed timestamps. This tests the recogniser, not VTE delivery or row stability. |
| TM6 `one_notification` | A finished command raises at most one notification, and only when it ran at least the configured time in a pane that was not visible when it ended. | Property-tested in `alder-terminal-model` (`tm6_one_notification`) with a logical clock, variable thresholds, repeated edges and tab switches. Examples cover visible siblings, the exact threshold, unknown status, reversed time, coalescing and closed panes. This is the notification request, not desktop delivery. |
| TM7 `path_is_total_and_confined` | The path recogniser returns for every input; a path recognised in a grove's session resolves under that grove's home or is refused. | Property-tested in `alder-terminal-model` (`tm7_path_is_total_and_confined`, `tm7_relative_positions_round_trip`): arbitrary strings, directories, traversal and diagnostic positions. Lexical confinement via P3b, not a proof of filesystem identity across a handoff. See [the VTE check](evidence/apps/terminal/README.md#paths-in-output-373). |
| TM8 `door_is_a_new_tab` | A door produces exactly the events a new tab in that place and folder produces; a refused argument changes nothing. | Not written. Planned: tested per case (#479); rests on OP3. |
| TM9 `offer_once` | The first-run offer is shown at most once per account, and state that cannot be read counts as "already shown". | Not written. Planned: property-tested (#375). |
| TM10 `no_silent_kill` | No close command is produced for a session with a running command without the dialog's answer for that close. | Property-tested in `alder-terminal-model` (`tm10_no_silent_kill`): track pane membership independently through pane, tab and window requests, idle, busy, unknown and missing reports, cancellation, stale answers, focus changes and exits. Examples cover group changes and waiting panes. This tests the decision, not PTY sampling or GTK delivery. |

Assumed, not proved: that VTE interprets what programs print as a terminal should, that `groves enter` places the child in the grove named, and that the shell sends the marks Alder's profile is written to send.

### File operations: the kernel (`alder-fileops-kernel`)

`alder_fileops_kernel::{plan, step}`. F9 is the save protocol (#324); F8 is the undo journal (#325).

| Claim | Statement | How |
| --- | --- | --- |
| F1 `plan_total` | For every operation, source set, destination and policy, `plan` returns a plan or a typed refusal; one step per source entry. | Property-tested (`f1_plan_total` over arbitrary, including malformed, input; `f1_well_formed_input_always_plans`). Not proved: the Lean proof waits for the proof toolchain (#78). |
| F2 `no_silent_overwrite` | No step replaces an existing destination entry unless it carries a `ReplacePermit` for that entry; no new name lands on a taken one. | Property-tested (`f2_no_silent_overwrite`). Not proved. |
| F3 `identical_is_skipped` | An entry reported byte-identical to its destination is skipped, never rewritten, and needs no answer. | Property-tested for the decision (`f3_identical_is_skipped`); the comparison is the adapter's. |
| F4 `keep_both_is_fresh` | The name chosen for "Keep both" exists neither in the destination nor among the plan's other outputs, and is the same for the same inputs. | Property-tested (`f4_keep_both_is_fresh`). Not proved. |
| F6 `no_self_nesting` | A plan never copies or moves a folder into itself or its descendants. | Property-tested (`f6_no_self_nesting`). Not proved. |
| F5 `move_conserves` | A move across devices removes a source entry only after `Synced` for its copy. At every step each entry is in at least one place. | Property-tested (`f5_move_conserves`: a random driver, with failures and nonsense events, against the machine). Assumes a failed copy leaves nothing at the destination. A lost place (`Event::Lost`, #803) fails the entry that found out, skips every entry not yet started and so never issues a removal without its sync (`a_lost_place_stops_the_rest_at_once`). A drive pulled mid-copy was seen in the dev VM to refuse writes with `PermissionDenied` before it answered `NotFound`, so five failures in a row after a success also count as a lost place (`Streak`). Not proved. A copy is durable before it is done (#849): a copy entry is `Done` only after `Synced` (property `a_copy_is_done_only_after_its_sync`), and `a_copy_to_a_stick_is_durable_before_it_is_done` cuts after every effect, loses the power (`MemFs::power_loss`) and finds everything counted done there whole; also run in the dev VM (`docs/evidence/gio-vm/copy-durable.log`). |
| F7 `trash_is_not_delete` | `Trash` never emits `Unlink`. Permanent deletion needs a `DeletePermit`; where there is no Trash, the plan refuses and the interface asks. | Property-tested (`f7_trash_is_not_delete`). Not proved. |
| F10 `progress_conserved` | Done, waiting, skipped, failed and awaiting an answer sum to the total at every step. A conflict holds only its own entry. | Property-tested (`f10_progress_conserved`, `f10_a_conflict_holds_only_its_own_entry`). Not proved. |

### File operations (`alder-fileops`)

`alder_fileops::{save, journal}`; the kernel's claims F1 to F7 and F10 are under "File operations: the kernel".

| Claim | Statement | How |
| --- | --- | --- |
| F8 `undo_is_inverse` | The recorded undo of a Trash, a rename, a batch of renames (#824: one action, one Undo; swaps and shifts go through names free at every step, so a cycle uses one temporary name) or a same-device move, applied to the result, restores names, places, identities and times. It refuses with a typed error when anything it depends on changed (the moved entry's stamp, the old place being free, its folder, the item in the Trash), checks everything before the first effect so a refusal changes nothing, and never guesses. | Property-tested (`f8_undo_is_inverse`, `f8_a_refused_undo_changes_nothing`, `f8_rename_many_is_inverse`) on `MemFs`; a batch cut after every effect is undoable, and nothing is refused after the first effect that could have been refused before it (`f8_rename_many_cut_after_every_effect_is_undoable`). A disk error half-way through a multi-item undo leaves what was put back and keeps the rest in the journal (`UndoError::Failed`); that is example-tested, not a property. Not proved. |
| F9 `save_is_atomic_and_never_stale` | A save is temporary file, sync, rename. Cut at any effect, the file holds the old or the new text. A save is refused when the stamp on disk is not the one opened, unless it carries an `OverwritePermit` for the version on disk. | Fault-tested on `MemFs`, cut after every effect (`f9_cut_after_every_effect`), and property-tested (`f9_save_is_atomic_and_never_stale`, `f9_stale_save_is_refused`). Not proved; the rename's atomicity and the window between the last check and the rename are the adapter's, assumed. **Mode (#1162):** the temporary file is made with `Tree::create_like` from the file it replaces: private at creation, given that file's permission bits (set-id included), group and extended attributes, and only then written, so it is never more readable than the file it replaces and the saved file keeps its mode. Property-tested on `MemFs`, cut or failed after every effect (`f9_the_temporary_file_is_never_wider`, for `0600`, `0755`, `04755`, `02755`, `0640`) and conformance-tested on real files in a temporary directory (`crates/alder-fileops-gio/tests/conformance.rs`, `modes`, the same modes, plus extended attributes where the filesystem has them). Not claimed: hard links are split (the saved path gets a new entry), the owner becomes the person saving, a security label or ACL is carried only as far as extended attributes go; a symbolic link is opened by resolving it at the edge, not by the port (see `save::save`). |
| F14 `trash_is_not_lost_by_accident` | An item leaves the Trash only by `restore`, `restore_to`, `purge`, `purge_expired` or `empty`; `purge` and `empty` need the kernel's `DeletePermit` and `purge_expired` an `ExpiryPermit`, which exists only for an item 30 days old or more; a failing call leaves the item listed; `expired` never names an item younger than 30 days. A drive's Trash is not listed while the drive is not mounted. | Property-tested over `MemFs` (`f14_an_item_leaves_only_by_the_named_calls`, `f14_expired_never_names_a_young_item`); the permits are by construction (the signatures). The real adapter's side is #784. Not proved. **Real adapter (#784):** `purge`, `empty`, `restore_to`, `purge_expired` and each item's place pass `conformance::purging` on a temporary directory and read a grove's Trash from `<groves>/<name>/.local/share/Trash` (`tests/trash_places.rs`); the drive Trash is `.Trash-$uid` of each mount, read, not run on a real drive. |
| F15 `permissions_round_trip` | For every mode, `set_permissions(details().permissions)` leaves the mode as it was (a class the three words cannot say, write without read or a set-id or sticky bit, is `Access::Other` and round-trips unchanged); and setting an `Access` changes only that class's read and write bits, never the file type, another class, the owner or the group. | Property-tested exhaustively over all 4096 modes, as a file and as a folder (`f15_permissions_round_trip`, `f15_setting_an_access_changes_only_that_classs_read_and_write_bits`) on the pure mode rules (`alder_fileops::details`) that `MemFs` and the real adapter both use; `MemFs` is tested through the port. The real adapter's side (against files in a temporary directory) is #784. Not proved. **Real adapter (#784):** `f15_on_real_files_every_mode_round_trips` and the details suite run against real files in a temporary directory; the pure mode rules are the same code. |
| F16 `eject_means_safe` | `SafeToRemove` is reached only after `eject` succeeded with nothing in flight and nothing written and unsynced below the mount; a device with work in flight or an unsynced write makes `eject` answer `DeviceBusy` and stays mounted; what was synced is there when the device is mounted again. | Property-tested over `MemFs` (`f16_eject_means_safe`), with the scripted cases of `conformance::devices` (password, locked phone that unlocks by itself, pulled out while mounted). The real adapter is exercised against recorded sequences and in the dev VM (#784). Not proved. **Real adapter (#784, run in the dev VM):** the mapping is unit-tested (recorded snapshot sequences, the `SafeToRemove` overlay set only after the eject future resolves, mount errors), and the adapter was run in the VM against a throwaway disk image hot-plugged as a QEMU USB stick (`docs/evidence/gio-vm`): `Added` on plug, `mount` to `Mounted` with the real size and free space, a copy of 33 files (every one byte-equal), `eject` refused with `DeviceBusy` while a process held a file open (the device stays `Mounted`), `eject` after that went `Unmounting`, `SafeToRemove`, `Removed` (the image's file system checks clean afterwards), and `Removed { was_mounted: true }` when the stick is pulled. Pulling it in the middle of a copy: the job ended with one failure and the rest skipped (`Event::Lost`, #803), 14 files whole at the destination and none partial, the 33 source files in place. A phone, a disc and a locked volume were not run (no such virtual device). |
| F17 `a_connection_ends` | Every `connect` ends in exactly one of `Connected` or `Failed` (`Cancelled` is a `Failed`); a server that does not answer ends as `Failed(Unreachable)` within 20 seconds of the fake's clock and never earlier; wrong credentials ask again and end as `WrongCredentials`, never `Unreachable`; a server that cannot prove its identity asks (`NeedsTrust`) before anything else and waiting for the answer is not unanswered, `No` ends as `NotTrusted`, `Always` is remembered and `Once` is not, a changed identity asks again and says so, and with nobody subscribed a first-seen host key is accepted and anything else declined (#850). | Property-tested over `MemFs`'s scripted network (`f17_a_connection_ends`: random connects, answers, cancels, drops and time) with the cases of `conformance::servers`. The 20-second bound is enforced by the adapter with a cancellable (#784); the real adapter is exercised in the dev VM, not by this test. Not proved. **Real adapter (#784, run in the dev VM):** the mapping is unit-tested (address to gvfs uri, error to `ConnectError`, the state file, lost places through `GioFs`), and the adapter was run in the VM against throwaway Samba, OpenSSH (SFTP) and WebDAV (TLS) containers on the host (`docs/evidence/gio-vm`): connect asks for credentials once, a wrong password asks again twice and then ends as `WrongCredentials` (never `Unreachable`), the right one gives `Connected` and a listing; stopping the container gives `Lost` (SFTP at once, SMB and WebDAV after about 6 s, by the probe) and `FsError::Disconnected` below the place; a silent address ends as `Unreachable` after 18 s for SFTP and WebDAV and after 5 s for SMB (the backend's own timeout); an untrusted TLS certificate ends as `NotTrusted`. **Trust question (#850, `docs/evidence/gio-vm/trust.log`):** a first-seen host key and a self-signed certificate ask, `No` ends as `NotTrusted`, `Always` is not asked again and `Once` is; a changed host key ends as `NotTrusted` without a question (ssh refuses it before GVfs can ask); with no subscriber a certificate is declined and a first-seen host key accepted. Not run: NFS and FTP, reconnecting WebDAV and SFTP after `Lost` (SMB was), and a password kept in the keyring. |

### Files: archives, and the browser's own decisions

[RFC](rfcs/2026-12-12-alder-files.md). F1 to F10 above are final as recorded. F11 to F13 belong to the archive job kinds (#738); FL1 to FL9 to `alder-files-model`. None is proved. Each row becomes "Property-tested" in the pull request whose test carries its ID.

| Claim | Statement | How |
| --- | --- | --- |
| F11 `extract_is_confined` | No step of an extract plan writes outside the destination folder: an entry whose path is absolute, contains `..`, or passes through a link that leaves the destination is refused with a typed reason, and the rest is still extracted. | Property-tested over generated member lists (`f11_confine_never_lets_a_path_out`: every planned path is a relative list of valid names, parents first, nothing absolute, dotted or a link), and example-tested end to end with crafted archives on `MemFs` (`f11_hostile_members_...`) and, for the real codec, a hand-written tar and zip (`alder-archive`'s `tests/codec.rs`). A link is never extracted at all, whatever it points at; a member under one is refused. Not proved. |
| F12 `archive_is_whole_or_absent` | Cut or cancelled after any effect, a compress job leaves no file under the archive's final name unless it is complete, and an extract job leaves no entry half-written under its final name. | Fault-tested on `MemFs`, cut after every effect, for both jobs (`f12_a_cut_at_any_effect_...`). It holds because nothing is written under a final name by the job's own staging: the archive or the entries are built in a hidden `.alder-stage-<n>` folder in the destination and arrive by the job machine's rename, which is atomic (the named assumption of F2 to F4). A cut leaves only the staging folder, which `Staging::abandon` or `finish` removes. Not proved. |
| F13 `archive_undo_is_only_its_own` | Undoing a compress removes the archive it made and nothing else; undoing an extract removes only entries that job created, while their stamp is the one it wrote. | Property-tested on `MemFs` (`f13_undo_of_an_extract_is_exact`: with conflicts kept both ways, Undo restores the folder exactly), and example-tested for a compress, an edited file, a file added to a folder the job made, and an entry replaced under a permit (not brought back; the toast says so). A refused undo changes nothing (F8's check). Not proved. |
| F18 `archive_reads_are_confined` | Reading an archive as a folder (#825) lists only what extracting would write: every listed name is a relative, valid name (no `..`, no separator), an entry whose path is absolute, leaves the folder, is a link or lies under one is not listed and is counted, and the one file `open_entry` writes lands directly under the temporary folder it was given. Nothing in the reading path writes into the archive. | Property-tested over generated member lists (`f18_archive_reads_are_confined`) on `MemFs`; the real codec's three formats browsed and opened in `alder-archive`'s `tests/codec.rs`. Not proved. |
| FL1 `history_round_trips` | In every tab, Back then Forward returns to the same place, and a tab's history is its own. | Property-tested (`fl1_history_round_trips`, `fl1_interleaved_tabs`) against independent histories with generated navigation, focus and close; shared-history and stale-delivery negative controls (#1025). |
| FL2 `selection_is_listed` | The selection names only entries of the current listing, and no command is built from an entry that is not listed. | Property-tested (`fl2_selection_is_listed`). |
| FL3 `sort_is_total` | For each sort the order is total and a function of the listing; the default is name, folders first, case-insensitive. | Property-tested (`fl3_sort_is_total`). |
| FL4 `places_follow_groves` | The sidebar's Groves section is exactly the port's list; with Groves unavailable it is absent and every other place is unchanged. | Property-tested against `FakeGroves` in `alder-files-model` (`fl4_places_follow_groves`): generated ordered running/stopped rows, then unavailability. Unit tests cover watches, state transitions, removal and independent volume/listing refreshes. New names use a second snapshot, not a live insertion (#916); no real service tested (#440). |
| FL5 `destroying_needs_the_dialog` | A job request carries a `ReplacePermit` or a `DeletePermit` only as the answer to the dialog's question for that entry. | Not written. Planned: property-tested on the model (#402); that only the dialogs construct a permit waits for #740. |
| FL6 `git_is_read_only` | Reading a checkout's status runs no program the repository names and writes nothing under it. | Tested in `alder-files` (`fl6_git_is_read_only`, #404) with a disposable checkout naming a hook, clean/smudge/process filters, `fsmonitor`, external diff and text conversion. Checks a marker outside the checkout, recursive bytes and modification times, and actual status and local tracking results. Covers those cases, not a proof for every repository or platform. |
| FL7 `share_is_what_was_asked` | A share command is produced only for a valid, unused name and a folder outside every grove; the access level maps to exactly one ACL, given as a SID; permissions change only after the sheet's question was answered yes. | Not written. Planned: property-tested against the `Sharing` fake (#584). |
| FL8 `search_says_what_it_missed` | The hits together with the places reported as not covered account for every folder under the query's root. | Property-tested on the fake (#768): for any tree, text, limit, cancel and look-in, `End::accounts_for` holds for every folder, hits are at most the limit and never repeat, and the end is last; a mutant that forgets the places left in the queue fails it. The same suite runs on a temporary directory against the adapter. |
| FL9 `recents_leave_out` | Nothing in the Trash, under a hidden folder or in a temporary folder is noted as recent or shown in Continue or Recents, and nothing older than the configured days is shown. | Not written. Planned: property-tested. |

Assumed, not proved: that the index returns what it indexed, that `net usershare` writes what it reports, and of the git library, everything beyond what FL6's test plants.

### Home backup: a backup never loses the last one, a restore never replaces unasked

`alder_backup::{exclude, plan, run, manifest}`; Groves' `groves_kernel::rebuild::plan`. Stated in the [Home backup RFC](rfcs/2026-12-12-home-backup.md); nothing is written, so every row is not run. Tracked in #568, #569 and #570.

| Claim | Statement | How |
| --- | --- | --- |
| HB1 `excluded_never_copied` | No step of a backup plan has a source at or under a left-out path, and container storage cannot be taken off the list. | Property-tested for the rules (`hb1_excluded_is_closed_under_descent`, `hb1_containers_always_excluded`, each with a mutant that fails it); and for the plan (`hb1_no_step_is_at_or_under_a_left_out_path`, with a mutant that ignores the rules; a chosen path leaves out a file as well as a folder, #689, and the oracle reads the rule paths itself, so the file at the path is covered). |
| HB2 `restore_never_overwrites_unasked` | A restore writes to an existing path only under a `Choice` made in the dialog, after moving that path to the Trash; no restore plan has a removal. | Property-tested for the plan (`hb2_restore_never_overwrites_unasked`, `hb2_restore_with_differences_needs_the_choice`, with a mutant that drops the Trash step); `RestoreStep` has no removal and `Choice` only comes from `choose`, by construction. The run's commands come with the run machine. |
| HB3 `last_good_survives` | Cut after any effect of a backup run, the location holds a complete backup: the earlier one or the new one. | Fault-tested at every effect over `MemStore` (`hb3_last_good_survives`: the run is killed after each effect, and the location holds the earlier backup or the new one, its manifest agreeing with its tree; a rerun then finishes; `hb3_the_property_catches_a_run_that_updates_in_place` is the mutant). On real files (`alder-backup-fs`, `hb3_a_killed_run_leaves_the_earlier_backup_or_the_new_one`): a child process runs the backup and exits without cleanup after each effect in turn, and the parent checks that the location holds the earlier backup or the new one, the manifest agreeing with the tree, and that a rerun finishes. It runs on the filesystem named by `ALDER_BACKUP_TEST_DIR`: ext4 in CI, and btrfs in the dev VM (recorded in the pull request). Assumed: the exchange of the two trees is atomic and `fsync` does what it says. The layout differs from the RFC's sketch in one respect: the live tree and `.incoming` are exchanged as whole folders, each holding `backup.json` and `Home/`, so the manifest and the tree cannot disagree. |
| HB4 `round_trip` | Back up then restore into an empty Home gives the same tree, less what was left out. | Property-tested over generated trees in memory (`hb4_back_up_then_restore_gives_the_same_tree`: paths, contents, modes, link targets and times, less what the plan leaves out; `hb4_the_property_catches_a_copier_that_loses_the_time`). Real filesystems follow with the real store. |
| HB5 `each_side_is_read_only_in_its_turn` | A backup writes nothing under Home; a restore writes nothing outside Home and the Trash. | By construction (`BackupCommand` has no command that names Home; `Command::writes`) and property-tested (`hb5_a_backup_writes_nothing_under_home_and_a_restore_nothing_to_the_backup`: Home is unchanged after a backup, the backup unchanged after a restore, and each command writes only where its type allows). |
| HB6 `unchanged_is_not_copied` | A second run over an unchanged Home copies no file. | Property-tested for the plan (`hb6_unchanged_is_not_copied`, with a mutant that always copies): a file with the same size, time and mode is linked. And end to end over `MemStore` (`hb6_a_second_run_over_an_unchanged_home_copies_nothing`). |
| HB7 `groves_rebuilt_never_replaced` | A grove is rebuilt only under a name no grove has, with no removal and no write into a home. | Property-tested on the restore side against `FakeGroveSource` (`hb7_groves_are_rebuilt_only_under_names_nobody_has`) and on Groves' side as GB1 below; over the bus in `groves-client`'s `backup` test and on real Podman in the `groves-e2e` job (`a_grove_is_rebuilt_from_its_record_over_its_home`). |
| HB8 `manifest_round_trips` | The manifest reads back as written; arbitrary bytes never panic the reader. | Property-tested (`hb8_manifest_round_trips`, `hb8_parse_never_panics_on_arbitrary_bytes`, `hb8_parse_never_panics_on_nearly_right_text`, with a mutant that fails the round trip). Not proved. |

Assumed, not proved: that `renameat2` with `RENAME_EXCHANGE` is atomic on the backup's filesystem and that `fsync` does what it says. A filesystem that cannot exchange two folders is refused when the location is chosen (`Reason::CannotSwapFolders`), before anything is copied. The service (`alder-backupd`, #569) is tested over real directories (`crates/alder-backupd/tests/engine.rs`: back up, change, back up again, restore into a fresh Home, a restore that asks, a location inside Home, a run that would not fit) and drilled in the dev VM (recorded in the pull request); the service does not add a claim of its own, it runs the machine the claims above are about.

### Units

`alder_kernel::units`

| Claim | Statement | How |
| --- | --- | --- |
| G1 `to_physical_monotone` | Converting logical to physical pixels at a scale preserves order and never overflows for lengths a display can have. | Proved |
| G2 `adjacent_no_gap` | Two logical rectangles that share an edge share it after conversion: no gap and no overlap. | Proved |

### Quantities: one rule for how a number is printed

`alder_domain::quantity` ([the rule](../crates/alder-domain/src/quantity/mod.rs))

| Claim | Statement | How |
| --- | --- | --- |
| Q1 `total_over_u64` | Every function (`size`, `size_of`, `rate`, `duration`, `remaining`, `age`, `day_and_time`, `Percent::of`) returns a non-empty text for every `u64` input and every offset. | Property-tested (and no panicking operation in the module: Tauten reports none) |
| Q2 `size_monotonic` | A larger byte count never prints as a smaller one (unit, then amount). | Property-tested |
| Q3 `size_digits` | A shown size is below 1000 in its unit (except terabytes), and has a decimal only below 100. | Property-tested |
| Q4 `size_of_never_inverts` | In "used of total" with used not above total, the printed used amount is not above the printed total. | Property-tested |
| Q5 `future_is_just_now` | An age whose `then` is not before `now` is "just now", never negative. | Property-tested |
| Q6 `age_monotonic` | An older thing never reads as younger. | Property-tested |
| Q7 `duration_two_units` | A duration has at most two units, the second the next smaller and not zero. | Property-tested |
| Q8 `remaining_never_short` | Below an hour, the time left shown is at least the time left. | Property-tested |
| Q9 `dates_are_dates` | Any instant more than a year before now prints as a date with a valid day. | Property-tested; the calendar conversion is checked by the example table (1970-01-01, 2000-02-29, year boundaries), not by an independent reference |

### Open and handoff: an offer stays where it was made

`alder_apps::{open, door}`

| Claim | Statement | How |
| --- | --- | --- |
| OP1 `plan_total` | `offers` and `plan` return for every target, catalogue and set of groves, and every offer has a kit action. | Property-tested (and no panicking operation in the crate: Tauten reports none) |
| OP2 `grove_stays_grove` | A plan for an offer placed in a grove starts and enters that grove and no other, and accepts only a path that grove holds. | Property-tested |
| OP3 `door_round_trips` | `parse(door.app(), door.to_args())` is the same door, for every door; a command line that is not a door is an error. | Property-tested |
| OP4 `one_label` | An offer's action says exactly its label's words, the labels are unique, and none names a product other than the one the owner named. | Property-tested for the action text; tested for uniqueness |
| OP5 `choice_stays_put` | A choice listed by `open::choices` is refused or runs where it says: a host choice never starts a grove or launches a grove's app; a grove choice launches only that grove's own app, with a path under that grove's home, and starts the grove only if the choice said it would. | Property-tested over a changing catalogue and groves (`op5_choice_stays_put`); the stale, moved and foreign cases are unit-tested (`changed_missing_and_inaccessible_choices_are_refused` fails if the app/path check in `plan` is removed, run once as a mutant). Not proved. Several files: `plan_many` is tested, not a claim |

What is not claimed: that the adapter starts what a plan says (the adapter issue), or that `groves enter` honours a folder.

### Configuration

`alder-config`

| Claim | Statement | How |
| --- | --- | --- |
| CF1 `resolve_total` | For any layers, valid or not, `resolve` returns a value of the key's kind for every key of the schema: the highest layer's valid value, else the default. It never fails and never panics on arbitrary bytes. | Property-tested, with a mutant that does not check the value against its kind (`cf1_the_property_catches_an_unchecked_resolve`), and a no-panic property over arbitrary bytes |
| CF2 `last_good` | In the reload machine, a text that does not parse never changes the effective configuration; an invalid value never changes its key. Every such event yields a diagnostic with a line. | Property-tested, with a mutant that takes a broken text as "the file is gone" (`cf2_the_property_catches_a_machine_that_forgets`) |
| CF3 `edit_is_local` | `edit(text, key, value)` parses, reads back `value` at `key`, and keeps every other line of `text` in order: comments, order, spacing and unknown keys survive. Setting a key to the value it has returns the text unchanged. | Property-tested, with a mutant that rewrites the document (`cf3_the_property_catches_an_edit_that_rewrites`) |
| CF4 `unknown_kept` | A key the schema does not know is never an error, never removed by an edit, and is reported once. | Property-tested, with a mutant that drops unknown lines (`cf4_the_property_catches_an_edit_that_drops_unknown_keys`) |
| CF5 `link_never_replaced` | For any chain of links, the write plan contains no step that writes over or beside a link: it writes beside the final target, or returns `Managed`. | Property-tested, with a mutant that writes the link's own path when the target is read-only (`cf5_the_property_catches_a_plan_that_replaces_a_link`) |
| CF6 `derived_is_a_function` | Derived files are a function of the effective configuration and the tokens: the same input gives the same bytes, and no derived file is an input. | Tested for the appearance service: `cf6_derived_is_a_function` (`alder-appearance-core`) writes the same choice with other spacing, comments, key order and layers and gets the same plan; the carry-over and the managed file are tested in `alder-appearance`. The rest of the derived files are #598 |

What is not claimed: that the adapter reads what is on a disk (the adapter issue's tests do), that a person sees a banner, and what a derived file says.

### Themes

`alder-theme-bridges`

| Claim | Statement | How |
| --- | --- | --- |
| T1 contrast | Ink on paper, accent ink on accent, and every text colour on every surface it is used on meet a stated contrast ratio in both palettes. | Tested over the tokens (floats; not kernel). Run today over light, light with more contrast and warm charcoal (4.5:1 for text, 3:1 for the third ink) and every accent. Two pairs miss and are held where they are, issue #446: light `ink-3` on `paper` 2.94:1 and the ochre accent's label 4.02:1. |
| T2 generation is a function (see CF6) | The same tokens produce byte-identical theme files; committed generated files match (`cargo tauten generated`). | Tested: determinism, and the committed `gtk-4.0/gtk.css` equals the generator's output (`alder-appearance` test, in CI's `cargo test`). `cargo tauten generated` is not wired. |
| T3 no structure | Colour files generated for other people's GTK apps contain only colour definitions. | Tested by parsing the output, for every accent |

### Architecture: the rings hold

`cargo xtask graph` over the resolved dependencies and [`rings.toml`](../rings.toml) ([the RFC](rfcs/2026-12-11-monorepo-and-app-architecture.md), accepted 12 December 2026). It is blocking in CI, and `--self-check` plants each violation and requires the detector to name it.

| Claim | Statement | How |
| --- | --- | --- |
| R1 `every_crate_placed` | Every workspace crate declares a tier and a layer, and has a row in the crate map. | Tested (`r1_every_crate_placed_checks_the_tier_as_well_as_the_map`); Tauten checks the declaration too. |
| R2 `inward_only` | A crate depends only on workspace crates of its own or an inner ring. | Tested (`r2_inward_only`) |
| R3 `kernels_alone` | A ring 0 crate has no dependency at all: none outside the workspace, none on another kernel. The rules read the shipped edges: an edge that is only a dev-dependency (`dep_kinds` of Cargo metadata) is not one (#486). | Tested for the workspace edges (`r3_kernels_alone`); Tauten (TAU-T003, `allowed-deps`) owns third-party ones. |
| R4 `pixels_and_world_apart` | Ring 2 (adapters) and ring 3 (the UI kit) never depend on each other. Only ring 4 holds both. | Tested (`r4_pixels_and_world_apart`) |
| R5 `apps_are_leaves` | No crate depends on a ring 4 crate, and nothing outside `apps/<name>/` depends on a crate inside it. Crates of one app may depend on each other. | Tested (`r5_apps_are_leaves_and_foreign_app_models_are_private`) |
| R6 `no_toolkit_inside` | The resolved dependencies of every ring 0 and ring 1 crate contain no `gtk4`, `glib`, `gio`, `libadwaita`, `relm4`, `wayland-*` or D-Bus crate, and such a crate with a third-party dependency declares its `allowed-deps`. | Tested (`r6_no_toolkit_inside`, `r6_a_core_crate_with_outside_dependencies_declares_them`) |
| R7 `one_owner` | Each D-Bus name has exactly one owning crate, and a crate listed as closed is used only by its listed consumers. Each permit constructor (`ForceQuitPermit`, `OverwritePermit`, `DeletePermit`, `ReplacePermit`, ...) is named only in the modules `rings.toml` `[permit]` lists for it, and a public constructor of a `*Permit` type that the table does not list is a finding; each generated file or folder in `[generated]` exists and has an owning workspace crate. **Persisted shapes are not checked:** the lock they would be checked against (`tauten-persisted.lock`) does not exist yet. | Tested for names and closed consumers (`r7_one_owner_allows_named_shell_consumer`, `r7_one_owner_a_served_name_is_listed`): a listed name's owner is a workspace crate, and a `dev.alderlinux.*` or portal name in a D-Bus service file under `apps/*/data/` or the image's `dbus-1/services/` is listed under `[bus]`. A name owned in code with no service file is not seen. Tested for permits (`r7_one_owner_a_permit_made_elsewhere_is_a_finding`, `r7_one_owner_an_unlisted_public_permit_constructor_is_a_finding`, `r7_one_owner_a_listed_module_must_exist`) and generated files (`r7_one_owner_a_generated_file_has_an_owning_crate`), and `cargo xtask graph --self-check` plants both permit violations. The permit scan is textual: test code is exempt, and a permit built by a struct literal or a macro is not seen. |
| R8 `rollback_safe_state` | Every persisted shape says what the previous image does with bytes the next image wrote. The A to B to A drill writes each app's state under B and starts the app under A. | Not written (needs `tauten-persisted.lock` and the drill's app state). |
| R9 `kit_is_complete` | Every `alder-ui` widget has a gallery entry with a fixture for each of its states and a committed reference render in light and the default dark. | Not written (`xtask gallery --check`, with the kit catalogue). |

`cargo xtask claims` checks this document's bookkeeping: a claim that says it is tested has a test whose name starts with its lower-cased ID, a claim marked "Not written" has none, a test named with an ID this document does not list fails, and "Proved" or "Modelled" claims are not checked until the proof records (#78) exist.

## What proofs do not reach

The claims above are about decisions. They say nothing about whether a surface looks right, whether an animation holds its frame rate or whether text is sharp. Presentation code (GTK, Relm4, the QML inside KWin and the session) is outside the proofs, and it is where most of what a user feels is made. It is held to three other checks:

| Check | What it catches | Where |
| --- | --- | --- |
| Design parity | A surface that differs from its mockup | Offscreen renders in CI, and a review per milestone ([design parity](design-parity.md)) |
| Budgets on reference hardware | Latency, missed frames, idle wakeups, memory | Measured at each milestone; a missed budget keeps the milestone open ([polish programme](rfcs/2026-12-10-polish-programme.md)) |
| Golden samples | Text, colour and motion that drifted | Photographs and captures kept in the repository and compared by eye at each milestone |

A proof that the taskbar's model is right does not show that the taskbar is. Both kinds of evidence are reported separately.

## Beyond proofs

- **Fuzzing** for parsers of bytes Alder did not write: notification bodies and markup, desktop entries, Podman's responses and event stream, `bootc status` JSON.
- **Tapes.** Every machine's inputs can be recorded and replayed; a field report becomes a regression test.
- **The drills.** Restart the shell with audio playing; A → B → A; create, reset and delete a grove. They run in CI once Phase 0 provides the VM harness.
- **Survival rule.** An artefact stays only if it is a machine-checked proof about shipped code, a test of behaviour a user can see, or a counterexample finder with a recorded catch.
