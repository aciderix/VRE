# Observatory Gate — The hours of autumn

[Original target](../references/gate.png) · [First study](../examples/gate.json) · [Editable revision](../examples/gate-v2.json) · [Full resolution](artwork/gate-v2.png) · [Critique](../examples/gate-v2.review.json) · [Language decision](decisions/0012-vcl-repetition-and-symmetry.md)

![Left to right, the first study, the revision at identical framing, then an oblique clay view of the revision](artwork/gate-revision.png)

The first two panels use the same camera and light. The clay view shows the stepped landing, staggered lantern towers and depth of the dial. Rebuild both published images with `cargo run --release --locked --example gate_study`.

## What changed

The earlier gate left too little space between the piers. The wing lanterns were 79 and 107 pixels above their reference centres. The pendulum was too short. Keeping the original study intact, the revision reuses its carved components and rebuilds the supporting assembly in VCL. Open the JSON directly. No authoring script runs at build time. [Version 3](#how-it-is-built) of the language states the paired sides once and repeats the arch stones.

- `opening` sets the width between the square shafts. Their axes move in opposite directions. The ivy, capitals, braces and arch follow. `pier_height` and `arch_rise` set the vertical proportions. The dial compensates for the two arch scales so a circle stays round.
- `wing_light` moves the lower lanterns. `watch_offset` staggers the rear row eastwards and shifts the lower towers by a smaller amount. `apse` sets the rear setback. The extended landing supports the rear pair. The stagger is a design choice based on the single view.
- `flank` sets the dressed stones on each side of the keystone, from 4 to 9. The arch holds 2 `flank` + 1 stones, each widened to close the ring. The jewels, runes and crescents follow.
- `banner_length` shortens the embroidered cloth about the rod. The sunburst moves with it. The gilt hem lies on the cloth and the point. The [assembly check](assembly.md#correct-a-floating-part) found it 17.8 mm in front of them. `pendulum` changes the suspension while the dial stays fixed. `azimuth` turns the meridian and its bearings.
- A shared bevel recipe builds 32 walking stones. Six [path arrays](geometry.md#follow-an-irregular-curve) lay out the raised motifs and chain accents. The open front arc clears the dial backing. Its two ends are embedded in the bearings.

The [editability report](editability.md) finds 24 active controls, ten derived quantities and 802 of 852 mesh parts driven. The assembly contains 223,392 triangles. No part holds explicit triangles: they occupied 28.5% of the first study's compact source and 0.83% of the VCL 2 revision's. Identical shapes make up 1.06% of the mesh parts, down from 4.46%. Reused leaf meshes still account for many parts. The technical tests also exercise both endpoints of every control separately. Some combinations can fail a derived constraint or create interference.

## Assembly checks

[The VCL 4 source](../examples/gate-v2.json) keeps the VCL 3 geometry, materials and controls. It adds 24 resolved requirements across two hems, two braces, two meridian bearing connections, six foot-to-plate joints and two step seats. All pass at the default settings. A [preview experiment](assembly.md#example-the-gate) lifts the hem template away from its supports and finds all eight broken links. The 21 disconnected vine leaves still need stem attachments.

## How it is built

The revision declares 657 nodes. Mirroring and repetition expand them into 878 scene parts, 852 of them with a mesh.

| Element | Construction |
|---|---|
| Piers | `west` is declared once and mirrored to `east` with the side variable `s`, which is 1 on the west and −1 on the east. The mirror carries the plinth, shaft, capital, banner, lynx, brooch and the braces to the lower tower: 54 parts on each side. The lynx tail multiplies its X coordinates by `s`, so the east tail keeps its VCL 2 shape instead of reflecting the west one. |
| Lantern towers | `west_wing` and `west_high` are mirrored with the same side variable. A term `s * watch_offset` along X moves both twins east once reflected, which keeps the stagger of the rear pair. The lower pair and its braces move by 0.35 `watch_offset`. |
| Votive lights | `west_votive` is mirrored without a side variable. |
| Arch | `stone` repeats `stones` times from the eastern springer, `stone_0`, to the western one. Each instance carries its springer, casing, rosette and soffit, takes sandstone, marl, sandstone and limestone in turn, and is widened by `widen` to close the ring. `jewel` repeats `stones` − 3 times, with its bed, inlay and lens, and skips the three stones behind the dial. The runes and crescents are path arrays of `stones` copies. Four bands and eleven beads follow arc paths instead of 73 listed points each. |
| Raised motifs | The sunburst, anthemion, spear and ivy leaves use the [`relief` shape](geometry.md#shape-reference): an outline and a front and back point build the same faceted solid as the VCL 2 triangles. |
| Steps and ivy | A shared bevel recipe builds the 32 walking stones. Each of the 396 leaves calls the `ivy_leaf` recipe at its own place. |

`vre call examples/gate-v2.json affects '{"key":"flank"}'` lists the 125 parts that `flank` moves and the nine declarations whose instances it adds or removes.

Restating the VCL 2 source did not change the design. Each part was compared with its predecessor. The mirrored side stays within 1 mm. The arch stones moved by at most 12.6 mm and the jewels by at most 6.6 mm. Two kinds of ID changed:

- The arch stones and jewels are numbered from 0, as repetitions are. `stone_1` to `stone_15` became `stone_0` to `stone_14`, in the same order. The beds, inlays and lenses of the jewels were numbered 1 to 6 and 10 to 15 after their stones. They are now numbered 0 to 11 and grouped under `jewel_0` to `jewel_11`.
- The suffix of a paired detail inside a pier follows the reflection: `east_lynx_eye_-1` is the image of `west_lynx_eye_-1`. The VCL 2 source numbered both sides along +X, so the east pins, ears, eyes and plumes `-1` and `1` swapped.

A generated part cannot be edited on its own. Edit its declaration, which changes every copy, or declare a part under the generated one.

## Measurement protocol

I traced the outer silhouette and passage by hand in [comparison settings](../examples/gate-v2.compare.json), using 165 points in original image coordinates. The tracing approximates edges and ignores fine gaps around the vines and lamps. Both sources use the unmodified 1,254 × 1,254 target, bound by SHA-256. The [perspective camera](../examples/gate-v2.camera.json) uses −18° yaw, 3.2° pitch and a 31° vertical field of view. The positive pitch keeps the walking surfaces visible. The view and dimensions are estimates.

| Fixed-view measure | First study | Revision |
|---|---:|---:|
| Full silhouette intersection over union | 0.8007 | 0.8884 |
| Symmetric contour distance | 26.13 px | 13.40 px |
| Foreground pixels blocking the traced opening of 195,871 px | 43,009 | 16,075 |
| Uninterrupted width at row 681, target 362 px | 291 px | 345 px |
| Uninterrupted width at row 839, target 343 px | 262 px | 316 px |
| RMS error of pendant and two banner emblems | 40.98 px | 12.22 px |
| Colour error on common foreground | 0.2561 | 0.2345 |
| Gradient disagreement | 0.8564 | 0.8529 |
| Weighted loss over frame and five regions | 0.5213 | 0.4091 |

[Settling the fallen leaves](assembly.md#lower-floating-parts-onto-their-support) anchored 56 pieces without changing the rounded silhouette or weighted loss. All 152 bed leaves now have a path to ground within 2 mm.

The VCL 2 source measured 0.4086 loss and 0.8888 intersection over union. The millimetre shifts described [above](#how-it-is-built) account for the difference.

The pendant interrupts row 522, where the expected interval runs from the left capital to the pendant tip. Comparing that row alone would confuse a change in pendant length with a change in pier spacing. Inspect the other rows and the border part IDs.

All ten landmarks were available during design, including the three marked `check_only` for camera fitting. These measurements describe the design view. An independent photograph or target view is still missing. The silhouette improved much more than the lighting and small edge structure. No image measurement assigns an artistic grade.

## Repeat the width trial

Use the repository root, a release build and `jq`. Both examples share the subject ID `gate`.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
s=examples/gate-v2.compare.json
f=examples/gate-v2.json
"$v" editability "$f" '{"probe":true}'
for name in gate gate-v2; do
  "$v" compare "examples/$name.json" references/gate.png "$s" > "$d/$name.json"
  jq '[.baseline.full, .baseline_spaces.expected_holes.regions[0]]' "$d/$name.json"
done
jq '.tracking.max_span_increase_px=5 |
    .candidates=[{"opening":3.58},{"opening":3.64},{"opening":3.68},{"opening":3.50}]' \
    "$s" > "$d/trials.json"
"$v" compare "$f" references/gate.png "$d/trials.json" > "$d/report.json"
jq '[.trials[].evaluation | {loss,blocked,opening_sections}]' "$d/report.json"
```

| Opening control | Weighted loss | Decision |
|---|---:|---|
| 3.54 m | 0.4091 | Keep the current source |
| 3.58 m | 0.4160 | Passes the guards but increases the loss |
| 3.64 m | 0.4266 | Worsens the spacing error between emblems beyond 5 px |
| 3.68 m | 0.4344 | Same spacing failure |
| 3.50 m | 0.4041 | Improves the score but worsens all three opening widths |

The last trial would win with the width guard removed. With the allowed increase in absolute width error set to zero, its three errors grow from 5, 17 and 27 px to 8, 22 and 32 px. VRE proposes no edit. This protects the measured rows during ranking. A direct edit still needs inspection.

## Rehearse a reversible local correction

Shorten the suspension on a fresh copy. Test the original length with the western relief protected. Then open the stored [review protocol](review-loop.md) on another copy.

```sh
"$v" open "$f" "$d/short.vre"
"$v" set "$d/short.vre" pendulum 0.49
jq '.tracking.max_span_increase_px=0 | .candidates=[{"pendulum":0.745}] |
    .regions[1].protect=true' "$s" > "$d/restore.json"
"$v" compare "$d/short.vre" references/gate.png "$d/restore.json" > "$d/result.json"
jq -e '.proposed_edit' "$d/result.json" > "$d/repair.json"
"$v" preview "$d/short.vre" "$d/repair.json"
"$v" apply "$d/short.vre" "$d/repair.json"
"$v" undo "$d/short.vre"
"$v" open "$f" "$d/gate.vre"
"$v" review "$d/gate.vre" examples/gate-v2.review.json
"$v" export "$d/gate.vre" "$d/gate.glb"
"$v" import "$d/gate.glb" "$d/reopened.vre"
cargo test --release --locked --test artwork -- --ignored
```

Only `line`, `weight`, `setting` and `prongs` change. Applying the correction reproduced the canonical GLB byte for byte. Undo reproduced the shortened GLB. The release tests measure six supports, clearance from both roofs to the outer band, both figures to the banners, and the meridian to the backing and bezel. They check topology, framing and GLB round trips. These local checks leave many joints untested. Keep the VCL or native project for editing.

## What still needs work

The reviewer supplied all 15 grades. The previous grades describe the first study as judged at the same cameras. They are annotations, with no accepted baseline in the new project. VRE records 13 blockers under the benchmark standard and returns `needs_work`.

Start with the west guardian. The head reads as a round domestic cat. The target has a long heraldic profile, an arched neck and a foreleg that encloses a distinct gap. Sculpt one head and neck together, preserve the paw contacts and check the profile before mirroring. The next material tests should separate the luminous cores from the tinted panes and vary chipped paving and moss around a single joint. The backs, physical scale and hidden joints remain design assumptions.

The source can still be shorter. Each leaf and walking stone is declared on its own. Repeating the leaves along their stem paths and the stones along each course would remove about 400 declarations. The leaves would then move, so the measurements above would have to be repeated.
