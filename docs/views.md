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
| [`measure_face`](#measure-a-round-face) | Measures a round face from one point on a coloured ring: its plane, rings, rotational orders, refined centres with heights from parallax, and rings of spots, with a sheet. | No |
| [`check_face`](metrology.md#check_face) | Test the same radial claims under several thresholds or on withheld rim marks. Returns a diagnostic overlay. | No |
| [`compare_face`](metrology.md#compare_face) | Pair named rings, patterns and spot families across an original and its fixed render. | No |
| [`inspect_details`](metrology.md#inspect_details) | Find local appearance and outline discrepancies, inspect the mesh under a probe and measure a part. | No |
| [`view_features`](#measure-internal-features) | Locates strokes, ovals and regularly spaced edges in a view or region and overlays them on the source. | No |
| `fit_cameras` | Fits parallel cameras and the subject's relative bounding box to views with yaw and pitch hypotheses, and optionally tests one cross-view point correspondence. | No |
| [`refine_camera`](#refine-one-camera) | Tests orientation, framing and lens hypotheses for a view using several known or triangulated points. | No |
| [`visual_hull`](#reconstruct-a-visual-hull) | Estimates a shared volume from approved fit silhouettes and proposes an inferred surface. | No |
| [`compare_views`](#compare-the-project-with-its-views) | Renders the project in each approved view's own pixels and measures outline, interior edges and part placement and size, with a sheet. Needs the project too. | No |
| [`fit_ovals`](#fit-measured-ovals) | Remeasures construction-view ellipses and fits one control to their projected dimensions. | No |
| [`compare_depth`](depth.md#agent-contract) | Compares a supplied local depth map to visible surfaces and reports discrepancies by part. | No |
| [`evaluate_views`](#evaluate-frozen-holdouts) | Scores a frozen project on withheld views with fixed poses. Needs the project too. | No |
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

### Measure a round face

`measure_face` measures a dial, bezel, rosette or wheel of one fit view. Agents use it to read counts, radii and spacing instead of estimating them by eye. It is the first tool of [ADR 0028](decisions/0028-measured-detail-inventory.md). See the [known-shape controls and paired replay](metrology.md). Holdout views are refused. Nothing is stored.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `view` | view ID | required | A fit view; its approved silhouette, if any, limits the subject. |
| `seed_px` | source pixels | required | A point on a coloured ring of the face, such as an enamel band. |
| `tolerance` | CIE76 colour difference, 2–60 | 16 | Largest difference from the seed's colour. |
| `centres_px` | up to 4 points, source pixels | none | Points near the centres of raised or sunken round elements, such as a stone. Each is refined. |
| `spot_px` | source pixels | none | A point on one small repeated spot, such as a cabochon. |
| `max_px` | 128–1024 px | 768 | Sheet height. |
| `plane` | `colour` or `rings` | `colour` | How the face's plane is found: the seed region's boundary ellipses, or the sharpest concentric luminance edges searched from that colour fit. See [the ring plane](metrology.md#a-plane-from-concentric-rings). |

The tool fits the boundary ellipses of the seed's colour region by RANSAC, scored by support and angular coverage. It then rectifies the face by stretching the ellipse's minor axis. R0, the face's radius, is the ellipse's semi-major axis. Angles run clockwise from up in the rectified face. The result gives:

- `plane`: the centre, R0 in pixels, the tilt and the minor axis's direction. Each fitted edge reports RMS, coverage and support. `tilt_spread_deg` is the difference between two edges' tilts. Above 3° the better edge alone sets the plane.
- `rings`: radial edge peaks around the face's centre and around each refined centre, visible on at least a third of the turn.
- `repeats`: the rotational order of each annulus 0.06 R0 wide, from its angular power spectrum. Neighbouring annuli with the same order are merged. `strongest_order` differs from `order` when a harmonic of narrow shapes was strongest.
- `centres`: each given point moved to where the face is most symmetric in its repeating annuli. `offset_r0` splits the move along the tilt and across it. `height_r0` is the offset along the tilt divided by tan(tilt), under a parallel camera. It is null below 6° tilt or without refinement. Its sign is ambiguous and a lateral offset can mimic relief.
- `spots`: for supported centres, the order of a ring of spots of the spot's colour at its radius. Each ring lists the angles seen and the positions the spacing predicts but the image does not show. Rings that are strong, regular and complete come first.

On the relic's original, with the seed on the enamel, the stone as centre and one cabochon as spot, the tilt is 26.3°. The two enamel edges differ by 4.8°. Around the refined stone the tool finds:

- order 16 from 0.42 to 0.54 R0, the sunburst's spikes;
- an order-eight colour pattern at 0.295 R0, 7 peaks seen and one predicted at 313°;
- ring candidates at 0.224 R0 and from 0.283 to 0.349 R0. Their identities require review.

The fixed [paired render](metrology.md) gives 28.0° against 27.4° expected. A separate centre on the model recovers the 16-fold repetition. Errors use `precondition` with target `seed_px` or `spot_px` when a point gives no usable region, and `out_of_range` for points outside the window.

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

### Compare the project with its views

Use `compare_views` to measure how closely the project resembles its references, before and after each edit. It needs both the project and the workspace: `vre mcp PROJECT --views WORKSPACE`, or `vre call PROJECT compare_views ARGUMENTS [SHEET.png] --views WORKSPACE`. The tool verifies each source it reads, fits parallel cameras as `fit_cameras` does, and renders the project with the beauty renderer in each view's own source pixels, composited on the reference's backdrop colour. Then it compares the two images. Nothing is written: the project, its history and the workspace stay unchanged. [ADR 0024](decisions/0024-compare-with-reference-views.md) records the method.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `views` | 2–16 IDs | every eligible view, if at most 16 | Complete `fit` views with a camera and a stored silhouette. A holdout, incomplete or unapproved view fails. Holdouts stay for the final evaluation. |
| `scale` | `view` or `source` | `view` | As in `fit_cameras`. |
| `frame` | `centre_m` in metres, `unit_m` 0.001–1000 m | from the model | Where the fitted box sits in the project: its centre, and the length of its largest relative side. By default the centre of the model's bounds and the length that best matches the fitted sides by least squares. Pin it when you compare revisions whose bounds change. |
| `anchors` | up to 32 | none | Landmark name to the expanded part whose bounds centre that landmark marks. |
| `parts` | up to 64 expanded IDs | every part with visible edges | Parts to align. |
| `contrast` | 1–255 | 22 | Minimum edge contrast, the same in both images. |
| `tolerance_px` | 0.5–8 source pixels | 1.5 | Distance within which edges agree and beyond which the outline counts as wrong. |
| `search_px` | 2–32 source pixels | 8 | Largest part shift searched. |
| `max_px` | 64–1024 | 1024 | Longest rendered side per view. Larger crops are reduced. |
| `panel_px` | 96–512 | 256 | Longest side of each panel of the returned sheet. |
| `match_features` | true or false | false | Also pair each view's lines, ovals and parallel runs with those of its render, as `features` in each view. |
| `preview` | edit | none | Measure this revision-bound edit instead of the current revision. A stale revision fails with `stale_revision`. |
| `detail` | `summary`, `parts`, `full` | `summary` | Every view with its 3 worst runs and regions and the 12 first parts; a page of parts with their views; or everything. |
| `offset`, `limit` | index, 1–200 | 0, 12 | Page controls for `parts`. Follow `next_offset` until null. |

**Result.** `frame` gives a reusable placement and `frame_from` identifies its source. A preview defaults to the unedited project's bounds. Copy `frame` into subsequent calls across saved revisions to keep them comparable. A saved design also returns the two digests for [evaluation](#evaluate-frozen-holdouts). `proportions` compares the model's sides in relative units with the fitted box: `ratio` above 1 means the model is too long on that axis, and `correct_by` is the factor that would match it. `score` averages the views: silhouette intersection over union, the outline's root mean square error in source pixels, and edge recall, precision and F-score. `inconsistent_views` lists the views the fitted box cannot explain.

Each entry of `views` gives the render size and scale and its camera in pixels per metre. Outside the summary it also gives `render_camera` and `window_px`. Pass that camera to `render` or `pick` to reproduce the compared frame, and divide a render coordinate by `render_scale` before adding the window origin to get source pixels.

- `silhouette`: `iou`, `missing_px` (reference area the model leaves uncovered), `excess_px` (model area outside the outline), and the model's signed distance along the reference outline. A positive distance means the model reaches beyond the outline, a negative one that it falls short. `worst_runs` gives the stretches beyond `tolerance_px` with their ends, length, mean and extreme in source pixels. `part` names the part that covers the stretch, or the nearest part when the model falls short.
- Outside the summary, `silhouette.symmetric_mean_px` averages both directed mean nearest distances between four-connected inner mask boundary pixel centres, including holes. `symmetric_percent_diagonal` divides by the reference mask bounding box diagonal and multiplies by 100. Both are null for an empty mask. `touches_border` flags a model reaching the crop boundary.
- `edges`: edge points more than 1.5 pixels inside each outline, from the same detector as `view_features`. An edge agrees when an edge of the other image lies within `tolerance_px` with a direction within about 34°. `recall` is the share of reference edges that the model reproduces, `precision` the share of model edges the reference shows. `missing_regions` and `extra_regions` are tiles of about an eighth of the view, ranked by the edge points without a counterpart. Each has its `share` of the tile's edges and the part found there.

`parts` ranks parts that two or more views confirm first, then the others, each by `impact_px2`: the shift times the edge length, which approximates the area that disagrees. A part's rendered edges belong to the nearer surface beside each edge. Their best shift within `search_px` is refined to a sixteenth of a pixel together with its size along each image axis, from 0.8 to 1.25. A view's result is reliable when the part shows at least 24 edge points, at least half of them then agree, no other shift 3 pixels away fits almost as well, and neither shift nor size reaches its limit. Reliable views combine by least squares into `move_m`, the world-axis move in metres that would bring the part onto the references, and `scale_by`, its size factor per world axis. An axis that no view constrains is null, and edges running along an image axis do not constrain it. `confirmed` means two or more views measure more image axes than the move has unknowns and still agree within `residual_px` of max(1.5, 2 × `tolerance_px`). `per_view` details each view's shift, size, agreement before and after and flags. `measured_parts`, `confirmed_parts` and `unreliable_parts` count the parts.

With `match_features`, each view also gives `features`. The [`view_features`](#measure-internal-features) detector runs on the reference crop and on the model's render in the same pixels, with the same contrast. It then pairs what both images show:

- **ovals:** near centres, with comparable sizes and the same shape. A rim and the outline of the rim with its shadow can lie a few pixels apart, so shape decides between them.
- **lines:** parallel within 8°, at most `search_px` apart, and overlapping by half the shorter one.
- **parallel runs:** the same direction, in neighbouring regions.

Each pair gives:

- the reference and model geometry in source pixels;
- the model part that shows the feature, which is the nearer surface beside it;
- `shift_px`, the reference minus the model;
- `move_m`, that shift as a world move in the view's image plane, where depth stays unknown;
- for ovals, `radius_ratio`; for lines, `angle_deg` and `length_ratio`; for runs, `pitch_ratio` and `count_difference`.

Pairs are listed largest discrepancy first. `missing` lists reference features that the model lacks, and `extra` lists model features that the reference does not show, with their parts. `paired` and `reference_paired_share` count them.

A summary keeps 3 pairs and 2 of each unpaired list per view: about 1–2 KB per view, so select two or three views. `parts` and `full` keep 16 and 64 pairs. Raise `search_px` when whole features are off by more than 8 pixels.

In a calibrated test, a disc moved by (−3, +2) cm in the model returns a rim shift of (−3.86, −2.39) pixels against (−4.0, −2.67), or (−2.9, +1.8) cm in the image plane. On the cube's front with `search_px` 16, the octagonal frame's left edge pairs 8.2 pixels inside the reference's. Its vertical edges at x = 95 and 285 against 84 and 300 show that the frame is about 14% too narrow.

`anchors` compares each bound landmark with the projected centre of its part in every view that marks it, says whether the part is visible there, and triangulates the landmark from two or more views into `target_m` and `move_m`.

A part's shift is `significant` when a reliable view fits it clearly better shifted than in place, by the same margin that flags an ambiguous optimum. Views confirm a move only if they still agree within a quarter of the move, or 0.75 px for small moves. `misplaced_parts` counts parts that are both confirmed and significant. They rank first.

`proposal` turns misplaced parts into one revision-bound `edit` that moves them toward the references. It is null for a preview and while the mean outline error exceeds twice `tolerance_px` (at least 2 pixels): until then part shifts mostly repeat the global error, and `note` says what to correct first. A group move requires agreement within tolerance from every expanded mesh in the subtree, including a parent mesh, with at least two confirmed and significant parts. The largest agreeing set wins. For equal coverage, the deepest group wins. An unmeasured sibling blocks a group move. Eligible leaves can move alone. A compiled preview that changes anything outside the allowed set vetoes the edit. Moves shorter than `tolerance_px` are not proposed, because the fitted cameras place outline parts within about a pixel. Each move in `moves` names its `node`, the measured `parts`, the world `move_m`, the `local_move_m` in its parent's axes, which its `put` adds to the node's position, and its `unobserved_axes`, left unchanged. `skipped` gives the reason for each confirmed part it cannot move: generated by a repeat or mirror, a position given by expressions, a node that also generates copies, or a declaration over 4 KiB. A proposal holds at most 8 moves, and 4 KiB of changes outside full detail. Its edit is checked against the project. Measure it with `preview` before applying it, and run `assembly` on the preview: a part moved alone can leave its neighbours.

The PNG sheet shows each view twice. On the left, the reference in grey, with uncovered reference in cyan, model outside the outline in orange, reference edges without a model edge in magenta, model edges without a reference edge in yellow, part shifts as white lines three times their length, and landmarks as rings with the predicted part centre as a cross. On the right, the model in the same frame. `sheet` gives each panel's rectangle.

**Workflow.** Correct the proportions first, then the outline runs. While the outline is several pixels off, part shifts mostly follow it. Then apply the proposal, or edit confirmed parts with the largest impact yourself, and look at the missing regions for details the model lacks. Measure each edit with `preview` before applying it, keep it only if the score improves, and compare again: each round starts from the new revision.

**Errors.** Without a workspace, with fewer than two views, or with a holdout, incomplete or unapproved view: `precondition`, with the view as `target`. Unknown parts: `not_found`. Values outside their ranges: `out_of_range`. More than 16 views: `limit`. A changed source: `integrity`. Cancellation through a background task stops at the next view or part.

**Across the examples.** A test renders each example from six directions onto a pale sheet and approves the outlines with `view_mask`. Every example then agrees with its own views and none receives a proposal:

| Example | Mesh parts | Intersection over union | Outline | Edge F-score |
|---|---:|---:|---:|---:|
| Relic | 91 | 0.940 | 0.56 px | 0.948 |
| Portal | 4 | 0.970 | 0.70 px | 0.721 |
| Plume | 219 | 0.943 | 0.49 px | 0.937 |
| Guardian | 299 | 0.955 | 0.63 px | 0.936 |
| Automaton | 456 | 0.972 | 0.53 px | 0.928 |
| Gate | 773 | 0.958 | 0.65 px | 0.904 |
| Gate v2 | 852 | 0.954 | 0.69 px | 0.855 |
| Sanctuary | 934 | 0.949 | 0.60 px | 0.936 |
| Cube | 445 | 0.993 | 0.38 px | 0.979 |

The outlines of thin parts and openwork lose pixels in the 256-pixel segmentation, which bounds the overlap below 1. Smooth surfaces such as the Portal's give fewer stable interior edges.

The test then moves the best-measured part of each example 4 pixels right and 3 up, with the placement pinned. It runs up to three rounds, previewing each proposal and keeping it only if the parts it moves come closer to the references:

- The plume's iris, the guardian's base, the automaton's trim and the cube's right shell come back to 0.64, 0.92, 1.04 and 1.06 pixels of their true places.
- The relic's skirt, the gate's tread, the gate v2's votive foot and the sanctuary's drip are left in place. A single view measures the move there, or a twin, a repeated motif or stairs make the views disagree, so nothing is confirmed.

No round takes a moved part further from its place. Without the preview check, one round of the cube had pushed its carrier from 0.5 to 1.7 pixels.

**Limits.** Cameras are parallel. The renderer's lighting differs from a reference's: shadows and highlights make edges that only one image shows. A repeated detail near a part can attract its alignment, which `ambiguous` flags only when the alternative fits almost as well. Moves are in world axes: convert them for a part under a rotated parent. Hidden surfaces and depth are not measured. The score measures image agreement, not artistic quality.

## Fit measured ovals

Use `fit_ovals` through MCP or CLI with a project and `--views` to fit one shared control to circles or ellipses identified by the agent. The [example](cube-assembly.md#experimental-oriented-variant) fits two caps at a fixed placement. The [schema](../src/fit/views/ovals.rs) is available at `vre://schema/fit_ovals`.

1. Run `compare_views` over all eligible fit views with one scale per view. Copy `workspace_sha256` and `frame` (centre in metres within ±1,000 km, unit 0.001–1000 m). Keep this frame through revisions.
2. Run default full-window `view_features`. Match an entire visible oval to a mesh. The measured `span_px` is the bounding width and height in image axes, accounting for rotation. IDs depend on detector settings and source bytes.
3. Supply 2–8 targets across at least two complete construction views with approved silhouettes and camera hints. Each record has `view`, local `oval` such as `oval0`, and expanded mesh `part`. Use a feature and a mesh only once per view. Maximum window side 2048 px. Set `key`, `bounds`, optional `protect` and `guard_m` as for [fit_views](cube-assembly.md#fit_views).

VRE verifies workspace and source hashes, redetects full-window ovals, fits parallel cameras and checks that the projected bounding centre stays within 8 px of the measured centre before and during the search. Check `inconsistent_views` before using a result. The report adds detector evidence, cameras, centre offsets and IDs such as `top.oval4` to the fit report. The agent remains responsible for semantic identity and occlusion. Stale workspaces, missing IDs, ineligible views, duplicate targets and mismatched centres fail explicitly. Invalid trials are skipped. Cancellation or an infeasible search leaves both files unchanged. Preview any returned edit separately. Only an applied edit needs undo.

```sh
target/release/vre call examples/cube/oriented.json fit_ovals examples/cube/ovals.json --views references/cube/oriented.json
```

## Evaluate frozen holdouts

Use `evaluate_views` once the design and independent camera hypotheses are recorded. It accepts a saved project and a workspace through the same host as `compare_views`. The [schema](../src/likeness/evaluate.rs) is available at `vre://schema/evaluate_views`. It reads the saved design without a preview, camera optimization, part alignment or edit suggestion. It never writes either input and needs no undo.

| Required field | Meaning |
|---|---|
| `document_sha256`, `workspace_sha256` | Copy from a non-preview `compare_views` result. These bind the serialized in-memory document and reference workspace including its revision under this VRE version. They differ from file hashes. |
| `views` | One to four distinct view IDs mapping to fixed poses. Only complete `holdout` views with approved silhouettes qualify. |
| `yaw_deg`, `pitch_deg` | Parallel pose in VRE convention, −360 through 360 and −90 through 90 degrees. |
| `origin_px` | Two coordinates of the projected world origin, inside the half-open window in full source pixels. |
| `px_per_m` | 0.001 through 1,000,000 source pixels per world metre. |

Record the request and poses before looking at results. VRE checks the hashes and view eligibility before reading source images, then verifies each source digest. It cannot certify blindness or police repeated trials. Use the same poses for each baseline and fresh views after feedback.

```sh
v=target/release/vre
"$v" call examples/cube/assembly.json evaluate_views "$(cat examples/cube/evaluate.json)" /tmp/check.png --views references/cube/views.json
```

The report identifies the two hashes, project revision, workspace ID and revision. Rows appear in view ID order with source digest, pose, window, render camera, scale, silhouette, interior edges and up to three worst runs and regions. The sheet uses the same overlay colours as the construction tool. Settings are fixed at contrast 22, tolerance 1.5 source pixels, longest render side at most 1024 px and panel size 416 px. Camera error contributes to the result. Inspect `touches_border` before interpreting a clipped outline.

A mismatch returns `integrity` targeting the digest field or source. Unknown views return `not_found`. Missing workspace, unapproved silhouette, incomplete visibility or another role returns `precondition`. A bad count or pose returns `out_of_range` with the offending field or ID. Cancellation returns `cancelled`. No partial edits are applied.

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

### Measure the cube assembly against its views

```sh
v=target/release/vre
"$v" call examples/cube/assembly.json compare_views "$(cat examples/cube/compare.json)" /tmp/cube-likeness.png --views references/cube/views.json
"$v" call examples/cube/assembly.json compare_views '{"views":["front","top"],"panel_px":512}' /tmp/front-top.png --views references/cube/views.json
```

The [first assembly](cube-assembly.md) scored a mean silhouette intersection over union of 0.929 and an outline error of 6.2 pixels. Its interior edges agreed poorly: recall 0.24, precision 0.34, F-score 0.28.

The proportions explained much of the outline. Relative to the six construction views, the case was about 5% too short: `correct_by` was 0.987, 1.049 and 0.966 for width, height and depth. On the front, the model fell short of the reference outline by 6.2 pixels along the top and 5.8 along the bottom.

Global scaling stretched the turbine and crossed four pairs. The [case height control](cube-assembly.md#fit-the-case-to-the-views) preserved roundness and reached 0.954 overlap and 4.156 px RMS. With the same frame and revised geometry the [six-view comparison](cube-assembly.md#fixed-frame-comparison) reaches 0.959 overlap, 3.637 px RMS and 0.284 edge F. Proportions are within 1.1% of the fitted box. The 96-cell [visual hull](#reconstruct-a-visual-hull) scores 0.972 and 2.47 px on its own construction silhouettes. It is a useful comparator without establishing a theoretical limit.

The top and base outlines regressed. Several rails and the corner guards still depart from the sheet by several pixels. The response proposes no move while the mean outline error exceeds 3 pixels. The [oblique results](cube-assembly.md#oblique-consistency-check) use fixed estimated cameras and are reported separately.

A calibrated test compares a model with its own renders: 0.99 intersection over union, 0.5 pixels outline error and an edge F-score of 1.0. Move a two-part badge by (−3, +2, 0) cm and both parts measure that move within 2 mm. The proposal moves their group by (−2.95, +1.82, +0.18) cm. Once it is applied, the badge lies within a pixel of its references and the edge F-score is 1.0 again. A tab under a parent turned by −90° is moved along its parent's X. Make a bar 15% taller and the tool proposes a factor of 0.86, against 0.87 expected.
