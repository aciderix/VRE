# ADR 0013 — Assembly contacts and declared relations

Accepted for the workshop prototype. All three parts are implemented. Covers step 5 of the [roadmap](../roadmap.md#next-steps).

## Context

The original examples placed parts by coordinates. Nothing recorded that a foot stands on a step, that a chain end is embedded in a bearing or that a leaf lies on a tread. `clearance` measures one named pair, and `inspect` reports overlapping bounding boxes. A repair pass checks up to four contacts named by its author. Before this decision no tool looked at the whole assembly, so a floating part can pass every image comparison. The gate's banner hems, 17.8 mm from their cloth, are an example.

Contact alone does not show intent. On the gate, 1,833 pairs of parts cross, mostly carved details embedded in their stones. The sanctuary's falling leaves and water drops float on purpose.

## Decision

1. **Measured contact graph.** *Implemented.* The read-only [`assembly`](../assembly.md) tool takes every pair of mesh parts whose bounds lie within a tolerance. Exact triangle tests, under budgets per pair and per analysis, classify each pair as a touch, a crossing or undetermined. The lowest point of the assembly is the ground, with +Y up. The report lists the anchored components and the floating groups, with the nearest gap of each group.
2. **Declared relations.** *Implemented.* VCL version 4 adds an optional `relations` list to a node. Each relation names a `kind`. All except `free` require a mesh target.
   - `rests_on`: the underside of the part touches the top of the target within a tolerance. Examples are planted feet, stones on their course and leaves on a tread.
   - `attached_to`: the surfaces touch in any direction. Examples are a hem on its cloth and a brace on its column.
   - `inset_into`: the part deliberately crosses into the target. Examples are a set jewel and a chain end in its bearing.
   - `free`: the part has no support within the asset. Examples are a falling leaf, a drop, or a lamp hung from an anchor outside the asset.

   Relations expand with `repeat` and `mirror`. A target inside the same expanded subtree takes the instance's suffix and renames. Any other target stays as written. `assembly` then compares declared and measured contacts. Report failed relations by endpoint. Sample unlisted crossings incident to a part with declared intent and show unexplained floating groups separately. Keep ordinary editing possible while a joint is broken. A repair pass rejects missing, altered, newly failing or indeterminate requirements.
3. **Roles and provenance.** *Implemented.* A node may carry a free-form semantic `role`, such as `pier`, `keystone` or `hinge`. It may also carry a provenance class from the [reconstruction model](../reconstruction.md#9-evidence-and-uncertainty-model): observed, inferred, completed, designed or imported. A nonblank evidence statement accompanies the provenance class. Inspection and review group findings by role. Node extras in the static GLB profile preserve these fields and the resolved target IDs.

## Correction by gravity

Implemented in [`settle`](../assembly.md#lower-floating-parts-onto-their-support). Propose a reversible downward translation per selected subtree. Crossing selections form rigid groups, and a support settles before its dependants. Use the first surface below under the current geometry. Support cycles stay in place. Declared joint intent and stability remain separate questions.

## Consequences

The measured graph found 79 floating parts on the gate revision, both banner hems among them. The hems now lie on their cloth. After settling the 56 fallen leaves, 21 vine leaves remain isolated. The same analysis finds 62 on the sanctuary, of which 40 float on purpose: falling leaves, drops and pollen. Of 50 declared free components, ten have a path to ground. They are reported separately from the other 22 floating parts with no declaration.

Measuring the gate's 852 parts and 223,392 triangles takes about one second. Budgets bound the worst case. A pair beyond them is reported as undetermined, never dropped. A part wholly inside another has no contact and is reported as floating until containment is tested. A single tolerance applies to the contact graph. Each seat and attachment has its own tolerance. The [measurement rules and worked preview](../assembly.md) describe the limits of each check.

## Not decided here

- Physical stability: the centre of mass over the support polygon, load paths and joint strength.
- Restricting a drop to a particular declared support or redirecting it toward an attachment point.
- Symmetry relations that must survive an edit. A `mirror` already keeps generated twins symmetric.
