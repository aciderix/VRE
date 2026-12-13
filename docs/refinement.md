# Reference-guided refinement

The agent's job is to explain a visible discrepancy, try one local change and verify what it did to neighboring features. VRE measures registered images and named surfaces. A reviewer supplies the artistic observations. The [decision record](decisions/0004-reference-review.md) explains the separation.

## A controlled experiment with a peacock feather brooch

[Editable VCL design](../examples/plume.json) · [Large portrait](artwork/plume.png) · [Second angle in clay](artwork/plume-side.png) · [Vector construction](vector.md)

The [target PNG](artwork/plume-target.png) is an earlier VRE render with an oversized opal. A reproduction can match every pixel and still have the stone penetrate its setting. Here we deliberately shrink the stone, test four repairs and retain the reference along with the source. This test measures a controlled change under fixed framing. Performance on a photograph depends on registration, occlusion and light.

![Top row shows the target and a trial with an undersized stone. Bottom row shows the selected repair and its residual against the target.](artwork/plume-comparison.png)

| Panel | Read it as |
|---|---|
| Upper left | Registered design target with an 11 mm stone radius |
| Upper right | Current revision, deliberately reduced to 6 mm |
| Lower left | Best admissible trial, 10.5 mm |
| Lower right | Discrepancy after the trial. Cyan shows missing coverage, orange shows excess coverage and magenta shows an RGB difference on shared pixels. |

The outline overlaps perfectly in all four trials. The useful evidence is inside the setting. The protected heel prevents a tempting global change to the fine wires.

| Trial index | Change | Measured result |
|---|---|---|
| 0 | Radius 11 mm | Reproduces the target but has a witnessed crossing between the opal and bezel. Excluded. |
| 1 | Radius 10.4 mm | About 0.095 mm from the bezel, inside the 0.1 mm tolerance. |
| 2 | Radius 10.5 mm | About 0.0074 mm from the bezel. The closest visual result among admissible trials. |
| 3 | Radius 10.5 mm and wider veins | Changes pixels in the protected heel. Excluded. |

The initial weighted discrepancy is approximately 0.0660 and the selected discrepancy is 0.0300. These are comparison values for this one camera, mask, objective and set of crops. A smaller value does not establish artistic merit or physical fit.

The [review record](evidence/plume-review.json) preserves the input hashes, trial outcomes and seven criteria below the benchmark thresholds. The comparison uses a working copy at revision one. The assessment uses the canonical 10.5 mm design at revision zero. Its status is `needs_work`. Inspect the unresolved rear fastening and the flat barbs near the shaft before adding further ornament.

### Reproduce the trial

Use the release build and a new output directory. Save the original proposal and render in separate files. The following commands require `jq`.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
"$v" open examples/plume.json "$d/work.vre"
"$v" set "$d/work.vre" jewel 0.006
"$v" render "$d/work.vre" "$d/before.png" examples/plume.camera.json
"$v" compare "$d/work.vre" docs/artwork/plume-target.png examples/plume.compare.json "$d/sheet.png" > "$d/report.json"
jq '{issue:.baseline.first_check,selected_trial,selected_loss,proposed_edit}' "$d/report.json"
jq -e '.proposed_edit' "$d/report.json" > "$d/edit.json"
"$v" preview "$d/work.vre" "$d/edit.json"
"$v" apply "$d/work.vre" "$d/edit.json"
"$v" clearance "$d/work.vre" examples/plume.contact.json
"$v" render "$d/work.vre" "$d/after.png" examples/plume.camera.json
"$v" render "$d/work.vre" "$d/side.png" examples/plume.side.json
"$v" export "$d/work.vre" "$d/ornament.glb"
"$v" import "$d/ornament.glb" "$d/reopened.vre"
"$v" undo "$d/work.vre"
```

The preview should report only `opal` as changed. The clean [assessment example](../examples/plume.assess.json) refers to the source at revision zero. Run it against that source. Review a new revision afresh before updating the recorded revision number.

```sh
target/release/vre assess examples/plume.json examples/plume.assess.json
cargo test --release --locked --test artwork -- --ignored
```

## Compare a PNG

Use `vre compare PROJECT REFERENCE.png SETTINGS.json [SHEET.png]`, MCP `compare` or Rust `vre::reference::compare`. The [settings](../examples/plume.compare.json) have the `comparison` schema in `vre schema` and `vre://schema`. The MCP arguments are `settings`, `png_base64` (plain base64 bytes, no URI prefix) and optional `include_sheet` (default false). The host reads no caller-supplied path over MCP. The whole MCP input line must fit in 8 MiB. Use the CLI for larger images.

