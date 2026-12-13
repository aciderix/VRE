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

The `tuft` control changes both ear tips. Look for clear separation between the ears and the open lunar crown. Inspect the cheek ornaments and eye sockets in gray clay to check where the inlays meet the face. The `halo` control links the crown's radius to its inset rings and pointed rays. `eye_height` changes the eye stones independently of their settings. After changing proportions, check the alignment of the separate pieces.

## Shape reference

Use the `kind` discriminator in each shape. Run `vre schema` for JSON types. Floating-point dimensions can reference a parameter with `"$key"` or a linear expression such as `{"param":"tuft","scale":1,"offset":0.37}`. Keep integer tessellation counts as integers.

| Kind | Inputs | How it builds |
|---|---|---|
| `surface` | `positions` of XYZ triples, `indices` of zero-based vertex triples | Explicit indexed triangles, counterclockwise from the outward side. Open edges are allowed. |
| [`vector_relief`](vector.md) | Single closed SVG path `d`, `scale`, `tolerance`, `depth`, optional `bevel` | Adaptive curve subdivision, then a capped extrusion or convex bevel. |
| [`vector_wire`](vector.md) | Single SVG path `d`, `scale`, `tolerance`, `radius`, optional `end_radius` and `segments` | Round filigree with optional taper along open contours. |
| `bezier_patch` | `control_points` of 16 XYZ triples, integers `u_segments` and `v_segments` from 2 to 128 | Open bicubic Bézier surface with U running across each row. Two triangles per cell. |
| `bevel` | Convex XY `profile`, positive `depth` and `width` | Extrudes along +Z from 0 to depth, chamfering both caps at 45°. Width is at most half the depth. |
| `profile_sweep` | XY `profile`, XYZ `path`, direction `up`, optional `subdivisions` and `closed` | Carries an oriented polygon along a path. Caps open paths. Subdivisions per span range from 1 (default) to 64. |
| `extrude` | XY `profile`, positive `depth` | Caps a simple polygon and extends it along +Z from 0 to depth. |
| `lathe` | `profile` of [radius, z], `segments` from 3 to 1024 | Revolves the profile around Z. Radii must be nonnegative. For poles, put exactly one complete edge on the axis. |
| `sweep` | XYZ `path`, positive `radius`, optional `end_radius`, `segments`, `subdivisions`, `closed` | Round tube with 3–128 sides (default 8) and 1–64 subdivisions per span (default 1). Higher subdivisions use Catmull–Rom interpolation. Open paths taper by arc length and have caps. Closed paths have constant radius. |
| `gem` | Positive `radius` and `depth`, optional `sides` from 3 to 128 (default 8) | Faceted stone with its girdle at the origin and table facing +Z. |
| `rosette` | `petals` from 2 to 64, `radius`, `amplitude`, `wire_radius`, optional `lift` | Closed periodic wire with sinusoidal Z motion. Radius must exceed the absolute amplitude plus wire radius. |
| `path_array` | Nested `motif`, integer `count` from 1 to 128, XYZ `path`, direction `up`, optional `subdivisions` and `closed` | Places rigid copies at the centres of equal-length intervals on the sampled path. |
| `radial` | Nested `motif` shape, `count` from 1 to 128, optional XYZ `offset` and `phase_degrees` | Translates the motif before rotating each copy about Z. Up to two nested repeaters. Copies retain separate shells. |
| `volume` | `resolution` from 8 to 64, ordered `strokes` | Tessellates an implicit field sculpted by 1–32 additive or subtractive ellipsoids. |

Profiles require 3–256 vertices and implicit closure. Omit the repeated starting point and remove adjacent collinear edges. Paths take up to 2048 points, at least two for open paths and three for closed loops. Every span needs distinct endpoints, including the closing span. Use local coordinates and positive lengths within 10,000 m of zero.

## Design a curved panel with trim

Each example below fits in a part's `shape` field. Give the panel, trim and end plate separate part IDs to adjust their placement and materials independently.

### Bow the panel

Set out the 16 controls in four rows. Moving the four inner controls toward the camera raises the middle without moving the boundary. The surface passes through its corners and generally misses its interior controls. The front follows the cross product of the increasing U and V directions. Reverse each row to flip the front.

```json
{
  "kind": "bezier_patch", "u_segments": 16, "v_segments": 12,
  "control_points": [
    [-0.06,0,0],    [-0.02,0,0],       [0.02,0,0],       [0.06,0,0],
    [-0.06,0.03,0], [-0.02,0.03,0.02], [0.02,0.03,0.02], [0.06,0.03,0],
    [-0.06,0.06,0], [-0.02,0.06,0.02], [0.02,0.06,0.02], [0.06,0.06,0],
    [-0.06,0.09,0], [-0.02,0.09,0],    [0.02,0.09,0],    [0.06,0.09,0]
  ]
}
```

A patch has open edges and zero thickness. To match adjacent edges, share the four boundary controls and the segment count on that edge. Separate parts keep separate vertices. Check the seams again after reducing detail with `vre lod`.

### Run a ridged band along the top

The first tangent points along +X. An `up` of +Z makes the ridge face the camera. The profile origin follows the path, so its placement controls the band's depth relative to the panel.

```json
{
  "kind":"profile_sweep", "up":[0,0,1],
  "path":[[-0.06,0.09,0],[0.06,0.09,0]],
  "profile":[[-0.004,-0.001],[0.004,-0.001],[0.004,0.002],[0,0.004],[-0.004,0.002]]
}
```

