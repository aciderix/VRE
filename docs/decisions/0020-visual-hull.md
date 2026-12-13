# ADR 0020 — Estimate the shared envelope from approved silhouettes

Accepted for the workshop prototype. Covers step 10 of the [roadmap](../roadmap.md#next-steps) using the [camera hypotheses](0019-camera-hypotheses-and-view-consistency.md).

## Context

An agent needs a reproducible starting volume before it places components. A missed pixel can remove a whole column of a subject, especially when an object is cropped, occluded or lit against a similar background. The agent needs to see each view's influence and to keep independent views for review.

## Decision

1. Use only complete fit views with approved outlines and camera hypotheses. Check their original sources at the workspace boundary. Fit parallel cameras, defaulting to one scale per view because sheet panels often differ in size. Record the assumed metric scale separately.
2. Round the fitted sides to a grid of cubic cells. Rasterize one window at a time with the even-odd rule at pixel centres. Project each cell centre and count the silhouettes containing it. Keep cells with unanimous support. Rust callers can inspect the grid, support counts and cameras with `vre::hull::reconstruct`. The [agent tool](../views.md#reconstruct-a-visual-hull) returns bounded measurements by default.
3. Count cells rejected by exactly one view. When the intersection is empty, these counts identify individual views whose removal would restore volume at the current cameras. Multiple simultaneous disagreements can leave no such candidate. Never discard a view automatically.
4. Only on request, merge exposed faces into rectangles. Split shared edges at neighbouring rectangle corners to prevent open seams. Return outward triangles as a proposed VCL surface, resting on Y = 0. Its provenance records the workspace, revision, sampling, camera and scale assumptions and contributing IDs or a digest of a long ID list. The agent previews and commits it using the target project's revision.

## Consequences

- Tests cover a box, an L-shaped prism, holes, a reduced mask, conflicting masks, incomplete evidence, cancellation, winding, signed volume and undo. On a calibrated chamfered prism with volume 0.9712 m³, six rendered masks give 0.97396 m³. Silhouette intersection over union is at least 0.995 on those views and 0.9892 on a seventh view at yaw 35° and pitch 25° kept out of fitting.
- The [cube result](../views.md#example-the-cube) gives a coarse silhouette envelope. Camera error and pixel sampling can cut into the true shape. Thin features may disappear, diagonal cell contacts can be non-manifold and hidden depressions remain filled. Inspect the mesh before using it. The estimate provides no guarantee of containment, wall thickness or physical scale.
- The cube's centre mechanism and grille depth still need shared landmarks, local profiles and editable parts. The two oblique views remain reserved for evaluating a frozen candidate.
