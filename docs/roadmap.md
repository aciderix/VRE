# VRE implementation roadmap

## 1. Strategy

Build VRE as a sequence of complete, testable capabilities. Do not attempt to implement the entire 3D industry at once.

The product's defining promise is agent-native artistic creation. The first release must prove that an agent can create and refine a meaningful asset through a reliable API, inspect what it has done, and export a useful result.

Image reconstruction is a major pillar, but it should connect to a functioning editable scene and authoring model. A depth map or point cloud demo alone is not a VRE milestone.

The roadmap is organized around outcomes and exit criteria, not calendar estimates. The scope of each milestone may be adjusted after technical spikes.

## Current implementation status

This branch is implementing the first foundation increment. The following capabilities have working code and CI coverage:
- Rust workspace and CI/release automation;
- stable entity IDs, vector/quaternion math, and affine world transforms;
- validated triangle meshes and convex profile extrusion;
- semantic asset/component scene graph;
- typed in-memory transform/name operations with undo/redo;
- versioned JSON `.vre` project save/load with validation;
- binary glTF 2.0 export preserving semantic hierarchy, local transforms, indices, and generated normals;
- CLI create, inspect, validate, OBJ, and GLB export lifecycle;
- first headless viewport renderer, component picking, and desktop inspection shell;
- transport-independent `vre-agent` inspection API and CLI JSON report with semantic hierarchy, affine world transforms, bounds, and geometry metrics;
- four deterministic diagnostic PNG captures per scene, with camera metadata and CI artifact validation;
- transport-independent `AgentSession` with preview/apply/undo/redo for asset creation, component creation, rename, translation, and transform replacement;
- bounded cuboid, convex-profile extrusion, path-swept profiles, capped revolved-profile recipes, and bicubic Bézier surface patches with stable entity IDs and session revisions;
- CLI preview/apply commands that write edited projects to an explicit output file;
- an MCP stdio server exposing project inspection, session status, operation preview/apply, undo/redo, and explicit revision-checked project saving;
- a transport-independent, bounded agent task registry with progress, cooperative cancellation, pause/resume checkpoints, and restart recovery snapshots;
- MCP background execution of bounded sequential operation batches, with task IDs, progress, cooperative cancellation, result receipts, and revision-conflict detection.

The read-only viewport, desktop viewer, inspection service, first semantic editing session, and initial MCP stdio tools/resources are implemented. Agents can read compact project summaries, full inspections, and targeted scene/node resources, discover the operation schema, preview and apply bounded operations, undo or redo them, and explicitly save with a revision check. This is still not a full agent-driven creation loop: durable task snapshot storage, automatic interrupted-batch recovery, transactional batch rollback, persistent operation journaling, SDK, richer geometry and sculpting, materials, production GPU rendering, and reconstruction workers remain unimplemented.



## 2. M0 — Architecture and engineering foundation

### Outcomes
- repository conventions and Rust workspace;
- architecture decision process;
- CI for formatting, linting, tests, and basic security checks;
- core IDs, units, error model, serialization strategy;
- initial project and scene schema;
- fixture strategy.

### Work
1. Establish Cargo workspace and minimum supported Rust toolchain.
2. Create initial project manifest and schema versioning.
3. Define stable IDs for project, scene, asset, part, operation, and task.
4. Establish coordinate, scale, and unit conventions.
5. Add tracing/logging and structured error types.
6. Define test fixtures and golden artifact storage.
7. Create ADRs for renderer, geometry data structures, operation history, and model-worker protocol.

### Exit criteria
- workspace builds on supported CI platforms;
- a project can be created, saved, reopened, and schema-validated;
- stable IDs survive save/load;
- a scene hierarchy round-trips correctly;
- core crates have no dependency on UI, MCP, or model-specific code.

## 3. M1 — Semantic scene and first agent-driven vertical slice

### Outcomes
An agent can create a small designed asset through a headless interface, inspect it, and export it.

### Work
1. Implement semantic scene graph with asset and part nodes.
2. Implement core geometry storage and a small set of useful geometry operations.
3. Add a minimal wgpu viewport and diagnostic camera controls.
4. Add operation envelope, validation, apply, history, and undo for supported edits.
5. Expose project/scene/asset inspection through CLI and MCP.
6. Add GLB export.
7. Build one reference asset workflow with multiple named components.

