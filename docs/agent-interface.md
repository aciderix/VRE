# Agent-native interface

## 1. First-class agent access

The agent interface is part of VRE's product architecture. It must not be a thin translation of desktop controls or an unstructured collection of helper scripts.

An agent should be able to work with design intent, assets, parts, constraints, geometry operations, diagnostics, and revisions. It should not need to know how the viewport is laid out or how a vertex buffer is stored.

The same domain API should power:
- MCP tools and resources;
- the command-line interface;
- the Rust SDK;
- the desktop application's own automation and macro features.

The first shared read service lives in the transport-independent vre-agent crate. Its inspection report is consumed by the CLI and is intended to be reused by future MCP and SDK adapters.

## 2. Design rules for tools

### Semantic
Use domain language. Prefer create_asset, define_component, refine_silhouette, apply_relief_pattern, and inspect_geometry over mouse clicks, viewport coordinates, or generic execute_script calls.

### Typed and bounded
Inputs must have explicit schemas, units, valid ranges, defaults, and target IDs. Avoid ambiguous free-form parameter blobs when a typed structure is possible.

### Discoverable
A tool description should say what it does, when to use it, what it modifies, required preconditions, expected output, and important limitations.

### Inspectable
Agents must be able to ask what exists, what an operation changed, what failed, and what evidence supports an inference.

### Reversible
Prefer preview + apply workflows, transactional edits, stable history, and undo/compensation.

### Composable
A sophisticated workflow should be built from small operations and reusable pipeline steps. Do not hide every feature inside one opaque generate_3d_asset tool.

### Context-efficient
Return concise summaries by default, with stable IDs and optional detail expansion. Do not return millions of vertices or entire texture buffers to the model.

## 3. First implemented read path

The first agent-facing service is intentionally read-only. It validates a native project and returns a bounded, versioned inspection report.

CLI invocation:

    vre inspect-agent project.vre
    vre inspect-agent project.vre --output report.json
    vre inspect-agent project.vre --render-dir ./inspection-views --size 512x512

The command always writes the JSON document to standard output. The optional output path also saves an identical copy. The render directory is optional; when supplied, four PNG captures are generated per scene: front, right, top, and three-quarter. Their paths, dimensions, camera parameters, triangle counts, pixel coverage, and coverage ratio are included in the JSON envelope.

The top-level format identifier is vre.agent_inspection, schema version 1. The nested project inspection also declares schema version 1. The compatibility contract is published as [JSON Schema](../schemas/agent-inspection-v1.schema.json). It includes:
- project ID, name, and scene count;
- scene IDs and aggregate node, asset, component, mesh, vertex, and triangle counts;
- nodes in stable identifier order, with ID, name, kind, and parent ID;
- local TRS and complete row-major affine world transforms;
- world position in meters;
- mesh vertex and triangle counts, degenerate triangle count, surface area, and local/world axis-aligned bounds.

The coordinate convention is explicit: linear units are meters and the world up axis is Z. A missing mesh is represented as null. Empty geometry bounds are null. Raw vertex and index buffers are deliberately excluded.

The report is read-only and validates the project before inspection. Diagnostic frames use the bounded CPU reference renderer, not a PBR pipeline. Their colors are intended for spatial review and geometry coverage, not material approval. Limits remain 4096 pixels per dimension and 2,097,152 pixels per frame.

## 4. Implemented semantic operation service

The first editing surface is a transport-independent `AgentSession` in the `vre-agent` crate. It owns a validated project and exposes a small, typed set of operations:

| Operation | Effect |
|---|---|
| `create_asset` | Adds a named top-level asset node |
| `create_component` | Adds a mesh-backed component below an asset or another component |
| `rename_node` | Changes a node's semantic/display name |
| `translate_node` | Moves a node in its parent-local frame, in meters |
| `set_transform` | Replaces the complete local translation, rotation, and scale |

