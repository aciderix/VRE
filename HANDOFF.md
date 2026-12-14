# Handoff · Mechanical Cube after the first frozen check

Branch `work/vre-creative-workshop`. The construction candidate and predeclared poses are in `3203713`. This follow-up records the results. Fetch the branch and fast-forward before making changes. Leave `main` alone.

## Current state

Start with the [worked example](docs/cube-assembly.md), [measurements](docs/evidence/cube-views.json), [agent contract](docs/views.md#evaluate-frozen-holdouts) and [roadmap steps 11–12](docs/roadmap.md#next-steps). The goal is faithful editable reconstruction with native CPU tools directed by a host agent, without a separate AI worker.

- `compare_views` previews keep the original frame. An unconfirmed mesh blocks a parent move. Use the fixed placement in `examples/cube/compare.json` across saved revisions.
- Relative to `6155379`, mean construction IoU went from .954 to .959, outline RMS from 4.156 to 3.637 px, interior edge F from .266 to .284. Top and base outlines regressed. Never raise the 3 px proposal threshold to force a correction.
- The cube has 445 mesh parts, one component and zero detected crossings and undetermined pairs at 0.05 mm, including individual control endpoints. GLB was reopened and validated. Recheck all of these after edits.
- Both obliques have now been seen. The [consistency check](docs/cube-assembly.md#oblique-consistency-check) gave .912 IoU on both, a slight regression. Their fixed poses are hypotheses. Keep the roles unchanged. Do not reuse those views for an independent claim. The hero is a duplicate. Preserve the existing request and results with their commit before starting another trial.

## Next work

1. Resolve the side assignment from construction evidence. Test camera tilt and perspective on shared landmarks. The cooler's illuminated strip may be on the wrong side in depth. Use fresh views to verify the chosen interpretation.
2. Measure the horizontal outlines of the guards and sills. Test the upper and lower profiles independently, with explicit per-view regression tolerances. The `right_shell` discrepancy also needs a new check under calibrated cameras. Cut real openings and model the recessed seams now represented by raised inserts.
3. Link `fit_views` targets to measured features and pinned cameras in the workspace. Test guard detachment, infeasible radii and cancellation. Preserve the 6 editable controls. Keep the VCL layout of one part per line.
4. Benchmark on new unseen views, with an independent evaluator, an offline replay and a second host agent. The original artistic benchmark remains open.

## Verification

Run the [replay commands](docs/cube-assembly.md#oblique-consistency-check) at the frozen revision. For new work run `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, `cargo test --locked --workspace --all-features`, `cargo test --release --locked --test artwork -- --ignored` and the Python MCP smoke test from CI. Regenerate all three cube renders and the indexed GLB from the saved model, reopen it and use the Khronos validator. The ignored artwork tests check the saved hashes. Record a new freeze explicitly for any new candidate.
