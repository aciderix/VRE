## Summary

<!-- Describe the intent and user-visible effect. -->

## Scope and design

- [ ] The change follows the VRE product and architecture principles.
- [ ] Domain logic remains independent from UI, MCP transport, and model-specific workers.
- [ ] Data contracts and units are explicit.
- [ ] Documentation is updated where behavior or architecture changed.

## Validation

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --all-targets --locked`
- [ ] Relevant CLI or end-to-end workflow exercised.

## Quality review

- [ ] Failure cases and diagnostics are covered.
- [ ] Destructive edits are previewable or reversible where practical.
- [ ] Reconstruction provenance and uncertainty are preserved.
- [ ] Artistic quality is reviewed at the appropriate scale.
- [ ] No capability is documented as implemented before it exists and is tested.

## Risks and follow-up

<!-- List limitations, migration requirements, and follow-up work. -->
