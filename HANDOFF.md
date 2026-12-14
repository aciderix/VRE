# Handoff · Stability of measured features and the ring plane

Work on `work/vre-creative-workshop`. Fetch and fast-forward before any changes. Leave `main` alone. Implementation commit `bb5456c` follows the five-run colour study at `1e59f21`. Claude then added the ring plane (`fe15620`, refined in the commit that carries this handoff). The user requested pushes.

## Goal and decisions

The user wants agents to recover detailed, editable geometry from evidence with as little visual guesswork as possible. Prioritise the software over polishing example scenes. Original images decide observable claims. Generated views carry hypotheses. Keep a working native CPU route with no model downloads. One RGB image cannot establish hidden volume, scale or reflectance.

Read [ADR 0030](docs/decisions/0030-check-face-stability.md), [ADR 0028](docs/decisions/0028-measured-detail-inventory.md), [ADR 0029](docs/decisions/0029-measurement-controls.md), the [replay and evidence](docs/metrology.md) and [roadmap step 13](docs/roadmap.md). The earlier [ChatGPT research proposals](https://github.com/aciderix/VRE/blob/1cab21c/HANDOFF.md#proposals-from-a-chatgpt-discussion-added-at-the-users-request-14-december-2026) remain available. Gemini's dependency suggestions were screened against crates.io metadata and prioritised in ADR 0029. No external weights, new runtime or dependency. No project or workspace format change.

## Latest result

- **The relic's dial was corrected from the measurements** ([details](docs/metrology.md#correcting-the-relic-from-the-measurements), image `docs/artwork/relic-correction.png`). In `scripts/author/relic.py`, then regenerated:
  - `jewel` goes from 21 to 16.8 mm;
  - the bezel is gold and runs from the stone's edge to 21.2 mm;
  - the cabochons move to 22.1 mm;
  - `corona` and `claws` are removed;
  - `sunburst` is one crown of 16 rays, in line with the arms, from 27 to 43 mm.

  With the ring plane on both sides of `examples/metrology/compare.json`, compared to the original:
  - the rays are 16 and 16, with a phase difference of +3.3° (was −7.9°);
  - the stone's edge is +0.030 R0 (was +0.089 with the colour plane);
  - the cabochon ring radius is +0.038 R0 (was +0.056).

  The original's own spot ring reads order 19 under the ring plane: unstable, so not asserted. `examples/refine.json` and `examples/search.json` now narrow the stone to 15.5 mm. The relic tests in `tests/artwork.rs` assert the new agreement.
- **Ring plane ([ADR 0031](docs/decisions/0031-plane-from-concentric-rings.md), [method and numbers](docs/metrology.md#a-plane-from-concentric-rings)).** `measure_face` and `check_face` accept `"plane": "rings"`; `colour` stays the default. The plane comes from luminance edges whose normals point along the radius, binned by rectified radius per polarity. The search covers every tilt up to 65° and every direction, and centres come from crossing normals. The band is 0.45–0.97 of the face's outline radius. R0 is the outer edge of the seed's band.
  - The release test renders a calibration dial with VRE and checks tilt within 1°, centre within 4 px, R0 within 4 px, and a tilt span of at most 0.5° over colour tolerances 12–20. The dial has textured enamel, ticks, a decoy ring, occluding arms and a raised bezel.
  - On eight parallel views of that dial: 0.4° and 2.8 px at most, against 3.2° and 24 px for the colour fit.
  - Perspective is not modelled: one of four views at a 35° field of view is 3.1° off.
- **Relic with the ring plane.** Tilt 25.6–31.5° over the five tolerances, against 21.8–38.0°; rays are order 16 in every trial. The plane is still rejected: projection spread 55 px, and the centres form two groups about 20 px apart depending on the colour start. The generated image's rings do not imply one tilt. Do not use its heights or gaps.
- Run [check_face](docs/metrology.md#check_face) before using any radial target. The five-trial colour sweep replays the earlier tilt span of 21.8–38° and gives a maximum circle projection spread of 57.318 px. One band returns 15 instead of 16. At tolerance 17 the spot family around centre 1 disappears. Preserve that missing result.
- The second replay uses 43 manually placed rim hints. Each point is withheld once and refined against the original pixels using the training ellipse's normal. The five tilts now span 32.538–33.237°, and all five ray orders are 16. Six marks lack a supported transition. Maximum projection spread is 3.049 px against the 3 px screen. The rim plane fails. The spot spectrum even favours 13 with the alternate rectification. Never treat that as a physical count.
- [Evidence and trial status](docs/evidence/relic-stability.json) and [diagnostic overlay](docs/artwork/relic-check-rim.png) are committed. The example is assisted, with no change to the original, cameras, project files or accepted models.
- Tests exercise analytic dials, a rotated cropped ellipse, a corrupted withheld point, cyclic angular shifts and the real full-resolution workspace. The added tool is available through the views CLI, shared tool API and MCP. No extra dependencies. The views catalog remains below 84 KiB.

- **Turntable video test (Stone Guardian; nothing of it is committed).** The user supplied two AI-generated turntable videos (12 s, 1920×1080, 24 fps, 288 frames), of the Guardian and of the Sanctuary. Only the Guardian was tested, with scripts outside the repository.
  - The rotation is not uniform: 1.1 to 2.0° per frame depending on the quarter turn. Each frame's angle came from the scroll of the base's hieroglyph band: phase correlation of a strip between frames, integrated, one turn (frames 28 to 284) normalised to 360°. A constant speed would have put the 90° profile at frame 100 instead of 111.
  - 36 views every 10°, at frames 28, 39, 50, 59, 69, 78, 87, 95, 103, 111, 119, 126, 134, 142, 150, 158, 167, 175, 183, 191, 198, 205, 211, 217, 223, 229, 234, 239, 243, 248, 252, 257, 261, 266, 271, 277. One sheet; camera yaw = minus the object's turn, pitch 0; outlines from `view_mask` with `"holes": false`.
  - A hull carved from 27 views predicts the 9 held-out views at IoU 0.85–0.93 (outline RMS 10–17 px), as well as its own fit views. The generated video behaves like one rigid object.
  - `examples/guardian.json` against the views, one scale per call: IoU 0.74–0.85, outline RMS 13–27 px, worst at the rear three-quarters. The model is 4% too wide and 7% too shallow. The base falls short by 20–47 px. The skull overshoots by 22–43 px in profile and rear views. By eye, the video shows a double halo ring with about 24 inward rays, a sun emblem on the back of the head and a flat collar that wraps round to the back. The model has a single ring, a fin at the nape and a conical collar.
  - Every view is reported inconsistent because the camera fit assumes a box, which does not suit a round bust.
  - The user has not yet chosen what follows: a tool that turns a turntable video into calibrated views, then correcting the Guardian from them, or the Sanctuary video.

## Earlier work

- Fixed ellipse refinement bias when support is identical, the angular location of flat peaks and weak spot acceptance. Height is null below 6° or without refinement. Added independent tilted dial controls to the release CI job.
- `compare_face` pairs radial windows named by the caller under one fixed camera. Check the source and render planes before using phase, radius or centre residuals. Missing or competing candidates get null deltas. The chosen inner edges have opposite polarity. Heights remain inferred in each plane, with sign ambiguity.
- `inspect_details` scans a fit view in full-resolution tiles and measures colour and contrast differences. A surface probe identifies the visible mesh. A part filter also gives whole-mesh measurements, material, topology and projected component centres. The known-box test exercises a single changed pixel, integrity, region, pagination, cancellation and volume.
- [Relic workspace](references/relic.views.json) uses the original image, step-4 outline and a pose estimate. [Paired inputs](examples/metrology/compare.json) use separate render seeds from projected mesh IDs for the setting and rays. A single shared centre missed one layer in the earlier attempt. The original shows 7 spots and predicts an eighth. Both faces return order 16. The compiled model contains two 16-island layers. The original's tilt spread is 4.8°. Source and model setting centres differ by about 79 px under this pose. Check the registration first. No model was edited.

## Next steps

1. Resolve the relic's plane with evidence beyond one image: the ring plane removes the threshold dependence on known geometry but leaves two optima on the relic. Options: score rim marks and rings jointly, model perspective (concentric circles then have shifted ellipse centres), or use another view of the same face. Constrain pose and edge identity with evidence independent of the enamel threshold. First benchmark partial occlusion, nested rims with bevels, lighting changes and perspective on known geometry. Compare the same physical edge across views before trusting R0 or inferred relief. The current detector can jump between neighbouring highlights. Keep the failed real case and the numeric screens. Separate threshold and fold effects in future trials. Investigate normal-aligned signed edge profiles and joint fits with several concentric contours. Then extend the bounded solver to noncircular polygons and profiles with clearance and contact constraints.
2. Trace the setting and engraved curves in an unwrapped band. Validate centreline, width and curvature at native resolution on a known specimen. Separate shadows and paint from relief using another angle. Keep unobserved relief unknown.
3. Persist an inventory with identities, evidence, uncertainty, source/pose invalidation and a tested migration. Bind candidate changes to records, rerender locally and globally under a fixed frame, protect neighbouring parts and verify undo.
4. Proceed to segmentation and symmetry completion, then test generated witnesses against original evidence. Evaluate optional CPU workers for segmentation and normals on the same known controls. [Depth](docs/depth.md) has been weak on generated images. Keep worker licences and weight provenance separate.
5. Preserve the [accepted cube and oriented trial](docs/cube-assembly.md), their freezes and the unapplied [hub proposal](docs/evidence/cube-oriented.json). Isolate side assignment and seek independent views. The already inspected obliques cannot be a blind benchmark. The [five generated sheets](references/generated/README.md) remain hypotheses.

## Verify

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --release --lib face::
cargo test --locked --release --test artwork -- --ignored
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
cargo +1.89.0 check --locked --workspace --all-targets --all-features
cargo build --locked --bin vre
uv run --with 'mcp==1.29.0' scripts/mcp_smoke.py
```

See [the exact calls](docs/metrology.md#check_face) for the diagnostic PNGs and reports. The full-resolution tests are compute intensive. Stick to release for the synthetic dial corpus and artwork acceptance.
