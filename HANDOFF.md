# Handoff · Measured detail inventory (ADR 0028, roadmap step 13)

Branch `work/vre-creative-workshop`. Fetch and fast-forward before making changes; leave `main` alone. The last commit before this handoff's commit is `2851c40` (ADR 0028). This handoff's commit adds the first version of `measure_face`.

## Goal

The user's priority since 14 December 2026: stop approximating details by eye. An agent must build every detail from a measured record and check it against the render. [ADR 0028](docs/decisions/0028-measured-detail-inventory.md) sets the rules:

- the original decides, and generated views are witnesses;
- code comes before light local models;
- five steps, each with a tested tool.

Step 1 is `measure_face`: measure a visible round face.

Why: the relic matches its original's outline at 0.876 IoU. Rectifying the original's dial showed that the model is still wrong:

- the original has 16 sunburst spikes; the model has 32, in two crowns of 16 (`sunburst` and `corona` in `examples/relic.json`);
- the model has a thin bezel with 4 claws where the original has a wide engraved setting;
- the model's stone is about a quarter too large.

## Done

- ADR 0028 with roadmap step 13 and the README list (`2851c40`).
- `measure_face`, first version, in `src/face.rs` (about 1,250 lines):
  - read-only, with no format change;
  - wired into `src/views.rs` (dispatch), `src/tools.rs` (catalog and routing) and `src/lib.rs` (schema);
  - the views catalog budget rose from 80 to 84 KiB (test `catalog_is_compact_unique_and_typed`); the default MCP catalog keeps 72 KiB;
  - `features::Oval::fit` is now `pub(crate)` and reused.
- Method:
  1. Lab colour region around `seed_px`, with ΔE below `tolerance`, inside the approved silhouette.
  2. Boundary points with normals.
  3. RANSAC ellipse, 3,000 deterministic draws, scored by support × angular coverage. The seed must lie near the curve (radial 0.7–1.35).
  4. Second concentric edge. The plane averages both edges when their tilts agree within 3°.
  5. Rectification: stretch the minor axis by 1/q. R0 is the semi-major axis.
  6. Rings: the 65th percentile of the radial edge profile.
  7. Repeats: angular power spectrum of Lab annuli 0.06 R0 wide, orders 2–64. The fundamental is chosen among the strongest order's divisors.
  8. Centres: grid search for maximum rotational symmetry. Height = offset along the tilt / tan(tilt).
  9. Spots: spectrum of the similarity to the spot's colour at its radius, around every centre. Ranked by ratio × completeness² / (1 + 10·rms/step). The spot itself must sit on the ring.
- Tests in `src/face/tests.rs`:
  - rectification round trip;
  - order and phase of a synthetic pattern;
  - the fundamental rule;
  - silhouette fill with a hole.
