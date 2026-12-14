# Five generated reference sheets

[Original art and provenance](../../docs/reference-targets.md) · [Test on the relic](#test-on-the-relic) · [Export the 15 individual views](#export-the-individual-pngs-with-vre)

Each sheet was generated from the corresponding original image with OpenAI image generation. Read each row from left to right as front, right-facing profile and overhead. All five sheets measure 2172 × 724 pixels. Each JSON file is a VRE workspace with three non-overlapping windows and hashes for the sheet and its source.

| Subject | Three views | Workspace | What to check against the original |
|---|---|---|---|
| [Celestial Relic](../relic.png) | [Sheet](relic.png) | [relic.json](relic.json) | Gem projection, wire depth and suspension loop. |
| [Ancient Automaton](../automaton.png) | [Sheet](automaton.png) | [automaton.json](automaton.json) | Base diameter, tail length and feather order. |
| [Observatory Gate](../gate.png) | [Sheet](gate.png) | [gate.json](gate.json) | Depth of stairs, lamp count and tower spacing. |
| [Stone Guardian](../guardian.png) | [Sheet](guardian.png) | [guardian.json](guardian.json) | Muzzle length, collar tiers and support for the halo. |
| [Abandoned Sanctuary](../sanctuary.png) | [Sheet](sanctuary.png) | [sanctuary.json](sanctuary.json) | Roof footprint, tree position, falls and bell clearance. |

These are inferred construction aids. A single original cannot establish the hidden geometry. Scale, overlap and small details can change between panels. The suggested cameras have yaw/pitch 0°/0°, −90°/0° and 0°/90° in VRE, with the front pointing down the image in the last view. They are uncalibrated. All views have the construction role `fit`. Only the relic's outlines are approved, at [revision 1](#test-on-the-relic). No view has correspondences or independent evaluation views. Keep original comparisons separate. The original source images and their landmark records remain unchanged.

## How consistent the three views are

`fit_cameras` fits one parallel camera per view, with default masks, to the bounding box the three views share. Each side of that box appears in two views, so the fit shows whether the views describe one object:

| Subject | RMS, one scale per sheet | RMS, one scale per view | Inconsistent views, per view |
|---|---:|---:|---|
| Sanctuary | 9.5 px | 3.3 px | none |
| Relic | 33.6 px | 4.4 px | profile |
| Gate | 31.7 px | 25.5 px | profile, top |
| Automaton | 61.8 px | 29.8 px | all three |
| Guardian | 56.6 px | 35.7 px | all three |

Only the sanctuary's views agree at one scale. The relic's agree once each panel has its own scale. For the gate, the automaton and the guardian, the profile and the overhead view disagree on the object's depth by tens of pixels: the generator invented different hidden proportions in each view. Use these sheets for rough proportions only where they agree, and never as evidence of fidelity.

## Test on the relic

The relic's three outlines were approved at revision 1 with the `view_mask` defaults: one part each, no holes, and 419, 256 and 240 points. With one scale per view, `fit_cameras` leaves 4.4 px RMS. The profile is inconsistent by 7.6 px in depth, and the overhead view is drawn 23% larger than the other two (832 against 677 px per unit). The views give a relative box of 0.698 × 1 × 0.255. The [existing model](../../examples/relic.json) measures 0.701 × 1 × 0.213: the same width, and the views make it 19% deeper.

**The existing model against the views.** `compare_views` with one scale per view and `match_features`:

| View | IoU | Outline RMS | Edge recall, precision | Reference features paired |
|---|---:|---:|---:|---:|
| Front | 0.853 | 7.1 px | 0.39, 0.49 | 19% |
| Profile | 0.676 | 14.0 px | 0.34, 0.49 | 32% |
| Overhead | 0.769 | 13.8 px | 0.29, 0.50 | 27% |

The longest outline runs are on the drop, which the views draw larger (front −9.5 px over 156 px, profile −28 px over 276 px), on the back plate and the star in profile (−9 px each), and along the arms seen from above (−16 px over 608 px). No part shift is confirmed by two views, so there is no proposal.

**The original decides.** Only the original is observed evidence. `vre register` aligns the model to it with its landmarks: yaw −23.65°, pitch −14.23°, fit RMS 27.9 px over 1254 px. Each candidate was rendered at that camera with its openings filled. Its outline was compared with the original's, from `view_mask` with `step` 4, after the best uniform scale and shift. A scratch script did this last step: VRE cannot yet compare a construction candidate with an oblique original under a fixed pose.

- **Centre stone.** The original shows a teal stone about 15.5 mm in radius (131 × 140 px). The front view gives about 17 mm (an oval of 40.3 px) set in a 20.6 mm ring. The model has `jewel` 0.021 m, of which 19.6 mm is visible. The views and the original agree: the stone is about a quarter too large. With `jewel` 0.0165 m the stone's oval pairs with the front view's at a radius ratio of 1.026; it had no pair before. The setting then shows a pale seat and a gap, so the bezel must change with it. The change is not applied.
- **Depth.** On the disc alone, rows 200 to 860, the IoU is 0.940, 0.941, 0.940 and 0.942 with the model's depth scaled by 0.85, 1, 1.19 and 1.35. The original cannot settle the depth, so the views' extra 19% stays an inferred hypothesis. On the drop, rows 860 to 1254, the IoU rises from 0.41 to 0.58 between 0.85 and 1.7: a deeper relic carries the drop forward and to the right, where the original shows it. The drop's place and size remain open, as does the loop's (IoU 0.66 on rows 0 to 200).

**Starting from nothing.** `visual_hull` at resolution 128, with the height set to the model's 0.288 m, takes 0.06 s. It keeps 81,750 cells and returns 3,150 triangles: an envelope of 0.196 × 0.288 × 0.070 m. It matches its own views at IoU 0.979, 0.960 and 0.961, with an outline RMS of 1.4 to 2.5 px. Against the original, with the same camera and registration, it scores 0.849 over the whole outline (the model 0.876) and 0.934 on the disc (the model 0.941). It is one closed volume with 2.25 mm steps, without openings, parts or materials.

What this shows:

- To correct a model, measure with the views and decide with the original. Where the original shows a part, as with the stone, the views give a precise measurement that the original can confirm. Where it does not, as with the depth, a correction stays inferred and must be recorded so.
- To start from nothing, the envelope gives the proportions in a fraction of a second. The parts, openings and details still have to be built on it, and the hand-built model still matches the original better.
- VRE still lacks a construction-time comparison with the oblique original under its registered pose. `compare_views` takes only fit views whose cameras it fits to a bounding box, and `evaluate_views` needs frozen hashes and holdout views.

To reproduce the VRE steps from the repository root after a release build:

```sh
mkdir -p out
v=target/release/vre
w=references/generated/relic.json
"$v" views "$w" fit_cameras '{"scale":"view"}'
"$v" call examples/relic.json compare_views '{"detail":"parts","scale":"view","match_features":true}' out/relic-views.png --views "$w"
"$v" register examples/relic.json references/relic.png references/relic.json out/relic-register.png
"$v" views "$w" visual_hull '{"detail":"full","resolution":128,"unit_m":0.288,"part":"hull"}' > out/relic-hull.json
"$v" open examples/relic.json out/relic-jewel.vre
"$v" set out/relic-jewel.vre jewel 0.0165
"$v" call out/relic-jewel.vre compare_views '{"detail":"full","scale":"view","match_features":true,"views":["front","profile"]}' --views "$w"
```

## Export the individual PNGs with VRE

From the repository root, after `cargo build --release --locked --bin vre`, run the following in a shell. The workspace records the source rectangle for every crop. Use the specified windows because a cut into equal thirds clips the arch.

```sh
mkdir -p out/views
for subject in relic automaton gate guardian sanctuary; do
  workspace="references/generated/$subject.json"
  target/release/vre views "$workspace" views
  for view in front profile top; do
    target/release/vre views "$workspace" view_image \
      "{\"view\":\"$view\",\"max_px\":2048,\"landmarks\":false}" \
      "out/views/$subject-$view.png"
  done
done
```
