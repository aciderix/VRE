# Draw editable relief and filigree

[Keeper's Quill](../examples/plume.json) uses one closed outline for each enamel field and separate tapered wires for the ribs. It is an original study for the owl's ornament. Inspect the [portrait](artwork/plume.png) and the [oblique clay view](artwork/plume-side.png) to distinguish the built layers from their highlights.

| Material view | Clay study |
|---|---|
| ![Gold and teal feather](artwork/plume.png) | ![Thickness and layer spacing](artwork/plume-side.png) |

## Path inputs

VCL accepts one SVG **path data string** in the `d` field. Supply the geometry only. Full SVG files, XML, transforms, styles, external resources, holes and multiple subpaths are outside this interface. Split a design into named parts. Give overlapping elements enough separation to read as intentional layers.

Start with `M` or `m`. Available commands are move, line, horizontal, vertical, cubic, smooth cubic, quadratic, smooth quadratic, elliptical arc and close (`M L H V C S Q T A Z`). Lowercase uses relative coordinates. An arc uses `rx ry rotation large-arc-flag sweep-flag x y`, with rotation in degrees and flags 0 or 1. Close a loop with `Z`. The usual drawing frame has positive Y down. VRE reflects Y, keeps X and the origin, then builds in the local XY plane. Use ordinary VCL transforms to orient the part in space.

- `scale` is the positive number of metres per drawing unit. Use 0.001 for a millimetre drawing. `tolerance` is the positive chord error in metres before floating-point conversion. Smaller values increase samples only on curved spans.
- `vector_relief` requires one simple closed outline. `depth` is the positive extrusion along +Z in metres. Optional `bevel` defaults to zero. A positive bevel uses a convex outline and must fit the edges and half-depth.
- `vector_wire` sweeps a round section along an open or closed path. `radius` and optional `end_radius` are positive metres. Leave off `end_radius` on a closed loop. `segments` is the integer number of sides, from 3 to 128, default 8. Reducing the [level of detail](quickstart.md) can reduce the radial sides while retaining the authored path tolerance.

The path is limited to 32,768 ASCII bytes. The sampling limits are 256 points for a profile and 2,048 for a wire, with one extra sample allowed to return to the start. Cubics have a recursion limit of 20. Geometry must remain inside the [VCL coordinate and scene budgets](geometry.md#validation). Invalid syntax, excessive tessellation and invalid solids reject the operation. Check tight wire bends and assembled intersections in a second view.

## Build a small motif

Each of these examples fits the `shape` field of a named node. An agent can put the plate and wire in one edit, with separate materials. Give the wire a local Z offset of 0.0015 m so it sits along the top of the relief.

```json
{
  "kind": "vector_relief",
  "d": "M0 0 C8 -2 23 -18 25 -40 Q6 -32 0 0 Z",
  "scale": 0.001, "tolerance": 0.00006, "depth": 0.0015
}
```

```json
{
  "kind": "vector_wire",
  "d": "M0 0 C8 -2 23 -18 25 -40",
  "scale": 0.001, "tolerance": 0.00006,
  "radius": 0.0007, "end_radius": 0.00014, "segments": 12
}
```

Use `vre schema` or the MCP `vre://schema` resource to inspect the shapes. The path remains editable in the VCL source. A preview returns a diff and leaves the project untouched. Applying a `put` replaces the named node, so retain its ID, transforms, material and existing modifiers. Use undo to restore it. A static GLB retains the mesh and stable part identity. Keep the native source to revise a curve.

### Edit the complete study

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
"$v" open examples/plume.json "$d/plume.vre"
"$v" set "$d/plume.vre" vein 0.00065
"$v" render "$d/plume.vre" "$d/thicker.png" examples/plume.camera.json
"$v" undo "$d/plume.vre"
"$v" render "$d/plume.vre" "$d/profile.png" examples/plume.side.json
```

The `vein` and `ridge` parameters tune rib and shaft radii. `jewel` changes the central opal radius. The [refinement exercise](refinement.md) uses all three kinds of evidence available here, including a contact measurement and a protected region.