- Documentation: [docs/views.md § Measure a round face](docs/views.md#measure-a-round-face).

### Results on the relic original

The original is `references/relic.png`, measured as a fit view with the step-4 silhouette.

- Plane: tilt 26.3°, R0 289.5 px. The two enamel edges differ by 4.8°.
- Around the refined stone centre (724.6, 490.1):
  - order 16 from 0.42 to 0.54 R0, ratio 20.2: the spikes;
  - 8 spots at 0.295 R0: 7 seen, one predicted at 313°;
  - rings at 0.224 R0 (the stone) and at 0.283, 0.335 and 0.349 R0 (the setting).
- Height of the stone's plane: 0.734 R0.

### Results on a render of the model

The render was made under the registered camera, yaw −23.65°, pitch −14.23°.

- Tilt 27.1° against 27.4° expected: the plane fit is validated on known geometry.
- Not yet right: around the model's stone no order 16 or 32 was found, spots gave order 3, and the height is 0.234 R0.

## Not done, in order

1. **Fix the model-render case before anything else.**
   - Check the starting centre. (683.8, 537.8), the teal centroid, may not be the stone's centre.
   - Check whether the four claws and the 16+16 alternating spikes defeat the refinement's choice of target bands.
   - Expected: order 16, with `strongest_order` 16 or 32; 8 spots; and a stone ring larger than the original's 0.224 R0.
2. **Add the acceptance test** in `tests/artwork.rs`. Build a temporary workspace with `references/relic.png` as source `original` (kind `image`) and view `oblique` = [0,0,1254,1254], role fit, camera yaw −25 pitch −7. Approve the silhouette from `view_mask` with `{"settings":{"step":4}}`. Call:

   ```json
   {"view":"oblique","seed_px":[394,381],"centres_px":[[723,490]],"spot_px":[673,548]}
   ```

   Assert:
   - an order-16 repeat around `centre 1`;
   - the first spot ring around `centre 1` has order 8, at least 7 seen and at most 1 missing;
   - the tilt is between 24° and 32°.
3. **Add a synthetic end-to-end test:** draw a tilted disc with an enamel ring, N teeth and M spots around a raised centre at a known height. Check tilt within 1°, counts exact, height within 0.03 R0, and errors (holdout refused, seed outside the window).
4. **Step 2 of ADR 0028:** run `measure_face` on the render under the original's camera and compare record by record: counts, radii in R0, spot positions, heights. Report missing, extra and off-by-how-much.
5. **Then the older work below,** unless the user says otherwise.

## Commands

```sh
cargo fmt --check && cargo clippy --release --all-targets -- -D warnings
cargo test --release --lib          # 168 tests, 4 in face::tests
cargo test --release --test artwork # 19 tests
```

Relic check: build the workspace as in item 2 above, then run:

```sh
target/release/vre views WS measure_face '{"view":"oblique","seed_px":[394,381],"centres_px":[[723,490]],"spot_px":[673,548]}' sheet.png
```

## Decisions and pitfalls

- **The seed must lie on the ring's colour.** Check `plane.seed_lab`. (420, 420) on the relic is dark metal and gives a false circle; (394, 381) is enamel, Lab (32, −9, −12).
- **The tilt carries the two edges' spread.** At 4.8°, heights are uncertain by about 15%. Heights also share one unknown sign per face. Never present them as metric.
- **Do not tune the tool to make the model's 32 spikes read 16.** The model is wrong there, not the tool.
- **Rectified face coordinates are relative to the ellipse's centre.** Raised elements shift along `minor` by height × tan(tilt).
- **Measurement scripts stayed in the session's scratch space.** The prototype that validated these methods was Python with OpenCV; nothing of it is in the repository.

## Proposals from a ChatGPT discussion (added at the user's request, 14 December 2026)

The user discussed VRE with ChatGPT while Codex was paused and asked to record its proposals here. They are proposals, not decisions: confirm priorities with the user before changing the order above.

Overall idea: VRE should become a tool of visual perception and metrology as much as a 3D tool. Better modelling tools do not fix an agent's imprecise reading of images. It rebuilds what it understands of the object, not what the image contains. The agent becomes an architect and supervisor; algorithms handle numerical precision.

1. **Image analysis layers.** Decompose each image into complementary layers:
   - silhouette;
   - segmentation of components;
   - depth and surface normals;
   - edges and curvature;
   - feature points;
   - vectors: lines, arcs, ellipses, curves;
   - symmetry and repeats;
   - material regions;
   - relief: engravings, hollows, bumps;
   - confidence.

   Some come from classical algorithms, others from AI models. Evaluate each layer's reliability separately.
2. **Visual metrology.** On the cube, for example:
   - a screw: apparent diameter, centre, outline, recess shape, orientation and cues of insertion depth;
   - the central propeller: angles between blades, profiles, varying widths, curvature, joints and depth differences;
   - an angle bracket: exact polygon, planes, chamfers, fillets and openings.

   The agent queries VRE for coordinates, distances, angles, profiles and geometric constraints instead of estimating them by eye.
3. **Specialised models to evaluate.** Check each one's licence and its accuracy on VRE's objects before integrating it. Keep the Rust core, with independent, replaceable inference modules run only when needed.

   | Model | Use |
   |---|---|
   | Depth Anything V2 Small | depth |
   | SAM 2.1 Tiny | segmentation |
   | DSINE | surface normals |
   | DeepLSD | precise line segments |
   | Tiny RoMa | pixel correspondences between views |
   | VGGT | multi-view cameras and geometry |
   | OpenCV | measurements, contours, ellipses, patterns, transforms |
   | nvdiffrast | geometric optimisation by differentiable rendering |

4. **A digital microscope.** The agent should not only receive a whole image reduced for its vision model. Inspect hierarchically: object, component, detail, micro-detail. VRE scans every region at the original resolution and puts the regions with complex detail on a work list. A small engraving covering 0.1% of the image is then not ignored. Zooming creates no information that the original lacks.
5. **A measured pipeline, not the agent's judgement of resemblance.**
   1. HD references.
   2. Contours, depth, normals, segmentation, curvature and correspondences.
   3. A geometric and visual database of measurements, relations, constraints and uncertainties.
   4. Parametric construction by the agent.
   5. Numerical optimisation of the parameters.
   6. Local and global error.
   7. Refinement until convergence or the limit of the data.

   Example: the agent decides a part is an ellipse; a solver finds the parameters that best match the observed contours.
6. **Generated views stay hypotheses.** Detect when a detail disappears, changes shape, moves or changes size between views. Use four provenance levels:
   - **observed**: measurable in the original;
   - **corroborated**: consistent across several views;
   - **inferred**: estimated by an algorithm or a model;
   - **unknown**: impossible to determine from the references.
7. **Measure real progress.** Build a corpus of known 3D models and generate their reference images automatically, without giving the models to the agent. Reconstruct them, then compare with the ground truth on:
   - surfaces and volumes;
   - component positions;
   - curvature and fine details;
   - editability.

   This shows objectively whether a depth or segmentation model helps.
8. **A dedicated phase.** Pause improving the five demonstration models and build a "VRE Visual Intelligence Engine": acquisition, extraction, measurement, structuring and validation of visual information. Keep VCL, the geometry engine, semantic relations, critique and correction as its foundations.

Claude's assessment, also awaiting the user's choice:

- **Records, not maps.** A map is still an image to interpret; the agent needs numbered records tied to parts, with uncertainty.
- **Hardware and licences.**
  - SAM 2.1 Tiny, DSINE and DeepLSD can run without a GPU.
  - VGGT, about one billion parameters, and nvdiffrast need one.
  - nvdiffrast's licence may restrict commercial use; check it.
- **Every model must pass the corpus before it is trusted.** Depth Anything was weak on these images ([depth.md](docs/depth.md)). Three of the five generated sheets are inconsistent by tens of pixels.
- **Suggested order:**
  1. the corpus and its scoring;
  2. the microscope;
  3. finish `measure_face` and step 2 of ADR 0028;
  4. solver fitting of primitives, extended to polygons and profiles;
  5. segmentation, then normal adapters, each validated on the corpus.

## Earlier work, unchanged

- [Five inferred reference sheets](references/generated/README.md) are construction hypotheses only. The [relic test](references/generated/README.md#test-on-the-relic) approved the relic's three outlines (workspace revision 1).
- Cube:
  - Keep the [accepted assembly](docs/cube-assembly.md) and the [oriented variant](docs/cube-assembly.md#experimental-oriented-variant) with their freezes and evaluations.
  - The obliques must never support a blind claim.
  - [fit_ovals](docs/views.md#fit-measured-ovals) and the unapplied [hub proposal](docs/evidence/cube-oriented.json) stay as they are.
- [Optional depth adapter](docs/depth.md): `compare_depth`, CPU only. It is weak on the generated sheets.
- Older next steps:
  - test the cube's side assignment alone;
  - benchmark the depth control on known relief;
  - extend measured fits to contacts and clearances;
  - compare candidates with an oblique original under its registered pose inside VRE.
