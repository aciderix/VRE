# Technical architecture

The [quickstart](quickstart.md) covers the runnable prototype. This document describes the target architecture. The [roadmap](roadmap.md) gives the order of implementation and acceptance tests.

## 1. Architectural intent

VRE is a Rust-first application with a modular core. [ADR 0015](decisions/0015-native-multiview.md) places native multi-view reconstruction before optional model integration. The host agent labels features and judges the design. VRE owns local image measurements, camera hypotheses, silhouette fusion, constrained optimization and inspection.

Rust owns the project model, scene graph, geometry orchestration, typed operations, history, validation, storage, agent interfaces, CLI, and desktop host. Specialized machine-learning models may initially run in isolated workers or external runtimes. Their outputs cross a versioned boundary and do not become the canonical project representation.

The architecture must support three execution modes over the same core:

1. **Interactive desktop:** viewport, asset inspection, art direction, and manual intervention.
2. **Headless automation:** CLI and batch pipelines without a visible window.
3. **Agent service:** MCP and SDK access to the same operations, with task progress and structured results.

Each interface uses the same Rust operations. An edit made through MCP must have the same meaning, history and diagnostics when inspected from the CLI or desktop.

## 2. System layers

```text
+------------------------------------------------------+
|                  External consumers                  |
|          AI agents · CLI scripts · artists           |
+-------------------------+----------------------------+
                          |
+-------------------------v----------------------------+
|                   Interface layer                    |
|            MCP server · CLI · Rust SDK                |
+-------------------------+----------------------------+
                          |
+-------------------------v----------------------------+
|                  Agent operation API                 |
|   schemas · plans · previews · transactions · diffs   |
+-------------------------+----------------------------+
                          |
+-------------------------v----------------------------+
|                  Application domain                  |
| projects · scenes · assets · parts · references       |
| operation history · task graph · provenance          |
+----------+----------------+--------------------------+
           |                |
+----------v----------+ +---v--------------------------+
|   Creative engine   | |     Reconstruction engine    |
| mesh · curves       | | segmentation · depth         |
| SDF · sculpt        | | cameras · multi-view         |
| materials · UV      | | point clouds · fusion        |
| detail · topology   | | evidence · uncertainty       |
+----------+----------+ +---+--------------------------+
           |                |
+----------v----------------v--------------------------+
|             Shared rendering and inspection          |
| viewport · diagnostic views · reports · validation    |
+-------------------------+----------------------------+
                          |
+-------------------------v----------------------------+
|                 Interoperability layer               |
|              glTF / GLB · imports · exporters         |
+------------------------------------------------------+
                          |
+------------------------------------------------------+
|        Optional adapters for external research       |
| VGGT · depth · segmentation · SfM/MVS · GPU backends |
+------------------------------------------------------+
```

The diagram represents logical boundaries, not a requirement to split every box into a separate process or crate immediately.

## 3. Rust workspace

### Initial implementation

The Cargo workspace declares Rust 2024 with a minimum Rust version of 1.89. The initial dependency direction is from the application to `vre-core`.

- **`vre-core`** owns the editable project, VCL declarations, declared parameters, geometry and semantic scene, view cameras, stored reviews and repair passes, the structured error type and project storage: locking, atomic replacement, format migrations and the journal. It can compile a document without a graphics window, a transport or a model runtime.
- **`vre`** consumes the compiled scene for deterministic CPU inspection, diagnostic images and static GLB delivery. `vre::tools` owns the agent-facing catalog, schemas, behaviour hints and bounded responses; the MCP server and the CLI `call` command are thin adapters over it. The optional Studio build is a separate presentation surface.

[ADR 0006](decisions/0006-reliable-foundations-for-agents.md) records these foundations.

VCL version 1 describes one asset. Each part has a stable ID and a name. A parent relationship composes local transforms. A group can omit its shape. A shape may reference a recipe and named parameters. The compiler resolves these references, validates concrete shape inputs and emits world-space geometry. The GLB preserves the hierarchy with identity node transforms so placement is applied exactly once.

VCL 4 adds [declared relations, roles and provenance](assembly.md). The core validates declarations and binds generated targets in shared repeat and mirror scopes. The workshop measures the compiled surfaces, including for preview and repair. Joint declarations live in editable sources and in the static GLB profile as resolved node metadata. Explicit document upgrades preserve existing project history in wrapper format 3.

