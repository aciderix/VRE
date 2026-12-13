# ADR 0019 — Camera hypotheses and consistency between views

Accepted for the workshop prototype. Continues step 9 of the [roadmap](../roadmap.md#next-steps), after [view masks and outlines](0018-view-masks-and-outlines.md). Prepares the visual hull of step 10.

## Context

A visual hull intersects silhouettes, so it needs, for every view, where the view looks from, how many pixels a unit spans and where the subject sits in the image. A supplied sheet states none of this reliably. Its labels can be wrong, its panels may be drawn at different scales, and a face view may show its subject slightly from above. Any number of views must be accepted, at any orientation, before the subject's dimensions are known.

## Decision

1. **Each view carries an orientation hypothesis.** Its `camera` holds `yaw_deg` and `pitch_deg`, as in VRE's renderer. The agent sets it with `views_edit` and states in the note what it assumes.
2. **The fit uses a parallel bounding box.** In a parallel projection, a box's projected width and height are linear in its three sides. The weights are the absolute components of the view's right and up vectors. `fit_cameras` takes the bounds of each view's approved silhouette, or of a fresh mask. It solves by alternating least squares for the sides and for one scale per group, in pixels per unit. A group is either each source, since one sheet is usually drawn at one scale, or each view. The result is any number of views at any orientation, with no closed list of directions.
3. **The answer states what it cannot know.** The sides are relative, the largest set to 1, until a dimension is supplied. A side that no view sees is reported as unobserved instead of guessed. Each view gets its scale, the image position of the box's centre and its residuals. A view whose residual exceeds the tolerance, 3% of its extent by default, is reported as inconsistent.

## Consequences

- On known renders of a 1.2 × 0.6 × 0.4 m box from eight orientations, masks and fit recover the proportions within 2% and the 256 pixels per metre within 2%. A side view labelled as a front view is reported.
- On the cube sheet, one scale per sheet leaves the front, rear and base views inconsistent, by up to 6.4%: one edge measures 297 to 333 pixels across the panels. With a scale per view, the six views agree within 1.8%, with relative sides W 0.953, H 1, D 0.933 at a face pitch of 0°.
- Bounding boxes do not determine the face views' elevation. Pitches from 0 to 15° fit equally well, while the height changes from 1 to 0.82 of the width. Shared landmarks, or the strip of the top that a face view shows, must decide it.

## Not decided here

- Perspective lenses, roll, and orientations refined from shared landmarks.
- Converting relative sides to metres from a supplied dimension.
- Cameras for held-out views, which the evaluator fixes separately.
