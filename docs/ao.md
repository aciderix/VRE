# Baking ambient occlusion on large scenes

Use `vre bake PROJECT OUTPUT.png SIZE DISTANCE_M` to capture shadows from nearby geometry in the [exported UV atlas](delivery.md#ambient-accessibility). The command reads the current revision, leaves the project and its history unchanged and replaces only the output PNG on success. A successful response includes the path and byte count. Regenerate the map and GLB together after geometry edits. Discard the PNG to remove the derived artifact.

## Choose a resolution

Read the scene-wide triangle count with `vre inspect PROJECT`. Each triangle occupies one square atlas tile with at least two pixels along each side. The suggested size is the smallest supported power of two that fits all the tiles.

| Triangles in the scene | Minimum size in pixels |
| --- | ---: |
| 1 through 16,384 | 256 |
| 16,385 through 65,536 | 512 |
| 65,537 through 262,144 | 1,024 |
| 262,145 through 500,000 | 2,048 |

The maximum size is 4,096 pixels. Increasing the size adds padding while keeping the same 16 deterministic cosine-weighted rays per triangle. All triangles act as two-sided blockers, including translucent materials. Each chart receives a constant estimate at the triangle centroid.

## Reproduce the five project bakes

The final argument is a positive, finite distance in metres. Choose this to match the size of the detail that should cast contact shadows. In the pendant example, the ray cutoff is two centimetres. The arch uses thirty centimetres.

```sh
cargo build --release --locked --bin vre
mkdir -p out/ao
target/release/vre bake examples/relic.json out/ao/relic.png 512 0.02
target/release/vre bake examples/gate.json out/ao/gate.png 1024 0.30
target/release/vre bake examples/guardian.json out/ao/guardian.png 1024 0.06
target/release/vre bake examples/automaton.json out/ao/automaton.png 2048 0.05
target/release/vre bake examples/sanctuary.json out/ao/sanctuary.png 2048 0.40
```

Look at the exported mesh using the PNG's red channel as linear occlusion on `TEXCOORD_0`, with nearest sampling. White means fully exposed. The CLI writes a separate texture. Material bindings remain unchanged.

## Work limits

The CPU implementation groups nearby triangles with a bounding volume hierarchy. It uses up to four workers. Each spatial batch of up to 512 triangles has a budget of 256 bounding-box or candidate-triangle tests per ray on average, with a minimum allocation for 64 triangles. The worker count leaves the tile order, sampling and budget boundaries unchanged. Exceeding the traversal budget aborts the bake. Check for duplicate shells and heavily overlapping geometry, or shorten the ray distance. If the atlas is too small, the diagnostic gives the minimum usable size.
