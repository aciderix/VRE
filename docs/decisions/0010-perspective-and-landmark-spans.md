# ADR 0010 — Perspective and landmark spans

Accepted for the workshop prototype. Extends [reference registration](0005-registered-references.md) and [stored reviews](0009-stored-reviews-and-repair-passes.md).

## Context

The sanctuary's original orthographic fit improved its training error while moving independent landmarks farther away. Fitting the camera first and adjusting the frame afterwards also made it hard to separate the effects of perspective, framing and model proportions.

## Decision

Keep one camera definition in `vre-core`. An optional vertical field of view selects a pinhole projection. The existing camera defaults, units and representation of parallel views stay the same. In the renderer, use the same ray for visibility, picking, sketch projection and shading. Store the fitted target and span in a review so a repair can reproduce the view.

Compare a finite list of fields of view with an orthographic solution under the same framing constraint. Rank by fitting landmarks alone. Report the held-out error separately, including any regression against the constrained parallel camera. Preserve the original registration algorithm when no perspective inputs are supplied.

Measure distances between named landmarks across the tested cameras. Carry those annotations into fixed-camera edit comparisons. An optional limit can exclude a trial when any absolute distance error worsens too much. A comparison proposes an edit. Acceptance and the checks on a stored repair remain separate decisions.

## Consequences

[Five framing studies](../perspective.md) can be replayed offline. Existing project and review data need no conversion for this optional camera setting. An older client with a strict camera schema cannot read a review that uses perspective. Single-image correspondences cannot recover physical size or distinguish a wrong annotation from a wrong shape. A second view, physical contact checks and an artistic review remain necessary.
