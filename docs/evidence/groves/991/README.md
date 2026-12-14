# Groves resource readings (#991)

14 December 2026. GTK debug build, **synthetic readings only**. These crops follow up
[the #985 observation](../../shell/2026-12-14-985-context.md), not a real engine run.

| Check | Light | Dark |
| --- | --- | --- |
| [08](../../../../design/mockups/08-groves.png): `work` retains 4.3 GB and 12.4% without an invented image size or core count. Stopped `playground` keeps its dashes. `rust-dev` retains its limits. | [Cards](cards-light.png) | [Cards](cards-dark.png) |
| [08b](../../../../design/mockups/08b-grove-detail.png): `rust-dev` shows 4 cores and 8.6 GB (8 GiB), not a comparison against a one-core, zero-byte computer. There is no disk split without the image size. | [Detail](rust-dev-light.png) | [Detail](rust-dev-dark.png) |

## Where the readings come from

- `groves-ui/src/worker.rs` passes the nonnegative inspection `SizeRw` (the writable layer, not a package inventory). Independently, `groves-engine/src/ops.rs::snapshot` pairs image IDs and sizes. `Grove::disk` in `groves-ui/src/app.rs` looks up the current container's nonempty image ID. The old lookup substituted zero on a miss. The card and detail now retain either known part, including zero. Only two known parts with a positive sum produce a bar.
- **Wire limitation:** `crates/core/groves-core/src/wire.rs` declares `ImageSummary` with `serde(default)` and `size: u64`. An omitted JSON `Size` on a matching image is already indistinguishable from an explicit zero in `Snapshot.image_sizes`. These checks distinguish a missing match from a supplied zero, not those two wire cases. No wire or engine change here.
- `Grove::cores` uses the definition's CPU limit, otherwise `HostInfo.cpus` from Podman info. Neither a missing host nor zero supplies a usable denominator. The same capacity feeds `cpu_tenths_percent` and the caption. The old code assumed one core; detail also assumed zero host memory. `groves-core/src/view.rs` formats only known quantities. The fixture supplies percentages directly, not samples or a host. It has no containers or image sizes. No fixture values changed.
- `stats::memory` retains the sampled usage. Podman can report host memory as the sample limit. With a positive sample limit but missing or zero host memory, the card therefore leaves the caption blank. A positive limit below a known host total gives “of …”; zero or a limit at or above a known total gives “no limit”. This is separate from the configured limit in detail. The fixture sets `work` to unlimited and `rust-dev` to 8 GiB directly.
- Disk and stats replies use container identity, not a reused name. Replacement clears writable bytes; restart and limit changes clear live samples. The existing measurement schedule is unchanged. The age under Updates is the age of the check, not the last package update.

## Exercise

In the offline Fedora build environment, `cargo test --locked -p groves-core -p groves-ui` covers synthetic samples, unmatched and changing IDs, zero and absent sizes, the disk split, one and many cores, limits, out-of-order CPU samples, restart, stopped and dated readings, and tabular figures. No real Podman backend, actions, desktop session or VM exercised.

Follow-up: synthetic samples at `10 → 20 → 15 → 30` check that `Grove::sample` discards the older timestamp without changing either reading, either series or the CPU baseline at `20`. Tests also check the memory captions above and that missing host capacity never discards known usage. The offline tests for both crates passed again, including the fixture assertions. The original captures were not rerun for this follow-up.

For the captures, build `cargo build --locked -p groves`. Use the headless Sway setup in [#985](../../shell/2026-12-14-985-context.md#reproduce) with `--pull=never --network none`, two build jobs and the worktree's `target`. Each capture uses a fresh container, private HOME and XDG directories, a private session bus without activation directories, Cairo at 1440×900, 1×. Set `GROVES_FIXTURE=1`, adding `GROVES_DARK=1` only for dark. After three seconds crop with `grim -g '280,80 1140x480'` for cards. For detail also set `GROVES_SHOW=rust-dev` and crop `280,80 1140x240`. No keyboard input.