Use a finite nonzero `up` direction away from the first tangent. On open paths the first tangent points from the first control to the second. On loops it bisects the unit incoming and outgoing directions. This keeps the initial section fixed when `vre lod` changes the subdivisions. Its projection perpendicular to that tangent gives local +Y. Local +X follows `up × tangent`. Parallel transport orients subsequent sections. More than one subdivision uses Catmull–Rom interpolation. With `closed: true` the final span returns to the start, spreading any residual roll around the loop. The default is an open path. Omit repeated points, avoid reversals and check tight bends for overlapping sections. Concave profiles work for this shape.

### Catch the light on a diamond end plate

```json
{
  "kind":"bevel", "depth":0.006, "width":0.001,
  "profile":[[-0.008,0],[0,-0.012],[0.008,0],[0,0.012]]
}
```

Position the plate at `[0.06,0.09,0]`. The width is the inward distance from each outline edge and the height of the cut. When width equals half the depth the chamfers share a single middle ring. Reduce the width if an inset edge collapses or reverses. A concave outline requires another construction such as an unchamfered `extrude`.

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

## Repeat a finished motif

Insert this part into a VCL document to form a spiral of twelve beveled scales. Set the angle to zero for a straight row, or set the step to zero for a ring.

```json
{
  "id": "scales", "name": "Spiral scales",
  "shape": {
    "kind": "bevel", "depth": 0.006, "width": 0.001,
    "profile": [[0.04,0],[0.05,-0.008],[0.07,0],[0.05,0.008]]
  },
  "modifiers": [{
    "kind": "array", "count": 12, "axis": "z",
    "center": [0,0,0], "angle_degrees": 30, "step": [0,0,0.003]
  }]
}
```

`array` copies the whole local mesh at this point in the modifier stack. The integer `count` of 2–128 includes the unchanged source at index zero. Copy `i` rotates around `center` by `i × angle_degrees`, then moves by `i × step` in the local axes. The rotation axis is `x`, `y` or `z` (default). The angle defaults to zero. Both XYZ vectors default to zero in metres, with each component bounded by ±10,000 m. Each vector component and the angle accept parameter expressions. A zero step requires distinct rotation angles modulo 360°.

Every copy inherits the current protection mask. Apply a later sculpt layer near one copy to change just that region. All copies share the same part ID, material and parent transform. Use separate parts when the agent must pick, move or remove an individual element. Inspect for overlap when repeating a symmetric shape. Each copy contributes its full geometry to the triangle and vertex budgets.

### Follow an irregular curve

Use a `path_array` for repeated stones or links. This example distributes nine gold studs when assigned to a part with a gold material.

```json
{
  "kind": "path_array",
  "path": [[-0.8,0,0],[-0.5,0.42,0],[0,0.54,0],[0.8,0,0]],
  "up": [0,0,1], "count": 9, "subdivisions": 8,
  "motif": {"kind":"lathe","segments":4,"profile":[[0,-0.01],[0.04,0],[0,0.03]]}
}
```

Supply 2–2,048 local points in metres, or at least three for `closed: true`. The default path is open. Do not duplicate the first point at the end of a loop. The default `subdivisions` of 1 uses line segments. Values up to 64 sample a Catmull–Rom curve. Spacing is measured on these segments before the part transform. The first and last copies each leave half an interval at an open end.

Local X follows the interpolated tangent frame. Local Z initially follows the component of `up` perpendicular to the first tangent. Parallel transport limits roll on bends. A closed loop spreads the residual rotation around the path. Coincident controls, reversals without a tangent and an invalid initial up direction fail validation. A combined `radial` and `path_array` hierarchy has at most two repetition levels. Normal vertex and triangle limits apply to the expanded mesh.

Each array has its owning part's ID and material. Copies keep separate shells. No welding or collision resolution occurs. Use the usual preview and undo flow for an edit. See the [gate](../examples/gate-v2.json) parts `rivets` and `chain_links_0`.

## Preview and revise

Use a [revisioned edit](quickstart.md) with `put` to add or replace the entire named part, including its material, transforms and ordered modifiers. Children keep their parent ID. `vre preview PROJECT EDIT.json OUTPUT.png` builds a proposed scene and returns changed and removed IDs, a brief-change flag, triangle count and the image artifact. The stored document stays unchanged. `vre apply PROJECT EDIT.json` validates the same edit, advances the revision and retains the source controls. Restore the previous document with `vre undo PROJECT`. Invalid geometry cancels the edit and reports the affected part ID.

## Validation

A part can have up to 32 ordered modifiers, 150,000 triangles and 450,000 vertices including its repeats. Scene limits are 1,024 parts, 500,000 vertices and 500,000 triangles. Each use of a shape template contributes its compact JSON size to a 32 MiB expansion limit, even when multiple parts call the same recipe. VRE rejects invalid indices, collapsed triangles, invalid profiles and empty volumes. A successful build alone cannot establish that all shells meet, self-intersections are absent or a mesh is ready to print. Use [delivery diagnostics](delivery.md) and inspect separate views before handing off an asset.

Run `cargo test --locked -p vre-core` to check cap orientation, shared edges, volume cuts, sweep taper, array masks, repeat budgets and invalid geometry. Run `cargo test --locked --lib lod::` to check detail reduction and preservation of shape controls.
