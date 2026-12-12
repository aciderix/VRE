# ADR 0003 — Editable ornament and surface review

Accepted for the creative tools prototype.

## Context

An agent needs to place a border on a folded surface, inspect individual facets under different lights and deliver the result while retaining every source control. The evaluation set includes objects at jewellery and architectural scales. A single projected image leaves the thickness, support and rear geometry ambiguous.

## Decision

Use bounded VCL operations for ornament. An oriented sweep retains its cross section, a patch keeps its control grid and an array repeats the result of earlier modifiers within one part. Use a child with its own ID for a separately selectable border. Resolve a projected path only against the named visible support and return a revision-bound edit. Keep the original surface and let the caller inspect the extra geometry before committing.

Use a center-sample raster for identity in every mode. A separate presentation pass can supersample radiance and trace light through a closed part. It cannot change which triangle a pixel selects. Use the same angle-weighted normals for smooth rendering and GLB delivery. Keep new material fields optional, with flat normals and no extra channels on legacy files. Older VCL readers that reject unknown fields need an upgrade to read the new controls.

## Consequences

The [projection example](../inlay.md) verifies a reversible addition on the gate. The [artwork suite](../benchmarks.md) tests hierarchy, framing, open surfaces and re-export. Reproject a border after reshaping its support. Validate joints and intersections separately. An attractive preview provides evidence for artistic review, while geometry checks and interchange tests provide separate evidence for delivery.