### Recommended demonstration asset
A designed fantasy relic or architectural prop with:
- a distinct silhouette;
- several semantic components;
- at least one layered or attached construction;
- real geometric secondary detail;
- at least one authored relief or ornamental feature;
- multiple material regions;
- clear front, side, and three-quarter inspection views.

The demonstration must be more than a cube, sphere, or texture-covered primitive.

### Exit criteria
- an agent can create a project and named asset;
- the asset has a meaningful component hierarchy;
- geometry can be modified through typed operations;
- the viewport can display shaded, wireframe, and silhouette views;
- changes can be inspected and undone;
- a valid GLB can be exported and reopened by an independent viewer;
- a test agent can complete the workflow without desktop UI automation.

## 4. M2 — Creative geometry and authored detail

### Outcomes
VRE can create and refine complex forms without reducing everything to primitive meshes.

### Work
1. Evaluate and implement core mesh data structures and operations.
2. Add curve/profile workflows for trim, borders, revolved architectural details, and repeated geometry.
3. Add SDF/volume sculpt prototype and explicit remeshing.
4. Add bevel, crease, boolean, symmetry, and controlled deformation workflows.
5. Add surface-constrained pattern and motif operations.
6. Add semantic masks and region targeting.
7. Add design briefs, shape language, and component constraints.
8. Add non-destructive or reversible feature history where practical.

### Exit criteria
- at least two geometry representations can coexist in one asset;
- an agent can add, edit, and remove a curve-based detail;
- an agent can create capped revolved-profile components with bounded tessellation;
- an agent can construct validated bicubic Bézier surface patches with explicit U/V tessellation;
- an agent can sculpt or blend a volume and convert it to a mesh with stated settings;
- detail operations can target a component or surface region;
- previews show the effect before commit for selected operations;
- tests cover geometry validity, scale, and representation conversion.

## 5. M3 — Agent-native interaction and context quality

The first MCP stdio transport now exposes the shared agent session through tools. This milestone improves context quality and makes agent access reliable and expressive enough for complex workflows.

### Work
1. Add MCP subscriptions/resource update notifications and capability/version negotiation around the implemented project, scene, and node resources.
2. Extend the implemented project/scene inspection report with focused asset queries, on-demand geometry detail, and explicit diagnostic findings.
3. Add plan/preview/apply flow for costly and destructive work.
4. Add task IDs, progress, cancellation, and error recovery. The initial MCP
   worker executes bounded sequential semantic-operation batches with safe
   cancellation boundaries and session-revision conflict detection.
5. Add structured diffs and revision checkpoints.
6. Add tool capability discovery and version negotiation.
7. Evaluate with at least two distinct agent clients or model families.
8. Measure tool-call efficiency and context size.

### Exit criteria
- agents can discover operations and schemas without repository-specific hidden knowledge;
- common operations return stable IDs and bounded responses;
- long jobs expose progress and safe cancellation;
- destructive edits respect project policy;
- agent evaluations are repeatable and report task success, failures, retries, and context use.

## 6. M4 — Visual reference and reconstruction foundation

### Outcomes
Images become useful geometric and semantic evidence inside a VRE project.

### Work
1. Implement reference asset management and metadata.
2. Add segmentation adapter and mask editing/inspection.
3. Add monocular depth adapter with explicit relative/metric semantics.
4. Add multi-view camera and geometry adapter (VGGT or another evaluated backend).
5. Add COLMAP-style SfM/MVS integration as an alternative/fallback where appropriate.
6. Implement point-cloud storage and visualization.
7. Implement camera and point-cloud alignment/fusion.
8. Preserve source-view evidence and provenance.
9. Add uncertainty records for components and regions.

### Exit criteria
- single-view input produces visible-region geometry hypotheses and explicit unknown regions;
- multi-view input can recover camera relationships and produce a fused geometry hypothesis on supported fixtures;
- relative depth is never mislabeled as metric depth;
- source views remain linked to generated geometry;
- observed, inferred, and completed regions can be inspected separately;
- failures and unsupported capture conditions generate useful diagnostics.

## 7. M5 — Semantic scene reconstruction and active feedback

### Outcomes
Reconstruction becomes a scene/asset workflow rather than a collection of maps.

### Work
1. Build semantic object and part decomposition.
2. Estimate object relationships and transforms.
3. Connect reconstruction results to Authoring Engine components.
4. Support explicit hidden-region completion as a design operation.
5. Add cross-view consistency checks.
6. Add camera coverage and missing-view diagnostics.
7. Prototype active view suggestions based on uncertainty.
8. Build scene reconstruction evaluation fixtures.

