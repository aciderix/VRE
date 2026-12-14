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
for part in lapis star sunburst corona; do
  args=$(jq --arg part "$part" '.part=$part | del(.region_px)' examples/metrology/relic.json)
  $v call "$p" inspect_details "$args" "out/relic/$part.png" --views "$w"
done
```

The loop uses jq to select each mesh and the whole view. The [archived JSON](evidence/relic-metrology.json) includes the paired comparison, local scan and the whole-part statistics. The original workspace mask uses the automatic outline at step 4, accepted here for construction. Its boundaries can be wrong around small holes. The render camera uses an estimated pose and fixed framing. Its parameters and the seeds are explicit in the requests.

### What the measurements say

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

The two model hints at (657,531) and (645,538) came from rendered part masks. The raised setting and the ray layer project around different centres. The ray hint recovers a 16-fold repetition. Inspection of the compiled meshes reveals **16 indexed islands in each of `sunburst` and `corona`**, plus eight in `lapis`. Equal frequencies can hide a duplicated layer. The eighth reference spot near 313° is predicted from spacing and remains unconfirmed. This is an assisted example with manually selected bands.

![Six full-resolution patches with reference, render and residual columns](artwork/relic-details.png)

The local scan covers [536,330,891,654) in the original. Its mean contrasts use 220,836 and 217,665 shared pixel pairs respectively. Different lighting, material, geometry, registration and occlusion all influence these values. Inspect an unfiltered region first. A part filter only samples the visible footprint of the current model.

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

## Shared contract

Both new tools are read-only and have no undo step. Use a host with `--views FILE`. Each returns a JSON report and one PNG via CLI or MCP. Full input schemas are at `vre://schema/compare_face` and `vre://schema/inspect_details`. Keep the request, view, revision, fixed camera and document, source and workspace hashes with the report. Repeat with the same pose after a candidate edit.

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
