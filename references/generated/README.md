# Five generated reference sheets

[Download all 15 individual PNG views](views.zip) · [Original art and provenance](../../docs/reference-targets.md)

Each sheet was generated from the corresponding original image with OpenAI image generation. Read each row from left to right as front, right-facing profile and overhead. All five sheets measure 2172 × 724 pixels. Each JSON file is a VRE workspace with three non-overlapping windows and hashes for the sheet and its source.

| Subject | Three views | Workspace | What to check against the original |
|---|---|---|---|
| [Celestial Relic](../relic.png) | [Sheet](relic.png) | [relic.json](relic.json) | Gem projection, wire depth and suspension loop. |
| [Ancient Automaton](../automaton.png) | [Sheet](automaton.png) | [automaton.json](automaton.json) | Base diameter, tail length and feather order. |
| [Observatory Gate](../gate.png) | [Sheet](gate.png) | [gate.json](gate.json) | Depth of stairs, lamp count and tower spacing. |
| [Stone Guardian](../guardian.png) | [Sheet](guardian.png) | [guardian.json](guardian.json) | Muzzle length, collar tiers and support for the halo. |
| [Abandoned Sanctuary](../sanctuary.png) | [Sheet](sanctuary.png) | [sanctuary.json](sanctuary.json) | Roof footprint, tree position, falls and bell clearance. |

These are inferred construction aids. A single original cannot establish the hidden geometry. Scale, overlap and small details can change between panels. The suggested cameras have yaw/pitch 0°/0°, −90°/0° and 0°/90° in VRE, with the front pointing down the image in the last view. They are uncalibrated. All views have the construction role `fit`, with no approved masks, correspondences or independent evaluation views. Keep original comparisons separate. The original source images and their landmark records remain unchanged.

## Export the individual PNGs with VRE

From the repository root, after `cargo build --release --locked --bin vre`, run the following in a shell. The archive uses the same filenames. The workspace records the source rectangle for every crop. Use the specified windows because a cut into equal thirds clips the arch.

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
