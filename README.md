# VRE

**An AI-native environment for 3D reconstruction, creation, and artistic refinement.**

VRE is a Rust-first 3D environment designed around a different assumption: **AI agents are not occasional assistants inside a human-oriented 3D editor. They are first-class creators, and the environment should be designed around the way they reason, plan, inspect, and iterate.**

The goal is not to generate another primitive mesh with a procedural material. VRE aims to give agents the tools and feedback loops needed to create detailed, coherent, art-directed assets and complete scenes: objects with considered silhouettes, layered construction, believable geometry, intentional surface details, strong materials, and production-ready topology.

> **Design thesis:** do not make an AI imitate a person clicking through a traditional 3D application. Give it a 3D workshop whose concepts, operations, feedback, and internal data are native to AI-driven creation.

VRE is under active foundation development. The working code now includes shared spatial primitives, validated mesh construction, a semantic scene graph, reversible scene operations, versioned native project save/load, a CLI demonstration asset, and a read-only desktop viewport. A transport-independent Rust agent service now produces versioned JSON inspection reports and supports preview/apply/undo/redo for bounded semantic asset and geometry operations. The CLI can preview an operation or save an applied result to a new native project file. A stdio MCP server now exposes project inspection, semantic operation preview/apply, session history, and explicit revision-checked saving. MCP stdio now exposes compact project summaries, full inspections, the operation schema, and URI-addressable scene/node context with targeted inspection for individual scenes and nodes. A transport-independent task lifecycle registry now provides bounded progress, cooperative cancellation, pause/resume checkpoints, and interrupted-task recovery snapshots. The MCP server can now run bounded sequential operation batches in background threads and exposes task status, progress, cancellation, and result receipts. Durable task snapshot storage, automatic interrupted-batch recovery, transactional batch rollback, persistent operation journaling, advanced authoring, GPU mesh rendering, and reconstruction workers remain future work.

---

## Why VRE?

Most 3D applications were designed for people manipulating viewports, menus, brushes, and panels. Exposing those interfaces to an AI through scripts or a thin tool layer is useful, but it does not solve the deeper problem:

- A model is asked to translate artistic intent into long sequences of low-level UI actions.
- The application exposes implementation details rather than meaningful creative operations.
- The agent often receives too little structured information about the scene and too little useful feedback about the result.
- Complex assets are reduced to a few primitives, noisy displacement, or textures that imitate detail without creating convincing geometry.
- Reconstruction tools may produce depth maps, point clouds, splats, or plausible-looking surfaces without producing a clean, editable, semantically organized asset.
- Iteration is fragile: agents need to understand what changed, what failed, what remains uncertain, and how to improve the result.

VRE is intended to address the whole loop: **understand → design → build → inspect → critique → refine → validate → export**.

## Two engines, one creative environment

VRE combines two deeply integrated capabilities.

### 1. Reconstruction Engine — understand visual references

Turn one or more images, a video, or a set of references into a structured and editable 3D interpretation.

The reconstruction pipeline should be able to:

- identify objects, components, materials, and spatial relationships;
- estimate camera parameters, relative or metric depth, and 3D structure;
- fuse multiple views while keeping track of which observations support each part;
- distinguish directly observed geometry from inferred, occluded, and creatively completed regions;
- represent an environment as a semantic scene graph, not merely a point cloud;
- ask for the most useful additional view when uncertainty is too high.

A single image cannot reveal every hidden surface. VRE must preserve that uncertainty instead of presenting guesses as facts.

### 2. Authoring Engine — create and refine with artistic intent

Create assets from a brief or refine reconstructed assets into deliberate artistic work.

The authoring pipeline should support:

- blockout and proportion design;
- silhouette refinement and shape-language control;
- semantic part construction and layered assemblies;
- hard-surface modeling and organic sculpting;
- curves, ornamental patterns, engraved details, panel lines, seams, bevels, folds, and surface wear;
- hybrid geometry representations, rather than forcing every task into one mesh type;
- materials, UVs, retopology, baking, LODs, collision proxies, and export.

These are not separate products. Reconstruction provides structure and evidence; authoring turns that structure into a designed, refined asset.

## Artistic quality is a core requirement

VRE should not define success as “the object is recognizable” or “the output contains a mesh.”

A strong result needs several levels of intention:

| Level | What VRE must help an agent control |
|---|---|
| **Design** | Concept, style, visual hierarchy, references, proportions, and design constraints |
| **Form** | Silhouette, volume, negative space, primary and secondary shapes |
| **Construction** | Components, joins, thickness, layered parts, and believable structure |
| **Detail** | Carvings, ornament, bevels, seams, damage, folds, and authored surface relief |
| **Surface** | Material identity, roughness, metallic response, color variation, and texture scale |
| **Production** | Topology, UVs, normals, baking, LODs, collisions, and export validation |

