# ADR 0014 — Measured briefs and GLB delivery profiles

Accepted for the workshop prototype. Covers [step 6](../roadmap.md#next-steps) and the delivery report in [ADR 0007](0007-reference-to-asset-loop.md).

## Context

An agent can change a control and preserve the silhouette while reducing a passage below its required clearance. A second risk appears at export. The per-triangle UV layout for baked occlusion duplicates every corner, and a standard glTF viewer loses the procedural finish even when VRE can read that finish back from metadata.

## Decision

Keep a revisioned, optional `requirements` object alongside the free-text brief in VCL 5. The compiler validates identifiers, units, ranges and resolved mesh references. The workshop measures the checks against a compiled revision or proposed edit. Drafts remain editable when outside their budgets. A repair cannot rewrite the requirements.

Prepare the exact proposed archive in memory through `delivery::prepare`. Reopen it, verify byte reproduction and compare compiled components. Publish the digest, measurements and omissions through the shared tool catalog. Export requires every declared check to pass. An uncertain measurement blocks delivery. Only an approved archive can reach the atomic file writer through the export tool.

Keep the UV atlas as the default. Offer an indexed profile without UVs for assets using material factors. Pack by source vertex and corner normal in face order. This preserves seams, hard edges and source identity. The two profiles share the strict importer. Keep the delivery brief, controls and journal in the project.

## Consequences

The [worked example](../delivery.md#measuring-a-proposed-delivery) demonstrates a smaller file without reducing the triangle count. Reopening costs extra CPU and memory and imposes the import limits on checked exports. Raw scene encoders remain available for callers that have no project. A fixed-camera proof isolates the loss of grain. Viewer compatibility, lighting, texture transfer and artistic fidelity still need separate review.
