# Project a raised border onto a visible surface

An agent can sketch a gold border on a folded banner in a fixed camera and ask VRE to follow its depth. The result is a separate, capped 3D wire attached to the banner. This keeps the fabric, its back and the decorations behind it unchanged. The example uses the [Observatory Gate](../examples/gate.json).

| Original banner | Projected gold border |
|---|---|
| ![Blue folded banner with a sun emblem](inlay-before.png) | ![The same banner with a raised gold border and two scrolls](inlay-after.png) |

## Reproduce the edit

Run from the repository root. The [pixel path](../examples/inlay.json) uses the front camera on the whole gate. Both pictures above use the same [oblique detail camera](../examples/inlay.camera.json) to check that the trim follows the folds.

```sh
cargo build --release --locked
v=target/release/vre
d=$(mktemp -d)
"$v" open examples/gate.json "$d/gate.vre"
"$v" render "$d/gate.vre" "$d/before.png" examples/inlay.camera.json
"$v" inlay "$d/gate.vre" examples/inlay.json > "$d/edit.json"
"$v" preview "$d/gate.vre" "$d/edit.json"
"$v" apply "$d/gate.vre" "$d/edit.json"
"$v" render "$d/gate.vre" "$d/after.png" examples/inlay.camera.json
"$v" pick "$d/gate.vre" 221 425
"$v" undo "$d/gate.vre"
```

The preview lists only `west_sash_piping` as changed. The front-camera pick after applying the edit hits the new wire. Undo restores the original assembly. To remove the border after making unrelated edits, use a `remove` change on its ID, provided the border has no descendants.

## Request and result

The CLI command `vre inlay PROJECT SETTINGS.json`, the MCP tool `inlay` and the Rust function `vre::annotation::inlay(&project, &settings)` share the same operation. Find the settings schema under `inlay` in `vre schema` or `vre://schema`. All fields are required.

| Field | Meaning |
|---|---|
| `camera` | Orthographic or [perspective camera](perspective.md) used for sketching. Supply the camera from the render report to keep framing fixed. Sampling uses nearest triangle coverage regardless of shading. |
| `target` | ID of the visible supporting part. Only this part may lie under the centerline. |
| `id`, `name` | Unused child part ID and its display name. Standard [VCL naming limits](quickstart.md) apply. |
| `material` | Existing VCL material ID for the wire. |
| `pixels` | Open path through 2–128 distinct integer `[x,y]` pixel centers inside the frame. The upper left is `[0,0]`. |
| `radius_m` | Positive finite wire radius in world metres. The centerline lies on the support, embedding approximately half the wire on a locally flat surface. |
| `max_depth_step_m` | Positive finite limit in metres on the camera depth change between consecutive samples. Set it above the depth change across one pixel of the intended slope and below a gap to another surface. |

Success returns an unapplied `Edit` with the current `revision`, a label and one `put` change. Use `preview` to check affected IDs. MCP `render` accepts this edit as `preview` for another angle. Only `apply` writes to the project and rejects a stale revision. If the scene has changed, verify the input view and project the border again.

## Sampling and limits

VRE visits every pixel interior crossed by each straight segment. A corner crossing advances on both axes. It intersects the subpixel path with the plane of the triangle visible at the pixel center, retains the marked corners and reduces intermediate points to a chord error of at most one tenth of the wire radius at sampled positions. The operation rejects a missed or occluded pixel, a depth discontinuity or a grazing face whose absolute normal dot view direction is below 0.1. Use a closer or more direct view to resolve small features. A path is limited to 4,096 pixel visits including shared endpoints counted per segment and 2,048 retained path points. Existing geometry and project budgets also apply.

A rigid or uniformly scaled parent receives an editable 12-sided `sweep` in local coordinates. For a sheared or nonuniformly scaled parent, VRE builds the round wire in world space and converts it to a local `surface` to preserve the requested radius. Both follow subsequent parent transforms. Reproject after changing the support's shape. The projection tests the sampled centerline only. Check the sides of thick wires, corners and tight turns for collisions or self-intersections. Features smaller than a pixel and hidden surfaces require another view.
