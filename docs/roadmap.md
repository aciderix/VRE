# VRE implementation roadmap

The first demonstration asks an agent to build the **Celestial Relic**, inspect its work, fix a visible weakness and export an editable assembly. Each milestone below describes a target and a test for leaving it. See the [quickstart](quickstart.md) for what runs today.

[Foundations](#m0-foundations) · [First asset](#m1-first-asset) · [Creative tools](#m2-creative-tools) · [Agent workflows](#m3-agent-workflows) · [Visual evidence](#m4-visual-evidence) · [Reconstruction and design](#m5-reconstruction-and-design) · [Production](#m6-production) · [Studio](#m7-studio) · [Interoperability](#m8-interoperability)

The [native multi-view plan](native-multiview.md) adds an eight-view mechanical cube to M2–M6. The original milestones, five art studies and exit tests remain in force. [ADR 0015](decisions/0015-native-multiview.md) makes the host agent and VRE's local CPU tools sufficient for the planned reference workflow. Optional inference research can follow the native benchmark.

## Implementation status

The current work concentrates on M2 and M3. Several later capabilities have narrow prototypes. This table records what can be exercised on the workshop branch. The exit tests below still apply to each milestone.

| Stage | Available evidence | What remains to demonstrate |
|---|---|---|
| M0–M1 | [Versioned projects, VCL, CLI and MCP](quickstart.md), previews, linear undo, [Celestial Relic](relic.md), CPU views and GLB export. [Structured error codes, serialized writers, a journal and tested migrations](decisions/0006-reliable-foundations-for-agents.md), now in project format 3. CI on Linux, macOS and Windows with the minimum Rust version, full-resolution tests, property tests and Khronos validation of the exported GLBs | Incremental compilation from the [dependency graph](decisions/0008-vcl-expressions-and-derived-quantities.md). Session replay beyond the 32-state window. Controlled artistic comparison. |
| M2 | [Profiles, curved surfaces and implicit volumes](geometry.md), [vector paths](vector.md), [projected trim](inlay.md), masked vertex strokes, [surface measurements](refinement.md#measure-a-contact), [declared controls](quickstart.md#declare-a-control) with unit, range and purpose, an [editability budget](editability.md) and [assembly checks](assembly.md) | Persistent attachment, multiresolution sculpting, detail preservation across conversions and tested reusable tools with budgets. The [revised gate](gate-v2.md), written in VCL 4, passes the editability budget. The six original studies still fail at least one check. |
| M3 | [Variant exploration](review.md), [local memory](library.md), [guarded trials and two-view assessment](refinement.md), [portable checkpoints](registration.md#save-and-reopen-a-review), [bounded responses and a shared tool layer for MCP and the CLI](quickstart.md#connect-an-agent), journal attribution and call telemetry, [stored located reviews, regressions against the accepted review and bounded repair passes](review-loop.md) | Branches, independent critique across views, links between stored reviews and checkpoints, cancellable tasks and evaluations with two agent clients. |
| M4–M5 | [Single-image landmark fitting](registration.md), [perspective and proportion checks](perspective.md), [prepared camera, mask and depth observations](quickstart.md#reconstruct-from-measured-or-estimated-depth), [bounded parameter trials](refinement.md#compare-a-png), [patina](aging.md), [reference workspaces, silhouettes, parallel cameras and visual hulls](views.md), [internal features and point correspondence](views.md#measure-internal-features), [pose and lens trials](views.md#refine-one-camera), [editable rear grille](cube-rear.md) | Refine multiple cameras jointly, fit components across views and evaluate withheld views. Optional adapter comparisons follow the native baseline. |
| M6 | [Material review](beauty.md), [topology checks, UVs, ambient accessibility, indexed GLB and measured delivery reports](delivery.md) | Retopology, transferable detail maps, richer optical response and independent production review. |
| M7–M8 | [Studio inspector, edit preview and recovery](studio.md), static GLB re-import within both VRE profiles | Integrated reference and task review, wider interchange and portable project handoff. |

## Next steps

The [December 2026 audit](audits/2026-12-12-audit.md) and [ADR 0007](decisions/0007-reference-to-asset-loop.md) set this order. Each step ends with a tested deliverable before the next begins.

1. **Measure editability.** *Done:* the [`editability` report](editability.md) measures raw triangle data, driven parts, duplicated shapes and inert controls against benchmark limits. All six studies fail at least one check; the baseline is recorded.
2. **VCL v2 expressions.** *Done:* [expressions, derived quantities with optional range constraints, and a dependency graph](decisions/0008-vcl-expressions-and-derived-quantities.md) behind the `affects` tool. Version 1 documents upgrade with an explicit `upgrade` change.
3. **Close the review loop.** *Done:* [reviews are stored with the project](review-loop.md) as located critiques; later reviews are compared with the last accepted one, and acceptance is refused on a regression. A repair pass holds a hypothesis and one or two changes, is checked at the review's fixed cameras before it commits, and leaves the last good state untouched when a check fails; `revert` restores the accepted state ([ADR 0009](decisions/0009-stored-reviews-and-repair-passes.md)).
4. **Rebuild the Observatory Gate in VCL.** *Done:* the [revision](gate-v2.md) passes the engineering checks with 24 active controls, ten derived quantities, paired supports and six path arrays, and holds no explicit triangles. [VCL version 3](decisions/0012-vcl-repetition-and-symmetry.md) states its mirrored piers and towers and its repeated arch stones; a parametric `relief` shape builds its faceted ornaments. A first VCL 3 rebuild of the original study tested the language before its constructions moved into the revision. The [review](../examples/gate-v2.review.json) remains open: improve one heraldic guardian in context before repeating it, check the tucked foreleg and seat, then revisit the lantern glass and worn paving. Repeating the ivy leaves along their stems would remove about 400 declarations.
5. **Semantic parts and relations.** *Done.* [VCL 4](decisions/0013-assembly-contacts-and-relations.md) binds declared joints, semantic roles and per-part provenance through repetitions, mirrors and the static GLB round trip. [Assembly previews](assembly.md) measure each relation before committing. Repair protects existing joints. `settle` follows moving supports and placed all 56 floating fallen leaves on the gate. All 24 declared gate joints pass. Open art work includes attaching 21 vine leaves to stems and separating four falling leaves and six drops from the sanctuary geometry. Keep the two examples as regression cases until corrections are measured. Review the 22 unexplained floating parts in the sanctuary, including the pendulum 43 cm from any part.
6. **Requirements and delivery.** *Done.* [VCL 5 delivery checks](delivery.md#measuring-a-proposed-delivery) measure saved or proposed edits, reopen the GLB and block exports outside the brief. The gate keeps 223,392 triangles in both profiles. The indexed version takes 9,820,680 bytes without UVs against 24,784,072 with the atlas. A fixed-camera sheet shows the loss of procedural grain. External viewer and artistic review remain separate.
7. **Task progress and cancellation (M3).** *Done:* [ADR 0016](decisions/0016-progress-cancellation-and-background-tasks.md). `compare` with trials, `explore`, `assembly` and a probed `editability` report steps and stop at the next step when cancelled. MCP keeps request order while it answers `ping`, applies `notifications/cancelled` and sends `notifications/progress`. `start`, `task` and `cancel` run read-only tools in the background and report a result as stale once the project moves on. Tests cancel the gate's four-trial comparison mid-run, find the project unchanged, run it again and refuse an edit planned at its revision. They also stop an export process and find no output.
8. **Reference workspace (M4).** *Done:* [reference views](views.md) and [ADR 0017](decisions/0017-reference-workspace.md). A workspace holds any number of views from sheets or separate images. Each view keeps its window in source pixels, role, orientation, visibility and landmarks. Every read checks the original bytes against their digests. `detect_views` proposes panels in reading order and handles unequal rows and missing panels. It finds the cube sheet's eight panels. `views_edit` refuses empty, out-of-bounds and duplicate crops and journals what each correction replaced. `view_image` returns a crop with its transform. Tests cover twelve and thirty-two panels, a corrected crop, a missing panel and landmark round trips.
9. **Geometric vision (M4).** *Started:* [`view_mask`](views.md#measure-a-views-subject) ([ADR 0018](decisions/0018-view-masks-and-outlines.md)) extracts each view's mask by growing the backdrop from the window's border, opens holes against a smooth backdrop model, traces editable outlines and proposes mirror axes. On calibrated beauty renders it matches exact coverage to 0.964–0.984 intersection over union, ground shadows excluded and the gate's passage open. The cube's eight sheet outlines are approved and stored. [`fit_cameras`](views.md#fit-cameras) ([ADR 0019](decisions/0019-camera-hypotheses-and-view-consistency.md)) fits parallel cameras and the subject's relative box to any number of views. It reports unobserved sides, keeps the scale relative and flags inconsistent views. It finds that the cube sheet is not drawn at one scale. [`view_features`](views.md#measure-internal-features) now measures lines, quadratic Béziers, circles, ellipses and regularly spaced parallel strokes. [The cube trial](views.md#locate-the-hub-and-grille) finds the hub within a pixel of the manual landmark and grille edge periods near 21 pixels. `fit_cameras` can test one proposed correspondence and reproject its inferred position ([ADR 0021](decisions/0021-image-features-and-correspondence.md)). [`refine_camera`](views.md#refine-one-camera) tests orientation and lens for one target against multiple model or triangulated points ([ADR 0022](decisions/0022-camera-refinement.md)). Next test joint pose refinement and repeated motifs beyond parallel edges.
10. **Volume reconstruction (M4–M5).** *First prototype complete.* [`visual_hull`](views.md#reconstruct-a-visual-hull) intersects approved silhouettes, excludes incomplete views, diagnoses inconsistent evidence and proposes a reversible inferred surface. [ADR 0020](decisions/0020-visual-hull.md) records the synthetic validation. The [cube envelope](views.md#build-and-inspect-the-cube-envelope) leaves the grille recesses filled. Use the measured spacing and a separate depth constraint when authoring louvers.
11. **Editable parts and inverse design (M2, M5).** *Started.* The [rear grille](cube-rear.md) uses measured screw positions and blade pitch with inferred depths. Its four controls passed assembly checks at their limits. The [first assembly](cube-assembly.md) adds the shared shell, eight corner guards, the hub and all remaining faces. [ADR 0023](decisions/0023-projected-part-dimensions.md) introduces a bounded control fit with checks on each measured axis, protected meshes and optional assembly checks. [`compare_views`](views.md#compare-the-project-with-its-views) ([ADR 0024](decisions/0024-compare-with-reference-views.md)) renders the project in each approved view's own pixels. It measures the outline, the interior edges and every visible part's shift and size, confirms moves across views and, once the outline is close, proposes them as one previewable edit. The [fixed comparison](cube-assembly.md#fixed-frame-comparison) now scores 0.959 overlap, 3.637 px contour RMS and 0.284 edge F. Local moves require agreement from every affected mesh and a compiled preview that preserves neighbours. [`fit_ovals`](views.md#fit-measured-ovals) now binds an edit proposal to measured ellipses across views. The [oriented trial](cube-assembly.md#experimental-oriented-variant) improves top and base but misses both oblique gates. With `match_features` ([ADR 0027](decisions/0027-paired-image-features.md)), each view also pairs its lines, ovals and parallel runs with the render's, and gives per-part shifts and size ratios. On the cube's front, the octagonal frame is about 14% too narrow. Next isolate side assignment from geometry changes, test projection against independent landmarks, and add clearance and joint constraints.
12. **Multi-view inspection and delivery (M3–M6).** *Started.* [ADR 0025](decisions/0025-frozen-view-evaluation.md) separates construction from frozen evaluation. The [first consistency check](cube-assembly.md#oblique-consistency-check) covers both obliques at fixed estimated poses. Both lost a little overlap. Undo and indexed GLB checks passed. Obtain fresh views for an independent test and measure landmarks with calibrated cameras. Replay the native workflow without model workers. A separate [local depth trial](depth.md) compares relative order on six construction crops. Next test predicted ordering on known relief and against native measurements before proposing edits. The optional worker registry and protocol remain research.
13. **Measured detail inventory (M4–M5).** *Started.* [ADR 0028](decisions/0028-measured-detail-inventory.md): agents build details only from measured records and check each one against the render. The [relic test](../references/generated/README.md#test-on-the-relic) found the model's sunburst, setting and stone wrong while its outline matched at 0.876 IoU. Five steps, each with a tested tool: measure a visible face, compare record by record, trace relief and engravings, segment parts and complete repeats by symmetry, then score generated views as witnesses for hidden faces. Geometry comes first; light local models are optional adapters that never measure alone.

    [Measurement controls and local inspection](metrology.md) now cover tilted circular targets, named radial comparisons and mesh measurements. [Stability checks](metrology.md#check_face) now test the influence of colour thresholds and held-out rim marks ([ADR 0030](decisions/0030-check-face-stability.md)). Next, use independent landmarks to constrain pose, fit polygon and profile parameters under constraints, trace engraved paths at native resolution, and persist the inventory with source and pose invalidation. Extend the controls to known non-circular relief, occlusion and independent views before testing segmentation or normals workers. [ADR 0029](decisions/0029-measurement-controls.md) records the experiments and adoption criteria.

14. **Reference-first drawing (M4–M5, current priority).** [ADR 0032](decisions/0032-reference-drawing.md) and [first working study](blueprint.md). Start each new reconstruction from evidence and a registered drawing. Test the following in order before resuming the complete Guardian.
    1. *First study complete.* [Joint camera and landmark registration](joint-registration.md) fits scales, offsets, orientation and a shared perspective term across seven generated views. Next support partial tracks around the full orbit and quantify camera uncertainty. Preserve the separate evaluation set.
    2. Extract part boundaries, internal ridges, repeat spacing and colour regions before meshing. Match tracks across views with epipolar constraints, visibility and confidence intervals. Check variation across thresholds.
    3. Combine tracks with silhouette bounds. Test optional relative depth against triangulated anchors and report ambiguous recesses, reflective surfaces and conflicts. Keep unresolved areas explicit.
       *Dense test done:* the [turntable photogrammetry study](turntable-photogrammetry.md) carves the silhouette hull with plane-sweep stereo from the 27 fit views. On the held-out views it keeps the hull's outline (IoU 0.917 against 0.924) and predicts images better (NCC 0.351 against 0.275). The hand-made Guardian reaches 0.657. Relative depth correlates at 0.61 with stereo depth and damages the result when used as geometry. A lathe measured from the silhouettes fits the pedestal at 0.982.
    4. Generate linked editable sections and curves with continuity, edge thickness and mounting constraints. Carry the source tracks through edits. Separate material colour from illumination and test texture transfer across views.
    5. Build eye, ear, muzzle, collar and disc studies from those drawings. Evaluate frozen geometry and local detail on separate views. Assemble the full Guardian only once local and whole-object registrations agree.

### Artistic tools alongside the cube

Advance these tools against concrete defects in the [six-study progression](native-multiview.md#progression-after-the-cube). Use each new feature on one representative part before repeating it.

- **Surfaces and sculpture (M2).** Constrain profiles across views. Add multi-profile lofts, offsets, hollowing, adaptive fillets and continuity checks, then test NURBS and Bézier joins. Develop local remeshing, multiresolution SDF and mesh brushes, curve-guided deformation and anatomical masks. Protect eyelid contact and carved details through a coarse edit.
- **Ornament (M2–M3).** Keep filigree, interlacing, engraving and stone settings attached during edits. Vary feathers, scales, petals and leaves using curvature and spacing rules. Verify overlap and relief from an oblique angle.
- **Materials and rendering (M6).** Test layered PBR, brushed-metal anisotropy, patina, refraction and dispersion under controlled lighting. Compare native progressive ray tracing to the current renderer for a fixed time budget. Check which details survive delivery.

The experiments below remain relevant to these steps:

- **Register evidence and intent (M3–M4).** The [five source records](reference-targets.md) link original PNGs, rights notes, crops, mask modes and named landmarks. [Checkpoints](registration.md#save-and-reopen-a-review) retain a revision, two renders and a decision. Link several checkpoints to a project and carry forward reviewed grades and unresolved findings.
- **Estimate framing and part relationships (M4–M5).** [Initial results](registration.md#five-independent-trials) show lower check-point errors on four studies. The sanctuary regressed and the gate reached an angle bound. The [constrained camera study](perspective.md) reduces the sanctuary error and records a rejected lens on the pendant. Next inspect the spacing of the pavilion lanterns and owl eyes across views, keeping the camera fixed during each edit. Test a held-out view of the same subject before claiming multi-view recovery.
- **Improve organic shape and connections (M2).** Deform the guardian's brow while retaining eyelid contact, expression and inlay. Repeat the attachment test on a folded gate banner. Inspect the hidden side and test joint and containment failures across an assembly.
- **Separate geometry, material and lighting (M6).** Relight the jewel, enamel, fur, foliage and water studies. Check which detail survives a clay pass, which depends on illumination and which transfers through export.
- **Evaluate autonomous review (M3–M6).** Compare an agent's localized observations with independent blind reviews on the five studies and a new brief. Report missed defects, regressions and disagreements by criterion. Use the tool-call telemetry to report calls, retries and response sizes.

## First implementation sequence

1. Record the architectural decisions, first brief and [evaluation procedure](quality-and-evaluation.md#benchmark-projects).
2. Establish the Cargo workspace, toolchain and continuous integration.
3. Save and reopen a versioned project with a semantic scene and stable identities.
4. Compile VCL declarations to typed operations. Record their dependencies and history.
5. Produce real geometry for an assembly with distinct parts, relief and material regions.
6. Render diagnostic views and connect spatial queries to the visible parts. Evaluate a viewport separately.
7. Expose the same creation, inspection and edit operations through CLI and MCP.
8. Build the Celestial Relic from its brief without desktop automation.
9. Evaluate the result, correct one weakness, compare revisions, test undo and reopen the GLB independently.
10. Expand the creative tools against the next benchmark projects.

The [Rust and inference decision](decisions/0001-rust-first-core-and-replaceable-inference.md) and [initial VCL decision](decisions/0002-vcl-and-inspection.md) define the starting architecture. Later milestones describe capabilities to validate. Specific libraries, model providers, a complete language grammar and experimental optimization techniques require evidence from prototypes.

## M0 Foundations

- **M0.1 Engineering and provenance.** Define the minimum Rust version, formatting, lint, test and security checks. Document units, axes, scale, structured errors and tracing. Set up fixtures and reference outputs. Record source identity, revision and provenance from the first project.
- **M0.2 Editable project.** Assign stable IDs to projects, scenes, assets, parts, operations and tasks. Separate spatial hierarchy from parameter dependencies. Add a versioned manifest, scene serialization, atomic writes, explicit schema migrations, a journal and undo. Specify how to recover from failed writes.
- **M0.3 Declarative VCL.** Validate typed JSON, resolve references, reject cycles and compile a dependency graph into shared operations. Keep the source editable and associate generated parts with their inputs. Evaluate a text syntax later.

**Exit test.** Build on supported CI platforms. Round-trip a scene and its dependencies with stable IDs. Migrate a known fixture, reject an unsupported version safely and undo an edit. Invalid input or an interrupted write leaves the previous project readable. The core works independently of the UI, transports and inference.

## M1 First asset

- **M1.1 Parametric construction.** Build a layered assembly with named parts, adjustable proportions, actual raised or recessed detail and several material regions. Make the effect of at least one parameter visible across related parts.
- **M1.2 Spatial perception.** Generate reproducible CPU views with fixed cameras. Test a minimal wgpu viewport, camera controls, picking, visibility, occlusion, distances and intersections. Map findings to part IDs. Distinguish intended contact from accidental overlap.
- **M1.3 Agent loop.** Use CLI and MCP to read the brief, create the Celestial Relic, inspect its hierarchy, critique a specific region, preview a correction, apply it, compare, undo and export. Start the [controlled evaluation](quality-and-evaluation.md#review-procedure) here.

**Exit test.** An agent completes the loop without UI automation. Inspect shaded, wireframe, silhouette and clay views from the front, side and three-quarter cameras plus a detail crop. Show a meaningful change, verify undo and reopen the selected revision's GLB in an independent viewer with its hierarchy and materials intact.

## M2 Creative tools

**Current implementation.** [Curved patches, oriented profiles, bevels and repeated motifs](geometry.md) extend VCL. An agent can [project, preview and undo a border](inlay.md) on the gate. [Studio lighting and material controls](beauty.md) support close inspection. The [five example assemblies](benchmarks.md) test authored assets, editing and static delivery. [ADR 0003](decisions/0003-editable-ornament-and-surface-review.md) records the distinction between editable geometry, picks and lighting.

[Editable vector paths](vector.md) add tapered filigree and curved relief to the construction tools. A [pairwise measurement](refinement.md#measure-a-contact) locates the nearest points of actual triangle surfaces.

**Next checks.** Keep projected marks attached through shape changes, preserve local detail during coarse sculpting and extend pairwise surface tests to whole-assembly joint and containment checks. Extend material work toward transferable texture maps and review hidden surfaces, contact shadows and finish under several light directions. The visual targets remain subject to artistic review.

- **M2.1 Hybrid geometry.** Combine polygon and subdivision meshes, curves and profiles, parametric features and sculptable volumes or signed distance fields. Test bevels, creases, booleans, symmetry and deformation. Recompute affected dependencies, preserve originals and report conversion settings and approximation errors.
- **M2.2 Agent-created tools.** Compose existing operations into named, versioned VCL recipes. Declare inputs, capabilities and budgets. Validate and test a recipe on a fixture before reuse. Enforce permissions and quotas during execution.
- **M2.3 Sketch-to-Geometry.** Project strokes, masks and annotations from a recorded camera onto selected surfaces. Resolve depth and occlusion, cross-check other views and preview an editable curve, cut or relief.
- **M2.4 Multiresolution sculpting.** Separate large deformations from local detail, protect selected regions and preserve part identity through subdivision, remeshing and conversion.
- **M2.5 Art direction.** Attach design rules, silhouette goals, focal areas, motif families, detail budgets and explicit exclusions to the brief. Apply rules across parts and report conflicts.

**Exit test.** Edit and remove a projected border on the **Observatory Gate** without touching the occluded side. Change the **Stone Guardian** at coarse scale while retaining a protected carving. Check two coexisting representations, a volume-to-mesh conversion, dependency updates and a recipe that fails safely when over budget.

## M3 Agent workflows

**Implemented first loop.** [Reference-guided refinement](refinement.md) locks the camera, measures discrepancies in named regions, compares proposed edits with protected crops and contact constraints, and enforces a reviewer-supplied rubric in two views. [ADR 0004](decisions/0004-reference-review.md) records the boundaries of that evidence.

**Next checks.** Connect the [review checkpoints](registration.md#save-and-reopen-a-review) across revisions. Track accepted views, grades and rejected changes by feature. Recheck each correction against neighboring features, occluded geometry and alternative lighting. Test on independent briefs and compare whether the revisions improve artist evaluations.

- **M3.1 Shared API.** Stabilize capability discovery, version negotiation, compact summaries, resource handles, plans, previews, transactions, diffs, checkpoints and task progress. Exercise cancellation, retry and recovery through two distinct agent clients or model families.
- **M3.2 Autonomous critique.** Separate reviews of composition, construction, materials and technical quality. Require localized evidence, a proposed correction, a comparison and a stopping condition. Keep disagreements available for human judgment.
- **M3.3 Parallel exploration.** Fork isolated alternatives from a common revision. Vary design hypotheses, hold comparison conditions fixed and track cost, diversity and rejected directions. Keep a selected branch editable.
- **M3.4 Creative memory.** Keep project decisions, artist preferences, failed attempts and their rationale private to their scope. Allow inspection, correction and removal.
- **M3.5 Knowledge base.** Index licensed references on architecture, anatomy, natural forms, materials and fabrication. Surface source and license information with retrieved guidance. Keep private project history separate.

**Exit test.** Compare distinct **Ancient Automaton** designs and improve a selected assembly. Verify repeatable critique, bounded context, safe cancellation, branch isolation, source attribution and absence of private recall in a second project. Record calls, failures, retries and cost.

## M4 Visual evidence

**First prototype.** [Camera registration](registration.md) compares parallel and perspective views from agent-supplied correspondences and checks original image identity. The five artworks depict separate subjects. They provide no multi-view calibration.

Register immutable images, contact sheets, video frames, masks, calibration, capture conditions and rights. Prioritize geometric analysis, agent annotations and silhouette intersection. Align, visualize and fuse prepared depth or point clouds while retaining source links and uncertainty by region. Keep comparisons with VGGT, COLMAP and depth or segmentation adapters optional and separate from the exit test.

**Exit test.** A single view leaves hidden areas explicit and relative depth unscaled. Overlapping views recover camera relationships and a fused hypothesis. Inspect observed, inferred and completed regions independently. Report missing scale, poor overlap, reflections, repeated structures or low texture when they compromise the result.

## M5 Reconstruction and design

- **M5.1 Semantic reconstruction.** Identify parts, support, containment, adjacency and transforms. Compare views, flag contradictions, rank useful additional views and turn hidden-region completion into an explicit authoring operation.
- **M5.2 Inverse design.** Search editable parameters for a target silhouette, proportion, layout or visual effect under hard constraints. Compare candidates across views. Investigate differentiable rendering only if it improves on the measured search baseline.
- **M5.3 World logic.** Use support, exposure, use, age and repair history to explain construction, damage and wear. Mark invented history as designed and keep competing interpretations available.

**Exit test.** Edit one part of a reconstructed scene and export it through the same authoring pipeline. Demonstrate a useful next view, measure improvement against a target in a held-out view and report unresolved ambiguity or an infeasible constraint.

## M6 Production

- **M6.1 Materials and visual causality.** Develop layered PBR materials, lighting and diagnostic passes. Isolate geometry, material and lighting changes with controlled renders to test explanations for a visual defect.
- **M6.2 Delivery and revisions.** Preserve high-detail sources. Add UV unwrapping and packing, retopology, decimation, normal, ambient occlusion and curvature baking, LODs, collision proxies and export checks. Merge selected parts across branches with dependency and conflict checks.
- **M6.3 Art direction across a world.** Carry shape, material, scale, narrative and motif rules across the **Abandoned Sanctuary**. Test a solstice projection as an optional inverse-design experiment.

**Exit test.** Produce a lower-cost GLB with validated UVs, normals and supported materials. Catch known bad fixtures. Generate headless turntables and before/after views. Report artistic, geometric and delivery judgments separately. Verify that a merged part preserves unrelated edits and the source sculpt remains editable.

## M7 Studio

Build **VRE Studio** on the shared operations. Add a scene and asset browser, synchronized reference views, component and region selection, direct manipulation, preview and history, material and lighting review, a task monitor and diagnostics. Include keyboard access, adaptable layouts, autosave and crash recovery.

**Exit test.** Open a project offline, review and adjust an agent edit, approve or undo it, cancel a job and recover the last consistent revision. Verify the same scene from the CLI.

## M8 Interoperability

Harden glTF/GLB round trips and metadata handling. Prioritize other formats through adapters with conformance fixtures. Document SDK and plugin contracts, capability discovery and example integrations. Package portable projects with source, rights, model and runtime dependency reports. For optional integrations, improve worker installation and version checks.

**Exit test.** Transfer a project to a clean machine. Detect missing dependencies, verify supported formats in CI, isolate a failing extension and let a third-party agent use documented operations without private knowledge.

## Release gates

Run the [benchmark suite](quality-and-evaluation.md#benchmark-projects) as each capability becomes relevant. Retain reports, assets, annotated renders and history. Every release needs documented contracts and examples, unit and integration tests, inspectable results, actionable errors, safe cancellation and reproducible headless workflows where applicable.

Keep proprietary foundation-model training, universal format coverage, full character rigging and animation, large-scale photorealistic material capture, distributed agent orchestration and real-time collaboration outside the initial milestones. A single photograph always leaves some geometry uncertain.
