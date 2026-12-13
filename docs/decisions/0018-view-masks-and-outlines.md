# ADR 0018 — View masks, outlines and mirror axes

Accepted for the workshop prototype. Implements the first part of step 9 of the [roadmap](../roadmap.md#next-steps), geometric vision, on the [reference workspace](0017-reference-workspace.md).

## Context

Fitting a camera, building a visual hull or comparing a candidate in one view all need the subject's silhouette in that view, in source pixels. The supplied images differ. The cube's sheet is a near-white page with crisp edges and light grey shells that almost match it. Its separate view has a soft shadow on a slightly noisy backdrop. VRE's own beauty renders use a dark radial gradient, a ground shadow, and a passage seen through the gate. A threshold on the backdrop colour fails on all three.

## Decision

1. **The backdrop grows from the window's border.** A pixel joins the backdrop when it differs from a backdrop neighbour by at most a step per channel. It must also stay within a drift of the border's median colour. Smooth gradients and soft shadows are crossed; the subject's edges are not. By default the step is the border's own roughness, the 90th percentile of neighbour differences plus two, from 3 to 12. The agent can set it.
2. **Holes match a model of the backdrop.** Enclosed regions become holes when every pixel stays within a tolerance of a smooth backdrop model. The model is a degree-4 polynomial per channel, fitted to the clean backdrop with shadows left out, then refitted without outliers. A hole must cover at least half a percent of the window, so highlights on the subject stay part of it.
3. **Outlines are polygons in source pixels.** The mask's boundary is traced on the pixel-corner lattice. At a diagonal contact the trace turns right, so diagonal neighbours stay apart. Each loop is simplified with Douglas–Peucker within `simplify_px`, and the result stays under 2,048 points. Outer loops and holes are reported separately, ready to store as a view's `silhouette`.
4. **Mirror axes are proposals.** For the vertical and the horizontal axis, VRE tries positions across the middle fifth of the subject at half-pixel steps. It reports the one with the greatest intersection over union between the mask and its reflection.
5. **The agent approves.** `view_mask` stores nothing and returns an overlay: backdrop in pink, holes in amber, outlines in green, the vertical axis dashed. The agent stores an approved outline with `views_edit`.

## Consequences

- Against exact render coverage, the masks reach an intersection over union of 0.974 on the portal, 0.984 on the gate with its passage open as a hole and 0.964 on the relic. Ground shadows stay backdrop. The remaining difference lies in anti-aliased edge pixels.
- With automatic settings, the cube's eight sheet views and its separate view each give one part and no hole. Only the separate view drops specks, 15 pixels. Face views are mirror-symmetric to 0.98 or more, the obliques to about 0.90. The eight sheet outlines are stored in the cube's workspace.
- A light part touching the backdrop through a gentle ramp can still leak. The overlay shows it, and a lower step fixes it. The tests record that a default step of 10 lost the cube's light corner shells.

## Not decided here

- Lines, circles, ellipses and curves fitted to the outline and interior edges, repeated spacing, and camera hypotheses from landmarks: the rest of step 9.
- Separating glow and reflections from the subject, and colour clusters inside it.
- Masks for a subject that touches the window's border.
