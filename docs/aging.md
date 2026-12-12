# The Drowned Sun

This [Abandoned Sanctuary](../examples/sanctuary.json) scene uses a maple canopy, broken column, tilted lantern and submerged causeway to tell the story of a flood. The ring behind the bell should remain open to the sky. The front view checks that opening. The [three-quarter camera](../examples/sanctuary.camera.json) separates the pools, steps and offering plate.

Run from the repository root with a fresh output directory.

```sh
cargo build --release --locked
mkdir -p out
target/release/vre open examples/sanctuary.json out/shrine.vre
target/release/vre render out/shrine.vre out/before.png examples/sanctuary.camera.json
target/release/vre age out/shrine.vre examples/aging.json > out/patina.json
target/release/vre preview out/shrine.vre out/patina.json
target/release/vre apply out/shrine.vre out/patina.json
target/release/vre render out/shrine.vre out/after.png examples/sanctuary.camera.json
target/release/vre export out/shrine.vre out/shrine.glb
target/release/vre undo out/shrine.vre
```

Compare the two captures. The lower steps develop a much stronger green cast than the sheltered plinths. The maple, ornaments, water and bell retain their materials. The scene exposes four controls. `tide` sets the water height and raises the floating lilies together in metres. `sun_turn` rotates the ring in degrees and `bell_swing` tilts the bell around its hanging point. `wire` sets the radius of the chime cords in metres. These are geometric controls, independent of the historical high-water mark.

## Patina operation

The [settings file](../examples/aging.json) names 1–256 distinct mesh IDs in `parts`. All fields are required. The Rust API `vre::aging::propose` returns a sequence of material and part edits. The CLI wraps them in one transaction at the current revision. Preview and generation leave the document untouched. Apply changes only material assignments, retaining part IDs, transforms, geometry and source materials. Undo restores all assignments together.

| Input | Effect |
|---|---|
| `rain` | Fraction of exposed material to tint, 0 to 1 |
| `damp` | Strength of the damp layer, 0 to 1 |
| `waterline_m` | World Y in metres where the layer fades out |
| `rise_m` | Positive distance in metres from full strength to the waterline |
| `tint` | Three sRGB channels in the range 0 to 1 |

A 512 × 512 overhead pass measures the area exposed to vertical rain, divided by total mesh area. Even unselected objects shield surfaces beneath them. The damp contribution comes from the area-weighted heights of triangle centres. The combined layer shifts the material toward the tint, zero metallic response and roughness 0.9.

The result is a uniform tint per affected component. Subpixel ledges, vertical walls, coarse triangles and extreme changes of scale limit the precision. The pass models neither water flow nor physical erosion. Preview a fresh proposal after adjusting geometry. Additional applications accumulate patina and allocate new materials. Invalid settings, missing IDs, groups, an entirely unaffected selection or exceeding the 256-material limit return an error before any edit.
