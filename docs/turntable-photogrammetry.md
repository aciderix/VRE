# Image-first reconstruction from a turntable

Do enough views from all around let an agent start from the images instead of drawing a model by eye? This test builds bases from the 27 `fit` views of the [Guardian turntable](../references/turntable/guardian/README.md) and judges each one on the 9 `holdout` views. Nothing about the held-out views enters a construction or a setting. The views are generated witnesses: the sides and back come from an AI video, and every surface below is inferred.

![Two held-out views predicted from the fit views through each base](artwork/guardian-photogrammetry-predict.png)

*The real image of a held-out view, then the same view predicted from the nearest fit views through the visual hull and through the photogrammetry base. A wrong surface blurs and doubles details: compare the halo's rays, the sun on the back of the head and the collar's pendants.*

## Camera

The views share a parallel camera with pitch 0 that turns about a vertical axis. View k sees the point (X, Y, Z), in pixels, at x = cx + X cos ψ − Z sin ψ and y = cy − Y, where ψ is its camera yaw. Opposite fit views mirror onto each other about cx = 236.0 px at IoU 0.921 over 9 pairs, with no vertical offset. Every score below uses this projection.

`compare_views` is not used for the scores. Its box camera fit gives this round bust 340 to 375 px per metre, depending on the view set, against 402 measured. That fit renders every candidate too small.

## Results on the held-out views

**Silhouette** is the IoU of each base's outline with the held-out outline. **Detail** predicts each held-out image from the fit views within 30° through the base's front surface. Its score is the median 7 × 7 NCC between prediction and image, plus the mean absolute grey-level error. A surface in the wrong place mixes pixels from different parts of the object.

| Base | Views used | Silhouette IoU | Detail NCC | Grey error |
|---|---:|---:|---:|---:|
| One image (y000): silhouette, thickness = width | 1 | 0.533 | – | – |
| One image (y000): silhouette and depth map | 1 | 0.642 | – | – |
| [Hand-made Guardian](../examples/guardian.json), placed by its silhouettes | original image | 0.657 | – | – |
| Depth maps only | 27 | 0.795 | 0.244 | 26.8 |
| Stereo, gaps filled with depth maps | 27 | 0.810 | 0.320 | 24.1 |
| Visual hull | 27 | **0.924** | 0.275 | 26.6 |
| Photogrammetry | 27 | 0.917 | 0.351 | 24.6 |
| Photogrammetry, smoothed (σ 1.5 px) | 27 | 0.886 | **0.480** | **23.2** |

![Held-out outlines: video in green, hand-made model in red, photogrammetry in cyan](artwork/guardian-photogrammetry-outlines.png)

- **Views beat drawing by eye.** The hand-made Guardian reaches 0.657 under the same rigid placement. Its halo is too large and faces another direction: in profile it shows a wide ellipse where the video shows the disc edge-on. Its collar also overhangs. The bases built from the views reach 0.89–0.92.
- **Photogrammetry places surfaces; the hull only bounds them.** Stereo matching along each row against the neighbouring fit views locates the visible surface. Voxels that three views see as empty in front of it are then carved from the hull. This raises detail agreement from 0.275 to 0.351 for a silhouette loss of 0.007. It is better in 7 of the 9 views; at 300° and 340° it is worse. Smoothing the result raises detail to 0.480 but erodes thin parts: silhouette 0.886.
- **Depth maps do not give geometry.** Depth Anything V2 Small was run on every fit view and affine-aligned to the stereo depth where that is confident:
  - median correlation 0.61 (0.33–0.68);
  - median error 19 px, about 13% of the object's depth;
  - 90th percentile error 56 px.

  Used for carving, the maps cut through the silhouettes (0.795). Filling stereo gaps with them is worse than stereo alone. In the front view, the map puts the base's rim nearest when the face is.
- **One image cannot recover the sides.** The front view alone, with its depth map, a round-object prior and a mirrored back, reaches 0.642. Profiles fall to 0.51–0.55. Without the map, a slab of the same width reaches 0.533.

![Front view: image, confident stereo depth and aligned AI depth map](artwork/guardian-photogrammetry-depth.png)

## How many views

[scripts/turntable_view_count.py](../scripts/turntable_view_count.py) rebuilds both bases from fewer fit views. It chooses them as evenly as the held-out angles allow, or takes them by name. It keeps the axis and yaw calibrated from the whole video and scores the same 9 held-out views ([numbers](evidence/guardian-view-count.json)).

| Views | Held-out IoU | Stereo's effect on detail NCC |
|---|---:|---|
| 1: front, with its depth map | 0.642 | – |
| 2: front and back | 0.565 | none |
| 2: front and profile | 0.782 | none |
| 3: front, three-quarter and profile | 0.860 | none |
| 3: every 120° | 0.867 | none |
| 4: every 90° | 0.823 | none |
| 6: every 60° | 0.907 | none |
| 8: every 45° | 0.930 | none (0.122 → 0.117) |
| 12: every 30° | 0.937 | worse (0.181 → 0.162) |
| 18: every 20° | 0.924 | better (0.212 → 0.226) |
| 27: all fit views | 0.924 | better (0.275 → 0.351) |

- **The outline saturates at about eight views.** More views can lower it slightly: each generated frame carves away its own inconsistencies.
- **Opposite views repeat each other.** With this parallel camera, a view and its opposite give mirrored outlines. Front and back together score below the front alone with a depth map. Four views at 90° give only two directions and score below three at 120°. Spread views over half a turn of directions.
- **Front and profile, the classic blueprint pair, give 0.782.** A three-quarter view raises this to 0.860.
- **Stereo needs neighbours within about 20°.** With sparser views it adds nothing. Relief between the silhouettes and the placement of details on unseen sides then remain unknown and must be labelled as design.

