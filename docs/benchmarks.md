# Two editable reference projects

The [evaluation protocol](quality-and-evaluation.md) separates geometric checks from artistic review. These examples exercise repeatable edits, fixed views and interchange. Use fresh output paths for each run. Keep the VCL JSON or native project for further edits. A GLB preserves the evaluated meshes and loses the authoring controls.

## Observatory Gate — High Noon

[Open the source](../examples/gate.json). Fifteen voussoirs span two ribbed limestone piers. The dial combines twelve rays, a swept meridian and a plumb line. Check that the open space beneath it stays readable in silhouette.

- Rotate the meridian and both pivots together with `azimuth` in degrees. The dial, stones and plumb line should remain fixed.
- Change `pendulum` from 0.49 to 0.65 metres. The bob should follow the end of the line.
- Scale the roof height with `spire` or change the arch molding radius in metres with `trim`. Each spire and finial shares a dependency on the height multiplier.

## Ancient Automaton — The Night Clerk

[Open the source](../examples/automaton.json). The owl has two clockwork shoulders, layered flight feathers, porcelain eyes and a brass-ringed chest. Its shoulders and dial use repeated recipes. Look for an expressive change in the negative space between wing and torso.

- Set `spread` to 32 degrees. Both wings should rotate outward in opposite directions and retain their inlays and feather pins.
- Set `minute` to 104 degrees to turn the gears and swing the pendulum. The teeth illustrate the motion. There is no contact or gear simulation.
- Change `tilt` in degrees and `gaze` in metres to move the head and pupils independently. The `iris` radius feeds both eye recipes.

## Compare revisions

Run from the checkout root. The camera spans below are in metres. They keep the framing constant when parts move.

```sh
cargo build --locked
mkdir -p out
printf '%s\n' '{"yaw":28,"pitch":8,"target":[0,4.26,0],"span":11,"mode":"clay"}' > out/gate-view.json
printf '%s\n' '{"target":[0,0.68,0],"span":1.85,"mode":"silhouette"}' > out/owl-view.json

target/debug/vre open examples/gate.json out/gate.vre
target/debug/vre render out/gate.vre out/gate-before.png out/gate-view.json
target/debug/vre set out/gate.vre azimuth -42
target/debug/vre render out/gate.vre out/gate-after.png out/gate-view.json

target/debug/vre open examples/automaton.json out/owl.vre
target/debug/vre render out/owl.vre out/owl-before.png out/owl-view.json
target/debug/vre set out/owl.vre spread 32
target/debug/vre render out/owl.vre out/owl-after.png out/owl-view.json
target/debug/vre undo out/owl.vre
target/debug/vre render out/owl.vre out/owl-undo.png out/owl-view.json
cmp out/owl-before.png out/owl-undo.png
```

At the original settings the gate has 127 nodes and 23,936 triangles. The owl has 125 nodes and 20,244 triangles. Both consist of multiple separate shells. Closed boundaries on each mesh leave intersections between assembled parts possible.