Detail should be designed at the appropriate scale. Texture must not be used to fake geometry that changes the silhouette or needs to hold up in close-up renders. Random noise is not a substitute for authored detail.

## Built for agents from the data model outward

VRE should expose a stable, typed, discoverable API through:

- **MCP** for model-facing tools and resources;
- a **headless CLI** for deterministic automation and scripting;
- a **Rust SDK** for integrations and higher-level agent workflows;
- a native desktop application for visual review, art direction, and human intervention.

The agent interface is not an afterthought. It shapes the underlying architecture.

A typical interaction should look conceptually like this:

1. Ask VRE to inspect the project and return a compact scene summary.
2. Provide a visual brief and reference images.
3. Ask VRE to identify the main parts and propose a construction plan.
4. Review the plan and its uncertainty before applying it.
5. Build and refine parts through semantic operations.
6. Request diagnostic views and structured quality reports.
7. Make targeted changes, compare revisions, and validate the final asset.
8. Export the asset and its scene metadata.

Agents should be able to inspect before acting, preview risky changes, apply reversible operations, and receive concise results with stable object identifiers.

## Rust-first architecture

Rust is the language of the application core, scene model, geometry orchestration, operation system, CLI, agent interfaces, storage, validation, and desktop host.

The initial architecture should not require every machine-learning model to be reimplemented in Rust. Vision and reconstruction models can run behind isolated, replaceable adapters (for example, ONNX Runtime, an external executable, or a dedicated inference worker). This preserves a Rust-first product without delaying the project by rebuilding every research model.

The intended separation is:

```text
AI agents / human artists
          |
   MCP · CLI · Rust SDK
          |
   Agent-facing operation layer
          |
  Project + semantic scene graph
          |
  ------------------------------------------------
  Reconstruction | Geometry | Sculpt | Materials
  Pipeline       | Core     | Engine | and UVs
  ------------------------------------------------
          |
  Inspection · Rendering · Validation · History
          |
  glTF / GLB · scene package · other formats
```

See [Architecture](docs/architecture.md) for the Rust workspace and subsystem boundaries, and [MCP server setup](docs/mcp-server.md) for connecting an agent to a native VRE project.

## Core design principles

1. **Intent before clicks.** Expose high-level, meaningful creative operations, not only low-level UI automation.
2. **Hybrid geometry.** Use meshes, subdivision surfaces, SDF/volumes, curves, parametric features, and point-based representations where each is strongest.
3. **Semantic structure.** Assets and scenes must retain meaningful parts, relationships, and stable identities.
4. **Inspectability.** Every important operation should be explainable, previewable, and measurable.
5. **Explicit uncertainty.** Observed, inferred, and artistically invented content must remain distinguishable.
6. **Iterative artistry.** Silhouette, proportions, construction, detail, and materials must be refined in repeatable passes.
7. **Reversible operations.** Changes should be recorded, diffable, undoable, and reproducible where practical.
8. **Replaceable intelligence.** Models and external reconstruction tools are adapters, not the owners of the project format.
9. **Interoperability.** VRE should create editable native projects and export assets to established formats.
10. **Human and agent collaboration.** The desktop interface remains valuable, but it must not be required for automation.

## Proposed technology direction

These are initial architectural choices to validate with prototypes, not immutable dependencies.

| Area | Initial direction |
|---|---|
| Language and core | Rust workspace |
| Desktop viewport | wgpu-based renderer, with a Rust-native UI layer |
| Automation | MCP server, CLI, Rust SDK |
| Data contracts | Versioned schemas and typed operations |
| Project storage | Versioned project manifest, scene data, geometry assets, references, previews, and operation history |
| Geometry | Separate mesh, curve, volume/SDF, and procedural subsystems |
| Vision inference | Replaceable model adapters and isolated workers |
| Reconstruction | Multi-view geometry, depth estimation, segmentation, point-cloud fusion |
| Delivery | glTF/GLB first; additional formats through import/export adapters |

## Working Rust foundation

The first workspace contains:

