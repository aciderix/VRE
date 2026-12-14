# Five generated reference sheets

[Original art and provenance](../../docs/reference-targets.md) · [Export the 15 individual views](#export-the-individual-pngs-with-vre)

Each sheet was generated from the corresponding original image with OpenAI image generation. Read each row from left to right as front, right-facing profile and overhead. All five sheets measure 2172 × 724 pixels. Each JSON file is a VRE workspace with three non-overlapping windows and hashes for the sheet and its source.

| Subject | Three views | Workspace | What to check against the original |
|---|---|---|---|
| [Celestial Relic](../relic.png) | [Sheet](relic.png) | [relic.json](relic.json) | Gem projection, wire depth and suspension loop. |
| [Ancient Automaton](../automaton.png) | [Sheet](automaton.png) | [automaton.json](automaton.json) | Base diameter, tail length and feather order. |
| [Observatory Gate](../gate.png) | [Sheet](gate.png) | [gate.json](gate.json) | Depth of stairs, lamp count and tower spacing. |
| [Stone Guardian](../guardian.png) | [Sheet](guardian.png) | [guardian.json](guardian.json) | Muzzle length, collar tiers and support for the halo. |
| [Abandoned Sanctuary](../sanctuary.png) | [Sheet](sanctuary.png) | [sanctuary.json](sanctuary.json) | Roof footprint, tree position, falls and bell clearance. |

These are inferred construction aids. A single original cannot establish the hidden geometry. Scale, overlap and small details can change between panels. The suggested cameras have yaw/pitch 0°/0°, −90°/0° and 0°/90° in VRE, with the front pointing down the image in the last view. They are uncalibrated. All views have the construction role `fit`, with no approved masks, correspondences or independent evaluation views. Keep original comparisons separate. The original source images and their landmark records remain unchanged.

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
