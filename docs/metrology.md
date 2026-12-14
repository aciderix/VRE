# Measuring fine details against an original

An agent can check three separate claims about the [relic](../examples/relic.json). How often does a feature repeat in the image? Where does the render disagree locally? What geometry did the project actually build? All three checks run on CPU with the original reference and the editable project.

## Replay

From the repository root, with the original [workspace](../references/relic.views.json) and the [requests](../examples/metrology/):

```sh
cargo build --locked --release --bin vre
mkdir -p out/relic
v=target/release/vre
p=examples/relic.json
w=references/relic.views.json
$v call "$p" measure_face examples/metrology/face.json out/relic/source.png --views "$w"
$v call "$p" compare_face examples/metrology/compare.json out/relic/pair.png --views "$w"
$v call "$p" inspect_details examples/metrology/relic.json out/relic/local.png --views "$w"
for part in lapis star sunburst; do
  args=$(jq --arg part "$part" '.part=$part | del(.region_px)' examples/metrology/relic.json)
  $v call "$p" inspect_details "$args" "out/relic/$part.png" --views "$w"
done
```

The loop uses jq to select each mesh and the whole view. The [archived JSON](evidence/relic-metrology.json) includes the paired comparison, local scan and the whole-part statistics. The original workspace mask uses the automatic outline at step 4, accepted here for construction. Its boundaries can be wrong around small holes. The render camera uses an estimated pose and fixed framing. Its parameters and the seeds are explicit in the requests.

### What the measurements said before the correction

