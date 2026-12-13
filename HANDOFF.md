# Handoff

Read this first (see `AGENTS.md`, "Handing work over between agents"). Delete this file in the commit that finishes the task below.

## Goal

Roadmap step 5, **semantic parts and relations** (`docs/roadmap.md`, [ADR 0013](docs/decisions/0013-assembly-contacts-and-relations.md)). The person wants corrections that are **automated and benefit any 3D model**, not fixes made by hand on one example. The current task is the generic correction operation `settle`. Declared relations in VCL 4 come next.

## State

- Branch `work/vre-creative-workshop`. Last commit with green CI on all 8 jobs: `8f2bd72` "Lay the gate's banner hems on their cloth". The commit that adds this file also adds the draft `src/settle.rs` and nothing else.
- **Done and tested:**
  - VCL 3: `repeat`, `mirror` with a `side` variable, arc paths, the `count` unit and the `relief` shape. See ADR 0012 and `docs/geometry.md`.
  - `examples/gate-v2.json` is the only VCL source of the gate. `examples/gate.json` is the original study, kept for comparison. The separate `observatory` rebuild was retired; git history before `7fb646c` still has it.
  - The `assembly` tool: `src/assembly.rs`, documented in `docs/assembly.md` and ADR 0013 part 1. It measures the contact graph of any project and reports floating groups with their nearest gap. It is available through the CLI (`vre assembly PROJECT [QUERY]`), `vre call` and MCP.
  - The gate's floating banner hems, fixed by hand in the `pier_hem` recipe.
- **In progress:** `src/settle.rs` is a draft. It is **not declared in `src/lib.rs`, has never been compiled, and its tests have never run.** It proposes an edit that lowers named declared parts along −Y until they rest on the first surface below. The drop is computed exactly over triangle pairs: vertices of one triangle inside the other in plan, plus edge crossings in plan. It refuses a declaration that builds several parts (`repeat`/`mirror`), skips parts that already touch, and turns a position given as a number, an `=expression` or a `$key` into the shifted value.
- **Not started:** applying `settle` to the gate, VCL 4 declared relations, roles and provenance.

## Next steps, in order

1. Finish `settle`:
   1. Declare `pub mod settle;` in `src/lib.rs` and add `"settle": schema_for!(settle::Settle)` to `schemas()`.
   2. Add a catalog entry in `src/tools.rs` with the `READ` hints and a short description. The catalog size test is strict. Dispatch it as `"settle" => crate::settle::propose(&project, &decode(args)?)?`. Add `"settle"` to the query group and the usage text in `src/main.rs`.
   3. Fix the draft tests. VCL has **no `box` shape**: use an `extrude` with a rectangle profile. Check in `crates/vre-core/src/geometry/profile.rs` whether `extrude` spans Z from 0 to `depth` or is centred. Remove the placeholder expression in the `leaf` line of the first test, then recompute the expected 5 cm gap and the `=-0.04 - 0.0495` expectation.
   4. Run `cargo test --locked --lib settle`, then clippy and fmt.
2. Apply it to the gate:
   1. List the 56 floating fallen leaves, `west_bed_leaf_*` and `east_bed_leaf_*`, with `vre assembly examples/gate-v2.json '{"detail":"full"}'`.
   2. Run `vre call examples/gate-v2.json settle '{"parts":[...]}'`, then preview and apply the returned `edit` on a copy made with `vre open examples/gate-v2.json /tmp/g.vre`.
   3. Write the resulting document back to `examples/gate-v2.json` and keep its one-entry-per-line layout. A `.vre` file is JSON with keys `cursor, format_version, journal, revision, states`, and the current document is in `states`. Alternatively, edit the leaf positions in the JSON directly with the values from the edit.
   4. Check that `assembly` no longer reports those leaves and that `vre compare examples/gate-v2.json references/gate.png examples/gate-v2.compare.json` keeps a loss of about 0.4091.
   5. Run the release tests, regenerate the images with `cargo run --release --locked --example gate_study`, and update the figures in `docs/assembly.md` and `docs/gate-v2.md`.
3. Document `settle` in `docs/assembly.md`, following the checklist in `AGENTS.md`. Also add a row to the command table in `docs/quickstart.md`, update roadmap step 5 and update ADR 0013's "Not decided here", since settling becomes decided.
4. Implement VCL 4 declared relations, ADR 0013 part 2:
   1. Add `Node.relations: Vec<Relation { kind: rests_on | attached_to | inset_into | free, target, tolerance_m }>`. `required_version()` returns 4 when a node declares one.
   2. Resolve targets under expansion: a target takes the suffix and renames of every repeat or mirror that also contains it. Store per-generator frames in `Scope` in `crates/vre-core/src/instances.rs`.
   3. Make `assembly` compare declared and measured contacts. A failed relation is a finding. An undeclared crossing is reported only for parts that declare relations. A floating group with a `free` part is intended.
   4. Start with the gate's hems, braces, bearings and feet, and the sanctuary's falling leaves and drops. The sanctuary is generated by `scripts/author/`.
5. Add roles and provenance, ADR 0013 part 3.

## Verify

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --release --locked --test artwork -- --ignored
cargo build --release --locked --bin vre && target/release/vre assembly examples/gate-v2.json
```

CI also runs the Khronos glTF validator and `scripts/mcp_smoke.py` with `mcp==1.29.0`. The 2.x Python SDK renamed `serverInfo`, so run the smoke test in a virtual environment with the pinned version.

## Decisions and reasons

- `assembly` measures geometry only. Intent, such as an inset versus a crossing or a part meant to float, comes from declared relations. The sanctuary's falling leaves and drops float on purpose.
- `settle` moves rigid parts along gravity only. A gap that varies along a part, like the hem over the wavy cloth, still needs a reshaped part.
- Repeat instance IDs start at 0. A mirrored subtree keeps its suffixes under the reflection.
- Every figure in the docs was measured. Measure again after any geometry change: assembly counts, compare loss, triangle counts.
- One agent works on this branch at a time. Merge and never rebase or force-push.

## Pitfalls

- The conventions are +Y up, metres, and the front camera on +Z. Compiled meshes are in world space with `f32` positions, so a test that sits exactly on a tolerance can fail by rounding.
- Default agent responses must stay under 16 KiB on the largest example. The release test `default_agent_responses_stay_small_on_the_largest_scene` checks it.
- A perspective camera close to the gate fails with "geometry reaches the camera plane". For close-ups, use a parallel camera without `fov_y_deg`.
