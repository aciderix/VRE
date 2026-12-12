# Geometry in a VCL project

Each named part can own a local shape and an ordered stack of modifiers. A part without a shape groups its descendants. Distances are in metres, Euler rotations in XYZ degrees, and the coordinate frame is right-handed with +Y up. The front camera looks down the negative Z axis.

To try the [Stone Guardian](../examples/guardian.json), use a fresh working copy. These commands start in the repository root.

```sh
cargo build --locked
mkdir -p out
target/debug/vre open examples/guardian.json out/guardian.vre
target/debug/vre render out/guardian.vre out/front.png
echo '{"yaw":34,"pitch":8,"mode":"clay"}' > out/clay.json
target/debug/vre render out/guardian.vre out/three-quarter.png out/clay.json
target/debug/vre set out/guardian.vre tuft 0.119
target/debug/vre render out/guardian.vre out/tall-ears.png
target/debug/vre undo out/guardian.vre
target/debug/vre inspect out/guardian.vre
```

The `tuft` control changes both ear tips. Look for readable negative space between the ears and the lunar disk. Inspect the cheek stripes and eye sockets in gray clay to check where the inlays meet the face. The `halo` control links the bronze disk's outer radius to its inset ring and pointed rays. `eye_height` changes the eye stones independently of their settings. After changing proportions, check the alignment of the separate pieces.

## Shape reference

Use the `kind` discriminator in each shape. Run `vre schema` for JSON types. Floating-point dimensions can reference a parameter with `"$key"` or a linear expression such as `{"param":"tuft","scale":1,"offset":0.37}`. Keep integer tessellation counts as integers.

| Kind | Inputs | How it builds |
|---|---|---|
| `surface` | `positions` of XYZ triples, `indices` of zero-based vertex triples | Explicit indexed triangles, counterclockwise from the outward side. Open edges are allowed. |
| `extrude` | XY `profile`, positive `depth` | Caps a simple polygon and extends it along +Z from 0 to depth. |
| `lathe` | `profile` of [radius, z], `segments` from 3 to 1024 | Revolves the profile around Z. Radii must be nonnegative. For poles, put exactly one complete edge on the axis. |
| `sweep` | XYZ `path`, positive `radius`, optional `end_radius`, `segments`, `subdivisions`, `closed` | Round tube with 3–128 sides (default 8) and 1–64 subdivisions per span (default 1). Higher subdivisions use Catmull–Rom interpolation. Open paths taper by arc length and have caps. Closed paths have constant radius. |
| `gem` | Positive `radius` and `depth`, optional `sides` from 3 to 128 (default 8) | Faceted stone with its girdle at the origin and table facing +Z. |
| `rosette` | `petals` from 2 to 64, `radius`, `amplitude`, `wire_radius`, optional `lift` | Closed periodic wire with sinusoidal Z motion. Radius must exceed the absolute amplitude plus wire radius. |
| `radial` | Nested `motif` shape, `count` from 1 to 128, optional XYZ `offset` and `phase_degrees` | Translates the motif before rotating each copy about Z. Up to two nested repeaters. Copies retain separate shells. |
| `volume` | `resolution` from 8 to 64, ordered `strokes` | Tessellates an implicit field sculpted by 1–32 additive or subtractive ellipsoids. |

Profiles require 3–256 vertices and implicit closure. Omit the repeated starting point and remove adjacent collinear edges. Paths take up to 2048 points, at least two for open paths and three for closed loops.

## Sculpt a volume

The following shape carves a hollow into the face of a tilted mass.

```json
{
  "kind": "volume",
  "resolution": 32,
  "strokes": [
    {"center":[0,0,0], "radii":[0.18,0.12,0.10], "rotation":[0,0,12]},
    {"center":[0,0,0.10], "radii":[0.08,0.04,0.04], "blend":0.01, "subtract":true}
  ]
}
```

Start with an additive stroke. Every stroke needs a local center and three positive radii. Rotation defaults to zero. A nonnegative blend width softens the transition against the previous field. It defaults to zero. The order matters as later additions can fill earlier cuts.

The project retains the original brushes. Each build samples the field on a uniform grid and extracts a triangle mesh using marching tetrahedra with shared edge crossings. Resolution specifies the number of cells along the longest padded bound. Features narrower than a grid cell can vanish or merge. Rebuild at higher resolution and compare several views. Keep thin ornaments as separate sweeps where precise sections matter.

The generated mesh then passes through each local modifier in order. `subdivide` adds edge midpoints. `protect` masks a sphere of vertices for subsequent edits, and `sculpt` offsets vertices along a specified direction with smooth falloff. `taper` changes the cross-section along one axis. `guide` interpolates offsets from an ordered list of guide points. These layers stay editable in the source.

## Validation

A shape has a 150,000-triangle budget including its repeats. Scene limits are 256 parts and 500,000 vertices and triangles each. VRE rejects invalid indices, collapsed triangles, invalid profiles and empty volumes. A successful build alone cannot establish that all shells meet, self-intersections are absent or a mesh is ready to print. Use [delivery diagnostics](delivery.md) and inspect separate views before handing off an asset.

Run `cargo test --locked -p vre-core geometry` to check cap orientation, shared edges, volume cuts, sweep taper, repeat budgets and invalid geometry.
