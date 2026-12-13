# Handoff — bring the Mechanical Cube to its construction views

Branch `work/vre-creative-workshop`, last pushed commit before this note: `2c92a1a`. CI was green on all eight jobs for `1cfa867`, `f808e06` and `2c92a1a`.

## Goal

Make [`examples/cube/assembly.json`](examples/cube/assembly.json) match the six construction views of [`references/cube/views.json`](references/cube/views.json). Measure every change with `compare_views`, then evaluate the frozen result on the two withheld obliques (roadmap step 12). Suggested targets for the six construction views:

- mean silhouette intersection over union at least 0.97;
- mean outline error at most 2 px, which also unlocks the tool's move proposals;
- edge F-score at least 0.6;
- no confirmed part more than 1 px off.

Keep one connected component and zero crossings and undetermined pairs at `tolerance_m` 0.00005.

## Done

- `compare_views`: [guide](docs/views.md#compare-the-project-with-its-views), [ADR 0024](docs/decisions/0024-compare-with-reference-views.md) and [cube example](docs/views.md#measure-the-cube-assembly-against-its-views). It renders the project in each approved view's own pixels and reports:
  - proportions, with `correct_by`;
  - outline runs, naming the part at fault;
  - interior edge recall and precision, with tiles of missing and extra detail;
  - each part's world move and size factor, marked confirmed when redundant views agree;
  - landmark checks, a sheet, and a `proposal`: one previewable edit that moves confirmed parts or agreeing groups, converted into their parents' axes.
- `vre call PROJECT TOOL ARGS [OUT.png] --views WORKSPACE` runs it from a shell.

## Current measurements

Workspace revision 2, default request:

- **Score:** mean intersection over union 0.929, outline 6.2 px, edge recall 0.24, precision 0.34, F-score 0.28.
- **Proportions:** model `[0.966, 0.954, 0.966]` against reference `[0.953, 1, 0.933]`, so `correct_by` is `[0.987, 1.049, 0.966]`. The case is about 5% too short and 3% too deep.
- **Front:** the top falls short by 6.2 px over 306 px and the bottom by 5.8 px. The lower corners (`toe_0`, `toe_3`) reach 5–6 px too far. The `hub_center` landmark is 5.9 px from the hub cap's centre.
- **Sides:** the top falls short by about 10.5 px and the bottom by 9.6 px. One vertical edge (`port_post_rail`, `forward_post_rail`) reaches 7.9 px too far, the other about 4 px.
- **Top:** the four corner pads reach about 7 px too far.
- **Base:** sills and toes reach 4–6 px too far.
- **Missing detail:** under the front and rear lintels, 94–97% of a tile's reference edges have no counterpart.
- **Proposal:** withheld, because the outline error is above 3 px.

## Experiment not committed

A root group `case` with scale `[0.987, 1.049, 0.966]` over every top-level node scores:

- intersection over union 0.956, outline 3.85 px and edge F-score 0.274, in preview;
- proportion ratios of 1.0.

Its defects:

- It adds one crossing, `back_lip` against `frame`.
- Counter-scaling the round parts so that they stay round adds three more: `porcelain` against `generator`, and `wheel` against `bolt_rim_1` and `bolt_rim_4`. The round parts are `generator`, `wheel`, `rotor`, `rotor_seal`, `bushing` and `hub` on the face, and `charge_bed`, `cowl`, `collar`, `halo`, `energy`, `dial`, `dial_step` and `roof_hub` on the roof.

A global scale is therefore a shortcut. Re-author the case instead.

## Next steps, in order

1. **Parametric case.** Add controls for the case's width, height and depth, each with unit, range and purpose. Drive the following from them:
   - the positions of `face`, `cassette`, `roof`, `floor`, `right` and `left`, now at ±0.3937625;
   - the `frame` surface;
   - the posts, rails, sills and lintels in `forward`, `starboard`, `aft` and `port`;
   - the corner guards in `north` and `south`.

   Round parts keep their shape. Fit the three controls to `proportions` until every ratio is within 1%. Check `assembly` on each preview.
2. **Outline runs.** Follow the outline runs to reshape the corner guards (toes, pads), the lower flanks (`boot_*`) and the side post rails and cheeks.
3. **Proposal.** Once the outline is within 3 px, preview `proposal.edit` with `compare_views` and with `assembly`, then apply it. Compare again after every round.
4. **Missing regions.** Inspect each view's `missing_regions` with `view_image` and `view_features` on that region. Add or reshape the missing detail, starting with the lintel inserts on the front and rear.
5. **Pinned numbers.** Update the docs and tests that pin the cube's numbers:
   - `docs/cube-assembly.md`, `docs/views.md`, the roadmap and the README;
   - in `tests/artwork.rs`: `the_cube_assembly_is_compared_with_its_construction_views`, `cube_fit_reports_a_conflict_and_can_recover_an_undersized_hub` and `check_cube_controls`;
   - `examples/cube/fit.json` if the hub moves;
   - the renders `docs/artwork/cube-assembly*.png` and `cube-assembly.glb`.
6. **Freeze.** Freeze the candidate and start step 12 on the obliques.

## Commands

```sh
cargo build --release --locked --bin vre
v=target/release/vre
"$v" call examples/cube/assembly.json compare_views '{}' /tmp/likeness.png --views references/cube/views.json
"$v" call PROJECT compare_views '{"preview": EDIT, "detail": "full"}' /tmp/preview.png --views references/cube/views.json
"$v" assembly PROJECT '{"tolerance_m": 0.00005, "preview": EDIT}'
```

Before pushing, run:

- `cargo fmt --all --check`;
- `cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --locked --workspace --all-features`;
- `cargo test --release --locked --test artwork -- --ignored`;
- `python scripts/mcp_smoke.py`, with `mcp==1.29.0` as in CI.

## Decisions already taken

- `compare_views` refuses holdouts. Keep the two obliques out of construction.
- No move is proposed while the mean outline error exceeds max(2 × `tolerance_px`, 2 px).
- A group moves as one only when two or more of its confirmed parts, at least half of its measured parts, agree. Generated copies and expression positions are reported, never edited.
- The full tool catalog with a workspace sits just under its 80 KiB budget, as `tools::tests::catalog_is_compact_unique_and_typed` checks. Trim descriptions when adding fields.