| Crate / app | Responsibility |
|---|---|
| `vre-core` | Stable entity IDs, vectors, quaternions, and validated transforms |
| `vre-geometry` | Validated triangle meshes, cuboids, convex polygon extrusion, swept profiles, revolved profiles, bicubic Bézier surface patches, merge, bounds, and transforms |
| `vre-scene` | Semantic asset/component hierarchy, transforms, validation, and traversal |
| `vre-project` | Versioned JSON-based `.vre` project files, schema checks, and safe save/load |
| `vre-io` | Binary glTF 2.0 export with hierarchy, local transforms, positions, indices, and generated normals |
| `vre-viewport` | Headless perspective renderer, depth buffer, diagnostic modes, and per-pixel component picking |
| `vre-agent` | Versioned project inspection reports and bounded semantic operation sessions |
| `vre-viewer` | Native eframe desktop application with scene hierarchy, properties inspector, and camera controls |
| `vre-ops` | Typed translation/rename/transform operations with in-memory undo/redo |
| `vre-cli` | Demo, native project lifecycle, validation, exports, and JSON agent inspection |
| `vre-mcp` | MCP stdio server delegating to the shared `vre-agent` service |

Run the demo:

```bash
cargo run --release -p vre-cli -- validate-demo
cargo run --release -p vre-cli -- demo
cargo run --release -p vre-cli -- demo --output ./target/aether-relic.obj
```

### Native VRE projects

The native `.vre` file is currently a versioned JSON document. It stores project metadata, semantic scenes, component hierarchy, local transforms, and mesh geometry. The loader rejects unsupported schema versions, duplicate project-wide IDs, malformed scenes, unknown fields, and files over the configured size limit. Saves validate and serialize before writing through a temporary file.

```bash
cargo run --release -p vre-cli -- create-demo ./AetherRelic.vre
cargo run --release -p vre-cli -- inspect ./AetherRelic.vre
cargo run --release -p vre-cli -- inspect-agent ./AetherRelic.vre
cargo run --release -p vre-cli -- inspect-agent ./AetherRelic.vre --output ./inspection.json --render-dir ./inspection-views --size 512x512

# Preview an agent operation, then apply it to a new project file
cargo run --release -p vre-cli -- preview-op ./AetherRelic.vre ./examples/agent/create-component.json
cargo run --release -p vre-cli -- apply-op ./AetherRelic.vre ./examples/agent/create-component.json ./AetherRelic-edited.vre
cargo run --release -p vre-cli -- preview-op ./AetherRelic.vre ./examples/agent/create-sweep-component.json
cargo run --release -p vre-cli -- apply-op ./AetherRelic.vre ./examples/agent/create-sweep-component.json ./AetherRelic-swept.vre
cargo run --release -p vre-cli -- preview-op ./AetherRelic.vre ./examples/agent/create-revolved-component.json
cargo run --release -p vre-cli -- apply-op ./AetherRelic.vre ./examples/agent/create-revolved-component.json ./AetherRelic-revolved.vre
cargo run --release -p vre-cli -- preview-op ./AetherRelic.vre ./examples/agent/create-bezier-surface-component.json
cargo run --release -p vre-cli -- apply-op ./AetherRelic.vre ./examples/agent/create-bezier-surface-component.json ./AetherRelic-bezier.vre
cargo run --release -p vre-cli -- validate-project ./AetherRelic.vre
cargo run --release -p vre-cli -- export-obj ./AetherRelic.vre ./AetherRelic.obj
cargo run --release -p vre-cli -- export-glb ./AetherRelic.vre ./AetherRelic.glb
```

Open the native desktop viewer:

```bash
cargo run --release -p vre-viewer -- ./AetherRelic.vre
```

Generate a headless PNG preview (640×480) without opening a window:

```bash
cargo run --release -p vre-viewer -- --render-preview ./AetherRelic.vre ./AetherRelic-preview.png
python3 scripts/check_png.py ./AetherRelic-preview.png
```

The GLB exporter now writes a binary glTF 2.0 scene with semantic node hierarchy, local transforms, triangle indices, float32 positions, and generated vertex normals. Materials, UVs, textures, and a complete round-trip importer remain future milestones. OBJ remains available as a lightweight smoke-test format.

