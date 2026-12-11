# Technical architecture

## 1. Architectural intent

VRE is a Rust-first application with a modular core and replaceable intelligence backends.

Rust owns the project model, scene graph, geometry orchestration, typed operations, history, validation, storage, agent interfaces, CLI, and desktop host. Specialized machine-learning models may initially run in isolated workers or external runtimes. Their outputs cross a versioned boundary and do not become the canonical project representation.

The architecture must support three execution modes over the same core:

1. **Interactive desktop:** viewport, asset inspection, art direction, and manual intervention.
2. **Headless automation:** CLI and batch pipelines without a visible window.
3. **Agent service:** MCP and SDK access to the same operations, with task progress and structured results.

Do not build three independent implementations of geometry or scene behavior.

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
|       External model workers and native libraries    |
| VGGT · depth · segmentation · SfM/MVS · GPU backends |
+------------------------------------------------------+
```

The diagram represents logical boundaries, not a requirement to split every box into a separate process or crate immediately.

## 3. Proposed Rust workspace

The first implementation should be a small, testable workspace. Create crates when they define a stable domain boundary; avoid premature fragmentation.

Suggested target layout:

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
│   ├── vre-agent/            # Shared inspection and semantic operation service
│   ├── vre-mcp/              # MCP stdio transport, tools, and context resources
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

This is a target map. Early milestones may combine related crates (for example, scene and project) until a real dependency boundary emerges.

### Dependency direction

- `vre-core` must not depend on application, UI, or model-specific code.
- Scene and geometry types must not depend on MCP or the desktop.
- Operations should work against domain interfaces, not UI widgets.
- Reconstruction adapters may depend on external processes and model runtimes, but the canonical scene model must not depend on a particular model.
- Renderer and UI consume scene snapshots; they do not own project truth.
- Import/export adapters translate between external formats and VRE's domain model.
- The vre-mcp server is a thin stdio transport over the same agent operation service used by other integrations. It must not implement independent scene or geometry behavior.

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

Choose one canonical convention and document it in the project schema. Recommended baseline: right-handed coordinates, meters for linear units, and a documented up axis. Export adapters must perform explicit conversions and test them. Never rely on silent convention assumptions.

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

The viewport is a shared service, not just a user interface feature.

It should support:
- shaded and unlit modes;
- wireframe and topology overlays;
- silhouette and orthographic checks;
- depth, normal, curvature, and material-ID visualizations;
- isolated component views;
- clay renders and neutral-lighting turntables;
- camera layouts and contact sheets;
- bounding boxes, scale references, and measurement annotations.

### Implemented reference viewport

The initial viewport is split into two packages:

- `vre-viewport`: a headless CPU reference renderer with perspective camera, Z-up orbit/pan/zoom, depth buffer, per-pixel component picking, solid, wireframe, and face-normal modes.
- `vre-viewer`: a native eframe/egui desktop shell with native project loading, semantic hierarchy selection, property inspection, and viewport interaction.

The headless renderer is deliberately deterministic and testable without a window or graphics driver. The desktop shell displays its RGBA output as a texture. It is a small/medium-scene reference implementation, not the intended high-density GPU renderer.

### Implemented agent inspection service

- `vre-agent`: transport-independent project inspection and a session-owned semantic operation API. It validates before preview/apply, returns bounded geometry measurements, allocates project-unique IDs, tracks revisions, and supports session-local undo/redo. Geometry recipes currently include cuboids, convex extrusion, path sweeps, capped profile revolution, and bounded bicubic Bézier surface patches.
- The same service exposes front, right, top, and three-quarter diagnostic captures with camera metadata and coverage statistics. The CLI writes PNGs as separate artifacts; reports remain compact and reproducible.
- The transport-independent task registry now defines bounded task records, progress, cooperative cancellation, checkpoints, and restart recovery.
- The MCP adapter runs bounded sequential operation batches on detached worker threads, updates the shared AgentSession task registry between operations, and exposes task list/status/cancel tools and resources. Batch steps use revision checks to detect interleaved writes. Durable task snapshots, automatic interrupted-worker recovery, and a persistent operation journal remain future work.

### Target renderer

The target remains a dedicated GPU mesh backend (likely wgpu) with:
- proper near-plane clipping and robust camera/frustum handling;
- GPU mesh upload and indexed drawing;
- PBR materials, authored normals, UVs, textures, and tone mapping;
- diagnostic passes for depth, normal, curvature, material IDs, silhouette, and topology;
- offscreen/headless rendering with deterministic golden-image fixtures;
- stable picking IDs and later component/region selection.

Keep camera, render settings, scene inspection, and picking contracts independent of the windowing framework so the desktop shell and future agent tools can reuse them.

## 7. Operation system and history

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

Operations should create a history record. The system should support undo, redo, branchable revisions, diffs, and replay for the subset of operations that can be made deterministic.

Long-running jobs belong in a task graph with dependency tracking, progress, cancellation, and resumable checkpoints where practical. AgentTaskRegistry records task transitions and bounded checkpoints. The first MCP executor runs at most two sequential operation batches concurrently, with no more than sixteen operations and 32 KiB of serialized input per batch. It releases the session mutex between operations, checks the expected revision at every boundary, and acknowledges cancellation only between operations. Each successful operation commits independently; failures and cancellation preserve earlier successes and expose their receipts in the task checkpoint. The worker is process-local: snapshots can represent interrupted tasks, but durable snapshot storage and automatic resumption are not implemented yet.

## 8. Inference and external tools

Machine-learning inference is an adapter boundary.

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

### Implemented foundation

The first native project format is a versioned JSON document with the `.vre` extension. Schema version 1 stores:
- project ID and display name;
- semantic scenes and their stable IDs;
- ordered asset/component records;
- local transforms;
- triangle mesh vertices and indices.

The current `vre-project` crate provides validated save/load, project-wide ID uniqueness, strict format/schema checks, bounded file reads, and temporary-file-based replacement. The CLI exposes `create-demo`, `inspect`, `validate-project`, and `export-obj`.

This is a deliberately small first schema. It does not yet package textures, materials, external references, preview renders, operation history, or model provenance. Those need explicit schema additions and migration tests rather than unversioned fields.

### Target project package

As the project grows, evolve the single-file document toward a package with immutable large assets:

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
- explicit schema versions and migration path;
- content hashes for large immutable assets;
- safe atomic writes and recovery;
- separation of source files, generated assets, and caches;
- enough metadata to reproduce key pipeline steps;
- external references can be copied into the project or remain linked with clear status.

The project format is owned by VRE. glTF/GLB is a delivery/interchange target, not a substitute for the richer editable project model. The `vre-io` crate now provides a basic binary glTF 2.0 exporter preserving semantic nodes, local TRS transforms, indexed triangle geometry, and generated normals. The current OBJ exporter remains a smoke-test bridge. Materials, UVs, textures, and GLB import are not yet implemented.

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
6. **Inference adapter:** a worker returning a typed depth map, segmentation mask, or camera/point result.

Record the results in Architecture Decision Records. Avoid locking the project to a crate based on popularity alone; benchmark compatibility, maintenance, licensing, and the actual operations VRE needs.

## 12. First implementation boundary

The first useful product slice should create a small but deliberately designed asset from an agent request, not just a cube:

- create a project and semantic scene;
- define an asset brief and named components;
- create and edit geometry through typed operations;
- render the result in the viewport and from diagnostic cameras;
- inspect the geometry and asset hierarchy through the agent API;
- record revisions and undo a change;
- export a valid GLB.

Image reconstruction can then connect to the same project and authoring model. This order proves that VRE can create and refine assets before adding the complexity of visual inference.