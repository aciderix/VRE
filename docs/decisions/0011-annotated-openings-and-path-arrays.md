# ADR 0011 — Annotated openings and repeated geometry

Accepted for the [Observatory Gate study](../gate-v2.md). Extends [the reference loop](0007-reference-to-asset-loop.md).

## Context

A painted background has no reliable alpha channel or single key colour. A comparison of whole frames mixes background, geometry and lighting. An edit that raises the overall silhouette overlap can also close a passage. In the first gate, fixed triangle lists for rows of stones and ornament made a local correction difficult.

## Decision

Allow closed polygon annotations on the original PNG in comparison settings. Keep the original file and its hash. Use pixel-centre even–odd coverage so nested bands and holes survive. Measure three horizontal sections of the largest qualifying enclosed opening and name the rendered parts on either side. An optional width error limit can veto trials. Keep the region measurements, colour and edge scores, and the two-view critique separate.

Add a bounded VCL shape for rigid copies along a sampled curve. Share interpolation, transport and seam correction with sweeps. Keep copies in the owning part so a recipe or a control can revise a whole row while preserving its identity. Each copy remains a separate shell. Individually editable ornaments still need separate parts.

## Consequences

The settings, shape vocabulary and evidence fields are additive. Existing VCL and project layouts are unchanged. Strict older readers need an update to open a source using the new shape. Rust callers should borrow or clone the mask because polygon annotations own their points. No inference worker, third-party code or renderer-specific project data is required.

Tracings encode the reviewer's interpretation. Three widths cannot guarantee connectivity or clearance through the whole model. A ray can hit a suspended object in front of the opening. Use the indicated IDs, a second view and surface measurements before editing.