- Supply a nonblank `reference_id` up to 256 bytes and a [camera](beauty.md) matching the target. Use beauty, clay or shaded mode. VRE freezes auto framing on the current scene for all candidates. For comparisons between successive runs, reuse the reported fixed camera. Set the framing manually or use the [landmark registration tool](registration.md). Optional `asset` and `sha256` fields bind the comparison to a project ID and original PNG bytes. A mismatch stops the comparison. The report always includes the measured SHA-256.
- Use one static PNG up to 16 MiB, 16–2,048 pixels per axis and 2,097,152 total pixels. Input samples are treated as sRGB after expansion to eight bits per channel. ICC profiles and text chunks are ignored. There is no implicit resizing or cropping.
- Set `mask` to `{"kind":"alpha","threshold":128}` for cutouts. The threshold is inclusive from 1 to 255. With a transparent render, the same threshold applies to its coverage alpha. Otherwise VRE uses center-sample geometry coverage. For a solid background use `{"kind":"key","color":[255,255,255],"tolerance":12}` to exclude target colors within the 0–441 Euclidean sRGB radius and pixels below alpha 128. Both methods require visible foreground and background. For an opaque reference without segmentation use `{"kind":"frame"}` and an opaque camera. This compares the whole image, including the backdrop. Ignore silhouette metrics in frame mode.
- For an opaque background with varying colour, supply a [traced mask](#trace-and-protect-an-opening). Its annotations refer directly to the original PNG.
- Optionally name up to eight `regions`. Provide unique names up to 80 bytes, `bounds_px` as `[left, top, right, bottom]` with the last two values **exclusive**, and `weight` greater than zero and at most 100. Pixel coordinates start at the upper left. Set `protect` to true to exclude trials that change any rendered RGB, alpha or mask sample there. These guards apply to this view only.
- An optional `preview` is a complete revision-bound edit evaluated first. Optional `candidates` are maps of one to eight existing parameter names to values in the controls' native units. The limit is eight trials in total and 12,582,912 evaluated pixels counting the baseline and all crops. Each trial starts from the same revision. A stale or invalid explicit preview aborts the request. An invalid parameter trial records its error independently.
- Registration with named spans returns [fixed-camera tracking](perspective.md#register-and-track-a-feature) for the baseline and trials. Set `tracking.max_span_increase_px` to veto edits that worsen any absolute span error by more than that amount. This guard applies to comparison proposals. A stored repair has [separate checks](review-loop.md).
- Up to four optional `contacts` use the [clearance request](#measure-a-contact). Each must be within tolerance without a witnessed crossing. Omit intentional embedded joints. An inconclusive or over-budget measurement cannot establish fit.

The default `balanced` objective measures foreground overlap (IoU), mean per-pixel OKLab distance clipped to one on the intersection and disagreement of signed, linear luminance gradients between adjacent shared samples. The gradient error divides absolute disagreement by the sum of both contrast magnitudes with a floor of 0.01 per pair. Loss is `1 − IoU × (1 − 0.45 × color_error − 0.25 × edge_error)`. The alternative `silhouette` uses only `1 − IoU` and requires segmentation. The full view has weight one. Crops contribute their declared weights to the normalized loss. A focal crop can overlap another. These weights rank trials only.

Check `shared` and `edge_pairs` before interpreting a zero error. Two empty masks have IoU one. The symmetric contour error is the average of both directed means of nearest boundary distance in pixels. Crop cuts do not introduce new boundaries. If comparison is impossible, `contour_measured` is false and the fallback is zero for equal masks or the crop diagonal otherwise.

### Read the evidence

- `baseline` and valid `trials[].evaluation` contain full and regional metrics, protection failures, measured contacts and a `first_check`. A contact issue takes precedence. Otherwise the largest weighted discrepancy identifies a region and an inspection prompt. Up to four discrepancy witnesses give pixels and the part currently visible there. They rank coverage disagreements or absolute peak-channel RGB residuals. The visible owner may be an occluder. A background witness has a null part ID.
- `baseline_spaces` and optional `selected_spaces` report four-connected enclosed openings and missing or extra foreground. Compare the overlap, pixels connected to the outside and pixels now covered by the opposite foreground. A hole can be deliberate. At most eight regions per category and four nearby part IDs per region are listed. `min_area_px` defaults to four and filters reporting only. Frame mode omits this analysis.
- `selected_trial` and `proposed_edit` are null unless a valid trial strictly improves the baseline while satisfying the guards. The earliest equally good trial wins. Inspect the selected trial's `diff`, then use ordinary preview, apply and undo. The returned edit is bound to the reviewed revision. No comparison commits an edit. CLI sheet output replaces only the named artifact and cannot overwrite its inputs. Keep separate paths for prior accepted renders.

### Trace and protect an opening

For a 100 × 100 image, the following mask traces an outer rectangle and its opening.

```json
{"kind":"contours","contours":[
  [[5,5],[95,5],[95,95],[5,95]],
  [[30,28],[70,28],[70,85],[30,85]]
]}
```

Use 1–32 implicitly closed loops and at most 1,024 points overall. Each loop needs at least three noncollinear points, distinct consecutive vertices and no repeated closing point. Coordinates are in original pixels from the top left, between zero and the image width or height inclusive. VRE tests pixel centres with the even–odd rule across all loops. Orientation is immaterial. The mask must contain foreground and background. This is a manual annotation. VRE retains the original RGB and SHA-256, and returns loop and point counts in the comparison summary. Keep the input settings for replay.

For segmented comparisons, the largest reported expected hole has `sections` at one quarter, half and three quarters of its bounding height, rounded down with duplicate rows removed. Each row gives the widest uninterrupted reference interval `expected_x_px` and the enclosed rendered interval `actual_x_px` with greatest positive overlap. Both are half-open. Ties go left. Check `overlapping_runs` for splits and `border_parts` for the two adjacent visible owners. A negative `width_delta_px` means the rendered interval is narrower. If no enclosed interval overlaps, the match, delta and border IDs are null.

Set the optional comparison field `max_opening_error_increase_px` to an integer from zero through the image width. VRE evaluates the same rows on each trial, reports `evaluation.opening_sections` and adds `opening(y=…)` to `blocked` for a missing match or an increase in absolute width error above the limit. A new match is allowed on a previously unmatched row. This guard needs a segmented reference opening of at least `min_area_px`. Omit the field for measurement alone. The guard affects comparison proposals only. It does not check physical clearance or change the project. [Replay an actual rejected trial](gate-v2.md#repeat-the-width-trial).

## Measure a contact

Use `vre clearance PROJECT SETTINGS.json`, MCP `clearance` or Rust `vre::clearance::measure`. The [settings](../examples/plume.contact.json) require two distinct mesh IDs `a` and `b` plus a nonnegative finite `tolerance_m`. Use compiled world space. The result gives unsigned `distance_m`, `relation` (`near` at or below the threshold, otherwise `clear`), nearest world points, source triangle indices and traversal counts. Triangle indices can change after edits. Use the stable part IDs for subsequent operations.

A strict edge passing through another face can yield a `crossing` witness. The search stops at a zero distance, so a null witness cannot rule out other intersections. Containment and penetration depth remain untested. This is a local surface measurement. The implementation rejects invalid geometry, more than 150,000 triangles per part, more than two million box pair visits or more than 500,000 triangle pair tests. Inspect smaller named parts when traversal exceeds those limits. To check every pair at once and find parts that float, use [`assembly`](assembly.md).

## Assess the artwork

Use `vre assess PROJECT ASSESSMENT.json`, MCP `assess` or Rust `vre::assessment::assess`. The [sample assessment](../examples/plume.assess.json) illustrates a reviewer finding remaining work on the brooch. This operation and clearance are read-only.

Supply `revision`, `reference_id`, `standard`, two `cameras` separated by at least 15° and 1–16 uniquely named `features`. The first feature must cover the whole object with empty `parts`. Later features list 1–32 distinct mesh IDs. An optional `preview` evaluates an uncommitted edit. An ID pass verifies feature visibility. At least one target pixel must be present in each overall view, and each named mesh must appear in at least one view. Recheck a hidden part with a different camera.

For each feature, supply a `ratings` map when ready. Each criterion needs a `grade` from zero to three and a concrete `observation` of up to 1,024 bytes. When the project holds an [accepted review](review-loop.md), VRE fills each omitted `previous` grade from it and reports the `comparison`; an explicit `previous` must agree with it. Without one, supply `previous` yourself to catch a decline. A low grade can also name a `region` in one of the two views, the `reference` fact and the next `edit`; VRE checks that the region shows the feature. VRE never fills in a missing judgment from a triangle count or a comparison metric.

| Criterion | Evidence to record |
|---|---|
| `composition` | Silhouette, proportions, pose and openings at delivery size |
| `identity` | Defining shapes, anatomy, landmarks and visible joints |
| `color` | Distribution of hues and contrast at the focal feature |
| `volume` | Thickness, overlap and form from the alternate camera |
| `detail` | Rhythm, purposeful variation and the motif that carries the design |

Use 0 for a missing or incoherent feature, 1 for a major mismatch, 2 for a close result with local issues and 3 for a convincing result under inspection. The `delivery` standard requires at least 2 in every cell. The `benchmark` standard requires 3 in the first four and at least 2 in detail. Mark a feature with `defining_detail: true` to require 3 for that detail in benchmark mode.

A low grade, declared regression or visibility failure blocks the review. Missing grades remain unreviewed. The result includes `status`, per-feature coverage, criteria, blockers marked `located` or not, the comparison with the accepted review and the proposed first repair in descending order of grade shortfall. No average can compensate for a failed feature. `meets_rubric` reflects the submitted critique, with separate physical and export checks still required. `assess` stores nothing; [`review`](review-loop.md) stores a located critique with the project.
