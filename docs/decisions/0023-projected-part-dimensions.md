# ADR 0023 — Fit a shared control to several measured dimensions

Accepted for the workshop prototype. Continues [camera refinement](0022-camera-refinement.md) and [assembly analysis](0013-assembly-contacts-and-relations.md).

## Context

The cube has two turned caps. An agent can choose to give them related radii without claiming that their centres coincide in space. A silhouette of the whole object barely changes when these caps grow. On the front, even the measured width and height favour different radii.

## Decision

Use [`fit_views`](../cube-assembly.md#fit_views) to propose one revision-bound edit. The agent names the expanded meshes and supplies fixed cameras and measured pixel spans. Project the vertices of each mesh in isolation using the renderer's parallel or pinhole projection. Reject a clipped target. Under a valid pinhole projection the extrema of each triangle lie at its vertices. This gives continuous dimensions without rendering a sequence of masks.

Minimize the root mean square of the supplied pixel residuals. Every observed axis must stay at least as close to its target as at the starting revision. Also allow exact protection of selected compiled mesh parts and an optional connectivity and crossing test. Keep the best rejected compromise that would have improved the mean at the expense of an individual observation. Returning this diagnostic helps an agent decide whether to revisit a camera, a measurement or the model.

## Consequences

The search is deterministic, bounded and cancellable. A read returns a previewable edit or no change. It can miss a narrow feasible interval. An isolated span does not measure visibility, placement, joint clearance, identity or artistic quality. Inputs are explicit measurements, independent of the reference workspace. Their provenance, crop scale and eligibility remain the caller's responsibility. A workspace-backed constraint set with source checks, per-view visibility and contour errors is still needed before scoring the benchmark.
