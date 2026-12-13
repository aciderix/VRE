# Mechanical Cube · shared case and controls

[Editable VCL](../examples/cube/assembly.json) · [Indexed GLB](artwork/cube-assembly.glb) · [Camera](../examples/cube/assembly.camera.json) · [Fit request](../examples/cube/fit.json)

![VRE inspection render showing the three-spoke hub, charge port and right cooler](artwork/cube-assembly.png)

This prototype joins the [rear cassette](cube-rear.md) to a chassis with eight corner protectors, four uprights, upper and lower rails, two side coolers, a maintenance hatch, a charge port and a generator face. The cyan sectors have thickness. The grille blades, bridge pieces and socket heads are individually addressable. Some details, including the small dark marks on the corner guards, are raised inserts. Cutting real slots and improving the shoulder transitions remain useful refinements.

| [Front](../examples/cube/front.camera.json) | [Rear and underside](../examples/cube/back.camera.json) |
|---|---|
| ![Front view in VRE](artwork/cube-assembly-front.png) | ![Reverse and underside in VRE](artwork/cube-assembly-back.png) |

These are new inspection cameras. The [workspace](../references/cube/views.json) contains six construction crops on the original sheet at revision 2. Both withheld obliques and the duplicate hero image stay out of this trial. The agent authored the assembly in VCL using the construction views and image measurements. The case depth, load paths, opposing side assignment, two cap profiles, finishes and scale of 320 pixels per metre are hypotheses. The editable design has six controls. Four belong to the cassette. The fifth, `hub_radius`, sets the front cap radius in metres and the upper cap radius at 1.25 times that value. This ratio models a shared design decision. The caps have distinct positions. The sixth, `case_height`, sets the case's height over its square footprint, from 1.0 to 1.15. It defaults to 1.075, the value that [fits the views](#fit-the-case-to-the-views).

## Fit the case to the views

The first assembly was a near cube. [`compare_views`](views.md#measure-the-cube-assembly-against-its-views) measured it about 5% too short against the six construction views.

- **Global scale rejected.** A global scale to the measured factors would stretch the turbine's rings into ovals. Counter-scaling them crossed the rings with their bolts and the porcelain.
- **The control.** `case_height` therefore scales a root `case` group vertically. The `turbine` group on the front, holding the generator, wheel, rotor, bushing, hub, vanes and locks, divides by the same value. So do the roof and floor stacks along their thickness.
- **Fitting it.** Previews from 1.04 to 1.10 kept one connected component with zero crossings. The outline error was smallest near 1.075: 4.16 pixels against 6.2 before. Intersection over union rose from 0.929 to 0.954, and the proportions came within 1.1% of the sheet.
- **Two shortcuts rejected.** Pulling the corner guards toward the axis made the outline worse and crossed parts. Flattening the turbine gained 0.1 pixel and crossed up to 28 pairs.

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

**Recovery trial.** On a separate edit at 0.0671875 m the proposal reaches 0.072631836 m and lowers RMS from 4.038 to 0.834 px. Only `hub_cap` and `roof_hub_cap` change. This tests a controlled perturbation. These numbers measure four dimensions on two crops. The accuracy of the entire cube, especially its depth and corners, remains unscored.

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

At 0.05 mm tolerance, the authored version has 439 mesh parts in one connected component, 458 touching pairs, zero detected crossings and zero undetermined pairs. Each control also retains connectivity and passes those crossing checks at both endpoints tested separately. The two undo steps restore a byte-identical render. The indexed GLB reopens with 576 nodes and 43,844 triangles. Khronos validation reported zero warnings and zero errors. These checks cover geometric proximity and export integrity. Mechanical strength and printability remain untested.
