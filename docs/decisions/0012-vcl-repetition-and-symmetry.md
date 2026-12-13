# ADR 0012 — VCL version 3: repeated parts, mirrored twins and arc paths

Accepted for the workshop prototype. Extends [ADR 0008](0008-vcl-expressions-and-derived-quantities.md). Complements the shape-level `path_array` of [ADR 0011](0011-annotated-openings-and-path-arrays.md).

## Context

The [roadmap](../roadmap.md#next-steps) asked for symmetry and repetition along curves before the Observatory Gate could leave its Python generator. VCL 2 can compute any dimension, but every part still had to be written out: the first study declared 787 parts, its west and east sides twice, fifteen voussoirs one by one and each ivy leaf separately. `radial`, `array` and `path_array` repeat geometry inside one part, so the copies share an ID and cannot be picked, reviewed or protected individually. Arcs were written as lists of 73 precomputed points.

## Decision

1. **`repeat` on a node.** A node instantiates itself and its subtree `count` times, a whole number from 0 to 256 given by a literal, a control or an expression. Instance `k` of `stone` is `stone_k`; descendants carry the same suffix, so a gem under each stone is `stone_gem_k`, and names carry the number, such as `Voussoir 3`. An index variable, `i` by default, is visible to the expressions of the node and its descendants; it cannot reuse the name of a control, a derived quantity or an enclosing index. Repetitions nest. An optional `along` places each instance on a `line`, an `arc` or a `path` polyline in the parent frame, centred in equal cells or from end to end, optionally oriented to the curve. An optional list of `materials` is taken in turn.
2. **`mirror` on a node.** A node adds a reflected twin of itself and its subtree across the parent's YZ, XZ or XY plane. The twin's IDs replace a required text, such as `west` with `east`; every ID of the subtree must contain it. Names follow where they contain the text. The compiler restores triangle windings under the reflection, and a control that moves the original moves its twin. An optional `side` variable is 1 in the original and −1 in the twin, so that a deliberate asymmetry, such as a pair of towers staggered in the same direction, stays one declaration.
3. **Generated parts are scene parts.** Tools name them like declared parts: `inspect`, `affects`, `assess`, `review` and `repair` accept `stone_3` or `east_sash`. A node may hang from a generated part. `source` and sculpt strokes name the declaration to edit instead, since editing it changes every copy. `affects` also lists the declarations whose instance count a control sets, because it cannot name parts that do not exist yet.
4. **Arc paths and counted controls.** A `sweep` or `profile_sweep` path may be `{"arc": {...}}`: a radius, or two radii for an ellipse, start and end angles in degrees, segments and a centre. A control may declare the unit `count`; its value and bounds must then be whole numbers, and an expression that evaluates to a whole number can set an integer field such as a `radial` count.
5. **Version 3.** These features need `"version": 3`. Every older document is valid and keeps its exact serialized form. `upgrade` accepts any version up to the newest this build reads.

## Consequences

A first VCL 3 rebuild of the gate reproduced the first study from 175 declarations instead of 787, in 69 KB instead of 292 KB, with 17 controls, no explicit triangles and no duplicated shapes. Its constructions then moved into the [concept-driven revision](../gate-v2.md), which became the only VCL source of the gate. Mirrored piers and towers and repeated arch stones state it in 657 declarations instead of 866, in 198 KB instead of 258 KB, with no explicit triangles; its 396 ivy leaves are still declared one by one. Each part stays within 12.6 mm of the VCL 2 source, and the weighted loss against the concept moves from 0.4086 to 0.4091. A release test compiles every control of every example at both ends of its range and checks that `affects` names every changed or removed part, and that each new part comes from a declaration the control counts.

Expansion happens at every compilation, bounded by the scene limit of 1,024 parts: the first rebuild's largest combination of controls built 997, and the revision builds 914 with nine stones on each side of the keystone. Generated parts are recomputed, not stored, so an edit to one copy needs a declared part. A mirror reflects geometry exactly, apart from terms that read its side variable; asymmetric detail, such as differently grown ivy, stays declared per side. Deterministic variation uses trigonometric hashes of the index inside expressions; VCL has no random function.

## Not decided here

Per-instance overrides of a repeated node, repetition along a sampled `path_array` curve with separate parts, and symmetry relations that a later edit must preserve belong to the semantic relations of roadmap step 5.