### Exit criteria
- a multi-object scene can be represented as named objects with transforms and relationships;
- a reconstructed object can be edited by part without rebuilding the entire scene;
- uncertainty is localized to claims or regions;
- the system can recommend a useful additional view for selected ambiguity cases;
- reconstruction outputs pass through the same authoring and export pipeline as created assets.

## 8. M6 — Artistic refinement and production pipeline

### Outcomes
Assets can move from high-detail authoring to a production-oriented deliverable.

### Work
1. Expand PBR material model and layered material authoring.
2. Add UV unwrapping and packing operations.
3. Add retopology/decimation pipeline with preserved source geometry.
4. Add normal, AO, curvature, and supported texture baking.
5. Add LOD generation and collision proxy workflows.
6. Add material and topology diagnostics.
7. Add camera-based artistic review and quality reports.
8. Add asset variants and branch/merge workflows.

### Exit criteria
- assets can retain a high-detail source and produce a lower-cost delivery mesh;
- UV and normal validation identifies known failure fixtures;
- materials export correctly to supported GLB material features;
- turntables and diagnostic views are generated headlessly;
- the quality report separates artistic, geometric, and production readiness.

## 9. M7 — Desktop authoring experience

### Outcomes
Artists can visually review, guide, and refine the same project that agents operate.

### Work
1. Improve scene hierarchy and asset browser.
2. Add reference boards and synchronized views.
3. Add component/region selection and direct manipulation.
4. Add operation preview and history UI.
5. Add material/lighting review tools.
6. Add task/job monitor and diagnostics panel.
7. Add keyboard accessibility, responsive layouts where appropriate, and useful defaults.
8. Add crash recovery and project autosave.

### Exit criteria
- the desktop uses the same scene and operation model as the agent API;
- a human can review, adjust, and approve agent changes;
- opening a project does not require network access for core functionality;
- long operations provide visible progress and recovery behavior.

## 10. M8 — Interoperability and ecosystem

### Outcomes
VRE becomes a reliable component in wider 3D production workflows.

### Work
1. Harden GLB export with materials, UVs, texture resources, and conformance fixtures; add GLB import and metadata round-tripping.
2. Add prioritized external formats through adapters.
3. Add plugin/capability discovery with versioned contracts.
4. Improve worker installation and model management.
5. Add reproducible project packaging and dependency reports.
6. Document extension APIs and publish example integrations.
7. Add CI fixtures for supported importers/exporters.

### Exit criteria
- supported formats have conformance fixtures;
- plugins cannot silently corrupt project data;
- project packages identify external model/runtime requirements;
- third-party agents can use documented APIs without private implementation details.

## 11. Evaluation program

Every milestone should be measured with a stable task suite.

### Artistic benchmark set
- a layered fantasy weapon or relic;
- a carved stone architectural prop;
- an organic sculpted bust or creature part;
- a mechanically assembled object;
- a small multi-object scene.

### Reconstruction benchmark set
- single image with hidden-side ambiguity;
- multi-view object with overlapping views;
- textureless object;
- reflective object;
- architectural scene with repeated structures;
- scene with known scale and camera calibration.

### Metrics
- visual quality reviewed at macro, meso, and micro scales;
- semantic component completeness;
- editability and hierarchy quality;
- topology and export validity;
- cross-view geometry consistency;
- uncertainty/provenance correctness;
- task success rate for agents;
- tool calls, retries, and context size;
- compute, memory, and elapsed time.

Do not collapse artistic and technical quality into a single score. Keep benchmark renders and human review notes alongside numerical metrics.

## 12. Deferred until justified

The following are valuable but should not block the first usable product:
- training a proprietary general-purpose 3D foundation model;
- complete support for every DCC file format;
- full character rigging and animation suite;
- photorealistic material capture at scale;
- distributed multi-agent orchestration inside VRE;
- real-time collaboration across multiple machines;
- fully automatic perfect reconstruction from one image.

## 13. Release gates

A feature is not complete because an API exists. It is complete when:
- its contract is documented;
- it has unit and integration tests;
- its outputs can be inspected;
- failure modes are reported;
- it participates in project history;
- it has an agent-facing description and example;
- it works through headless automation where appropriate;
- it preserves project integrity on cancellation and error.

The roadmap should be revised based on measured prototypes, not on the number of features added.