# ADR-0013: Bounded bicubic Bézier surface patches

## Status

Accepted for the initial creative-geometry implementation.

## Context

Profile extrusion, path sweeps, and profile revolution provide useful volumetric or capped forms, but they do not let an agent directly author a smoothly varying open surface. Curved panels, shells, covers, fairings, and organic transitions need a surface primitive whose shape is controlled by a small, explicit set of points.

The first implementation should be deterministic, compact to describe in an agent request, and bounded before allocation. It should use the existing mesh validation, preview/apply, history, inspection, and export pipeline.

## Decision

Add `Mesh::bezier_patch` and the `bezier_patch` agent geometry recipe.

- A patch has exactly 16 finite 3D control points.
- The control net is row-major: four V rows, each containing four U columns.
- Coordinates are in meters.
- U and V subdivision counts are independently bounded to 2–128.
- Tessellation evaluates the bicubic Bernstein basis on a regular parameter grid.
- The generated mesh is validated by the existing mesh constructor; degenerate triangles are rejected.
- The maximum generated vertex count is bounded to 262,144.
- The agent operation uses the normal preview/apply/session history path and the published JSON Schema.

The parameter grid preserves the control-net corner points. Triangle winding follows increasing U then increasing V. An agent must choose control-net ordering consistently to obtain its intended normal direction.

## Deliberate limitations

This operation creates one open triangle surface, not a closed solid. It does not automatically add thickness, cap boundaries, weld separate patches, enforce positional or tangent continuity between patches, preserve an editable parametric surface after tessellation, or generate UVs. Self-folding or degenerate patches may be rejected by mesh validation.

These limitations are explicit so agents do not mistake a valid surface mesh for a watertight printable or manifold volume.

## Consequences

Agents gain a direct and bounded way to author smooth curved surfaces without scripting low-level vertex buffers. The same geometry can be previewed, applied, inspected, undone, saved, and exported through the existing pipeline.

Future work can build on this primitive with multi-patch surface networks, continuity constraints, thickness, trimming, adaptive tessellation, and retained parametric feature history without changing the meaning of this initial operation.
