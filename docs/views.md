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
| [`view_features`](#measure-internal-features) | Locates strokes, ovals and regularly spaced edges in a view or region and overlays them on the source. | No |
| `fit_cameras` | Fits parallel cameras and the subject's relative bounding box to views with yaw and pitch hypotheses, and optionally tests one cross-view point correspondence. | No |
| [`refine_camera`](#refine-one-camera) | Tests orientation, framing and lens hypotheses for a view using several known or triangulated points. | No |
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

### Measure internal features

Use `view_features` to locate edges inside a view before drafting a part. It verifies the original bytes and returns proposed features plus a PNG overlay. All positions are in original source pixels with X right and Y down. A result is a measurement of an image edge, which may come from lighting. This read-only operation has no undo step. Record a confirmed landmark separately through `views_edit`.

| Field | Range | Default |
|---|---|---|
| `view` | One workspace view ID | Required |
| `region_px` | Half-open [left, top, right, bottom) inside that view, 8–2048 px per side | View window |
| `contrast` | Minimum luminance step, 1–255 | 22 |
| `min_px` | Minimum endpoint separation for a stroke or major diameter of an oval, 8–2048 source pixels | 16 |
| `offset`, `limit` | Starting index and 1–64 results **per family** | 0, 8 |

Read `workspace`, `revision`, `source`, `view` and `role` before using a result. Reserve holdouts for independent evaluation. The report includes the region and settings, total `counts`, `features` and `next_offset` (null at the end). Page with the same settings. IDs such as `line17` remain stable across pages of the same analysis. Recheck them when the source, crop, parameters or detector changes. The PNG has a longest side of at most 768 pixels. Subtract the region origin and multiply by `scale` for overlay coordinates.

| Family and colour | Reading the proposal |
|---|---|
| Green line | `ends_px`, `length_px` and RMS perpendicular error in pixels. |
| Magenta quadratic | `control_px` holds the start, Bézier control and end. `rms_px` measures fit at arc length samples. |
| Orange circle or ellipse | `center_px`, `radii_px` (major, minor), clockwise major-axis `angle_deg` from +X, fraction of supported samples `coverage` and their normal `rms_px`. |
| Cyan parallel run | `members` references line IDs, possibly on other pages. `first_px` and `last_px` are line midpoints. `pitch_px` is the perpendicular spacing between like edges. Count edges with care when several runs describe one set of bars. |

An empty array is valid. For a missed detail, narrow the window or decrease the contrast threshold. An out-of-view region gives `out_of_range`. A window over 2048 pixels per side or more than 160,000 edge points gives `limit_exceeded`. Reduce the region or raise contrast. A changed image gives `integrity`. The [design record](decisions/0021-image-features-and-correspondence.md) covers the search limits.

### Fit cameras

`fit_cameras` uses each view's `camera` hypothesis, `yaw_deg` and `pitch_deg` as in VRE's renderer, and the bounds of its approved silhouette. A view without an approved silhouette is measured with default mask settings.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `views` | IDs, 2–512 | every `fit` view with a camera | Distinct fit views only. |
| `scale` | `source` or `view` | `source` | Views on one source share one scale, or each view has its own. |
| `track_px` | Map of selected view IDs to [x, y] in source pixels | empty | One physical landmark marked in at least two fit views. |
| `tolerance` | share, 0.001–0.2 | 0.03 | The largest residual, as a share of the observed extent, before a view is reported as inconsistent. |

The result gives `subject` with `width`, `height` and `depth`, relative with the largest at 1, plus `unobserved` sides. It also gives `scales` in pixels per unit, and `views` with each view's scale, `centre_px`, observed and predicted extents and residuals. It then lists `inconsistent` views and `rms_px`. A view without a camera hypothesis fails with `precondition`. [ADR 0019](decisions/0019-camera-hypotheses-and-view-consistency.md) records the model.

With `track_px`, mark **one** point that could be visible in several panels. Use the same camera set and scale policy as the intended reconstruction. The report adds a `track` with the inferred `point_relative` in the fitted box frame (+Y up, +Z toward the front, origin at the box centre, longest side 1), number of observations, maximum viewing-line separation, `outside_box`, Euclidean RMS and maximum errors in pixels and the worst view. Each fitted view gains a predicted pixel position. Unmarked views have null observations and errors. The fit keeps camera angles fixed. Inspect the new projections for mistaken identity or occlusion before making any edit.

Points outside their windows fail with `out_of_range`. A holdout, an unselected view, too few marks or viewing lines all within 5° of parallel or antiparallel fail with `precondition`. No shared point is assumed from matching landmark names. See the [deliberate mismatch](#locate-the-hub-and-grille).

### Refine one camera

Use `refine_camera` to check a pose hypothesis against several explicitly paired landmarks. It verifies all participating sources, fits the framing at the initial angles, then tries a bounded search. It returns camera settings for the target window at source resolution. The operation is read-only and cancellable. It leaves no state to undo.

| Field | Values | Default |
|---|---|---|
| `view` | Target `fit` ID with yaw and pitch, window at most 2048 px per side | Required |
| `search_deg` | [yaw, pitch] half ranges in degrees, each 0–45. Zero locks that axis | Required |
| `lens_trials_deg` | Up to eight distinct vertical fields of view in 5–110° | Empty, parallel only |
| `donors` | 2–32 distinct complete `fit` IDs with stored silhouettes and camera hints, excluding the target | Empty for known world points |
| `landmarks` | 4–32 marks, including at least four for fitting | Required |

Each mark has a unique `name` (1–80 ASCII letters, digits, hyphens or underscores), a target `pixel` in original source coordinates and optional `check_only` (default false). Use distinct positions and non-collinear fitting points. Choose one coordinate frame for all marks.

- **Known model.** Supply `point_m` as XYZ in metres in the same frame as the project, within ±1,000,000 per axis. The [rear panel trial](cube-rear.md) includes a complete request and render commands.
- **Triangulation.** Supply `donor_px` as a map from two or more selected donor IDs to source pixels of this same physical point. Different marks may use different subsets. The donor set fixes the box frame and per-view scales for all marks. The viewing lines need at least 5° separation. Compare each `donor_rms_px` with pixel picking uncertainty. To render a project in a different coordinate frame, transform the camera target and scale its span together. A visual hull also shifts the lowest occupied Y to zero.

`seed` and `seed_camera` use the initial angles with parallel rays and optimized framing. `trials` lists parallel first, then each requested lens, with fitting and check RMS errors in source pixels. `selected` is the zero-based index of the lowest fitting RMS. The matching `camera` uses coordinates in `frame` (`model_m` or `relative_box_center`). Each returned landmark includes the 3D point, its observed and predicted source pixels, error and donor RMS where available. A missing check set gives null check RMS. Checks behind the camera plane are unevaluable.

Inspect `warnings` for ambiguity, search limits, missing or regressing checks and donor inconsistencies. A target outside the fit set, excluded donor or ambiguous triangulation fails with `precondition`. Invalid pixel positions give `out_of_range`. A changed PNG fails with `integrity`. No lens is installed automatically. Keep the seed when independent evidence does not justify a change. [ADR 0022](decisions/0022-camera-refinement.md) records the assumptions.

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

### Locate the hub and grille

```sh
v=target/release/vre
w=references/cube/views.json
d=$(mktemp -d)
"$v" views "$w" view_features '{"view":"front"}' "$d/front.png" > "$d/front.json"
"$v" views "$w" view_features '{"view":"rear"}' "$d/rear.png" > "$d/rear.json"
"$v" views "$w" view_features '{"view":"rear","region_px":[470,245,630,395],"limit":4}' "$d/grille.png"
```

| Front hub | Rear grille |
|---|---|
| ![Orange fitted edge around the front hub and magenta arcs on the illuminated ring](artwork/cube-features-front.png) | ![Cyan lines mark regular edges across the grille](artwork/cube-features-rear.png) |

These are overlays on the original sheet at workspace revision 2. The first front oval has centre (192.433, 312.074) px, 0.99 px from the manually placed `hub_center`. Its radii are 23.435 and 22.431 px. The 0.259 px RMS measures local edge fit. This small departure from a circle could be due to framing or bevel highlights. Check the camera before choosing a 3D profile.

The leading rear run contains six like edges spaced 20.69 px apart. The leading side runs measure 20.81 and 21.11 px. The independent camera scales still need to be applied before comparing physical spacing. The number of edge observations alone cannot fix the number or depth of louvers.

A deliberate mismatch illustrates why the agent must verify point identity. Try treating the front hub, a side grille centre and the top cap as a single point.

```sh
"$v" views "$w" fit_cameras '{"scale":"view","track_px":{"front":[192.433,312.074],"side_a":[909.525,322.406],"top":[180.444,770.584]}}'
```

The solution lies near the box centre and has 6.98 px RMS error. The largest error is 8.44 px on `side_a`. These are three separate features on different faces. Reject the match even though the solution falls inside the box. Neither oblique contributes to these measurements.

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
