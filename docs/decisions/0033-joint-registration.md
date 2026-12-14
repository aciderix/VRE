# 0033 · Register reference drawings together

Accepted for roadmap step 14. Follows [0032](0032-reference-drawing.md).

## Context

A pupil can serve as the origin of a small drawing, but using a different landmark for each drawing leaves the relative placement of adjacent parts unknown. The silhouette fit also assumes a box and flags every view of the round Guardian. A reconstruction should quantify what the images support before committing to a surface.

## Decision

Fit a common set of landmarks and cameras without a scene. Fix an origin point and one camera's angles and scale. Compare fixed orientations, bounded angle corrections and an optional shared perspective term. Solve only from training marks. For each check landmark, predict each observation from the others. Never choose a trial by minimizing check errors. Return reusable camera settings to the existing drawing operation. Preserve the earlier parallel path for unregistered inputs.

## Consequences

The [seven-view study](joint-registration.md) estimates a local frame for several details. Every landmark must be visible across the selected views. Constrained projection, generated image errors and author-supplied correspondences limit the interpretation of camera parameters. Further work needs partially overlapping tracks, occlusion handling, feature matching and uncertainty in camera parameters. Retain the separate final evaluation set.
