# Handoff

Read this first (see `AGENTS.md`). Delete this file in the commit that finishes the task below.

## Goal

Roadmap step 10, the **visual hull** (`docs/roadmap.md`, `docs/native-multiview.md#construction-and-checks`, item 3). Intersect the approved silhouettes of any number of views under fitted cameras, so that the first 3D estimate of a subject comes from its reference views. The person wants every tool to work for any number of views, not only the cube's eight.

## State

- Branch `work/vre-creative-workshop`. Last commit with green CI on all 8 jobs: `3358a4b` "Fit parallel cameras to any number of views and report inconsistent ones". The commit that adds this file also adds the draft below.
- **Done and tested** (steps 7 to 9 so far):
  - Tasks, progress and cancellation: ADR 0016.
  - The reference workspace: `docs/views.md`, ADR 0017.
  - `view_mask`, with masks, holes, outlines and mirror axes: ADR 0018.
  - `fit_cameras`, with parallel cameras, relative sides, a scale per source or per view, and inconsistent views: ADR 0019.
  - The cube's workspace `references/cube/views.json` is at revision 2. It holds approved outlines for the eight sheet views and camera hypotheses for the six fit views. One scale per view is needed, because the sheet is not drawn at one scale.
- **In progress:**
  - `src/cameras.rs` now exposes typed `Fitted` cameras in `Solution.cameras`, with `axes`, `project` and `eye`. It compiles and its tests pass.
  - `src/hull.rs` is a **draft**: it is **not declared in `src/lib.rs`**, has never been compiled, and its tests file `src/hull/tests.rs` does not exist.
  - The draft defines `Request`, `Stencil` (even-odd fill of a view's silhouette over its window), `carve`, `Hull::mesh` and `report`.
    - `carve` projects voxel centres with `Fitted::project`. It counts, for each view, the voxels it alone carved, and lists conflicts when nothing remains.
    - `Hull::mesh` turns boundary faces into rectangles and returns triangles in metres, resting on y = 0.
    - `report` returns the measurements. In `full` detail it also returns `changes`: an upgrade to VCL 4, then a `put` of a `surface` part with role `visual hull` and provenance `inferred`, naming its views.
- **Not started:** primitives for step 9, meaning lines, circles, ellipses, curves and repeated details, plus orientation refined from shared landmarks; and step 11.

## Next steps, in order

1. Finish `src/hull.rs`:
   1. Replace `crate::vre_identifier`, which does not exist, with a part ID check: the core's `vcl::identifier` is `pub(crate)`. Either expose a public helper in `vre_core` or check the ID in place.
   2. Declare `pub mod hull;` in `src/lib.rs`.
   3. Add a `visual_hull` workspace tool. Add its dispatch in `src/views.rs` `call` and the name list in `src/tools.rs`. Add a catalog entry in the `views` feature with a short description: the catalog test bounds the full catalog at 80 KiB. Add `"visual_hull"` to `schemas()` in `src/lib.rs`.
   4. Check winding: a `surface` part needs outward counterclockwise triangles. Check the mesh with `assembly` or by rendering it in clay.
2. Write `src/hull/tests.rs` with synthetic silhouettes, rectangles and polygons in source pixels on a workspace:
   1. A box seen from six axis views gives the box, with a fill near 1.
   2. An L-shaped prism is recovered.
   3. A deliberately shrunk mask shows in `carved_alone` for that view.
   4. An empty intersection names the conflicting view.
   5. Two views give `spanning = false` and a warning.
3. Add a release test in `tests/artwork.rs` on calibrated renders. Render a known model, for example a bevel or the portal, from six axis views and one oblique, with a fixed `span` and `target`. Get masks with `vision::segment` and outlines with `vision::report`, then build a temporary workspace. The hull must contain the object, with a volume at least that of the object. Rendering the hull from each view should reproduce each silhouette, with an IoU of 0.95 or more.
4. Run the hull on the cube with `vre views references/cube/views.json visual_hull '{"detail":"full"}'`. Optionally add it to a project with `vre call PROJECT preview/apply`, then render it. Record the results in `docs/views.md` and in an ADR, 0020.
5. Update `docs/roadmap.md` step 10 and `docs/native-multiview.md` item 3, then delete this file.

## Verify

```sh
cargo fmt --all --check
cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings   # CI uses the latest stable clippy
cargo test --locked --workspace --all-features
cargo test --release --locked --test artwork -- --ignored
cargo build --locked --bin vre && python scripts/mcp_smoke.py   # with mcp==1.29.0 in a virtual environment
```

## Decisions and reasons

- Parallel cameras from silhouette bounding boxes; perspective and roll come later (ADR 0019). The sides of the subject's box are relative, the largest set to 1, and `unit_m` converts them to metres as an explicit assumption.
- The hull is proposed as an edit; nothing is written to the workspace. Its provenance is `inferred`, and recesses that no silhouette shows stay filled. Held-out views are never used to build it.
- The hull's default scale is one scale per view, because the cube sheet's panels differ by up to 12%.

## Pitfalls

- CI's clippy is newer than the container's: run `cargo +stable clippy`. It now flags `chunks_exact` with a constant size.
- On Windows CI, random property tests can find new cases. Fix the reference oracle, not VRE, when VRE's stricter rule is right.
- The sign of a view's yaw matters for the hull, unlike bounding boxes. The cube's side signs are unconfirmed (see the views' notes).
- The workspace file writes number arrays on one line, through `inline_numbers` in `src/views.rs`. Keep edits going through `views_edit` so the journal stays consistent.