VCL 5 adds optional [delivery requirements](delivery.md#defining-a-brief) in the source document. The compiler checks the declaration and mesh targets. The workshop measures the compiled geometry and the actual archive, with the same checks available in a preview. Both GLB profiles preserve the resolved assembly. The editable brief stays in the project.

### Longer-term boundaries

The following layout is a map of possible future responsibilities. Extract crates as stable boundaries emerge.

```text
/
├── Cargo.toml
├── rust-toolchain.toml
├── README.md
├── AGENTS.md
├── apps/
│   ├── vre-studio/          # Native desktop application
│   └── vre-cli/             # Headless command-line interface
├── crates/
│   ├── vre-core/             # IDs, units, errors, shared primitives
│   ├── vre-project/          # Project lifecycle, manifest, migration
│   ├── vre-scene/            # Semantic scene graph and asset hierarchy
│   ├── vre-geometry/         # Meshes, curves, surfaces, geometry contracts
│   ├── vre-sculpt/           # Volumetric and mesh sculpt operations
│   ├── vre-design/           # Design briefs, constraints, shape language
│   ├── vre-materials/        # Materials, texture sets, surface assignments
│   ├── vre-ops/              # Typed operations, previews, transactions
│   ├── vre-render/           # Viewport, render passes, diagnostic views
│   ├── vre-pipeline/         # Job graph, dependencies, progress, cancellation
│   ├── vre-reconstruction/   # Image analysis and geometry reconstruction
│   ├── vre-agents/           # Agent-facing domain API and context summaries
│   ├── vre-mcp/              # MCP transport and tool/resource registration
│   ├── vre-validation/       # Geometry, visual, and export diagnostics
│   ├── vre-io/               # Import/export adapters
│   └── vre-storage/          # Asset blobs, history, serialization
├── workers/
│   └── vision/               # Optional external inference worker adapters
├── schemas/
│   ├── project/
│   └── operations/
├── docs/
└── tests/
    ├── fixtures/
    ├── integration/
    └── golden/
```

### Dependency direction

- `vre-core` must not depend on application, UI, or model-specific code.
- Scene and geometry types must not depend on MCP or the desktop.
- Operations should work against domain interfaces, not UI widgets.
- Reconstruction adapters may depend on external processes and model runtimes, but the canonical scene model must not depend on a particular model.
- Renderer and UI consume scene snapshots; they do not own project truth.
- Import/export adapters translate between external formats and VRE's domain model.
- The MCP server is a thin transport over the same agent operation service used by other integrations.

Avoid circular crate dependencies. If two systems need to communicate, define a small domain contract in the lower-level layer.

## 4. Core domain model

### Project

A project owns:
- a versioned manifest;
- scenes and asset definitions;
- source references and their metadata;
- geometry and material data;
- previews and diagnostic captures;
- an operation journal and revision metadata;
- external-resource and model provenance.

### Semantic scene graph

A scene is more than a hierarchy of generic nodes. Nodes should have stable IDs and typed semantic roles.

Candidate node kinds:
- scene root;
- asset;
- component/part;
- mesh representation;
- curve or surface representation;
- volume/SDF representation;
- camera;
- light;
- reference image or video;
- material;
- collection or assembly.

A part should be named by its meaning when known (for example, `guard`, `pommel`, `capital`, `keystone`, `hinge`), not just `Object_17`.

The model must still permit unknown or user-defined semantic types. Do not hard-code a closed list of object categories.

### Provenance and confidence

Properties and geometry regions should optionally carry provenance:

- directly observed from a source image or scan;
- inferred by a model or geometric process;
- artistically designed or completed;
- imported from an external asset;
- manually edited.

Confidence is contextual. A camera estimate, an object classification, and a hidden surface completion should not share one meaningless global confidence value. Use per-observation and per-region evidence records where practical.

### Coordinate conventions

The prototype uses right-handed coordinates in meters, +Y up, with the front camera on +Z. VCL node rotations use XYZ Euler angles in degrees. Export adapters must test any conversion explicitly.

## 5. Hybrid geometry architecture

No single representation is appropriate for every asset or operation.

| Representation | Best suited for | Important limitations |
|---|---|---|
| Polygon mesh | Interchange, explicit surface editing, runtime assets | Dense edits and complex booleans can become expensive |
| Subdivision surface | Smooth designed forms and controllable topology | Requires meaningful control loops and crease design |
| SDF / volume | Sculpting, blending, robust shape union, organic forms | Needs conversion/remeshing for many downstream uses |
| Curves / splines | Cables, trim, borders, ornament, repeated profiles | Must define tessellation and attachment rules |
| Parametric features | Repeated and editable construction, measured objects | Can become rigid when used for free-form art |
| Point cloud / Gaussian representation | Reconstruction evidence and visual reference | Not automatically a clean editable production mesh |
| NURBS / patch surfaces | Smooth precise surfaces and controlled transitions | More complex editing and conversion workflows |

Representations should be composable. An asset may contain a hard-surface mesh body, a sculpted volume, curve-based trim, and several material regions. Conversion between representations should be explicit and should preserve source data when possible.

The system must distinguish:
- the editable working representation;
- derived representations for preview or processing;
- the final delivery representation.

## 6. Rendering and inspection

Use deterministic CPU views to inspect the first projects and build reproducible test artifacts. Save the camera, projection, resolution, render mode and revision with each comparison. Test a future interactive viewport against the same scene and camera conventions. Choose a GPU backend after measuring it on representative scenes.

### Target inspection modes

- shaded and unlit modes;
- wireframe and topology overlays;
- silhouette and orthographic checks;
- depth, normal, curvature, and material-ID visualizations;
- isolated component views;
- clay renders and neutral-lighting turntables;
- camera layouts and contact sheets;
- bounding boxes, scale references, and measurement annotations.

Keep the headless path available for automation and regression tests. A wgpu prototype can test interactive mesh upload, camera response and diagnostic passes.

## 7. Operation system and history

### From a declaration to an edit

The [VRE Creative Language (VCL) decision](decisions/0002-vcl-and-inspection.md) sets the initial compiler boundary. A versioned JSON document describes the intended construction. The compiler resolves parameter references, checks dependencies and produces concrete geometry operations against stable IDs. Retain the declaration so an agent can inspect which parameters drive each feature and submit a targeted revision. VCL version 2 adds expressions and derived quantities. Version 3 adds parts repeated along lines, arcs and paths, mirrored twins with renamed IDs and arc paths for sweeps; generated parts are expanded at each compilation and named like declared ones ([ADR 0012](decisions/0012-vcl-repetition-and-symmetry.md)). A static dependency graph tells which derived quantities and parts each control reaches, following transforms to descendants; the `affects` tool exposes it. The compiler still rebuilds the whole scene and finds changed parts by comparing compiled results ([ADR 0008](decisions/0008-vcl-expressions-and-derived-quantities.md)).

For example, widening an opening may move both piers and change the span of a lintel. Review those affected parts together, leaving an unrelated ornament fixed. A missing reference or a cycle should produce a diagnostic before any change reaches the saved project. A dependency records what may change. Comparing renders under fixed conditions tests what changed visibly.

### Operation contract

All important edits should be represented as typed operations. An operation should specify:

- stable operation type and schema version;
- target project, scene, and object IDs;
- validated parameters;
- preconditions;
- expected affected resources;
- estimated cost and destructive impact;
- preview support where meaningful;
- deterministic or explicitly stochastic behavior;
- result summary and diagnostics;
- undo/compensation strategy.

Operations should create a history record. The system should support undo, redo, branchable revisions, diffs, and replay for the subset of operations that can be made deterministic. The prototype keeps 32 snapshot states for undo and an append-only journal of 256 events that records each commit, undo, redo, review, repair pass and revert with its base revision, operations, actor and time. Recording a review or a rejected pass adds an event without a new revision. Branches and replay remain to be built.

Long-running jobs belong in a task graph with dependency tracking, progress, cancellation, and resumable checkpoints where practical. The prototype has progress, cancellation and background tasks in the shared tool layer ([ADR 0016](decisions/0016-progress-cancellation-and-background-tasks.md)). The graph, dependencies and checkpoints remain to be built.

## 8. Inference and external tools

The [native reference workflow](native-multiview.md) must run end to end without an inference adapter. Preserve a source digest, crop-to-sheet transform, camera assumptions, visible regions and evaluation role for each view. Cache derived masks and volumes against their inputs. Recompute affected projections when a camera, mask or part changes. Keep held-out resources outside the fit task.

Machine-learning inference is an optional adapter boundary.

Define capabilities rather than binding the application to a model name. Example capabilities:
- image segmentation;
- monocular depth;
- metric depth;
- multi-view camera and geometry estimation;
- view synthesis;
- material classification;
- visual language analysis.

Each adapter should declare:
- supported capability and version;
- accepted input types and limits;
- output schema version;
- device/runtime requirements;
- confidence and diagnostic fields;
- licensing and model-weight metadata;
- execution and cancellation behavior.

A worker can initially be Python-based if the underlying research model requires it. Communication should use a documented, versioned protocol and structured payloads. Do not let Python become a required dependency for scene, geometry, storage, or project operations.

## 9. Project storage

Use a versioned native project format. The exact on-disk layout is to be validated with a working prototype.

A possible directory/package shape:

```text
example.vre/
├── project.json
├── scenes/
│   └── main.scene.json
├── assets/
│   ├── geometry/
│   ├── materials/
│   └── textures/
├── references/
├── previews/
├── history/
│   └── operations.jsonl
└── cache/
```

Requirements:
- stable IDs independent of file paths;
- schema version and migration path;
- content hashes for large immutable assets;
- safe atomic writes;
- separation of source files, generated assets, and caches;
- enough metadata to reproduce key pipeline steps;
- external references can be copied into the project or remain linked with clear status.

The prototype stores one JSON file per project in format 3 and migrates formats 1 and 2 on load. Format 3 adds [stored reviews, repair passes and the accepted baseline](decisions/0009-stored-reviews-and-repair-passes.md). Writers hold an advisory lock on a sidecar `.NAME.vre-lock` file while they read, change and replace the project; editors that keep a project open detect outside changes by fingerprint. See [ADR 0006](decisions/0006-reliable-foundations-for-agents.md).

The project format must be owned by VRE. glTF/GLB is a delivery/interchange target, not a substitute for the richer editable project model. glTF's role as a scene, mesh, material, and animation delivery format makes it a sensible first export target.

## 10. Reliability, security, and performance

- Treat external model outputs and imported files as untrusted.
- Validate file paths and reject path traversal during extraction/import.
- Run third-party workers with explicit permissions and resource limits.
- Keep GPU memory, CPU time, and disk usage visible for long jobs.
- Make cancellation safe; do not leave a half-written project after a cancelled operation.
- Prefer bounded allocations and explicit limits for untrusted geometry.
- Use tracing spans with project, task, and operation IDs.
- Test geometry invariants with property-based and fuzz testing where appropriate.
- Separate deterministic correctness tests from model-quality evaluations.

## 11. Technical decisions to validate early

Before choosing a large set of dependencies, create focused spikes for:

1. **Viewport:** wgpu rendering, mesh upload, camera controls, diagnostic passes.
2. **Geometry:** mesh data structure, curves, SDF storage, remeshing, and interoperability.
3. **Scene model:** stable IDs, hierarchy, component metadata, serialization.
4. **Operations:** preview/apply/undo semantics and history storage.
5. **Agent access:** typed operation schemas, MCP transport, and context summaries.
6. **Native visual evidence.** Register a sheet and intersect masks with known cameras. Verify projection against held-out views. Defer the typed inference adapter experiment until the native path has a measured baseline.

Record the results in Architecture Decision Records. Avoid locking the project to a crate based on popularity alone; benchmark compatibility, maintenance, licensing, and the actual operations VRE needs.

## 12. First implementation boundary

The [M1 demonstration](roadmap.md#m1-first-asset) centers on the Celestial Relic. An agent should complete these steps.

1. Create a project and semantic scene.
2. Define an asset brief and named components.
3. Create and edit geometry through typed operations.
4. Render the result from fixed diagnostic cameras and check it in the viewport prototype.
5. Inspect the geometry and asset hierarchy through the agent API.
6. Record revisions and undo a change.
7. Export a valid GLB.

Image reconstruction can then connect to the same project and authoring model. This order proves that VRE can create and refine assets before adding the complexity of visual inference.