Run local quality gates:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
python3 scripts/check_docs.py
```

The current viewport is a read-only reference renderer intended for small and medium scenes. It uses a deterministic CPU triangle rasterizer and an eframe desktop shell; diagnostic captures are spatial review aids, not PBR material previews. It is not yet a high-density GPU mesh renderer. SDF sculpting, materials, UVs, MCP transport, and image reconstruction remain future work.

## CI and release discipline

GitHub Actions applies rustfmt on development branches, then runs formatting checks, Clippy, unit/integration tests, native project round-trips, agent inspection reports, diagnostic and viewport PNG integrity checks, end-to-end demo validation, documentation checks, and workspace builds on Linux, Windows, and macOS for every pull request and relevant branch push. When the formatter changes source files, it commits the formatting-only change to the development branch and dispatches fresh CI and documentation runs for that new commit.

Versioned releases are tag-driven (`vMAJOR.MINOR.PATCH`). The release workflow verifies the tag matches the Cargo workspace version and points to a commit reachable from `main`, repeats the quality gates, builds platform binaries, uploads artifacts, and only then publishes a GitHub Release. No release is created from an unverified build.

## Documentation

- [Product vision](docs/vision.md) — the problem, user experience, creative ambition, and product principles.
- [Technical architecture](docs/architecture.md) — Rust workspace, subsystems, project model, and integration boundaries.
- [Viewport and inspection](docs/viewport.md) — camera controls, diagnostic rendering, component picking, and current renderer limits.
- [Agent interface](docs/agent-interface.md) — the implemented read-only inspection contract and future agent transport.
- [Agent inspection JSON Schema](schemas/agent-inspection-v1.schema.json) — machine-readable schema version 1.
- [Visual reconstruction](docs/reconstruction.md) — images, depth, camera recovery, multi-view fusion, semantic scenes, and uncertainty.
- [Artistic authoring](docs/artistic-pipeline.md) — design language, hybrid geometry, sculpting, detail, materials, and production.
- [Roadmap](docs/roadmap.md) — milestones, deliverables, and acceptance criteria.
- [Quality and evaluation](docs/quality-and-evaluation.md) — artistic quality dimensions, diagnostics, and benchmark strategy.
- [Agent contributor guide](AGENTS.md) — working rules for coding agents contributing to this repository.
- [ADR 0001](docs/decisions/0001-rust-first-core-and-replaceable-inference.md) — why the product core is Rust-first while model inference remains replaceable.
- [ADR 0002](docs/decisions/0002-versioned-json-project-format.md) — the initial versioned `.vre` project format.
- [ADR 0003](docs/decisions/0003-initial-glb-export-profile.md) — the initial binary glTF 2.0 export profile.
- [ADR 0004](docs/decisions/0004-headless-reference-viewport.md) — a deterministic headless reference renderer and separate desktop shell.
- [ADR 0005](docs/decisions/0005-agent-inspection-contract.md) — versioned, transport-independent agent inspection and diagnostic views.
- [ADR 0006](docs/decisions/0006-agent-operation-session.md) — semantic preview/apply operations and session-local undo/redo.
- [Agent operation JSON Schema](schemas/agent-operation-v1.schema.json) — machine-readable semantic edit request schema version 1.

## Roadmap at a glance

1. **Foundation:** Rust workspace, project format, semantic scene graph, operation history, test fixtures.
2. **First vertical slice:** headless scene creation, a real viewport, semantic geometry operations, and agent access.
3. **Creative geometry:** hybrid representation, sculpting, detail operations, and design-oriented workflows.
4. **Visual reconstruction:** references, segmentation, depth, camera estimation, multi-view fusion, and uncertainty.
5. **Artistic refinement:** materials, UVs, retopology, baking, diagnostics, and iterative quality improvement.
6. **Production and ecosystem:** reliable import/export, desktop polish, plugins, and broader model integrations.

The full plan and exit criteria are in [the roadmap](docs/roadmap.md).

## Research and interoperability references

VRE will build on proven work where it makes sense, rather than attempting to recreate every model:

- [VGGT](https://vgg-t.github.io/) — multi-view visual geometry inference, including camera parameters, point maps, depth maps, and tracks.
- [Depth Anything V2](https://depth-anything-v2.github.io/) — monocular depth estimation, including metric-depth variants.
- [SAM 2](https://ai.meta.com/sam2/) — promptable image and video segmentation.
- [COLMAP](https://colmap.github.io/) — scriptable Structure-from-Motion and Multi-View Stereo.
- [Model Context Protocol](https://modelcontextprotocol.io/) — a standard interface for model-facing tools and resources.
- [glTF 2.0](https://registry.khronos.org/glTF/) — an interoperable runtime 3D asset delivery format.

These projects solve parts of the problem. VRE's value is the coherent, editable, artistic workflow that connects them.

## Project status

**Status: Rust foundation, reference viewport, and first shared agent read path.** The native project model, first hierarchical GLB exporter, read-only desktop viewport, headless PNG preview path, and transport-independent agent inspection report are implemented and covered by CI. The first bounded semantic editing operations and session-local undo/redo are implemented. Persistent history, MCP transport, broader sculpting/detail tools, materials, and visual reconstruction are not implemented yet.

The first implementation should prove one complete, inspectable, agent-driven creation loop before expanding into a large collection of disconnected features.