Detail scores in this table come from sources farther away when there are fewer views. They compare hull and stereo within a row, not between rows.

## Modelling on the base

The base is a starting point for parts, not an asset. The script measures a round part directly from the silhouettes, as an orthographic blueprint.
- For each row of the pedestal (446–490), the left and right extents in all 27 fit views give a diameter, which does not depend on centring.
- Their difference gives the centre by least squares. The pedestal is round within a median diameter spread of 8.0 px between views. It sits (−6.3, −4.0) px off the turntable axis, the same at every height.
- The radius runs from 111.0 to 124.8 px.

The result is an editable `lathe` part with 47 profile points. It matches the held-out views at IoU 0.982 within its rows (0.976–0.993). The photogrammetry base reaches 0.963 there.

![The photogrammetry base and the measured pedestal in VRE, from four directions](artwork/guardian-photogrammetry-base.png)

The base is still rough: carving leaves pits, and smoothing erodes the halo's rim and the ears. Later parts should be measured the same way:
- the collar as a profile;
- the halo with [`measure_face`](views.md#measure-a-round-face) and [blueprint](blueprint.md) traces;
- the face from the registered views.

Each part should then be checked on the held-out views.

## A measured halo

The halo is the hand-made Guardian's largest error. [scripts/turntable_halo.py](../scripts/turntable_halo.py) measures it from the fit views and replaces the base's rough halo with editable parts: two `lathe` rings, a `radial` set of rays and four ornaments with inlays. Each measurement has one source:

| Measurement | Source | Value |
|---|---|---|
| Outer edge | 3D circle fitted to the 27 silhouettes | radius 145.4 px (0.36 m), centre 25 px behind the axis |
| Plane and rim thickness | the base's outer-ring voxels where nothing hides them | yaw 4.96°, tilt −1.62°, rim 17.1 px |
| Ray count | periodogram of four unwrapped back views | 28 (amplitude 16.7; 29 scores 11.7) |
| Ring radii, as fractions of the radius | the unwrapped back views | inner ring 0.54–0.60, rays 0.60–0.79, outer ring 0.81–1.00 |
| Ornament tips | silhouettes of the near-front and near-back views | 1.14–1.16 of the radius, at 0°, 90°, 180° and 270° |
| Thickness of the inner ring and rays, ornament outline | designed | 0.6 of the rim; rhombi |

![The back view unwrapped around the measured circle, and the base with the measured halo in VRE](artwork/guardian-halo.png)

In the halo's image region of the held-out views ([numbers](evidence/guardian-halo.json)):

| Model | Silhouette IoU | Detail NCC |
|---|---:|---:|
| Hand-made Guardian | 0.559 | – |
| Photogrammetry base | 0.871 | **0.271** |
| Base with the measured halo | **0.898** | 0.239 |

The measured halo improves the outline and is a named, editable part. It predicts the held-out images slightly worse than the base. Its faces are flat, and stereo kept the relief of the rope, the cartouches and the rays pixel by pixel. Two earlier attempts failed on the fit views and are not used:
- A centre plane taken from the top of the rim alone put the halo 5 px too far back.
- Replacing only part of the base's halo slab left its rough rays in front of the measured ones.

## Replay

Python 3 with numpy, opencv-python-headless, scipy, scikit-image, trimesh and fast-simplification (BSD, Apache-2.0 and MIT licences) runs the [script](../scripts/turntable_photogrammetry.py). These are needed only for this study. Depth maps are optional; see [depth](depth.md).

```sh
cargo build --release --locked --bin vre
w=references/turntable/guardian/views.json
target/release/vre views "$w" views '{}' > out/workspace.json
python3 scripts/depth_anything.py --weights out/depth/q8.onnx --workspace "$w" --blueprint out/workspace.json --out out/maps1 y000 y010 y030 y040 y050 y070 y080 y090 y110 y120 y130 y150 y160 y170
python3 scripts/depth_anything.py --weights out/depth/q8.onnx --workspace "$w" --blueprint out/workspace.json --out out/maps2 y190 y200 y210 y230 y240 y250 y270 y280 y290 y310 y320 y330 y350
mkdir -p out/maps && cp out/maps1/* out/maps2/* out/maps/
target/release/vre export examples/guardian.json out/guardian.glb
python3 scripts/turntable_photogrammetry.py "$w" out/photogrammetry --depth out/maps --model out/guardian.glb
target/release/vre new out/base.vre guardian_base "Guardian photogrammetry base"
target/release/vre apply out/base.vre out/photogrammetry/base_edit.json
target/release/vre apply out/base.vre out/photogrammetry/pedestal_edit.json
python3 scripts/turntable_halo.py "$w" out/photogrammetry out/halo --model out/guardian.glb
target/release/vre apply out/base.vre out/halo/halo_edit.json
target/release/vre apply out/base.vre out/halo/base_without_halo_edit.json
```

The full run takes about 15 minutes on four CPU cores, and the halo about 10 more. `report.json` holds every number above, view by view; the [committed copy](evidence/guardian-photogrammetry.json) is the run behind this page. The base keeps the Guardian example's height, 1.225 m, because the video has no metric scale.

## Limits

- The views are generated. Their agreement shows a consistent object, not a real one.
- The camera has no perspective or pitch. The mirror test and the 1 px fit errors bound this only on silhouettes.
- Stereo fails on dark, plain stone, and its 7 × 7 window mixes object and backdrop at edges. Edges are therefore not carved, which leaves thin overhangs uncorrected.
- The free-space carving thresholds were chosen on the fit views. The smoothed variant was tried once on the held-out views and is reported as such.
- The hand-made model's placement is a rigid fit to silhouettes from a VRE export. Its score measures shape, not materials.
