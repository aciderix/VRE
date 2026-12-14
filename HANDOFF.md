# Handoff · Combine image evidence with high-level modelling

Work on `work/vre-creative-workshop`. Fetch and fast-forward before edits. Leave main untouched. Reply in French and keep repository text in English. See [the previous handoff](https://github.com/aciderix/VRE/blob/99fad70/HANDOFF.md).

## Direction

The user clarified that a reconstruction should combine MCP modelling operators with photogrammetry and depth maps on all available views. The agent should author meaningful editable parts, never hand-build the subject triangle by triangle. Use the registered point and patch tests as evidence for the modelling tools. Avoid fitting an old eyeballed mesh. Do not use the uncommitted draft scripts/author/bastet.py. The optional turntable importer remains deferred.

## Current milestone

[Joint registration](docs/joint-registration.md) now solves common camera settings for seven overlapping construction frames. The MCP replay uses nine manually marked landmarks and three separate checks. Check error fell from 7.18 to 1.98 px RMS. This experiment and the brow/iris transfer are measurement tests only. The previous branch tip 99fad70 passed CI. The current workspace suite passed 291 tests, with 25 ignored. Formatting, clippy, MCP replay, GLB re-import and external validation passed.

## Next steps

Use all 27 fit views of the [turntable](references/turntable/guardian/README.md) with local relative fields. The nine holdouts are for frozen evaluation only. The generated images are imperfect witnesses. Use verified local depth maps under out/fusion/batch0 and batch1 if available. The next modelling target is a native high-level solid from fused evidence. Keep numeric uncertainty, source registration, measured constraints and explicit design decisions distinct. Continue [step 14](docs/roadmap.md#next-steps) with partial tracks around the orbit and image matching. Keep the local studies as regression tests.

## Verification

Run cargo fmt --all --check, cargo clippy --locked --workspace --all-targets --all-features -- -D warnings, cargo test --locked --workspace --all-features and cargo build --release --locked --bin vre. From the repository root run python3 -B scripts/guardian_registration.py out/fresh-registration with a new directory. No model or weights are needed for that study.