The table and images below describe the model before [the correction](#correcting-the-relic-from-the-measurements), with the colour plane on both sides.

| Evidence | Original | Render or compiled model |
|---|---:|---:|
| Fitted outer radius R0 | 289.5 px | 281.9 px |
| Apparent tilt / disagreement between two fitted edges | 26.3° / 4.8° | 28.0° / 1.5° |
| Angular order in the chosen ray band | 16 | 16 |
| Supported colour peaks / inferred order | 7 / 8 | 8 / 8 |
| Radius of the sampled spot ring | 0.295 R0 | 0.359 R0 |
| Inner edge candidate | 0.224 R0 | 0.313 R0 |
| Mean local contrast over 1 px in the centre | 10.34 | 6.17 |
| Mean local contrast over 4 px in the centre | 22.35 | 16.97 |

![Original above the render, each with its rectified face](artwork/relic-metrology.png)

The expected tilt of the model's dial under this camera is about 27.4°. On the original, the two fits differ by more than 3°, so the better edge alone sets the plane. The camera and registration need review before interpreting any shift as a part edit. The inner edge changes contrast polarity. The setting has competing contours. Neither observation justifies automatically resizing the stone.

The two model hints at (657,531) and (645,538) came from rendered part masks. The raised setting and the ray layer project around different centres. The ray hint recovers a 16-fold repetition. Inspection of the compiled meshes revealed **16 indexed islands in each of `sunburst` and `corona`**, plus eight in `lapis`. Equal frequencies can hide a duplicated layer. The eighth reference spot near 313° is predicted from spacing and remains unconfirmed. This is an assisted example with manually selected bands.

![Six full-resolution patches with reference, render and residual columns](artwork/relic-details.png)

The local scan covers [536,330,891,654) in the original. Its mean contrasts use 220,836 and 217,665 shared pixel pairs respectively. Different lighting, material, geometry, registration and occlusion all influence these values. Inspect an unfiltered region first. A part filter only samples the visible footprint of the current model.

### Correcting the relic from the measurements

The measurements of the original changed five things in [the authoring script](../scripts/author/relic.py), with R0 as the enamel's outer edge, 75 mm in the model:

- `jewel` goes from 21 to 16.8 mm, from the stone's edge at 0.224 R0.
- The bezel now runs from the stone's edge to the first setting ring at 0.283 R0 (21.2 mm). It is gold, like the original's setting, instead of pale electrum.
- The eight cabochons and their cups move from 23.75 to 22.1 mm, the ring the original shows at 0.295 R0.
- `corona` is removed. The original has one crown of 16 rays, one every 22.5° in line with the cardinal arms. `sunburst` now holds those 16 rays, with phase 0. Each ray is widest at its base, at 27 mm, and reaches 43 mm.
- The four `claws` are removed: none is visible on the original.

`examples/refine.json` and `examples/search.json` now narrow the stone from 16.8 to 15.5 mm, so their labels stay true.

![The original, the model before and the model after, centred on the stone](artwork/relic-correction.png)

[The paired request](../examples/metrology/compare.json) now uses the ring plane on both sides, so both R0 are the enamel's outer edge. The colour plane is unusable on this render: depending on the seed pixel, it gave tilts from 0° to 46° where the camera implies 27.4°. Deltas are render minus source:

| Feature | Before | After |
|---|---:|---:|
| Render plane: R0 and tilt (27.4° expected) | 311.3 px, 27.8° | 310.8 px, 28.1° |
| Rays: orders, phase difference | 16 and 16 (two crowns of 16 in the mesh), −7.9° | 16 and 16 (one crown), +3.3° |
| Cabochons: render order and seen, radius difference | 8 and 8, +0.056 R0 | 8 and 8, +0.038 R0 |
| Stone's edge | ambiguous; +0.089 R0 with the colour plane | +0.030 R0 |
| Setting ring | ambiguous | ambiguous |

The original's own spot ring is not stable under the ring plane: it reads order 19 there, against 8 with the colour plane at tolerance 16. [check_face](#check_face) already found that spot family unrepeatable, so the cabochon count rests on the model's ring and on the colour measurement of the original. Registration still shifts the two faces' centres by about 80 px, so only radii, counts and phases support edits.

### Sensitivity to the enamel colour threshold

Changing only the colour tolerance in the original [face request](../examples/metrology/face.json) changes which pixels define the ellipse. The [five runs](evidence/relic-sensitivity.json) keep the same seeds and the same centre index. The ray band overlaps [0.42, 0.48) R0.

| Tolerance (ΔE76) | Tilt | Radius (px) | Inferred height (R0) | Ray order | Spots at centre 1 | Predicted gap |
|---:|---:|---:|---:|---:|---:|---:|
| 14 | 38.0° | 308.7 | 0.411 | 16 | 7 of 8 | 178.6° |
| 15 | 32.5° | 298.7 | 0.597 | 16 | 7 of 8 | 43.4° |
| 16 | 26.3° | 289.5 | 0.734 | 16 | 7 of 8 | 313.3° |
| 17 | 21.8° | 283.7 | 0.350 | 15 | undetected | — |
| 18 | 32.6° | 298.6 | 0.643 | 16 | 7 of 8 | 178.9° |

At 17 the only spot candidate is around the face origin. Switching centres would silently change the hypothesis. Even the four runs with matching counts disagree on the gap. These are sensitivity measurements on a single image. Do not use any of the gap predictions or height estimates as construction targets. First constrain the plane with independent landmarks or another consistent view.

```sh
for t in 14 15 16 17 18; do
  args=$(jq --argjson t "$t" '.tolerance=$t | .max_px=256' examples/metrology/face.json)
  target/release/vre views references/relic.views.json measure_face "$args" "out/relic/t$t.png"
done
```

## check_face

Run this read-only operation before using a radial measurement as an edit target. It can invalidate a seemingly precise answer even when a single fit has a low error. It returns JSON and one PNG via `vre views`, `vre call` or MCP. It never writes to the project or workspace and needs no undo. Use a release build for these full-resolution checks.

```sh
cargo build --locked --release --bin vre
mkdir -p out/relic
for trial in check check-rim; do
  target/release/vre views references/relic.views.json check_face \
    "examples/metrology/$trial.json" "out/relic/$trial.png" > "out/relic/$trial.json"
done
```

| [Colour sweep](../examples/metrology/check.json) | [Marked rim](../examples/metrology/check-rim.json) |
|---|---|
| ![Five fitted boundaries on the original](artwork/relic-check.png) | ![Five fitted rims with independent checks](artwork/relic-check-rim.png) |
| Tilt 21.799–37.958° | Tilt 32.538–33.237° |
| Maximum projected spread 57.318 px | Maximum projected spread 3.049 px |
| Ray orders 16, 16, 16, 15, 16 | Ray order 16 in all folds |
| Plane rejected | Plane rejected |

The [two reports](evidence/relic-stability.json) use the same seeds and the same five tolerances. The second request includes 43 manually placed hints around the outer enamel edge. Six had no supported transition during their check. The largest detected radial discrepancy was 6.856 px. Rim fitting improved agreement across trials, but support still failed. The fitted radius also changed, so the same fraction of R0 can sample different pixels. The two methods even favour different spot orders, 8 and 13. Neither number is reliable evidence of the physical count. The predicted gaps remain unsuitable for placing stones.

### Inputs

The full schema is at `vre://schema/check_face`. All positions are absolute source pixels, right and down positive. Choose a construction view with a verified image. A silhouette, when present, limits the subject. Measurements use the native crop up to six million pixels.

| Field | Contract |
|---|---|
| `measurement` | [measure_face request](views.md#measure-a-round-face), with the same seeds, nominal tolerance (16 by default) and optional centres. Here `max_px` bounds the preview's longest side only. |
| `tolerances` | 3–7 ascending CIE76 thresholds within 2–60, separated by at least 0.5. Include the nominal value. |
| `features` | 1–4 claims with distinct nonblank `id` strings up to 48 bytes, `kind` of `repeat`, `spots` or `ring`, a `centre` index (0 for face, 1–4 for supplied centres), and a half-open `band_r0` interval within [0,2]. Repeats must overlap the band. Other radii must lie inside it. Spots must include the supplied spot seed. |
| `rim_px` | Optional 12–48 approximate marks on the same visible edge, at least 2 px apart and at least three per trial. Supply them in order around the rim, spanning its perimeter. |

Without rim marks, each trial fits the seed colour region at the requested tolerance. Two boundaries must agree within 3° of tilt for that trial to pass. With marks, the plane uses geometry instead. The tolerance still controls spot-colour matching. The seed remains part of the shared request but does not choose the marked rim. Trial i withholds indices congruent to i modulo the number of trials. An ellipse fitted to the remaining hints supplies search normals. Each search samples up to 4 px in both directions in 0.5 px steps and selects the strongest two-pixel CIE76 contrast of at least 12. Only training edges enter the final fit.

### Reading a result

- Keep the request and its digest with the workspace revision, source and workspace hashes. Claim IDs are local to the request. Align `trials`, `observations` and `candidates` by tolerance index. A candidate count of zero means absent, more than one means ambiguous, and null means the trial failed. No alternative centre is substituted.
- Each rim trial needs at least six training edges, 80% training support, seven of twelve angular sectors, all check marks supported, check RMS at most 2.5 px and each radial error at most 5 px. The preview draws each fitted ellipse and centre. Green crosses are within 2.5 px, amber within 5 px, red above 5 px and circled red unsupported.
- `plane.repeatable` requires all trials to pass, a tilt span at most 3° and a maximum pairwise projection spread of 3 px or less over 72 common circle directions. A single supported trial cannot establish repeatability.
- A feature additionally requires one hit per trial, consistent order and edge polarity where applicable, a radius span at most 0.015 R0, and a refined centre span at most 3 px for supplied centres. Phase and angular position shifts must stay within one tenth of a period. Spot positions and predicted gaps each use one-to-one circular matching. A changed count fails that check.
- `height_repeatable` is separate. All trials need a supported centre, an inferred height, a repeatable plane and an absolute height span at most 0.03 R0. It still assumes concentricity and parallel projection. No metric depth follows from this test.
- Invalid inputs and holdout requests fail before the sweep. A failed trial precondition stays in the report. Source integrity failures and cancellation stop the operation. For a failed plane, inspect the overlay, identify a consistent physical boundary and check it against another view before proposing edits. Avoid tuning thresholds on the example to get a pass.

### A plane from concentric rings

`measure_face` and `check_face` accept `"plane": "rings"`. The colour fit then only bounds the region and starts the centre. [ADR 0031](decisions/0031-plane-from-concentric-rings.md) records the method:

1. Take luminance edges inside the subject whose normals point along the radius. Keep those between 0.45 and 0.97 of the face's own radius, the median distance of its outline. Raised central parts and the outline itself stay out, and the band does not depend on which ring the seed picked.
2. Bin their rectified radii per polarity. The score is the mean number of edges sharing an edge's bin. It grows with both the concentration and the number of radial edges.
3. Search every tilt up to 65° and every direction of the minor axis. For each candidate, take the centre where the rectified edge normals cross, by reweighted least squares.
4. Refine centre and shape locally on the score itself.
5. Set R0 to the outer edge of the band the seed lies on, in the final plane.

Rings raised above the face keep their own centres and do not sharpen with it. `plane.ring_search` gives the score at the colour fit and at the end, the number of edge points and the strongest rings, with radius in R0, polarity and share. In `check_face`, a trial passes when at least two rings each hold 2% of the radial edges. One measurement takes about 5 s on 640 × 640 px.

#### Known geometry

The test `concentric_rings_recover_a_rendered_dial_plane_at_any_colour_threshold` renders a calibration dial with VRE. It has:

- a bevelled case and a textured enamel ring crossed by 48 brass ticks;
- a decoy blue ring;
- a raised bezel and stone, 16 teeth and 8 studs;
- four arms over the enamel.

Twelve views vary the pose, the light and the projection. The truth is the enamel plane at z = 0.0135 m, with outer radius 0.085 m (209.2 px).

| Views | Colour fit: largest tilt error, centre error | Rings: largest tilt error, centre error |
|---|---:|---:|
| 8 parallel views, key and grazing light | 3.2°, 24 px | 0.4°, 2.8 px |
| 4 views with a 35° field of view | 5.8° | 3.1° |

Colour tolerances from 12 to 20 move the colour fit's tilt over 10.3° and 8.9° in two views. The rings method moves it 0.1° in both, with R0 between 205 and 211 px. Perspective is not modelled: concentric circles then project to ellipses with different centres.

#### The relic

With `"plane": "rings"` added to the [colour sweep request](../examples/metrology/check.json), the five tolerances give these results:

- tilts from 25.6° to 31.5°, against 21.8–38.0° for the colour fit;
- a ray order of 16 in every trial, against one 15 before;
- the plane is still rejected: the projected circles spread over 55 px;
- the centres fall in two groups about 20 px apart, depending on the colour fit that starts them;
- the spot family stays unrepeatable.

On known geometry the criterion has one clear maximum. On this generated image several planes score alike: its rings do not imply one tilt. Treat the relic's plane as unresolved until another view or independent rim evidence constrains it. Keep `colour`, the default, for results that must be compared with earlier reports.

```sh
jq '.measurement.plane = "rings"' examples/metrology/check.json > out/relic/check-rings.json
target/release/vre views references/relic.views.json check_face out/relic/check-rings.json out/relic/check-rings.png
```

## Shared contract for model comparisons

Both model comparison tools are read-only and have no undo step. Use a host with `--views FILE`. Each returns a JSON report and one PNG via CLI or MCP. Full input schemas are at `vre://schema/compare_face` and `vre://schema/inspect_details`. Keep the request, view, revision, fixed camera and document, source and workspace hashes with the report. Repeat with the same pose after a candidate edit.

Use a `fit` view with an approved silhouette. The fixed camera requires `target` and `span` in metres, a colour mode (`beauty`, `shaded` or `clay`) and the exact window size, 1–2048 pixels per side. These tools refuse holdouts and do no automatic registration. A changed image fails integrity verification. A missing mask or incompatible camera fails a precondition. Invalid ranges identify the offending field. Use the existing camera and workspace contracts in [views](views.md).

## compare_face

- `reference` and `render` each take [measure_face settings](views.md#measure-a-round-face), naming the same view with equal `max_px`. Supply absolute source seeds and window-local render seeds. The render uses its own automatic silhouette. Use a parallel camera.
- Supply 1–8 `links` with distinct nonblank `id` strings up to 64 bytes. Names persist in the caller's request only. Choose `kind` from `ring`, `repeat`, `spots`. A spot link needs both spot seeds. `centres` gives the reference and render indices. Zero selects the fitted face, 1–4 select supplied centres in order.
- `reference_r0` and `render_r0` are half-open intervals within [0,2] in units of each fitted radius. Ring and spot radii must lie inside. Repetition bands must overlap. Spots must include the seed.
- Read `source_plane`, `render_plane` and the centre lists first. `plane_needs_review` flags a missing second edge or a spread above 3°. Heights assume concentricity and parallel projection. Their common sign is ambiguous.
- Each record echoes its link and counts candidates. Only a unique pair gives deltas, signed render minus source. Centre shifts use source pixels with the crop offset restored, right and down positive. Phase differences wrap to half a period on either side of zero when the orders match. Radii use R0. Check `polarity_reversed` before assigning identity. `reference_only`, `render_only`, `undetected` and `ambiguous` leave deltas null. An unmatched detection is inconclusive.

## inspect_details

Give the view ID and camera. Optional `region_px` is an absolute half-open source rectangle [left, top, right, bottom) inside the window, default whole window. Optional `part` names an expanded mesh ID. Groups and unknown IDs fail. `tile_px` is 8–128, default 48. Page from `offset` 0 using `next_offset`, with `limit` 1–12, default 6.

Choose `rank` to sort nonempty tiles. Ties follow scan order.

| Rank | Score |
|---|---|
| `texture` (default) | Larger of the two mean absolute differences in local contrast at 1 and 4 px |
| `colour` | Mean CIE76 distance at shared pixels, assuming sRGB and D65 |
| `outline` | Missing plus extra pixels divided by union pixels |
| `detail` | Mean reference contrast at 1 px, including missing areas in unfiltered scans |

Contrast is the CIE76 distance to the neighbour right or down. Pairs belong to the tile of the first pixel and never cross the selected region. Shared contrast uses both endpoints in both masks. Check pair counts and coverage. Unsupported metrics can rank at zero. `summary` covers the region across pages. Each row gives bounds, stats, the dominant visible part and a probe at the largest colour or contrast discrepancy, falling back to the first covered pixel. The model surface can be absent. Coordinates, normal and depth belong to the rendered model. The PNG shows reference, render and residual at 1:1, with magenta for contrast, green for colour, cyan for missing and orange for extra.

With `part`, `model_part` also measures the entire mesh including hidden triangles. Bounds and size are in metres, area in m². Signed volume sums oriented tetrahedra in m³ only for meshes with zero boundary, winding conflict and non-manifold edge counts. Overlaps can double count, shells can cancel, and seams can split indexed islands. The first 64 component bounding-box centres are projected to absolute source pixels in vertex order. Material settings come from the project. Neither the physical volume nor intrinsic reflectance of an unknown object is determined by one RGB view.

## Controls

```sh
cargo test --locked --release --lib face::
cargo test --locked --lib microscope
cargo test --locked --release --test artwork relic_ -- --ignored
```

The analytic fixture projects three toothed dials independently of the detector. It checks radius within 1 px, tilt within 1°, relative height within 0.03 R0 and exact tooth/stud counts of 16/8, 12/6 and 20/10. A separate box test checks 0.24 m³ and 2.36 m², alters one pixel in an offset sheet and verifies its tile and mesh identity. These tolerances apply only to those controls. See [ADR 0029](decisions/0029-measurement-controls.md) for further experiments.