The first geometry recipes are centered cuboids, convex 2D profiles extruded along local Z, convex profiles swept along an open 3D polyline, capped revolved profiles, and bicubic Bézier surface patches. Profile sections are capped at 128 points; sweep paths are capped at 256 stations; dimensions and coordinates are finite and bounded to 10,000 meters. Node names are limited to 128 UTF-8 bytes.

### Swept profile geometry

The GeometrySpec::SweptPolygon variant accepts a convex 2D cross-section and a sequence of 3D path stations, all in meters. The profile's X/Y coordinates are mapped to a frame perpendicular to each local path tangent. A minimum-rotation parallel-transport step carries the frame between stations to reduce unwanted twisting. Adjacent rings are connected with quad strips split into triangles, and both ends are capped.

The first version uses a piecewise-linear open path and one constant profile. It rejects repeated stations, near-180-degree reversals, invalid/concave/self-intersecting profiles, and oversized input. It does not yet support closed loops, varying cross-sections, hollow profiles, automatic corner fillets, or path self-intersection resolution.

### Bicubic Bézier surface patches

Use a `bezier_patch` geometry recipe for a smooth, controllable open surface such as a curved panel, shell, cover, fairing, or organic transition. Supply exactly 16 finite 3D control points in row-major order: four rows along V, each containing four points along U. Coordinates are in meters. Set `u_segments` and `v_segments` to subdivision counts from 2 to 128; the result contains `(u_segments + 1) × (v_segments + 1)` vertices and twice the segment-product in triangles.

The patch interpolates its boundary corners, is tessellated deterministically, and is validated for finite vertices and non-degenerate triangles before preview/apply. Each request creates one independent triangle surface. It is not automatically thickened or closed, adjacent patches are not automatically welded, and positional/tangent continuity between patches remains the agent's responsibility.

Example geometry payload (abbreviated; the actual request requires all 16 points):

```json
{
  "kind": "bezier_patch",
  "control_points": [
    {"x": -0.5, "y": -0.5, "z": 0.0}
  ],
  "u_segments": 16,
  "v_segments": 16
}
```

See [create-bezier-surface-component.json](../examples/agent/create-bezier-surface-component.json) for a complete request.

### Preview, apply, undo, redo

A preview validates the target, parameters, local transform, composed world matrix, and resulting geometry. For geometry creation it returns vertex/triangle counts, local/world bounds, and surface-area measurements. Preview does not modify the project, increment its revision, allocate an entity ID, or create history.

Apply repeats validation, assigns a project-unique stable entity ID, mutates the owned project, validates the complete project, increments the session revision, and records an inverse operation. A new edit clears the redo branch. Undo and redo operate in last-in/first-out order; redo preserves the original created node ID. The session retains at most 128 inverse operations.

The current history is **in memory only**. It is not yet serialized in the native `.vre` format and does not survive closing the process. The CLI apply command therefore writes a new project file; the long-lived Rust session API is the basis for a future MCP service that can retain undo/redo during a connected session.

### CLI usage

```bash
vre preview-op ./AetherRelic.vre ./examples/agent/create-component.json
vre apply-op ./AetherRelic.vre ./examples/agent/create-component.json ./AetherRelic-edited.vre
```

The request document uses schema version 1. Its machine-readable contract is [agent-operation-v1.schema.json](../schemas/agent-operation-v1.schema.json). A component request has this shape:

```json
{
  "schema_version": 1,
  "request": {
    "type": "create_component",
    "scene_id": 1,
    "parent_id": 2,
    "name": "pommel cap",
    "geometry": {
      "kind": "extruded_polygon",
      "points": [[-0.1, -0.1], [0.1, -0.1], [0.1, 0.1], [-0.1, 0.1]],
      "depth": 0.04
    },
    "transform": {
      "translation": {"x": 0.0, "y": -0.5, "z": 0.0},
      "rotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0},
      "scale": {"x": 1.0, "y": 1.0, "z": 1.0}
    }
  }
}
```

The request is validated before any mutation. The CLI preview prints a plan; the apply command saves the resulting project to its explicit output path and prints a receipt. It does not expose a persistent undo command because CLI invocations do not share an in-memory session.

## 5. Interface surfaces

