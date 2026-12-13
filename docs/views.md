# Reference views

A reference workspace records every view of one subject: the original images, a window per view, its role and its landmarks. It accepts any number of views, from one photograph to several sheets with unequal rows and missing panels. [ADR 0017](decisions/0017-reference-workspace.md) records the design. The [cube's workspace](../references/cube/views.json) is the worked example.

## Start a workspace

Copy the original images into a directory, unchanged. The workspace file goes beside them, for example `references/cube/views.json`. Run the tools from a shell or give the file to an agent's server:

```sh
vre views WORKSPACE TOOL [ARGUMENTS [OUTPUT.png]]
vre mcp PROJECT [OUTPUT.glb] --views WORKSPACE
```

The workspace tools need a workspace chosen by the host. Elsewhere they fail with `precondition`. Arguments never contain paths: a source's file is a plain name in the workspace's directory.

## Tools

| Tool | Purpose | Writes |
|---|---|---|
| `views` | Sources with their bytes checked (`verified`, `changed` or `missing`), counts by role, overlapping windows and the views. `detail` `parts` pages them with `offset` and `limit` (1–200, default 50). `full` returns every field. | No |
| `detect_views` | Proposes one window per object on a source, in reading order, each matched to the existing view it covers. | No |
| `view_image` | Returns one view's crop as a PNG, reduced to `max_px` (64–2048, default 768), with landmarks marked and the transform to source pixels. | No |
| `view_mask` | Measures one view's subject: a mask without backdrop or soft shadows, holes, outlines as polygons in source pixels, mirror axes and an overlay PNG. | No |
| `fit_cameras` | Fits parallel cameras and the subject's relative bounding box to views with yaw and pitch hypotheses, and reports the views the others cannot explain. | No |
| [`visual_hull`](#reconstruct-a-visual-hull) | Estimates a shared volume from approved fit silhouettes and proposes an inferred surface. | No |
| `views_edit` | Adds sources and puts or removes views at the workspace revision, all or none. | The workspace file |

### Detect the panels of a sheet

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `source` | ID | required | The source to cut into views. |
| `tolerance` | 8-bit level, 0–128 | 24 | The largest difference from the backdrop that still counts as backdrop. The backdrop is the median colour of the outermost pixels, or transparency. |
| `min_area_px` | pixels, 1–1,000,000 | 400 | Smaller objects are ignored and counted in `specks_ignored`. |
| `merge_gap_px` | pixels, 0–256 | 16 | Closer objects form one view, such as a part and its shadow or a detached tassel. |
| `margin_px` | pixels, 0–256 | 12 | The backdrop kept around each object. A margin stops halfway to a neighbour. |

Each proposal gives `row`, `column`, `window_px`, `object_px`, `area_px`, `touches_border` and the matched `view`, if any. A proposal without a view is a panel still to record. `views_without_object` lists views that no longer cover an object. Proposals are never stored.

### Edit the workspace

An edit names the `revision` it was planned at (0 creates the file), a `label` and its `changes`:

- `add_source`: `id`, `file`, `kind` (`sheet` or `image`), optional `rights` and `origin`. VRE reads the PNG and records its SHA-256 and size.
- `put_view`: a whole view, which replaces the view with the same ID. `window_px` is `[left, top, right, bottom)` in source pixels, at least 8 × 8. `role` is `fit`, `holdout` or `unused`. Optional fields: `orientation` (free text), `camera` (`yaw_deg` −180 to 180, `pitch_deg` −90 to 90, a hypothesis), `visibility` (`complete`, `partial`, `occluded`), `landmarks` in source pixels inside the window (at most 64), `features`, `origin` (`detected`, `agent`, `human`, `imported`), `note` and `silhouette`. A `silhouette` holds `outer` and `holes`, closed loops of at least three points in source pixels inside the window, at most 4,096 points in all.
- `remove_view`: `id`.
- `remove_source`: `id`, once no view uses it.

The response gives the new revision and any overlapping windows. Failures change nothing, and `target` names the view or source at fault:

| Code | Cause |
|---|---|
| `stale_revision` | Another edit came first. Read `views` and plan again. |
| `out_of_range` | The window is empty, too small or leaves its source, a landmark lies outside its window, or the camera hint is out of range. |
| `already_exists` | Two windows on one source overlap by 90% or more of the smaller one, or an ID repeats. |
| `precondition` | The window holds only backdrop, or a removed source still has views. |
| `integrity` | A source's bytes no longer match the digest. |
| `invalid_input` | The file name has a directory, a parent or a leading dot. |

Each journal entry keeps what its changes replaced. To reverse a correction, put the replaced view back with another edit.

### Measure a view's subject

`view_mask` takes a `view`, an optional `max_px` for the overlay (64–2048, default 768) and optional `settings`:

| Setting | Unit, range | Default | Meaning |
|---|---|---|---|
| `step` | 8-bit level, 1–64 | from the border, 3–12 | The largest difference between neighbouring backdrop pixels. Soft shadows and gradients stay below it. Raise it for a steep shadow; lower it if a light part of the subject leaks. |
| `drift` | 8-bit level, 1–255 | 160 | The largest difference between backdrop and the border's median colour. |
| `holes` | boolean | true | Find enclosed regions that show the backdrop, such as a passage under an arch. |
| `hole_tolerance` | 8-bit level, 0–64 | 12 | The largest difference between a hole and the smooth backdrop model at its place. |
| `min_area_px` | pixels, 1–100,000 | 64 | Smaller parts and holes are dropped. A hole must also cover half a percent of the window. |
| `simplify_px` | pixels, 0–8 | 1 | The largest distance between the traced outline and its polygon. |

The result gives `backdrop` (border colour, the step used and `shaded_px`, the shadow and gradient pixels kept out of the subject) and `mask` (`area_px`, `share`, `bounds_px`, `parts`, `holes`, `hole_px`, `specks_removed_px`). It also gives `silhouette` with `outer` and `holes` in source pixels, the `simplify_px` used, and `symmetry` with the best `vertical` and `horizontal` mirror axis (`at_px`, `iou`). The overlay shows backdrop in pink, holes in amber, outlines in green and the vertical axis dashed. Nothing is stored. To approve an outline, put the reported `silhouette` on the view with `views_edit`. [ADR 0018](decisions/0018-view-masks-and-outlines.md) records the method and its tests against exact render coverage.

### Fit cameras

`fit_cameras` uses each view's `camera` hypothesis, `yaw_deg` and `pitch_deg` as in VRE's renderer, and the bounds of its approved silhouette. A view without an approved silhouette is measured with default mask settings.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `views` | IDs, 2–512 | every `fit` view with a camera | The views to fit. |
| `scale` | `source` or `view` | `source` | Views on one source share one scale, or each view has its own. |
| `tolerance` | share, 0.001–0.2 | 0.03 | The largest residual, as a share of the observed extent, before a view is reported as inconsistent. |

The result gives `subject` with `width`, `height` and `depth`, relative with the largest at 1, plus `unobserved` sides. It also gives `scales` in pixels per unit, and `views` with each view's scale, `centre_px`, observed and predicted extents and residuals. It then lists `inconsistent` views and `rms_px`. A view without a camera hypothesis fails with `precondition`. [ADR 0019](decisions/0019-camera-hypotheses-and-view-consistency.md) records the model.

### Reconstruct a visual hull

Use `visual_hull` for a first estimate of the volume consistent with several silhouettes. Check the masks and camera hypotheses first. The tool verifies each contributing source against the workspace, fits parallel cameras and intersects the approved outlines, including holes. Neither the workspace nor the project changes. MCP clients can follow progress and cancel the calculation.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `views` | 2–512 distinct IDs | all eligible views | Only complete `fit` views with a camera and a stored silhouette qualify. Omitted or empty lists skip other views. Explicitly selecting one of those other views fails. |
| `scale` | `view` or `source` | `view` | Use a separate scale per view or share one per source. |
| `resolution` | 16–128 cells | 48 | Cells along the longest side of the fitted box. |
| `unit_m` | 0.001–1000 m | 1 | Assumed length of that side before carving. |
| `part` | VCL ID | `visual_hull` | Target for the proposed surface. |
| `detail` | `summary`, `parts`, `full` | `summary` | First 25 views, a page, or all views and a proposed edit for a nonempty hull. |
| `offset`, `limit` | nonnegative index, 1–200 views | 0, 25 | Page controls for `parts`. Follow `next_offset` until null. |

The response identifies the workspace and its `revision`. In X, Y, Z order, `grid` gives cell counts, rounded box size in metres, voxel size and half-open occupied bounds. `subject_m` measures the surviving envelope. `occupied`, `fill` and `volume_m3` give its cell count, fraction of the grid and estimated volume. Absolute measurements depend on `assumptions.unit_m`. An unobserved side defaults to this length. Check `spanning` for a warning about insufficient independent viewing directions.

Each view reports `consistent` at 3% extent tolerance, `carved_alone` (cells only this view excludes) and its share of the grid. A large count warrants checking the mask and pose. An empty hull has no edit. Its `conflicts` list names views whose individual removal would restore cells at fixed cameras, with `would_keep` counts. Only the first 25 appear outside full detail. Several incompatible masks can leave this list empty.

A changed source fails with `integrity`. Missing evidence fails with `precondition`. Reduce resolution for the 128 × 2²⁰ projection or 150,000 triangle limits. Reduce window sizes, outline complexity or view count for raster limits of 64 × 2²⁰ pixels per view, 256 × 2²⁰ total pixels and 256 × 2²⁰ summed products of window height and outline point count.

Full detail adds `triangles` and `changes` for a fresh project. The edit upgrades to VCL 4 and puts a surface with inferred provenance. Use the **project** revision for preview and apply. In an existing project, omit the upgrade at VCL 4 or later and choose an unused part ID because `put` replaces a matching part. Inspect topology after applying and use `undo` to reverse the edit. [ADR 0020](decisions/0020-visual-hull.md) explains the sampling limits.

## Example: the cube

```sh
v=target/release/vre
w=references/cube/views.json
"$v" views "$w" views
"$v" views "$w" detect_views '{"source":"sheet"}'
"$v" views "$w" view_image '{"view":"front","max_px":256}' /tmp/front.png
```

`views` reports two verified sources and nine views: six `fit`, two `holdout` and one `unused`. `detect_views` finds the sheet's eight objects in two rows of four. Each matches its recorded view, from `front` to `rear_oblique`, and none is missing. The ninth view is the separate three-quarter image. It repeats the front oblique's viewpoint, so it stays `unused`.

`view_mask` gives one part per view with automatic settings. The steps chosen from the border are 3 or 4, and there are no holes. The six face views are mirror-symmetric to 0.98 or more about their vertical axis, the obliques to about 0.90. The eight sheet outlines, from 75 to 188 points, are stored in the workspace at revision 1. Revision 2 adds camera hypotheses to the six fit views: front 0°, rear 180°, sides ±90° and top and base at a pitch of ±90°. The side signs and the faces' pitch of 0° are unconfirmed.

`fit_cameras` shows that the sheet is not drawn at one scale. One edge measures 297 to 333 pixels across the panels, and with one scale the front, rear and base views are inconsistent. With `"scale":"view"` the six views agree within 1.8%: width 0.953, height 1 and depth 0.933, relative. A face pitch from 0 to 15° fits the outlines equally well, so the elevation must come from shared landmarks.

To correct a crop, read the view with `views` and `detail` `full`. Change `window_px` and put it back at the current revision. To record a panel that a sheet lacks, leave it out. The protocol then reports that view as unevaluated.

### Build and inspect the cube envelope

Run from the checkout after a release build, with `jq` available.

```sh
d=$(mktemp -d)
v=target/release/vre
"$v" views references/cube/views.json visual_hull '{"detail":"full"}' > "$d/hull.json"
jq -e 'select(.changes) | {revision:0,label:"Build inferred cube",changes}' "$d/hull.json" > "$d/edit.json"
"$v" new "$d/cube.vre" blockout Cube
"$v" preview "$d/cube.vre" "$d/edit.json"
"$v" apply "$d/cube.vre" "$d/edit.json"
"$v" inspect "$d/cube.vre" '{"detail":"full"}'
echo '{"width":560,"height":480,"yaw":32,"pitch":23,"mode":"beauty"}' > "$d/camera.json"
"$v" render "$d/cube.vre" "$d/hull.png" "$d/camera.json"
"$v" export "$d/cube.vre" "$d/cube.glb" indexed
```

At workspace revision 2 the six fit outlines leave 84,299 cells in a 46 × 48 × 45 grid (84.84%). With the longest box side assumed to be 1 m the envelope spans 0.917 × 1 × 0.938 m. The 448 triangles have zero boundary edges, non-manifold edges or winding conflicts. The indexed GLB is 19,036 bytes. Undo removes the part and redo restores it.

![VRE render of the cube envelope with stepped ridges along the sides](artwork/cube-hull.png)

The ridges show where the silhouettes narrow. They extend across the faces because the outlines give no measurements of the interior panels. The surface still fills the grille recesses and the centre mechanism. Keep the two obliques out of construction for the later independent comparison.
