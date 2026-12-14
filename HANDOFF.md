# Handoff · Can a calibrated turntable make a better Guardian?

Work on `work/vre-creative-workshop`. Fetch and fast-forward before any changes. Leave `main` alone. The last commit before this handoff is `d5fc734`; CI was green on it (8/8). Claude stopped at a usage limit. The previous handoff, with the full metrology and ring-plane record, is at [`d5fc734`](https://github.com/aciderix/VRE/blob/d5fc734/HANDOFF.md).

## Goal and decisions

The user wants to know whether enough reliable reference images from different angles let an agent build a better 3D model. "It is just a test." Answer it with measured before/after numbers and images.
- **Tool deferred.** The user accepted a tool that turns a turntable video into calibrated views, but warned that "it is starting to be a lot". Do not build it unless the test shows it is worth it and the user confirms.
- **Data kept.** The user asked for all of the test's material in the repository.
- **Reply to the user in French.** Repository text stays in English.

Read `AGENTS.md`, then [references/turntable/guardian/README.md](references/turntable/guardian/README.md): source, method, baseline numbers, caveats and commands.

## Done

- `references/turntable/guardian/` holds:
  - the user's AI-generated video;
  - the per-frame angles measured from the scroll of the base's hieroglyph band;
  - a 6 × 6 sheet of 36 views, one every 10°;
  - a workspace with 27 `fit` views and 9 `holdout` views (y020, y060 … y340), with approved outlines and yaw hypotheses.
- Baseline:
  - a hull carved from the 27 fit views predicts the held-out views at IoU 0.85–0.93, so the views are consistent;
  - `examples/guardian.json` reaches IoU 0.74–0.85 against the views;
  - the model is 4% too wide and 7% too shallow, its base is too small and its skull overshoots in profile. The README has the per-view table.
- `4c7f4c5` repaired CI. Since the relic correction, a review test had expected a hidden bezel. It now restores the earlier 21 mm stone, and three docs give the relic's new counts (95 nodes, 64,032 triangles).

## Direction set by the user: work from the images, not freehand

The user's words, translated: "We are doing things backwards. We draw a model freehand, then look for what matches the image. Use the images as the blueprint, as in orthographic modelling, through the MCP operations rather than triangle by triangle. Perhaps photogrammetry from one or several views, combined with depth maps, can be the working base."

The test already supports this. A hull built only from the video's images predicts the held-out views at IoU 0.85–0.93. The hand-made Guardian reaches 0.74–0.83 on them. Do not correct `scripts/author/guardian.py` by eye.

Proposed order, not started. Confirm it with the user, then record the change of approach in an ADR.
1. **Image-derived base.** Start from `visual_hull` on the 27 fit views. Refine it where silhouettes see nothing: between the halo and the head, under the collar, the eye sockets. Two refinements:
   - photo-consistency carving across the calibrated views;
   - per-view relative depth from the optional Depth Anything adapter ([docs/depth.md](docs/depth.md)), aligned to the hull's rendered depth with one scale and shift per view, then fused.

   Label the result inferred, with uncertainty per region. Never label it observed.
2. **Parts traced from the images and that base.** Lathe profiles come from silhouettes (base, collar), the halo from measured ellipses (`measure_face`), extrusions and sweeps from contours. Fit each part to the base surface. Keep named, editable parts: AGENTS.md says a hull or scan is not an editable asset. The agent chooses structure; the images give the dimensions.
3. **Verify.** Compare with the held-out views, using the same view sets as the baseline in the README. Make a before/after image and report to the user in French.

Limits to tell the user:
- One image gives no photogrammetry, because there is no parallax. It gives only a relative depth guess, which has been weak on generated images.
- The generated three-view sheets disagree with each other ([references/generated/README.md](references/generated/README.md)). The turntable is the first consistent multi-view source.
- If the example changes, keep `tests/artwork.rs` (search for `guardian`) and the Guardian's counts in `docs/benchmarks.md` and `docs/editability.md` in sync. Regenerate the gallery.

## Pitfalls

- `compare_views` takes at most 16 views and fits one scale per call; keep the same view sets before and after. It refuses held-out views. Its box camera fit flags every view of a round bust in `inconsistent_views`; ignore that flag here.
- Camera yaw is minus the object's turn: at the 90° view the nose points to image right. Frame 28 faces the camera.
- The original `references/guardian.png` is a three-quarter view, not a front view.
- Two held-out frames, 140° and 180°, were looked at during the first inspection. The calibration scripts were not kept; `angles.json` holds their output.
- The user also supplied a turntable video of the Sanctuary. It was not tested or added. Ask for it again if needed.

## Backlog from the metrology work

The relic's dial was corrected from measurements; see [docs/metrology.md](docs/metrology.md). Open items, in the previous handoff:
- resolve the relic's plane with evidence beyond one image;
- trace engraved curves in an unwrapped band;
- persist a measured inventory;
- segmentation and symmetry completion;
- preserve the cube trials.

## Verify

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --release --lib face::
cargo test --locked --release --test artwork -- --ignored
target/release/vre views references/turntable/guardian/views.json views '{}'
```
