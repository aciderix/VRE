# Register drawings together before modelling

[Construction inputs](../examples/blueprint/guardian-register.json) · [Measured results](evidence/guardian-registration.json) · [Editable patches](../examples/blueprint/registered.json) · [Indexed GLB](artwork/guardian-patches.glb)

The Guardian [turntable](../references/turntable/guardian/README.md) provides generated views of one subject. The seven selected frames show common landmarks on both ears, a hoop, a drop, the halo, the forehead, nose, ankh and collar tip. An agent marked these points by hand in the original sheet. The initial angles come from the base band's motion. No model geometry, depth field or silhouette fit enters the registration.

![Seven registered crops for each of the forehead stone, breast stone and pupil](artwork/guardian-registration.png)

Each column is a construction view, ordered y000, y010, y030, y040, y050, y330 and y350. Each row shows a different check landmark at 4× magnification. Cyan brackets centre on the supplied observation. Red crosses show predictions with the initial angles. Yellow plus signs show the last trial. Each prediction uses only the other six observations of that landmark. The check landmarks never fit the cameras. The nine evaluation frames remain outside the experiment.

| Trial | Fit RMS, 63 marks | Prediction RMS, 21 checks | Worst check |
|---|---:|---:|---:|
| Fixed angles with fitted scales and offsets | 6.064 px | 7.183 px | 11.483 px |
| Refined parallel views | 1.713 px | 2.102 px | 3.905 px |
| Refined views with shared perspective | 1.040 px | 1.984 px | 3.848 px |

The initial ±12° search hit its bounds in y330 and y350. Repeating with ±20° gave yaw corrections of +13.62° and +13.33° respectively. These could reflect tracking drift, lens assumptions or inconsistencies in the generated subject. The controls are development checks. Their values were seen during this study. They cannot establish accuracy on unrelated images. The fitted inverse distance of 0.355 per nominal metre describes the projection under this scale convention.

## Transfer to drawings

The replay gives the original [brow drawing](../examples/blueprint/brow.json) and two [iris strips](../examples/blueprint/iris.json) the same solved cameras. Each uses three construction views (y000, y030, y050). The column correspondences are supplied by the agent. VRE locates the vertical colour boundaries, triangulates and compiles the ordered rows. The model contains three separate open surfaces with study colours, 34 vertices and 28 triangles. The eyelids, pupil, intervening area, thickness, support and physical materials remain unresolved.

![Outer iris strip measured in three images](artwork/guardian-iris.png)

| Region | Construction RMS | y010 vertical RMS | Largest vertex movement under threshold changes |
|---|---:|---:|---:|
| Brow inlay | 0.851 px | 0.385 px | 0.361 nominal mm |
| Outer iris | 1.010 px | 0.924 px | 0.665 nominal mm |
| Inner iris | 0.586 px | 0.214 px | 0.915 nominal mm |

The y010 camera participates in registration. Its colour crossings are excluded from the three-view surface construction. The script projects the middle column of each vertex pair into y010 and remeasures the vertical boundaries there. This only tests vertical agreement. Thresholds for red minus blue on the brow are 36, 42 and 48. Green minus red on the iris uses 16, 22 and 28. Movement is measured from the middle threshold with the cameras fixed. In particular the inner iris has the lowest image residual yet moves most as the threshold varies. The initial drawing assumed 1,000 pixels per metre. No physical scale was observed.

## Replay

From the repository root, use a fresh output directory. The [script](../scripts/guardian_registration.py) runs the actual MCP tools over standard input and exports through the CLI.

```sh
cargo build --locked --release --bin vre
python3 -B scripts/guardian_registration.py out/registration > out/registration-results.json
target/release/vre views references/turntable/guardian/views.json register_views \
  examples/blueprint/guardian-register.json out/checks.png > out/cameras.json
```

## Agent contract

`register_views` is read-only. The host chooses the reference workspace. No project, edit, undo or model download is involved. The tool verifies referenced image bytes. Its complete schema is at `vre://schema/register_views`. Discard a trial or change the landmarks and run again.

* Supply 3–32 distinct `views` with role `fit` and camera hints. Every named track in `fit_px` (6–32 names) and `check_px` (1–16 different names) contains one [x,y] pair per view in that order. Use full source pixels. Select visible, matching features with spread in both axes. `origin` names a training point fixed at world zero. The first view fixes orientation and scale. Set `px_per_m` to 4–2,500,000 and record whether it is measured or assumed.
* `search_deg` gives the half range for yaw and pitch, 0–20°. Other camera scales can vary from one quarter to four times the first scale. Image offsets are free. `max_inverse_m` (0–1,000, default 0) enables a shared perspective trial when positive. For camera right, down and eye coordinates X,Y,Z, the predicted pixel is the projected origin plus scale times [X,Y] divided by (1 − inverse_m × Z). This assumes the optical axis passes through the origin. No roll, distortion, moving principal point relative to the origin or independently varying lenses are estimated.
* Each trial starts from the preceding solution. The damped least-squares solve uses a Huber loss with a 3 px transition and at most 80 iterations. The last requested trial supplies the cameras. Check `bounds_hit`, `lens_at_ceiling`, residuals and per-view checks before use. Poor angular coverage, near-collinear marks, stale sources, holdouts, invalid windows or projections at the focal plane can prevent a solution. Every check needs at least 5° of ray separation among the remaining views. Split incompatible view sets and identify mismatches before trying to build a patch.
* Default `detail` is `summary`. Use `parts` with `offset` (default 0) and `limit` (1–200, default 4) for named tracks. Their `point_m` uses all observations of a check point for inspection only. Its individual `predicted_px` values exclude their target observation. `noise_m_per_px` is the square root of the trace of the inverse point normal matrix for independent one-pixel errors with fixed cameras. It excludes registration error, wrong identities and shape changes.
* `full` includes the tracks, per-view check scores, a PNG of up to eight views by five check marks and `drawings`. Select the entries you need and supply `rows_px` to [blueprint](blueprint.md). Preserve each entry's view, origin, scale and `pose` together. The optional pose overrides the workspace angle hint and binds to the view ID and workspace digest. A new workspace revision requires re-registration. A single posed view still needs an explicit assumed plane to create geometry. A relative depth estimate still cannot set metric position.
