# ADR 0022 — Refine one camera from several landmarks

Accepted for the workshop prototype. Continues [point correspondence](0021-image-features-and-correspondence.md) and uses the [registration lens search](../perspective.md).

## Context

A silhouette alone poorly constrains elevation. A camera fit can also hide a modelling error. The workshop needs reproducible pose trials with separate landmarks for checking the proposal. The cube sheet presents a further problem. A screw visible on a face may be invisible from all other construction views. Opposite panels may even have identical fasteners.

## Decision

- [`refine_camera`](../views.md#refine-one-camera) works on one fit crop at a time. Use either independently specified 3D marks in the project's world frame or triangulated marks from a fixed set of other complete fit views. The two frames cannot be mixed. Explicit view IDs keep holdouts, the target and unrelated lookalikes out of triangulation.
- Fit donor scales separately to approved outlines. Triangulate each point using the same fixed cameras and least squares as `fit_cameras`. Report donor residuals separately. Positions remain relative to the box centre. Errors in the donor poses propagate to the solution.
- Establish a parallel baseline with seed angles and solved framing. Compare a bounded parallel search and up to eight pinhole fields. Reuse registration's scale, translation and pose search and the renderer's projection. There is no mesh containment constraint at this stage. Inspect the complete frame after applying a camera to an asset.
- Minimize pixel RMS on fitting points. Check points never enter framing or selection. Return both the baseline camera and the proposal and warn when checks regress. A proposal leaves the workspace and project unchanged. Perspective results can be used for rendering. The workspace camera hints and visual hull still assume parallel rays.

## Evidence and limits

A calibrated fixture triangulates six fitting marks and two checks from front and right views, then recovers the third view's 27° yaw and 16° pitch within 0.02° and selects the 35° lens from parallel, 15°, 35° and 55°. Moving a check mark 30 pixels changes its error and leaves the chosen camera identical. Tests cover opposite and excluded donors, duplicate fields of view, invalid windows, cancellation, locked pose and degenerate points.

The [rear grille](../cube-rear.md) uses designed points because the sheet does not establish their shared visibility. Its fitted error decreases while its check error increases slightly. Keep the seed orientation. These checks are internal consistency tests on one source image. Scale, hidden surfaces, pose and lens remain hypotheses. Joint multi-camera adjustment, roll and lens distortion remain open.