The CLI provides deterministic automation and a human-debuggable escape hatch. It should support project inspection, imports and exports, pipeline invocation, operation execution from JSON, diagnostic report generation, task status, and cancellation.

MCP is the preferred general connection for external language-model agents. VRE should expose tools for actions and queries, resources for project, scene, asset, operation, and diagnostic context, and prompt templates only where they provide reusable workflows.

Keep MCP as a transport adapter over the VRE agent service. Business rules belong in Rust domain services, not in MCP handlers.

### Implemented MCP context resources

The first stdio server exposes the following stable read resources:
- `vre://project/summary`: compact project, scene, geometry, and session totals;
- `vre://project/inspection`: the versioned project inspection report;
- `vre://schemas/agent-operation-v1`: the authoritative operation JSON Schema;
- `vre://scenes/{scene_id}`: focused inspection of one scene;
- `vre://nodes/{node_id}`: focused inspection of one semantic node.

Scene and node URIs use stable numeric project IDs, never viewport coordinates or list positions. Their `AgentSession` inspection methods compute geometry metrics only for the requested scene or node; they do not build a full-project report first. Resource payloads are JSON and capped at 1 MB; large projects should be inspected progressively through scene and node resources. The project summary, full report, and targeted reports all use the same validated `vre-agent` domain model.

The Rust SDK should expose typed data structures and operations for native Rust integrations. It should not require an MCP server to be running.

The desktop UI is for human review, art direction, visual inspection, and direct editing. It should expose the same operations and history system, not a parallel undocumented state model.

## 6. Tool families

The initial tool vocabulary should be deliberately small. Expand it based on real agent tasks.

| Family | Example capabilities |
|---|---|
| Project | create, open, save, inspect, migrate |
| Scene | summarize, list nodes, query hierarchy, measure relationships |
| References | add image/video, inspect metadata, segment, compare |
| Design | create brief, set constraints, define style and design language |
| Assets | create, duplicate, group, rename, assign purpose |
| Components | define part, connect parts, set parent/child relation |
| Geometry | create primitive/profile, edit mesh, build curve, boolean, remesh |
| Sculpt | apply brush, sculpt region, smooth, blend, refine volume |
| Detail | apply engraving, trim, seam, bevel, pattern, wear, surface relief |
| Materials | create, inspect, assign, adjust PBR properties |
| Reconstruction | estimate depth, recover cameras, fuse views, propose geometry |
| Inspection | render view, generate turntable, inspect silhouette, inspect topology |
| Validation | run checks, retrieve diagnostics, compare revisions |
| History | preview diff, undo, redo, create revision, restore |
| Delivery | export, package, validate export |

These names are conceptual. Final tool names and schemas should be established by the first protocol implementation and tested with multiple agent clients.

## 7. Proposed operation envelope

Every operation request should have a stable envelope. The exact serialization will be versioned, but the conceptual shape is:

    {
      "schema_version": "1",
      "operation_id": "op_...",
      "operation": "geometry.refine_silhouette",
      "target": {
        "project_id": "project_...",
        "scene_id": "scene_...",
        "node_id": "asset_..."
      },
      "parameters": {
        "region": "upper_guard",
        "direction": "broaden",
        "amount": 0.08,
        "preserve_primary_proportions": true
      },
      "mode": "preview",
      "seed": 42
    }

This is illustrative, not the final schema. Units and numeric ranges must be explicit, and the system must not silently reinterpret invalid values.

An operation result should include status and stable operation ID; changed object IDs; a concise summary; diagnostics and warnings; preview or artifact references; elapsed time and task ID for long jobs; and rollback or undo reference when available.

## 8. Plan, preview, apply

Operations should support one or more of these stages:

- Plan: validate inputs and return intended effects, dependencies, cost estimate, and risk.
- Preview: calculate a non-committing result or temporary artifact where practical.
- Apply: commit the operation to the project.
- Inspect: return a structured report and visual artifacts.
- Undo: reverse or compensate for the committed operation.

Do not pretend every operation can be perfectly reversible. For operations that cannot be replayed deterministically, preserve source data and checkpoints and provide explicit limitations.

