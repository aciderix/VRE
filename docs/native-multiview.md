# Native multi-view reconstruction · Mechanical Cube

**Benchmark in progress, M2–M6.** A single multimodal agent should be able to turn several views of one object into a named, editable assembly using the [native tool path](decisions/0015-native-multiview.md). VRE already offers [camera fitting](registration.md), [fixed-view comparisons](refinement.md), [bounded repairs](review-loop.md) and [checked GLB export](delivery.md). The [reference workspace](views.md) now supports sheet detection, masks, [internal feature measurement and point checks](views.md#locate-the-hub-and-grille), camera hypotheses and a first [cube envelope](views.md#build-and-inspect-the-cube-envelope). A first [editable rear grille](cube-rear.md) exercises the camera solver. Joint component fitting and multi-view review remain planned.

## The eight-view sheet

The [original sheet](../references/cube/sheet.png) measures 1,448 × 1,086 pixels. Its SHA-256 is `8598653e…9036d`. The [reference workspace](views.md) of the cube, [views.json](../references/cube/views.json), records its windows and landmarks in source pixels. They were read by hand on a 1280 × 960 display and scaled by 1.13125. The windows include margins and shadows. They are independent of any eventual object mask. The lower row has different column spacing from the upper row. Cutting the sheet into eight equal tiles can clip the oblique views.

The original is stored byte for byte. Each window holds exactly one view, and its object and shadow sit 13 to 51 source pixels inside every edge. Each landmark falls on its feature. `detect_views` finds the same eight panels in reading order and matches each to its recorded view. A [three-quarter view](../references/cube/hero.png) of 1,254 × 1,254 pixels came with the sheet. It is a ninth view on its own source. It shows the same viewpoint as `front_oblique`, so its role is `unused`: it does not count as independent evidence and stays out of fitting.

| Position | View ID | Purpose |
|---|---|---|
| Top row 1 | `front` | Fit the three-spoke hub, segmented ring, lower vent and chamfered frame. |
| Top row 2 | `rear` | Locate the grille surround, fasteners, louvers and gold marks. |
| Top row 3 | `side_a` | Measure the side panel with the luminous inset on the image's left. |
| Top row 4 | `side_b` | Check the opposite panel independently before imposing symmetry. |
| Bottom row 1 | `top` | Separate the concentric cap and continuous ring from the front hub. |
| Bottom row 2 | `base` | Constrain the underside plate, corner bands and vents. |
| Bottom row 3 | `front_oblique` | Withhold for checking the front assembly, bevels and top-to-side joins. |
| Bottom row 4 | `rear_oblique` | Withhold for checking the grille recess, rear framing and corner continuity. |

The six construction views are approximately face-on. Test parallel and perspective projections independently. A visible strip of the top on several face views suggests tilt. VRE uses +Y up, the front camera on +Z and a right-handed frame. Confirm side assignment and top rotation from shared details before choosing transforms. Keep scale relative until a dimension is supplied. Record any chosen authoring scale separately from measured metres.

## Construction and checks

Each stage produces evidence for the next. The agent chooses the semantic correspondences and what to change. Rust performs the repeatable numerical work. Each proposed operation must follow the [agent contract](agent-interface.md#7-plan-preview-apply) and expose bounded, revision-aware previews.

1. **Reference workspace.** *Done: [reference views](views.md).* Accept separate images or one sheet. Preserve original bytes, digest, rights and dimensions. Detect background gutters and connected regions. Let the agent split, merge or correct windows, label orientations, flag occlusion and set fit or holdout roles. Keep the transform from every crop or normalized image to the original. Test unequal columns, missing views and duplicate panels. Reject an empty crop. Verify landmark coordinates round-trip to the source within one pixel.
2. **Geometric vision.** [`view_mask`](views.md#measure-a-views-subject) handles masks, holes, outlines and mirror axes. [`view_features`](views.md#measure-internal-features) and [`fit_cameras`](views.md#fit-cameras) add internal strokes, ovals, parallel runs and checks for one proposed correspondence. [Single-view pose and lens trials](views.md#refine-one-camera) use several points and independent check marks. Broader pattern matching and joint camera adjustment remain open. Start with background-connected masks, colour clusters and gradients. Trace contours, fit lines, circles, ellipses and Bézier curves, and propose symmetries and repeated spacing. Use vanishing lines and shared landmarks to estimate camera hypotheses. Show overlays for approval. Keep the floor shadow, cyan glow and metal reflections out of solid silhouettes. Record alternatives when a mirrored inset, repeated grille or uncertain camera makes matching ambiguous. Treat shading as a cue whose lighting assumptions must be tested.
3. **Volume reconstruction.** *First prototype implemented in [`visual_hull`](views.md#reconstruct-a-visual-hull), [ADR 0020](decisions/0020-visual-hull.md).* Back-project approved foreground masks into a shared bounded grid. Intersect the supported silhouettes to estimate a visual hull. Skip missing or occluded evidence and report disagreement by view. Test a known synthetic chamfered object, a deliberately wrong mask and an underconstrained two-view case. For an empty intersection, report any single view whose removal would recover volume at fixed cameras. Retain the grid, resolution and support map as evidence. Surface recesses, blind holes and wall thickness need additional constraints or explicit design decisions.
4. **Editable construction.** The [rear grille trial](cube-rear.md) tests measured blade spacing and an assumed recess. Build a common shell and one corner guard next. Check how the bevel meets two panels before instancing the guard. Fit the front hub, cap, grille, side insets and base as separate parts. Sketch a profile in one view and constrain its depth from another. Make rim width, bevel radius, hub radius, recess depth, slat count and spacing editable within declared ranges. Use actual openings and relief where they affect shadows. Preserve source-view IDs on each claim and distinguish observation, inference and authored completion.
5. **Multi-view constraint solver.** Freeze the approved cameras and enumerate adjustable controls, protected parts and tolerances. Search within the evaluation and time budgets. Minimize projected contour, span and landmark errors per construction view. Reject broken contacts, invalid wall thickness, collisions or regressions on protected features. Return the best feasible alternatives and residuals. On ambiguity, retain the competing interpretations and name a useful extra view. On cancellation, conflict or no improvement, preserve the last accepted revision.
6. **Visual fidelity inspection.** Render each approved projection at the reference framing. Supply side-by-side images, overlays, contour differences, error maps and links from discrepancies to named components. Use clay, depth, normals and relighting to separate surface shape from paint or highlights. Review the worst local defect, try one bounded repair and inspect affected neighbours and the whole object. Maintain a ledger of accepted states, rejected edits and unresolved issues.

## Evaluation protocol

- **Separate fitting from evaluation.** Extract the six fit views before the builder receives images. Keep both obliques out of masks, correspondences, optimization, candidate choice and stopping decisions. An evaluator may independently fix their cameras using predeclared framing anchors on the outer shell. Exclude those anchors from scoring. Freeze the candidate before revealing results. If a builder has seen the complete sheet, label the exercise a consistency check. If a held-out result guides a later edit, use fresh views for an independent claim.
- **Test a real edit.** Perturb the hub radius, fit it back to the front ring while protecting the frame and cap, and report the change in all six projections. Try an infeasible radius and a detached corner. Confirm rejection, undo, redo, save and reopen. A wider hub can match the front while protruding too far in profile. The view report must expose that failure.
- **Record evidence by view.** Before running the trial, declare masks, visibility exclusions, landmark sets, tolerances, work limits and baseline. Report silhouette intersection over union, symmetric contour distance in source pixels, landmark reprojection error and the worst region. Normalize by object diagonal for cross-resolution comparisons. Show both baseline and candidate. A missing or uncalibrated view stays unevaluated. Establish tolerances first on known-camera synthetic fixtures and publish real-sheet results separately.
- **Keep three verdicts.** Measure geometric evidence, review artistic fidelity per [criterion](refinement.md#assess-the-artwork), then verify [assembly](assembly.md), [editability](editability.md) and [delivery](delivery.md). An aggregate gain cannot excuse a failed protected feature. Compare material readability at two distances. Reopen the GLB and the editable project separately.
- **Demonstrate autonomy.** Replay a recorded sequence on CPU with networking disabled for VRE and no model worker installed. Record build, inputs, seeds, task progress, cancellation outcome, time, peak memory, calls and failures. Repeat with two host agents using the shared CLI or MCP operations. Record their independent art decisions separately.

## Progression after the cube

The [five original art targets](reference-targets.md#five-art-targets) remain separate briefs. Each currently has a single reference. Additional views of the same subject are needed for new independent multi-view trials. Preserve the existing milestone order and use this progression to stress the new tools.

| Study | Next challenge |
|---|---|
| Mechanical Cube | Shared shell, interchangeable panels, corners, vents, fasteners and emissive insets. |
| Celestial Relic | Repeated filigree, stone seating, reflected and transmitted light. |
| Observatory Gate | Constrained openings, repeated masonry and trim following curved surfaces. |
| Ancient Automaton | Feather overlap, expressive head, pivots and mechanical contacts. |
| Stone Guardian | Anatomical volumes, muzzle and eyelid continuity, protected carved detail. |
| Abandoned Sanctuary | Architecture, foliage, water, depth layering and lighting across a scene. |
