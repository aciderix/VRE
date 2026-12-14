# Drawing on registered views

For a common frame across parts, [register the views together](joint-registration.md) before drawing. The original local study below uses a pupil as its own origin.

Start with the images. Pick the part, its support, common landmarks and which edges must agree. Draw on every usable view. Check the image overlays and conflicts before adopting any geometry. A separate render comparison can then test the assembled model.

![Three source crops with cyan measured rows and gold reprojections](artwork/guardian-blueprint.png)

The central section of the gold brow in the [Guardian turntable](../references/turntable/guardian/README.md) is the first example. Cyan follows the two colour boundaries. Small gold crosses mark the projections of the 14 inferred vertices. The input contains seven interior seeds per view, camera registration and a colour rule. No Guardian mesh is used.

[Editable surface](../examples/blueprint/inlay.json) · [GLB](artwork/guardian-inlay.glb) · [Measured samples with relative depth](evidence/guardian-blueprint.json) · [Fourth-view check](evidence/guardian-fourth.json)

## Replay

From the repository root, with Python 3 and the release binary, choose a new output directory.

```sh
cargo build --release --locked --bin vre
python3 scripts/guardian_blueprint.py out/brow
```

The [script](../scripts/guardian_blueprint.py) calls the actual MCP server with a workspace and an unused project path. It first exercises a [conflicting trace](../examples/blueprint/conflict.json). It then builds the [colour strip](../examples/blueprint/brow.json), saves the full reports, overlays, editable VCL and indexed GLB and checks another view. The equivalent construction call from the CLI is

```sh
v=target/release/vre
w=references/turntable/guardian/views.json
"$v" views "$w" blueprint examples/blueprint/brow.json out/trace.png > out/trace.json
jq -e '.document // error("inspect status and conflicts")' out/trace.json > out/trace.vcl.json
"$v" open out/trace.vcl.json out/trace.vre
```

## Interpretation

* The origin is registered on the lower pupil tip in each crop. The declared 1,000 px/m is a design convention. The camera angles are turntable hypotheses. The author chose the sampled region and matched columns. Image processing finds the top and bottom at each column where red minus blue crosses 42 on an eight-bit scale. Thresholds, illumination and the generated views affect those edges.
* In y000, y030 and y050, the final 42 projected marks have 0.952 px RMS Euclidean residual, 2.157 px maximum and two low-contrast marks. This is training agreement on the selected region after adjusting correspondences. A wider trial with y350 and the angled, low-contrast tip disagreed at several stations. That tip remains unresolved.
* In y010, another construction view excluded from the three-view fit, the script projects the fixed vertices relative to the pupil. It queries both crossings at the predicted column of each pair. The 14 **vertical** errors have 0.577 px RMS and 1.073 px maximum. The check depends on the local registration and the same colour rule. It does not independently measure horizontal displacement, depth, camera accuracy or artistic fidelity. The nine designated holdouts remain outside this workflow.
* The proposal is an open, double-sided patch of 12 triangles with a neutral study material. Thickness, mounting, finish and the rest of the Guardian are unresolved. Do not extrapolate local errors to the whole object.

## Operation contract

`blueprint` is read-only and available to CLI and MCP with a workspace. The schema is also available at `vre://schema/blueprint`. Source bytes must match the workspace. Each drawing uses a distinct fit view with a camera hint. Holdouts, out-of-window seeds and incompatible grids are rejected. The workspace revision and digest identify the evidence. No history entry or undo is needed. Discard a proposal or open it as a new project for edits.

- Supply a VCL `part` ID and 1–32 `drawings`. Each drawing has a `view`, `origin_px` in the full source, `px_per_m` from 1 to 10,000,000 and `rows_px` of corresponding [x,y] marks. The origin is the same world point in all views. Use X right, Y up, Z toward the front camera. Pixels run right and down. Allow 1–64 rows of 2–256 columns, at most 2,048 vertices and 8,192 observations. Match physical points in row order, including for mirrored views. A silhouette tangent can move between views.
- For ordinary marks, `snap_px` from 0 (default) to 12 searches half-pixel steps along the local normal. It maximizes the largest RGBA channel difference across one pixel minus four per pixel of travel. Weak contrast below 12 is counted. Review highlights and seams. Flat areas retain their seed.
- Alternatively, `ribbon` takes one row of interior seeds and generates two rows. Provide nonzero RGB `weights` in −1 to 1 and a `threshold` in −765 to 765. Vertical scans stop where the weighted sum falls below threshold or becomes transparent. Each crossing is interpolated between pixel centres. Missing runs and clipped boundaries are errors. Use a seed within 64 px of both edges. Omit snapping and radius.
- One view returns image marks and world rays with `unknown_depth`. Only an explicit `plane_m` (−1,000 to 1,000 m toward the camera) proposes planar placement. Multiple views solve each point by least squares. Viewing lines need at least one pair separated by 5° or more, counting opposite rays as parallel. Poor angular coverage amplifies uncertainty. Any residual exceeding `tolerance_px` (0.01–32, default 2) gives `conflict` and withholds the entire document. Zero residual alone cannot prove correspondence.
- For one row, omit `radius_m` for `curve_only` or specify 0.000001–10 m to propose a sweep. Two or more rows propose an open triangulated surface. VCL compilation failure gives `invalid_geometry` and a diagnostic. Check topology, folds, occlusion and joins separately.
- Default `detail` is `summary`. Use `parts` with `offset` (default 0) and `limit` (1–200, default 10) to inspect points by stable [row,column]. Only `full` includes registration, all samples and a compiled candidate source under `document`. The overlay shows the first four drawings. Red crosses exceed tolerance. The measurements include source colour, ray, optional relative depth, projection and error. The source can include lighting and reflections.

## Optional relative depth before modelling

Use the [local adapter environment and pinned weights](depth.md). This example reads local files only. The first call supplies the verified workspace digest. No comparison, camera render or existing asset is required.

```sh
w=references/turntable/guardian/views.json
target/release/vre views "$w" views '{}' > out/workspace.json
python3 scripts/depth_anything.py --workspace "$w" --blueprint out/workspace.json \
  --weights out/depth/q8.onnx --out out/maps y000 y030 y050
python3 scripts/guardian_blueprint.py --depth out/maps out/brow-depth
```

Each drawing can include the resulting JSON as `depth`. VRE checks the workspace, source, view, crop and map length. It records estimator metadata and the map digest. Per-mark `near_u8` is a within-image cue, larger for nearer. The same seeds must yield identical geometry with and without this cue. It can guide which marks deserve another view. It cannot resolve an unseen face or a metric distance. The adapter does not prove which estimator produced arbitrary supplied bytes.