## 9. Context architecture

Model context is limited. VRE must make useful project information available progressively.

### Default compact summary
A project summary should include project and scene IDs; scene hierarchy overview; asset names and roles; bounding boxes and scale; reference count and status; active revision; pending tasks; warnings and unresolved uncertainty.

### On-demand detail
Agents can request one asset's component tree, geometry statistics, material assignments, topology report, reference evidence, specific operation history, render captures, and a selected region's detail.

### Stable resources
Use stable IDs and addressable resources. Never require an agent to rely on changing list indices or viewport coordinates as the identity of an object.

### Visual context
Provide render captures, turntables, crops, diagnostic images, and camera metadata as separate artifacts with descriptive IDs. Include the view configuration used to create each capture.

### Large outputs
Keep large geometry buffers, images, and textures in project assets. Return resource handles, summaries, hashes, and bounded previews rather than embedding massive payloads.

## 10. Creative workflows as reusable recipes

Expose recipes as transparent compositions of underlying operations. A recipe should remain inspectable and editable, not become an opaque magic button.

Example: create_stylized_fantasy_relic
1. parse brief and extract constraints;
2. propose silhouette and major components;
3. create a blockout;
4. generate component geometry;
5. apply selected design motifs;
6. create secondary and tertiary details;
7. assign materials;
8. render inspection views;
9. run validation;
10. return suggested improvements.

The agent should be able to stop after any stage, change the design, swap a component, or replace a recipe step with direct operations.

### Profile-revolved components

Use a `revolved_profile` geometry recipe for rotationally symmetric parts such as columns, shafts, pedestal bases, handles, vases, and turned ornament. Each station is `[radius, z]` in meters around the component's local Z axis. Supply 2–128 stations and 3–256 circumferential segments. Heights must be strictly increasing or strictly decreasing; radii must be positive. VRE creates a capped mesh and returns normal preview geometry metrics. The profile does not touch the axis, so pointed poles and open-ended surfaces are not part of this first version.

Example geometry payload:

```json
{
  "kind": "revolved_profile",
  "profile": [[0.22, 0.0], [0.34, 0.12], [0.25, 0.82], [0.18, 1.0]],
  "segments": 48
}
```

## 11. Asynchronous tasks

Reconstruction, remeshing, high-resolution sculpting, baking, and rendering may take longer than a single tool call.

Long-running work should return a stable task ID, expose progress and current stage, allow safe cancellation, report partial outputs without presenting them as final, resume from checkpoints where feasible, and preserve project consistency if cancelled or failed.

Keep task status separate from operation success. A task may complete successfully while emitting quality warnings that require review.

## 12. Human approval and risk

Not all edits need confirmation. However, the system should make risk explicit.

Examples of higher-risk operations include deleting or replacing major scene branches, destructive remeshing without preserving source data, overwriting linked source assets, high-cost jobs that consume significant resources, and exporting over an existing target file.

Support explicit apply policies such as automatic, preview-required, or approval-required. The project owner or host agent decides the policy.

## 13. Model independence

Do not hard-code tool behavior around one model provider or one agent framework.

- Use JSON-schema-compatible typed contracts.
- Keep tool outputs concise and deterministic where possible.
- Include examples and meaningful error messages.
- Support standard MCP transport and a local CLI.
- Do not require proprietary model calls for core geometry operations.
- Allow the host agent to supply its own vision-language models, planning models, or code models.

## 14. Evaluation with real agents

The agent API is not successful merely because an MCP client can list its tools.

Build repeatable evaluation tasks: create a designed asset from a written brief; reconstruct a simple object from multiple views; inspect and refine an existing asset; fix a geometry validation issue; create a scene with spatial relationships; and compare revisions and explain the differences.

Measure task completion rate, tool calls and context tokens, unnecessary retries, invalid operation rate, time and resource cost, visual quality at multiple scales, and the percentage of results that remain editable and exportable.

A smaller toolset that agents can use reliably is better than a huge tool catalog that produces inconsistent results.
