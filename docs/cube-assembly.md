# Mechanical Cube · shared case and controls

[Editable VCL](../examples/cube/assembly.json) · [Indexed GLB](artwork/cube-assembly.glb) · [Camera](../examples/cube/assembly.camera.json) · [Fit request](../examples/cube/fit.json) · [Per-view evidence](evidence/cube-views.json)

![VRE inspection render showing the three-spoke hub, charge port and right cooler](artwork/cube-assembly.png)

This prototype joins the [rear cassette](cube-rear.md) to a chassis with eight corner protectors, four uprights, upper and lower rails, two side coolers, a maintenance hatch, a charge port and a generator face. The cyan sectors have thickness. The grille blades, bridge pieces and socket heads are individually addressable. Some details, including the small dark marks on the corner guards, are raised inserts. Cutting real slots and improving the shoulder transitions remain useful refinements.

| [Front](../examples/cube/front.camera.json) | [Rear and underside](../examples/cube/back.camera.json) |
|---|---|
| ![Front view in VRE](artwork/cube-assembly-front.png) | ![Reverse and underside in VRE](artwork/cube-assembly-back.png) |

These are new inspection cameras. The [workspace](../references/cube/views.json) contains six construction crops on the original sheet at revision 2. Both obliques stayed out of fitting. The [frozen check](#oblique-consistency-check) uses them separately. The duplicate hero stays unused. The agent authored the assembly in VCL using the construction views and image measurements. The case depth, load paths, opposing side assignment, two cap profiles, finishes and scale of 320 pixels per metre are hypotheses. The editable design has six controls. Four belong to the cassette. The fifth, `hub_radius`, sets the front cap radius in metres and the upper cap radius at 1.25 times that value. This ratio models a shared design decision. The caps have distinct positions. The sixth, `case_height`, sets the case's height over its square footprint, from 1.0 to 1.15. It defaults to 1.075, the value that [fits the views](#fit-the-case-to-the-views).

## Fit the case to the views

The first assembly was a near cube. [`compare_views`](views.md#measure-the-cube-assembly-against-its-views) measured it about 5% too short against the six construction views.

- **Global scale rejected.** A global scale to the measured factors would stretch the turbine's rings into ovals. Counter-scaling them crossed the rings with their bolts and the porcelain.
- **The control.** `case_height` therefore scales a root `case` group vertically. The `turbine` group on the front, holding the generator, wheel, rotor, bushing, hub, vanes and locks, divides by the same value. So do the roof and floor stacks along their thickness.
- **Fitting it.** Previews from 1.04 to 1.10 kept one connected component with zero crossings. The outline error was smallest near 1.075: 4.16 pixels against 6.2 before. Intersection over union rose from 0.929 to 0.954, and the proportions came within 1.1% of the sheet.
- **Two shortcuts rejected.** Pulling the corner guards toward the axis made the outline worse and crossed parts. Flattening the turbine gained 0.1 pixel and crossed up to 28 pairs.

## Fixed-frame comparison

Compare `6155379` with the [candidate frozen in 3203713](https://github.com/aciderix/VRE/blob/32037132f221d40b929b5932f63f23bbbd04e63d/examples/cube/assembly.json). Both use the same [placement](../examples/cube/compare.json) and six camera fits from workspace revision 2. Refitting the model bounds after changing a protruding part would alter every projection.

- The turbine sits 31.25 mm deeper at the assumed scale. Its frame follows the displaced hub. The wheel is wider and stepped, with a larger fastener seat. Three emissive sectors remain visible in the reference, including the short arc below the hub. The cap keeps its original physical radius.
- New clipping planes shape the shoulders. The uprights, rails and cooler thicknesses change independently. The coolers have offset openings, longer fins and separate luminous cores. Four actual open frames surround the maintenance grilles. A lighter basalt finish separates the boots from the seals.
- A first narrower shell lost coverage and produced 14 crossings. A deeper corner cut disconnected the rails. Both were discarded. Some slots remain raised dark inserts. Joints and edge highlights still look much harder than on the sheet.

![Construction view overlays and corresponding renders](artwork/cube-fit.png)

Each cell goes from baseline to candidate. IoU is silhouette intersection over union. RMS samples signed distance along the approved outline. Symmetric distance averages both directions on the raster boundaries. The last column names the nearest part on the worst candidate outline run.

| View | IoU | RMS px | Symmetric px | Edge recall | Edge precision | Worst run |
|---|---|---|---|---|---|---|
| Front | .954 → .958 | 4.458 → 4.180 | 3.810 → 3.291 | .236 → .242 | .312 → .301 | `toe_3` |
| Rear | .950 → .960 | 4.699 → 3.903 | 4.085 → 3.191 | .369 → .369 | .450 → .446 | `toe_1` |
| Side A | .946 → .960 | 4.858 → 3.385 | 6.638 → 5.562 | .216 → .281 | .254 → .318 | `port_post_rail` |
| Side B | .950 → .963 | 4.630 → 3.206 | 6.439 → 5.442 | .229 → .225 | .259 → .258 | `forward_post_rail` |
| Top | .961 → .957 | 3.496 → 3.837 | 5.140 → 5.326 | .196 → .229 | .312 → .329 | `north_pad_0` |
| Base | .963 → .957 | 2.798 → 3.309 | 4.719 → 5.027 | .150 → .202 | .284 → .248 | `starboard_sill_insert` |

Mean IoU rose from .954 to .959, mean outline RMS fell from 4.156 to 3.637 px and edge F rose from .266 to .284. Both horizontal outlines regressed. Only 25.8% of reference interior edge samples find a matching edge at 1.5 px. The automatic proposal threshold remains 3 px. VRE correctly abstains here.

## Oblique consistency check

The [frozen request](../examples/cube/evaluate.json) follows [ADR 0025](decisions/0025-frozen-view-evaluation.md). Both checks use the same assumed parallel poses and complete masks. Neither render touches the crop border. The builder had seen the original sheet in the brief. The oblique scores were withheld until the freeze. This is a consistency check with camera uncertainty. Fresh views are needed for a blind trial.

![Oblique discrepancy maps paired with the frozen renders](artwork/cube-holdout.png)

| View | IoU | RMS px | Symmetric px | Symmetric % of diagonal | Edge recall | Edge precision |
|---|---|---|---|---|---|---|
| Front oblique | .914 → .912 | 8.991 → 9.161 | 9.192 → 9.010 | 1.845 → 1.809 | .226 → .232 | .273 → .267 |
| Rear oblique | .913 → .912 | 8.830 → 9.136 | 8.694 → 8.345 | 1.775 → 1.704 | .256 → .263 | .309 → .309 |

The symmetric distance and recall improve slightly, while IoU and one-way RMS deteriorate on both views. The front lower rail falls short by up to 20.3 px. The rear upright extends up to 19 px too far. Both highest-count missing edge regions point to `right_shell`. The placement of the illuminated strip relative to the front is suspect. Check side assignment and camera tilt with landmarks before reshaping another panel. No landmark error was measured on the obliques.

**Art review.** On a 0–3 scale, my provisional scores are composition 2, identity and connections 2, colour 2, volume 1 and detail 1. The three-spoke hub and warm clips read at a distance. In close-up the faceted guards, raised marks, shallow-looking grille and uniform directional highlights lose the reference's layered construction and machined finish. This misses the benchmark.

Replay both versions from the repository root with the release CLI and `jq`. The original document uses its own digest. The reference workspace and camera settings stay fixed.

```sh
v=target/release/vre
d=$(mktemp -d)
w=references/cube/views.json
git show 6155379:examples/cube/assembly.json > "$d/old.json"
for model in "$d/old.json" examples/cube/assembly.json; do
  name=$(basename "$model" .json)
  "$v" call "$model" compare_views "$(jq '.detail="parts"' examples/cube/compare.json)" "$d/$name-fit.png" --views "$w" > "$d/$name-fit.json"
  q=$(cat examples/cube/evaluate.json)
  if [ "$name" = old ]; then
    hash=$(jq -r '.data.document_sha256' "$d/old-fit.json")
    q=$(jq --arg hash "$hash" '.document_sha256=$hash' examples/cube/evaluate.json)
  fi
  "$v" call "$model" evaluate_views "$q" "$d/$name-check.png" --views "$w" > "$d/$name-check.json"
done
```

## fit_views

Use this read-only tool when a control changes several measurable dimensions. It works through `vre call PROJECT fit_views JSON`, MCP and Rust `vre::fit::views::solve`. The [schema](../src/fit/views.rs) is also available as `vre://schema/fit_views`. The caller supplies measured targets directly. Check that they come from eligible construction views before use. This project operation does not read a workspace or authenticate an image.

| Input | Meaning |
|---|---|
| `key`, `bounds` | One existing control, finite increasing lower and upper values in its own units, within its declared range and including the current value. |
| `observations` | 2–12 records. Each has a unique nonblank `id` up to 64 bytes, expanded mesh ID `part`, fixed `camera` and `span_px`. Multiple observations may share one camera. |
| `camera` | Standard render camera with explicit world `target` and vertical `span` in metres. Use the measured crop dimensions in pixels, 1–2048 per axis. The default projection is parallel. Optional vertical field of view is 5–110 degrees. |
| `span_px` | Positive width and height in crop pixels within the image dimensions. One may be null. Measure the complete projected part. Occlusion, placement and visible-only spans are outside this metric. |
| `protect` | Up to 16 expanded mesh IDs. Defaults to empty. Their compiled parts must remain identical, including world vertices, hierarchy and materials. List individual children to protect a group. |
| `guard_m` | Optional proximity tolerance from 0 to 0.05 m. When supplied, each prospective winner must have one connected component and zero detected crossings and undetermined pairs. Omission skips this check. See [assembly limits](assembly.md). |

The search tests at most 37 values including the baseline, over four progressively narrower grids. The score is RMS in pixels, with equal weight per measured axis. A proposed edit must lower the score without increasing any individual absolute error from baseline. Ties favour a smaller change. This local search can miss solutions.

The response returns `revision`, `key`, `from`, `to`, `evaluations`, `guard_m`, `rms_before_px`, `rms_after_px` and the target, initial and proposed spans by observation ID and mesh. `rejected` counts invalid candidates, protected changes, regressions and failed assembly checks. Valid losing trials need no assembly check. `conflict` identifies the lowest-RMS trial among those that improved the mean but worsened at least one axis, listing the affected observations and errors. It may be null. No assembly check is implied for that trial.

An absent improvement returns `edit: null`. A returned edit can go to `preview`, then `apply` at the reported revision. Only applying it changes the project. Undo restores the previous document. Missing parts, invalid bounds, nonfixed cameras and clipped baseline meshes fail with a structured error and target. Invalid trial projections are skipped. Cancellation through a background task stops at a trial, observation or assembly checkpoint and writes nothing.

## Measured example

Run `view_features` on each full construction window. On the front, `oval0` has radii 23.435 and 22.431 px and angle 165.021°. Its axis-aligned width is twice the hypotenuse of the first radius times the cosine and the second radius times the sine. Swap sine and cosine for height. On top, `oval4` has radius 29.305 px. The [request](../examples/cube/fit.json) uses the source window sizes, parallel seed orientations, an assumed shared scale and framing centred on the measured caps.

| Dimension | Image, px | Authored, px | Deliberately undersized, px | Refit from undersized, px |
|---|---:|---:|---:|---:|
| Front width | 46.739 | 46 | 43 | 46.484 |
| Front height | 44.999 | 46 | 43 | 46.484 |
| Top width | 58.610 | 57.5 | 53.75 | 58.105 |
| Top height | 58.610 | 57.5 | 53.75 | 58.105 |

**Keep the authored radius.** Starting at 0.071875 m, a compromise would reduce RMS from 1.002 to 0.848 px while increasing front height error from 1.001 to 1.626 px. The solver rejects it. A different camera, highlights on a bevel or a noncircular cap could explain the discrepancy.

**Recovery trial.** On a separate edit at 0.0671875 m the proposal reaches 0.072631836 m and lowers RMS from 4.038 to 0.834 px. Only `hub_cap` and `roof_hub_cap` change. This tests a controlled perturbation. These numbers measure four dimensions on two crops. The [fixed-frame comparison](#fixed-frame-comparison) checks the complete model separately.

In the six fixed views, the undersized and recovered caps gave these edge recalls, in sheet order. Front .235 → .242, rear .369 → .369, side A .281 → .281, side B .225 → .225, top .228 → .228 and base .202 → .202. Overall outline RMS stayed at 3.636 px. Fitting the caps alone cannot repair the profile. A separate 0.1 m radius bound failed range validation. Previewing a lift of the upper guards by 0.08 local metres left eight components and 88 floating meshes. The assembly check exposed this failure and the edit was discarded.

## Reproduce

Run from the checkout with Rust and jq. Use a new directory for the writable project.

```sh
cargo build --locked --release --bin vre
v=target/release/vre
d=$(mktemp -d)
p="$d/aster.vre"
w=references/cube/views.json
"$v" views "$w" view_features '{"view":"front"}' "$d/front.png"
"$v" views "$w" view_features '{"view":"top"}' "$d/top.png"
"$v" open examples/cube/assembly.json "$p"
"$v" render "$p" "$d/original.png" examples/cube/assembly.camera.json
"$v" assembly "$p" '{"tolerance_m":0.00005}'
q=$(cat examples/cube/fit.json)
"$v" call "$p" fit_views "$q"
"$v" set "$p" hub_radius 0.0671875
"$v" call "$p" fit_views "$q" > "$d/fit.json"
edit=$(jq -ec '.data.edit' "$d/fit.json")
"$v" call "$p" preview "$edit"
"$v" call "$p" apply "$edit"
"$v" assembly "$p" '{"tolerance_m":0.00005}'
"$v" undo "$p"
"$v" undo "$p"
"$v" render "$p" "$d/restored.png" examples/cube/assembly.camera.json
cmp "$d/original.png" "$d/restored.png"
"$v" export "$p" "$d/assembly.glb" indexed
"$v" import "$d/assembly.glb" "$d/reopened.vre"
"$v" inspect "$d/reopened.vre"
```

At 0.05 mm tolerance, the authored version has 445 mesh parts in one connected component, 464 touching pairs, zero detected crossings and zero undetermined pairs. Each control also retains connectivity and passes those crossing checks at both endpoints tested separately. Undo, redo and a return to the initial document restore a byte-identical render. The indexed GLB reopens with 582 nodes and 44,988 triangles. Khronos validation reported zero warnings and zero errors. These checks cover geometric proximity and export integrity. Mechanical strength and printability remain untested.

## Experimental oriented variant

[Editable source](../examples/cube/oriented.json) · [Workspace revision 3](../references/cube/oriented.json) · [GLB](artwork/cube-oriented.glb) · [Front](artwork/cube-oriented-assembly-front.png) · [Rear](artwork/cube-oriented-assembly-back.png) · [Measurements](evidence/cube-oriented.json)

![Oriented Aster trial](artwork/cube-oriented-assembly.png)

This trial remains separate from the accepted assembly. Its geometry and camera assumptions were frozen in `2fcced3`, before scoring this variant at both previously seen oblique poses. The upper vents and the projecting front mechanism suggest side A at +90° and side B at −90°, placing the luminous recess toward the generator. The silhouettes alone cannot resolve the assignment. The new model also changes the shoulder profiles and thicknesses, opens the lower intake with internal ribs, recesses the side lights and moves the upper hub and hardware. These changes were evaluated together.

The two [side A](../examples/cube/side_a.pose.json) and [side B](../examples/cube/side_b.pose.json) trials use assumed mesh landmarks and vertical fields of view of 12°, 24°, 36° and 55°. Both selected 24° on fitting marks and hit search limits. Check-mark RMS deteriorated from 5.68 to 7.03 px and 4.76 to 6.65 px respectively. Keep the parallel cameras pending better evidence.

| View | Accepted RMS px | Trial RMS px | Trial IoU | Trial edge recall |
|---|---:|---:|---:|---:|
| Front | 4.180 | 4.030 | .957 | .279 |
| Rear | 3.903 | 3.756 | .960 | .371 |
| Side A | 3.385 | 2.924 | .964 | .279 |
| Side B | 3.206 | 3.011 | .964 | .243 |
| Top | 3.837 | 3.257 | .966 | .267 |
| Base | 3.309 | 2.986 | .966 | .212 |

[Six-view comparison](artwork/cube-oriented-fit.png). The same frame gives mean IoU .959 → .963, outline RMS 3.637 → 3.327 px and edge F .284 → .296. The 3 px proposal threshold still blocks local moves. [Oblique overlays](artwork/cube-oriented-check.png) show symmetric mean distance improving from 9.010 to 8.599 px and 8.345 to 8.062 px. Overlap fell from .912 on each to **.908 and .909**, both below .910. Keep the original assembly and thresholds. Fresh views are required for an independent test.

The six controls retain their declared ranges. At 0.05 mm assembly tolerance the 477 meshes form one component with no detected crossings or undetermined pairs, also at each individual control endpoint. The 46,936-triangle indexed GLB reopened successfully. Both flat and indexed exports passed Khronos validation. Physical dimensions remain inferred.

The [measured fit](views.md#fit-measured-ovals) suggests changing `hub_radius` from .071875 to .07235718 m. RMS drops from 3.928 to 3.648 px. A .076171875 m trial gets 2.049 px overall but makes the front height error 2.531 px instead of .150 px. The solver rejects it. Neither trial was applied. A separate [local depth comparison](depth.md) uses these same six fit crops and leaves the design untouched.

```sh
v=target/release/vre
d=$(mktemp -d)
p=examples/cube/oriented.json
w=references/cube/oriented.json
for t in side_a side_b; do
  "$v" views "$w" refine_camera "examples/cube/$t.pose.json" > "$d/$t.json"
done
"$v" call "$p" compare_views examples/cube/compare.json "$d/fit.png" --views "$w" > "$d/fit.json"
"$v" call "$p" fit_ovals examples/cube/ovals.json --views "$w" > "$d/ovals.json"
"$v" call "$p" evaluate_views examples/cube/oriented.evaluate.json "$d/check.png" --views "$w" > "$d/check.json"
```
