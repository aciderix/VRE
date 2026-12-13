# Perspective and proportion checks

A large displacement can come from camera pose, framing or geometry. Fit several cameras to the **same** landmarks, inspect the withheld points and keep one view fixed while testing edits.

![Sanctuary reference and VRE projection with landmark errors](artwork/sanctuary-landmarks.png)

The left panel is the original PNG. The right panel shows the editable study under the proposed camera. Cyan landmarks drive the fit. Amber landmarks are withheld. A line runs from each annotation to the projected model feature. Compare the bell and the two foreground lanterns.

## Reproduce the five studies

From the checkout root, use Rust and Python 3 with its standard library. Choose a new output directory.

```sh
cargo build --release --locked --bin vre
python3 scripts/lens_study.py out/lenses
```

The [script](../scripts/lens_study.py) keeps the [original landmarks](reference-targets.md) and 8 px frame border. It records the [previous orthographic fit](registration.md#five-independent-trials), fits a constrained parallel view, then tests vertical fields of 12°, 20°, 28°, 36°, 45°, 55° and 65°. Every trial includes all geometry within the border. The chosen projection minimizes the fitting error. The table shows **only the RMS error on withheld points**, in original image pixels. Lower is better.

| Study | Previous fit | Constrained parallel | Fit choice | Choice error | Working decision |
|---|---:|---:|---:|---:|---|
| Pendant | 40.1 | 29.3 | 36° | 32.1 | Reject the proposal and keep the constrained parallel camera |
| Owl | 37.3 | 37.3 | 20° | 36.6 | Small change, check the eyes |
| Gate | 43.8 | 36.4 | Parallel | 36.4 | Pitch reaches the search limit |
| Feline | 44.3 | 37.7 | 12° | 37.1 | Small change, inspect the muzzle |
| Sanctuary | 146.9 | 75.2 | 65° | 58.8 | Recheck the lanterns and pavilion width |

For the sanctuary, most of the gain comes from enforcing the border during fitting. The 65° result is at the upper end of the tested fields. The 55° fit is within 1 px RMS of it. These are working hypotheses. The five images depict different subjects and each supplies just two or three withheld points. No artistic grade, unique focal length or physical scale follows from these numbers.

The script writes `results.csv`, the parallel renders and cameras in `orthographic/`, one [verified checkpoint](registration.md#save-and-reopen-a-review) per subject and settings for subsequent comparisons in `working/`. Each checkpoint retains the actual proposal, even when rejected. The script vetoes a proposal if check RMS increases over the parallel control. This is a study policy. VRE itself never promotes a registration to an accepted review. The script restores each project to a temporary file, checks byte equality and replays its working comparison. Removing the new output folder discards the experiment.

## Use a perspective camera

Set `fov_y_deg` in a [camera](quickstart.md#see-correct-and-compare) or enable **Perspective** in [Studio](studio.md). A minimal manual view is `{"width":960,"height":960,"yaw":25,"pitch":8,"fov_y_deg":45,"mode":"beauty"}`.

- Omit the field for orthographic projection. The pinhole accepts 5° through 110° vertically at unit zoom. The sensor is centered, with square pixels and no roll or distortion.
- `target` is a world position in metres. `span` is the vertical extent in metres at that plane and unit zoom. Eye distance equals span divided by twice the tangent of half the vertical field. Auto framing fits the vertices at unit zoom. Zoom changes magnification around the same eye. A mesh reaching the camera plane fails the render. Increase span or move the target.
- The render report includes a frozen `camera`, `projection`, `eye_distance_m`, `effective_fov_y_deg` and `meters_per_pixel` at the target. Parallel views return null for distance and field. A pick reports local scale on a plane parallel to the image at the hit. Depth remains in metres relative to the target, positive toward the eye.
- Pass the returned camera to render, pick, stroke, inlay or [a stored review](review-loop.md). All eight passes use the same center-sample geometry. Beauty also shades four subpixel samples. Parallel contact sheets and turntables keep their previous settings.

## Register and track a feature

Run a single study with `jq` from the repository root.

```sh
v=target/release/vre
d=$(mktemp -d)
jq '.lens_trials_deg=[12,20,28,36,45,55,65]' references/automaton.json > "$d/spec.json"
"$v" register examples/automaton.json references/automaton.png "$d/spec.json" "$d/points.png" > "$d/fit.json"
jq '{warnings,check_delta_vs_orthographic_px,spans}' "$d/fit.json"
jq '.comparison | .tracking.max_span_increase_px=0.5 | .candidates=[{"tilt":-2}]' "$d/fit.json" > "$d/compare.json"
"$v" compare examples/automaton.json references/automaton.png "$d/compare.json" > "$d/trial.json"
jq '(.baseline,.trials[0].evaluation) | {eyes:.tracking.spans[0],blocked}' "$d/trial.json"
```

The CLI, MCP and Rust use the same [registration contract](registration.md). Keep the asset ID, original PNG digest, dimensions and named mesh IDs. Changes to settings are previews. Discard the result to revert. Only an explicit edit changes the model.

- Supply up to eight distinct `lens_trials_deg` with an orthographic seed. For one prescribed perspective field, set `review.camera.fov_y_deg` and omit the list. The fitted zoom is 1. The target plane passes through the fitting landmarks' centroid. Each pose uses a bounded scale search and a least-squares lateral shift subject to the frame limits. Up to five rounds add extreme vertices to the constraints. The angle search is local and can miss the global optimum.
- `lens_trials` gives each camera, fit and check errors, coarse pose ambiguity and which fit was selected. `check_delta_vs_orthographic_px` is available with a parallel control and withheld points. Positive values indicate regression. To reuse a parallel control after rejection, copy `.lens_trials[0].camera` into `.comparison.camera`.
- Optional `spans` lists up to 64 unique unordered pairs of distinct landmark names, for example `[["left_pupil","right_pupil"]]`. Each report gives observed and projected Euclidean lengths, the signed difference in pixels (model minus reference) and its range across tested cameras. `check_only` is true if both endpoints were withheld. Each trial's `spans_px` follows input order. Spans never steer camera fitting.
- Supplying spans carries `tracking` into the returned `comparison`. The [comparison](refinement.md#compare-a-png) remeasures the baseline and each candidate under one fixed camera. Tracking requires a target, span, asset, digest, 2–64 landmarks and 1–64 pairs. Missing parts, unknown names, invalid positions and duplicate pairs fail validation. A hidden mesh can still project a bounding-box landmark. Inspect `visible_part_pixels`.
- Optional `tracking.max_span_increase_px` is a finite nonnegative tolerance. A candidate is blocked as `span(a,b)` if any absolute distance error increases over the baseline by more than this tolerance. Omitting it reports measurements without a veto. Selection still requires lower image loss and satisfaction of other guards. Recheck any proposal against neighboring geometry and another angle before committing.

Across the eight cameras, the owl's pupils project **48.7–54.1 px too far apart**. The sanctuary's lanterns project **94.5–175.9 px too close together**. These are leads for inspection. Moving an eye also affects its housing, brow and clearance at the beak. An improved span alone cannot certify a repair.
