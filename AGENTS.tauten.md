<!-- tauten agent profile, cargo-tauten 2.1.0. Project-specific rules live in AGENTS.md. -->
## Strictness profile (tauten 2.1.0)

This workspace uses **tauten 2.1.0** (`tauten.v2.toml`). `cargo tauten check`
must pass before you report a task as done. It runs `tauten-driver` on
Charon's pinned nightly (`nightly-2026-09-17`) inside an isolated
`target/tauten-v2` directory (leaving stable builds untouched) and evaluates
compiler-resolved MIR/`TyCtxt` Fact Graphs with Lean-proved
`tauten-analyzer-kernel`.

**Claim bases.** Every diagnostic carries an honest claim basis:
- **proved-under-assumptions**: decided by the Lean-proved
  `tauten-analyzer-kernel` over compiler-resolved MIR facts.
- **compiler-mir**: decided directly over `rustc`'s typed MIR and `TyCtxt`.
- **heuristic**: advisory warning threshold that never blocks CI.

### Rules enforced by `cargo tauten check`

| Rule | Severity | Basis | Meaning |
| --- | --- | --- | --- |
| `TAU-E001` | error | proved-under-assumptions | Component effect budget violation (`fs.read`, `fs.write`, `net`, `clock`, `env`, `process`, `unsafe`, `ffi`) across calls, closure/coroutine captures, and `dyn Trait` coercions. Pure crates locked to `effects = []` in `tauten.v2.toml` cannot acquire effects silently. |
| `TAU-E002` | error | proved-under-assumptions | Inferred effects lock drift (`cargo tauten effects --lock`). |
| `TAU-R006` | error | compiler-mir | Linear `#[must_finish]` type dropped on normal or `?` exit without completion. |
| `TAU-A020` | error | compiler-mir | Detached `JoinHandle` / `smol::Task` dropped silently (`deny_join_handle_drop = true` in `tauten.v2.toml`). |
| `TAU-A008` | error | compiler-mir | `#[non_suspendable]` or lock guard (`MutexGuard`, `RwLock*Guard`, `Ref*`) held live across `.await`. |
| `TAU-U003` | error | compiler-mir | Exported `extern "C"` function may unwind across an FFI boundary. |
| `TAU-U004` | error | compiler-mir | Explicit production `panic!`/`.unwrap()`/`.expect()` outside `#[tauten::startup]` (shrink-only `tauten-structure-ratchet.toml`). |
| `TAU-C001..C004` | error | compiler-mir | Function cognitive complexity, nesting depth, file production SLOC, and split-invariant ADT surface budgets (`tauten-structure-ratchet.toml`). |
| `TAU-S050` | error | compiler-mir | Narrow capability minted outside `#[tauten::startup]`. |
| `TAU-S051` | error | compiler-mir | Test or mock capability constructor called in production code. |
| `TAU-P001` | error | compiler-mir | Transitive persisted ADT shape drift (`tauten-persisted.lock`). |
| `TAU-M001` | warning | heuristic | Large intra-crate module dependency cycle (reports smallest breaking edges via `cargo tauten modules`). |
| `TAU-M002` | error | proved-under-assumptions | Cross-component dependency violation or stale shrink-only ratchet. |
| `TAU-M003` | error | compiler-mir | Unclaimed non-test module when `require_component_coverage = true`. |

### Working agreements

1. **Zero `#[effects]` attribute boilerplate.** Effects are inferred bottom-up
   from MIR automatically. Never add `#[tauten::effects(...)]` attributes.
2. **Never widen a pure crate's effect budget in `tauten.v2.toml`.** Kernel,
   domain, and model crates locked to `effects = []` stay pure; IO, clocks,
   env, processes, and `unsafe` live in `edge` crates and reach pure code as
   parameters and events.
3. **Keep tiers and layers declared.** Every crate still declares
   `[package.metadata.tauten]` (`tier` and `layer`) for Alder's ring rules
   (`cargo xtask graph`, `cargo xtask crate-map`, `cargo xtask spawn`,
   `cargo xtask taste tokens`), alongside its `[components.<crate>]` budget in
   `tauten.v2.toml`.
4. **Shrink budgets and cycles as you refactor.** Use `cargo tauten audit` to
   inspect exact transitive `unsafe`/FFI reachability and `cargo tauten modules`
   to inspect intra-crate cycles and breaking edges.
5. **Dual Lean 4 proof paths.**
   - Pure value-oriented domain/model crates: `cargo tauten emit-lean -- -p <crate>`
     emits bare Lean 4 in under 1 second.
   - Imperative `no_std` kernels (`alder-update-kernel`, `groves-kernel`,
     `alder-fileops-kernel`): Charon + Aeneas + `TautenMachine.Calibrate`
     (`proofs/gate.sh`, run via `cargo tauten proofs` inside
     `ghcr.io/tauten-dev/tauten-lean:v2.1.0`).
6. **Code hygiene alongside MIR checks.** `cargo clippy --locked --workspace --all-targets -- -D warnings`
   remains mandatory; do not add `#[allow]` (use `#[expect(lint, reason = "...")]`
   on the smallest item only when truly safe, never in a kernel crate).
