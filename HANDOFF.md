# Handoff — finish the Mechanical Cube with `compare_views`

Branch `work/vre-creative-workshop`. The last pushed commit before this note was `a744fd9`. This note's commit follows it and adds `render_camera` to `compare_views` outside the summary. CI was green on all eight jobs for every commit up to `9e5bfa9`. Check `a744fd9` and this commit in the GitHub checks.

## Goal

Roadmap step 11, editable parts and inverse design. Make [`examples/cube/assembly.json`](examples/cube/assembly.json) match the six construction views of [`references/cube/views.json`](references/cube/views.json). Measure every change with `compare_views`. Then freeze the result and evaluate it on the two withheld obliques, which is step 12.

The person wants agents to be able to reproduce an object *precisely*, not approximately. Report numbers, and say plainly what is not done.

## Done this session

- **`compare_views`.** It renders the project in each approved view's own pixels and reports:
  - proportions, with `correct_by`;
  - outline runs, naming the part at fault;
  - interior edge recall and precision, with tiles of missing and extra detail;
  - each part's world move and size, confirmed when redundant views agree and `significant` when it fits clearly better shifted;
  - landmark checks and a sheet;
  - a `proposal` edit that moves misplaced parts or agreeing groups, converted into their parents' axes.

  See the [guide](docs/views.md#compare-the-project-with-its-views) and [ADR 0024](docs/decisions/0024-compare-with-reference-views.md). In `parts` or `full` detail each view now also gives `render_camera` and `window_px`. Pass that camera to `vre render` or `vre pick` to reproduce exactly the compared frame.
- **Safety sweep.** `tests/artwork.rs::every_example_agrees_with_its_own_views_and_returns_a_moved_part` checks all nine examples. None receives a proposal against its own renders. A moved part returns within 1.5 px in about half of them, and the tool declines in the rest. No round takes a part further from its place.
- **`case_height` control** (ratio, 1.0–1.15, default 1.075). It stretches a root `case` group vertically. A `turbine` group on the front, and the roof and floor thickness, divide by it, so the rings stay round. The fit is described in [the cube guide](docs/cube-assembly.md#fit-the-case-to-the-views):
  - intersection over union 0.929 → 0.954;
  - outline 6.2 → 4.16 px;
  - edge F-score 0.28 → 0.27;
  - proportions within 1.1%;
  - one connected component, zero crossings at 0.05 mm.

## Measured facts to rely on

- The references' own visual hull, at resolution 96, scores 0.972 and 2.47 px. That is about the floor for any shape against this sheet, because the panels are not drawn exactly to one scale.
- The proposal is withheld while the mean outline error exceeds max(2 × `tolerance_px`, 2) = 3 px. The cube is at 4.16 px, so proposals stay off until its outline improves.
- Remaining outline errors, per edge profile:
  - corner guards (`north_pad_*`, `toe_*`, `boot_*`) reach a few pixels too far while the flanks between them fall short;
  - the front hub protrudes about 10 px beyond the side views' outline. In the references it sits recessed inside the octagonal frame.
- **Front details.** `view_features` on the reference front (window `[9,118,369,511]`) finds the octagonal frame's vertical edges near x = 83.6 and 300, its horizontal edges near y = 197.4 and 434.6, and the hub (`oval0`) at (192.4, 312.1) with a radius of 23 px. The model's octagon is smaller, with a wider black margin. The reference shows two cyan arcs, the model three.

## Tried and rejected, with numbers

- **Global non-uniform scale to `correct_by`:** 0.956 and 3.85 px, but 1–4 crossings.
- **Corner guards pulled toward the axis:** a factor of 0.98–0.94 made the outline worse (4.22–4.83 px) and caused 28–42 crossings.
- **Corner guards kept at their size and translated:** no gain, and 20 parts floating.
- **Flattened turbine:** a 0.85 depth gained 0.1 px and caused 3–28 crossings.
- **Leaving out the most disagreeing view when combining part moves:** it rescued one case and confirmed a wrong move in another.

## Next steps, in order

1. **Front face.**
   - Render the model's front with `views[0].render_camera` from `compare_views {"detail":"parts","views":["front","top"]}`.
   - Measure it the same way as the reference. Put the render into a temporary workspace with `views_edit` (`add_source`, `put_view`), then run `view_features`.
   - Resize and centre the octagonal frame (`porcelain`, `baseplate`, `rim_seat`) and the rings to the reference's edges above.
   - Recess the turbine so that it no longer protrudes in the side views. Move it back as a group rather than flattening it, and check `assembly` on each preview.
   - Target: higher edge recall on the front view, zero crossings.
2. **Corner guards and flanks.** Reshape them, following the outline runs and the per-edge profiles. The profile method is in the git history of this session's scratch work; reproduce it by reading `missing` (cyan) and `excess` (orange) bands from the sheet panels, or simply from `worst_runs`.
3. **Other faces.** Repeat step 1 for each one, driven by `missing_regions`, starting with the tiles under the front and rear lintels.
4. **Proposal.** When the outline is under 3 px, preview each `proposal.edit` with `compare_views {"preview": …}` and with `assembly`. Keep it only if the moved parts' `offset_px` decrease.
5. **Pinned numbers.** After each committed change, update:
   - `docs/cube-assembly.md`, `docs/views.md`, `docs/roadmap.md` and the README;
   - `the_cube_assembly_is_compared_with_its_construction_views` in `tests/artwork.rs`, whose bounds pin the current numbers;
   - the renders, using `examples/cube/{assembly,front,back}.camera.json`;
   - `docs/artwork/cube-assembly.glb`, with `vre export … indexed` and the Khronos validator as in CI.
6. **Step 12.** Freeze the candidate and evaluate it on the obliques.

## Commands

```sh
cargo build --release --locked --bin vre
v=target/release/vre
"$v" call examples/cube/assembly.json compare_views '{}' /tmp/likeness.png --views references/cube/views.json
"$v" call PROJECT compare_views '{"preview": EDIT, "detail": "full"}' /tmp/preview.png --views references/cube/views.json
"$v" assembly PROJECT '{"tolerance_m": 0.00005, "preview": EDIT}'
"$v" views references/cube/views.json view_features '{"view":"front","limit":40,"min_px":24}' /tmp/front-features.png
```

Keep `examples/cube/assembly.json` in its layout of one part per line. Write it with a formatter that dumps each top-level value compactly and each part on its own line, placing `parent` after `name`. The current file round-trips exactly with that rule.

Checks before pushing:

- `cargo fmt --all --check`;
- `cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --locked --workspace --all-features`;
- `cargo test --release --locked --test artwork -- --ignored`, about 80 s;
- `cargo +1.89.0 check --locked --workspace --all-targets --all-features`;
- `python scripts/mcp_smoke.py`, with `mcp==1.29.0` as in CI. Newer `mcp` releases renamed fields.

## Pitfalls

- **Frame drift.** `compare_views` places the model by its bounds unless `frame` is given. Pin `frame` from the first comparison when you compare revisions whose bounds change, or part moves will follow the drift.
- **Catalog budget.** The full tool catalog with a workspace sits just under 80 KiB (`tools::tests::catalog_is_compact_unique_and_typed`). Trim descriptions when adding request fields.
- **The cassette control test.** `check_cube_controls` checks that the cassette's controls leave its housing parts unchanged. A global control such as `case_height` is exempt and checked for joints only.
- **Default summary size.** It is about 12.7 KB on the cube. Keep it under 16 KiB.
