# ADR 0025 — Pair image features between a view and the model's render

Accepted for the workshop prototype. Extends [ADR 0024](0024-compare-with-reference-views.md) for step 11 of the [roadmap](../roadmap.md#next-steps).

## Context

`compare_views` says where edges disagree, in tiles, and how whole parts should move. It does not tell an agent which ring of the reference corresponds to which ring of the model, or how much larger the reference's frame is. On the cube, about a quarter of the reference's interior edges have a counterpart. The remaining gap is in details, and an agent needs concrete targets: this edge, this ring, so many pixels, this part.

The catalog sits just under its 80 KiB budget, so a new tool would not fit.

## Decision

1. **One option of `compare_views`.** `match_features` runs the `view_features` detector on the reference crop and on the render in the same pixels and frame, with the same thresholds. It reuses the comparison's cameras, render and part attribution.
2. **Pair conservatively and greedily, by ascending cost.**
   - Ovals need near centres, comparable sizes and a similar axis ratio, with orientation counting for ellipses. A rim and its outline with a shadow can lie a few pixels apart; without the shape term the greedy assignment crossed them in a test.
   - Lines need to be parallel within 8°, offset by at most `search_px` and overlapping by half the shorter one.
   - Runs need the same direction and neighbouring regions.
3. **Report each pair in source pixels:**
   - the shift that would bring the model's feature onto the reference's;
   - the size or pitch ratio;
   - the model part, taken as the nearer surface beside the feature;
   - the shift as a world move in the image plane, with depth left unknown.

   Unpaired features are listed as missing from the model or extra in it. A summary keeps a few rows per view.

## Consequences

- A calibrated test pairs the probe with its own renders, with the rim within a pixel and its radius within 3%. With the disc moved by (−3, +2) cm, it measures (−3.86, −2.39) pixels against (−4.0, −2.67).
- On the cube's front, the pairs show the octagonal frame about 14% too narrow and its left edge 8.2 pixels inside the reference's. The model's ring of radius 85 pixels has no counterpart in the reference.
- Pairing is local. Dense parallel edges can pair with a neighbour within `search_px`, which happens on the cube's diagonals at 16 pixels. One view measures in-plane moves only. Features hidden by lighting or shadow in one image are reported as missing or extra, not as errors of the shape.
