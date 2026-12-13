# ADR 0021 — Measure internal edges and check a proposed correspondence

Accepted for the workshop prototype. Continues step 9 of the [roadmap](../roadmap.md#next-steps), using [parallel cameras](0019-camera-hypotheses-and-view-consistency.md) and the [reference workspace](0017-reference-workspace.md).

## Context

The [cube envelope](../views.md#build-and-inspect-the-cube-envelope) fills the central mechanism and the grille. Silhouettes constrain their surroundings, while edges **inside** the image can locate a hub, estimate the pitch of louvers or trace an inset. Reflections, light strips and cast shadows also produce edges. Several panels carry nearly identical fasteners. The same label can refer to distinct physical points.

## Decision

1. Measure a selected view at source resolution. Composite alpha over white and measure luminance gradients with a Sobel operator. Suppress weaker neighbours along the gradient, interpolate peak position and link nearby peaks along the tangent while preserving contrast polarity. The image window can be narrowed to isolate a part.
2. Fit line segments and quadratic Béziers to open spans. Split poor fits at high deviation. Fit a circle and a general ellipse by least squares on centred, scaled chains. Verify each oval against local edge directions with consistent polarity around the proposed perimeter. Require at least 62% angular support and less than 0.78 px RMS normal error on supported samples. Reject singular fits, outlines crossing the crop and extreme foreshortening. Suppress overlapping hypotheses of nearly the same size, centre and orientation.
3. Group parallel strokes by comparable length, overlap, regular spacing and **matching contrast direction**. Matching both transitions across a stripe gave a spurious 10.4 px period on the rear grille. The leading run now measures 20.69 px. Horizontal runs proceed down the image and vertical runs to the right. One part can produce several runs of different edge transitions.
4. Let the agent inspect [proposals and overlays](../views.md#measure-internal-features). A feature ID identifies an ordered proposal for fixed inputs. Only the agent chooses correspondences. No automatic association by name, nearest centre or repeated pattern.
5. For one explicit set of source pixels, minimize summed squared reprojection distances under the fitted parallel cameras. Solve the three normal equations in the box frame. Require a pair of viewing lines at least 5° apart, treating opposite directions as parallel. Show the largest residual, individual errors and predictions in unmarked fit views. Leave the orientations unchanged. The caller must assess whether the predicted point could be visible there.

## Consequences

- Tests recover a rotated ellipse and a circle in an offset window, a quadratic edge and the full pitch of a striped panel. They also cover cancellation, invalid regions, hidden RGB under full transparency, paging, independent projection, a displaced mark, holdout exclusion and opposite cameras. The MCP smoke test verifies the actual hub and three grille runs.
- The detector uses no learned model. Weak or equal-luminance boundaries, small fasteners, clutter, occlusion and changing contrast can defeat it. For bounded work it considers the 1,024 longest traces for ovals and the 256 longest straight segments for runs of 3–16 edges. Use a smaller region to inspect secondary features.
- A low error can result from unrelated points on different panels. The estimate alone cannot establish identity, visibility, camera calibration, a surface normal or a physical depth. Next test several independently confirmed landmarks while refining orientation and lens.
