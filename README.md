# VRE

**An AI-native environment for 3D reconstruction, creation, and artistic refinement.**

VRE is a 3D workshop designed for AI agents and human artists. An agent should be able to work from a brief or visual references, build an object from named parts, inspect the result from several angles, correct a flaw and deliver a usable asset. The artist directs the work and can review or revise individual decisions.

[Register multiple views](docs/joint-registration.md) and [draw a 3D detail directly on reference images](docs/blueprint.md) with the CLI or MCP, starting from an empty project path. A [turntable study](docs/turntable-photogrammetry.md) compares the bases that images give, from one view to 27, with a model drawn by eye.

**Status — working Rust prototype.** The current focus is on editable form and local critique (M2–M3). See [what works and what remains](docs/roadmap.md#implementation-status), [the next steps](docs/roadmap.md#next-steps) and the [quickstart](docs/quickstart.md).

---

![The Celestial Relic, Observatory Gate, Stone Guardian, Ancient Automaton and Abandoned Sanctuary rendered by VRE](docs/gallery.png)

[View the five models at full resolution](docs/benchmarks.md) · [Inspect material and lighting controls](docs/beauty.md) · [Project an editable border onto a folded banner](docs/inlay.md)

VRE rendered this gallery from the editable examples. The [reference inventory](docs/reference-targets.md) distinguishes these images from the five external art targets, records the lessons from SVG & 3D Design and lists what to inspect next on each model.

### Benchmark in progress · one object from eight views

The [Mechanical Cube plan](docs/native-multiview.md) adds a multi-view reconstruction exercise. One host agent interprets the references and directs edits. VRE [measures the hub and repeated grille edges](docs/views.md#locate-the-hub-and-grille), tests point correspondences, fits parallel cameras and estimates a [first envelope from six silhouettes](docs/views.md#build-and-inspect-the-cube-envelope) using local Rust tools. A first [editable rear grille](docs/cube-rear.md) tests the new camera solver and four geometry controls. The [six-sided prototype](docs/cube-assembly.md) joins the cassette to the case. Its [multi-view fit](docs/cube-assembly.md#fit_views) can reject a radius that improves the average while making one dimension worse. [`compare_views`](docs/views.md#measure-the-cube-assembly-against-its-views) measures the assembly against the six construction views in their own pixels, with outline, edge and part corrections. A fitted case, recessed hub and reshaped guards bring mean silhouette overlap to 0.959. Interior edge F is still 0.284. [`evaluate_views`](docs/views.md#evaluate-frozen-holdouts) scores the [two obliques](docs/cube-assembly.md#oblique-consistency-check) separately at fixed estimated poses. Both score 0.912 overlap. This path requires no additional AI model. The [roadmap](docs/roadmap.md#next-steps) separates planned work from working prototypes.

[`fit_ovals`](docs/views.md#fit-measured-ovals) now measures the hub directly on two faces. An [experimental revision](docs/cube-assembly.md#experimental-oriented-variant) improves all six construction contours but misses the oblique gate. An [optional local depth experiment](docs/depth.md) uses Depth Anything V2 Small on the six fit crops. Agents can inspect rank differences by mesh with `compare_depth`. No images leave the machine during inference.

### Revise the Observatory Gate

![Original gate, revised gate at the same camera and a second view in clay](docs/artwork/gate-revision.png)

The [gate study](docs/gate-v2.md) keeps the original PNG and both editable sources. VRE measures the passage between the piers, identifies its borders and can reject a higher-scoring edit that makes the opening less faithful. The [two-view critique](examples/gate-v2.review.json) records remaining problems with the guardians, lighting and stonework.

The [VCL 4 assembly](docs/assembly.md) checks 24 declared joints, including the mirrored hems and the meridian bearings. Its piers and towers are declared once and mirrored, the `flank` control sets how many stones repeat around the arch, and no part holds explicit triangles.

The [VCL 5 delivery example](docs/delivery.md#measuring-a-proposed-delivery) tests a proposed brief on this gate. It measures the opening and the download size, then shows which surface detail a standard viewer can lose.

### Fit the camera to an original image

[Compare the owl and its reference](docs/artwork/automaton-landmarks.png) or [repeat the five registration trials](docs/registration.md). VRE can [compare perspective and orthographic cameras](docs/perspective.md), then measure the distance between named features under a fixed view. Withheld points favor the new framing on the sanctuary and flag a regression on the pendant. A review checkpoint preserves the original PNG, editable project, decision and both camera views.

### Try a local repair

An agent can [close the review loop](docs/review-loop.md): it stores a located critique with the project, tries a correction of at most two changes that VRE refuses if it touches a protected neighbour, and restores the accepted state when a later review regresses.

In the [reference-guided brooch study](docs/refinement.md), an agent compares four changes to a stone setting. The closest image match intersects the bezel. VRE checks the actual surfaces, rejects a change to protected filigree and returns a previewable edit. [See the comparison](docs/artwork/plume-comparison.png) and [inspect the editable vector paths](docs/vector.md).

## Run VRE

From the repository root with stable Rust installed, open the editable Celestial Relic in [Studio](docs/studio.md).

```sh
cargo run --locked --features studio --bin studio
```

For a headless session, render an example and export the same assembly to glTF 2.0.

```sh
cargo run --release --locked -- render examples/automaton.json owl.png examples/automaton.camera.json
cargo run --release --locked -- export examples/automaton.json owl.glb
```

See the [quickstart](docs/quickstart.md) for project edits, camera controls, MCP, critique, depth reconstruction and tests.

## What should the first agent build?

The **Celestial Relic** is the first test. An agent should be able to change a ring's proportions while keeping its ornament aligned, inspect the silhouette and relief, undo the change and export the selected revision as a GLB. This small project tests the entire creative loop.

The **VRE Creative Language (VCL)** expresses construction as typed declarations with named parameters and dependencies. The VCL compiler in Rust translates these declarations into the same geometry operations used by the other interfaces. The first representation uses versioned JSON. The [VCL decision](docs/decisions/0002-vcl-and-inspection.md) describes the boundary and open questions.

## Two engines, one editable project

**Reconstruction** starts from images or video. It should identify objects, estimate camera positions and depth, combine views and link each reconstructed region to the available evidence. A single image leaves hidden surfaces uncertain. The agent should be able to request a better view or mark an invented completion explicitly.

**Authoring** starts from a brief, a reconstructed asset or both. It should give the agent control over proportions, silhouette, assembly, sculpting, materials and production geometry. A sculpted body, curve-based border and parametric ornament can belong to the same object. Each remains individually editable.

## Artistic quality is a core requirement

Review the result at several scales and keep artistic judgments separate from technical checks.

| Level | What VRE must help an agent control |
|---|---|
| **Design** | Concept, style, visual hierarchy, references, proportions, and design constraints |
| **Form** | Silhouette, volume, negative space, primary and secondary shapes |
| **Construction** | Components, joins, thickness, layered parts, and believable structure |
| **Detail** | Carvings, ornament, bevels, seams, damage, folds, and authored surface relief |
| **Surface** | Material identity, roughness, metallic response, color variation, and texture scale |
| **Production** | Topology, UVs, normals, baking, LODs, collisions, and export validation |

Use real geometry for details that affect silhouette, shadow or close-up readability. Check the result under different lighting and at the intended viewing distance.

## One core for agents and artists

The Rust core owns the project, scene, operations and geometry. Vision models should connect through replaceable adapters so that part IDs, provenance, uncertainty and history remain independent of the model that produced an observation.

The CLI supports headless automation. MCP is the interface for agent tools and project resources. The Rust SDK and VRE Studio should use the same domain operations. An artist should be able to inspect what an agent changed, compare revisions, undo an edit or approve a result.

## Technology direction

The Rust core, replaceable inference boundary and initial VCL approach are recorded decisions. The specific renderer, geometry libraries, model integrations and full VCL grammar are open research choices.

| Area | Initial direction |
|---|---|
| Language and core | Rust workspace |
| Inspection and desktop | Deterministic CPU views first, then evaluate wgpu for an interactive viewport |
| Automation | MCP server, CLI, Rust SDK |
| Data contracts | Versioned JSON VCL and shared typed operations |
| Project storage | Versioned project manifest, scene data, geometry assets, references, previews, and operation history |
| Geometry | Separate mesh, curve, volume/SDF, and procedural subsystems |
| Visual evidence | Native geometric analysis and agent annotations. Optional model adapters for later experiments. |
| Reconstruction | Multi-view geometry, depth estimation, segmentation, point-cloud fusion |
| Delivery | glTF/GLB first, with additional formats through import/export adapters |

## Documentation

- [Twelve capabilities](docs/vision.md#twelve-capabilities-to-develop) — product vision and examples of intended use.
- [Technical architecture](docs/architecture.md) — Rust workspace, subsystems, project model, and integration boundaries.
- [Agent interface](docs/agent-interface.md) — MCP, semantic tools, planning, inspection, transactions, and context design.
- [Visual reconstruction](docs/reconstruction.md) — images, depth, camera recovery, multi-view fusion, semantic scenes, and uncertainty.
- [Artistic authoring](docs/artistic-pipeline.md) — design language, hybrid geometry, sculpting, detail, materials, and production.
- [Roadmap](docs/roadmap.md) — milestones, deliverables, and acceptance criteria.
- [Quality and evaluation](docs/quality-and-evaluation.md) — artistic quality dimensions, diagnostics, and benchmark strategy.
- [Agent contributor guide](AGENTS.md) — working rules for coding agents contributing to this repository.
- [ADR 0001](docs/decisions/0001-rust-first-core-and-replaceable-inference.md) — why the product core is Rust-first while model inference remains replaceable.
- [ADR 0002](docs/decisions/0002-vcl-and-inspection.md) — how VCL compiles to shared operations and supports headless inspection.
- [ADR 0003](docs/decisions/0003-editable-ornament-and-surface-review.md) — editable ornament, lighting and surface selection.
- [ADR 0004](docs/decisions/0004-reference-review.md) — image comparison, geometry checks and artistic judgments.
- [ADR 0005](docs/decisions/0005-registered-references.md) — reference identity, camera estimates and portable review checkpoints.
- [ADR 0006](docs/decisions/0006-reliable-foundations-for-agents.md) — structured errors, serialized writers, the journal, declared controls and bounded agent responses.
- [ADR 0007](docs/decisions/0007-reference-to-asset-loop.md) — the reference-to-asset review loop adapted from SVG & 3D Design.
- [ADR 0008](docs/decisions/0008-vcl-expressions-and-derived-quantities.md) — VCL version 2: expressions, derived quantities and the dependency graph.
- [ADR 0009](docs/decisions/0009-stored-reviews-and-repair-passes.md) — stored reviews, the accepted baseline and bounded repair passes.
- [ADR 0010](docs/decisions/0010-perspective-and-landmark-spans.md) — perspective, landmark distances and fixed-camera edit checks.
- [ADR 0011](docs/decisions/0011-annotated-openings-and-path-arrays.md) — annotated openings in a reference and rigid copies along a curve.
- [ADR 0012](docs/decisions/0012-vcl-repetition-and-symmetry.md) — VCL version 3: repeated parts, mirrored twins, arc paths and counted controls.
- [ADR 0013](docs/decisions/0013-assembly-contacts-and-relations.md) — VCL 4 contact checks, semantic roles and per-part provenance.
- [ADR 0014](docs/decisions/0014-delivery-requirements-and-indexed-glb.md) — VCL 5 delivery briefs and indexed GLB.
- [ADR 0015](docs/decisions/0015-native-multiview.md) — a native multi-view workflow for one host agent.
- [ADR 0016](docs/decisions/0016-progress-cancellation-and-background-tasks.md) — progress and cancellation of long operations, and background tasks over the shared tools.
- [ADR 0017](docs/decisions/0017-reference-workspace.md) — a reference workspace for any number of views, from sheets or separate images.
- [ADR 0018](docs/decisions/0018-view-masks-and-outlines.md) — view masks without backdrop or soft shadows, holes, editable outlines and mirror axes.
- [ADR 0019](docs/decisions/0019-camera-hypotheses-and-view-consistency.md) — parallel camera hypotheses for any number of views, relative scale and inconsistent views.
- [ADR 0020](docs/decisions/0020-visual-hull.md) — a visual hull from approved silhouettes with per-view evidence.
- [ADR 0021](docs/decisions/0021-image-features-and-correspondence.md) — internal image features and cross-view point checks.
- [ADR 0022](docs/decisions/0022-camera-refinement.md) — refining a camera using known or triangulated points.
- [ADR 0023](docs/decisions/0023-projected-part-dimensions.md) — fitting one shared control to measured part spans in several fixed views.
- [ADR 0024](docs/decisions/0024-compare-with-reference-views.md) — comparing the project with its approved views in their own pixels: outline, edges, part moves and sizes.
- [ADR 0025](docs/decisions/0025-frozen-view-evaluation.md) — fixed framing for previews and held-out views scored under fixed poses.
- [ADR 0026](docs/decisions/0026-relative-depth.md) — relative depth from an optional local estimator, compared read-only with the visible surfaces.
- [ADR 0027](docs/decisions/0027-paired-image-features.md) — pairing the lines, ovals and parallel runs of each view with the model's render, with targets per part.
- [Measure details against the original](docs/metrology.md) — [test radial measurements](docs/metrology.md#check_face), compare features, inspect pixel-level differences and query model geometry ([ADR 0029](docs/decisions/0029-measurement-controls.md)).
- [ADR 0028](docs/decisions/0028-measured-detail-inventory.md) — building details from measured records: the original decides, code before models, five steps from one face to hidden sides.
- [ADR 0030](docs/decisions/0030-check-face-stability.md) — checking a face measurement's stability before using it.
- [ADR 0031](docs/decisions/0031-plane-from-concentric-rings.md) — a round face's plane from its sharpest concentric rings, independent of the colour threshold.
- [December 2026 audit](docs/audits/2026-12-12-audit.md) — independent verification of the prototype and the plan that followed, in French.

## Roadmap at a glance

| Stage | What the agent or artist should be able to do |
|---|---|
| M0–M1 | Save and reopen a project, build and refine the Celestial Relic through VCL, inspect it and export a GLB. |
| M2 | Create reusable tools, project drawings onto geometry, sculpt at several resolutions and direct the style of the Observatory Gate and Stone Guardian. |
| M3 | Critique and compare parallel Ancient Automaton designs using private creative memory and an attributed knowledge base. |
| M4–M5 | Reconstruct editable scenes, ask for better views, work backward from visual targets and model the physical history of a place. |
| M6 | Test what caused a visible change, prepare production assets and maintain artistic coherence across the Abandoned Sanctuary. |
| M7–M8 | Review work in VRE Studio and transfer projects between applications and machines. |

See the [implementation sequence](docs/roadmap.md#first-implementation-sequence) and [benchmark projects](docs/quality-and-evaluation.md#benchmark-projects).

## Research and interoperability references

These projects are research references and interoperability targets.

- [VGGT](https://vgg-t.github.io/) — multi-view visual geometry inference, including camera parameters, point maps, depth maps, and tracks.
- [Depth Anything V2](https://depth-anything-v2.github.io/) — monocular depth estimation, including metric-depth variants.
- [SAM 2](https://ai.meta.com/sam2/) — promptable image and video segmentation.
- [COLMAP](https://colmap.github.io/) — scriptable Structure-from-Motion and Multi-View Stereo.
- [Model Context Protocol](https://modelcontextprotocol.io/) — a standard interface for model-facing tools and resources.
- [glTF 2.0](https://registry.khronos.org/glTF/) — an interoperable runtime 3D asset delivery format.
