# Five editable reference projects

The [evaluation protocol](quality-and-evaluation.md) separates geometric checks from artistic review. These examples exercise repeatable edits, fixed views and interchange. Use fresh output paths for each run. Keep the VCL JSON or native project for further edits. A GLB preserves the evaluated meshes and loses the authoring controls.

See the [external art targets](reference-targets.md#five-art-targets) for the visual brief and next modeling test for each study. Every image on this page is a VRE render.

![Five rendered assemblies](gallery.png)

| VCL source | Studio portrait | Nodes | Triangles | Check at a second angle |
|---|---|---:|---:|---|
| [Celestial Relic](../examples/relic.json) | [Pendant](artwork/relic.png) | 97 | 64,496 | [Wire crossings and bezel clearance](relic.md) |
| [Observatory Gate](../examples/gate.json) | [Arch](artwork/gate.png) | 787 | 187,780 | [A projected border on folded fabric](inlay.md) |
| [Stone Guardian](../examples/guardian.json) | [Caracal](artwork/guardian.png) | 301 | 194,316 | [Ear tips, halo and sculpted skull](geometry.md) |
| [Ancient Automaton](../examples/automaton.json) | [Owl](artwork/automaton.png) | 469 | 289,004 | Feather overlap and shoulder pivots |
| [Abandoned Sanctuary](../examples/sanctuary.json) | [Shrine](artwork/sanctuary.png) | 990 | 375,372 | [Water level and exposed stone](aging.md) |

![Clay studies of the five assemblies from 68 degrees](artwork/profiles.png)

Run `cargo run --release --locked --example gallery` to regenerate the portraits and both strips from the VCL documents and their matching `.camera.json` files. [Authoring scripts](../scripts/author/README.md) record how each example was assembled. Their proportions, hidden surfaces and decoration were designed for the exercise. The pictures are rendered directly by VRE.

The [editability baseline](editability.md#baseline-of-the-examples) measures how much of each source its controls can change. Run `cargo test --release --locked --test artwork -- --ignored` for the full-resolution checks. Each scene must fit the supplied camera, preserve its parts through [GLB delivery](delivery.md) and produce an identical re-export. The test checks edge orientation, manifold edges and the two-sided flag on open meshes. The shrine uses open sheets for leaves, flowers and roof corners. Inspect joints and intersections separately before fabrication.

## Additional planned benchmark

The [Mechanical Cube](native-multiview.md) tests reconstruction of one object across eight views. Its source is a reference sheet. The gallery above remains the baseline for the five existing VRE models.

## Observatory Gate — High Noon

See the [VCL 4 revision and matched-camera measurements](gate-v2.md). The original study below remains available for comparison.

[Open the source](../examples/gate.json). Fifteen voussoirs span two ribbed limestone piers. The dial combines twelve rays, a swept meridian and a plumb line. Check that the open space beneath it stays readable in silhouette.

- Rotate the meridian and both pivots together with `azimuth` in degrees. The dial, stones and plumb line should remain fixed.
- Change `pendulum` from 0.49 to 0.65 metres. The bob should follow the end of the line.
- Scale the roof height with `spire` or change the arch molding radius in metres with `trim`. Each spire and finial shares a dependency on the height multiplier.

## Ancient Automaton — The Night Clerk

[Open the source](../examples/automaton.json). The owl has two clockwork shoulders, layered flight feathers, concentric glass eyes and a brass-ringed chest. Its shoulders and dial use repeated recipes. Look for an expressive change in the negative space between wing and torso.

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
