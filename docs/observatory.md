# Observatory Gate in VCL 3

[Source](../examples/observatory.json) · [Stored review](../examples/observatory.review.json) · [First study](../examples/gate.json) · [Concept-driven revision](gate-v2.md) · [Language decision](decisions/0012-vcl-repetition-and-symmetry.md)

![Left, the first study; right, its VCL 3 rebuild at the same camera and light](artwork/observatory.png)

This document rebuilds the [first gate study](benchmarks.md#observatory-gate--high-noon) without its Python generator and without changing its design. The study declares 787 parts in 292 KB, four of them reachable by controls. The rebuild declares 175 nodes in 68 KB. Repetition and mirroring expand them into 842 parts, and 17 controls reach every one of them. No part holds explicit triangles, and no shape is copied verbatim.

The [revision in VCL 2](gate-v2.md) answers a different question: it changes the proportions toward the supplied concept and measures the gain. This rebuild keeps the study's proportions and tests how compactly VRE can state them. The two documents share the subject but not their part IDs.

## How it is built

| Element | Construction |
|---|---|
| Steps | `course` repeats `courses` times. Each course lays 10 or 11 `flagstone` parts along a line. Their chipped corners and heights vary with the index, and their materials alternate. One `slab` recipe builds the treads and gilt nosings. |
| Piers | The `west` pier is declared once and mirrored to `east`. Inside it, the lynx's ears and eyes and the banner buckles are mirrored left to right. |
| Towers | `west_wing` and `west_high` are mirrored. `wing` and `high` set their heights and `spire` their roofs. |
| Arch | Four bands and eleven beads follow arc paths. `stone` repeats `stones` = 2 `flank` + 1 times, with each stone widened by `widen` to close the ring and carrying its border, fret, soffit, rune and crescent. `jewel` repeats `stones` − 3 times and skips the three stones behind the dial. Rivets and stars are `array` modifiers. |
| Dial | It is scaled with the arch and stays round when the arch is stretched. One `rays` recipe builds every ray ring, and the compass count is the `rays` control. The standoffs repeat along an arc, and the chains are mirrored. |
| Votive lights | Declared on the west side and mirrored. |
| Ivy and fallen leaves | Each vine is declared, so that the two sides grow differently. Its 31 to 86 leaves repeat along its stem path, with size, tilt and green varied by index. Tufts, fallen leaves and broken stones repeat in each bed with deterministic variation. |

## Controls

| Control | Unit, range | What it changes |
|---|---|---|
| `span` | m, 3.7–4.6 | Distance between the pier axes. The arch and dial scale with it. Towers, lanterns, steps and vines keep their distance from the piers. |
| `rise` | ratio, 0.85–1.25 | Vertical stretch of the arch. The dial stays round on the crown. |
| `flank` | count, 4–9 | Stones on each side of the keystone. |
| `trim` | m, 0.012–0.036 | Radius of the arch mouldings. |
| `courses`, `step_rise` | count 1–5; m, 0.14–0.24 | Number and height of the steps. Everything above stands on the top step. |
| `wing`, `high`, `spire` | ratios | Heights of the outer and inner towers and of their roofs. |
| `banner` | m, 1.2–2.1 | Length of the banners. The point, border, badge and tassel follow it. |
| `lynx` | deg, 0–45 | Turn of the lynxes toward the passage, mirrored. |
| `rays` | count, 8–16 | Rays of the compass and season rings, and stones of the sign ring. |
| `azimuth`, `pendulum` | deg; m | Meridian ring and plumb line, as in the study. |
| `ivy`, `leaf`, `fallen` | ratio; m; count | Leaf density along the vines (1 places the study's 244 leaves), typical leaf size, fallen leaves per bed. |

Nine derived quantities compute the stone count and pitch, the scale of the arch, the height of the top step and the banner offset. One of them, `clearance`, keeps at least 4 m of free height under the plumb bob. Each control builds at both ends of its range. Some combinations fail that constraint, such as a 0.8 m `pendulum` under a 4.6 m `span` and a 0.85 `rise`. The heaviest combination builds 997 of the 1,024 parts a scene allows.

![Twelve variants, each with one or two controls at the end of their range](artwork/observatory-variants.png)

## Compared with the study

Both versions were measured with the [review protocol](quality-and-evaluation.md#review-procedure): identical views, a registration and comparison against the supplied concept, the editability report, and a graded critique in two views.

| Measure | Study | VCL 3 rebuild |
|---|---:|---:|
| Landmark fit error, ten landmarks, 1,254 px frame | 57.6 px | 57.4 px |
| Held-out landmark error | 43.8 px | 43.2 px |
| Weighted loss against the concept, frame mask | 0.3091 | 0.3097 |
| Region loss, dial and suspension | 0.3141 | 0.3137 |
| Region loss, western relief | 0.3128 | 0.3144 |
| Source size | 292 KB | 68 KB |
| Declared nodes, scene parts | 787, 787 | 175, 842 |
| Controls, derived quantities | 4, 0 | 17, 9 |
| Explicit triangle data | 28.5% | 0% |
| Mesh parts driven by controls | 3.8% | 100% |
| Duplicated shapes | 3.8% | 0% |

Both registrations reach the same angular bound, which shows the study's proportions rather than the construction. In clay the two versions are hard to tell apart.

The [stored review](../examples/observatory.review.json) grades the rebuild against the study under the delivery standard and meets the rubric. Three cells drop from 3 to 2 in close-up. All three come from replacing the study's explicit relief triangles:

- **Dial volume.** The compass rays are bevelled plates. Their flat tops miss the ridge highlight of the study's faceted rays.
- **Banner detail.** The sunburst badge reads flatter, for the same reason.
- **Ivy volume.** The leaves are flat extruded outlines without the study's central fold.

A parametric relief shape, a fan of facets from an outline to a raised point, would restore all three without explicit triangles.

## Reproduce

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
"$v" editability examples/observatory.json '{"probe":true}'
"$v" call examples/observatory.json affects '{"key":"flank","limit":5}'
"$v" open examples/observatory.json "$d/gate.vre"
"$v" review "$d/gate.vre" examples/observatory.review.json
"$v" set "$d/gate.vre" flank 5
"$v" render "$d/gate.vre" "$d/eleven-stones.png" examples/observatory.camera.json
cargo test --release --locked --test artwork -- --ignored
```

`affects` lists the 153 parts that `flank` moves, and the declarations whose instances it adds or removes. With `flank` at 5, the arch holds eleven wider stones and eight jewels.

## Limits

- The grades are the agent's own. No independent artist reviewed either version.
- The driven share is 100% because `span`, `courses` and `step_rise` move whole assemblies. The per-control counts in the editability report are more informative.
- A generated part cannot be edited on its own. Declare a separate part, or hang one from the generated part, to change a single stone.
- Mirroring is exact. The vines stay declared per side so that the two sides differ.
- The study's proportions differ from the concept: the measured gain of the [revision](gate-v2.md) does not apply here. The next step is to carry that revision's proportions into this construction.
