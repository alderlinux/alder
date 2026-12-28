<!-- Name the accepted issue. Use "Refs #N" for partial work and "Closes #N" only when this satisfies the issue. -->
Refs #

## Outcome

<!-- What a user or a maintainer can now observe. Name the governing RFC if there is one. -->

## What was exercised

<!-- Commands and their results, test names, a VM run, a screenshot next to the mockup. Say plainly what was NOT run. -->

- [ ] `cargo fmt --check`, `cargo test --workspace`
- [ ] `cargo tauten check` (pure crate effect budgets in `tauten.v2.toml` clean)
- [ ] `cargo deny check`
- [ ] Image changes: `bootc container lint` passes; booted in a VM: yes / no
- [ ] Surface with a mockup: parity points checked ([docs/design-parity.md](../blob/main/docs/design-parity.md)); screenshot attached

## Notes for the reviewer

<!-- New dependencies and why; new crates with their tier and layer; documentation updated; upstream issues linked. -->
