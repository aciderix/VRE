# Agent-native interface

This document describes the target API. Consult the [quickstart](quickstart.md) for executable examples and the [roadmap](roadmap.md) for the order of delivery.

## 1. First-class agent access

The agent interface is part of VRE's product architecture. It must not be a thin translation of desktop controls or an unstructured collection of helper scripts.

An agent should be able to work with design intent, assets, parts, constraints, geometry operations, diagnostics, and revisions. It should not need to know how the viewport is laid out or how a vertex buffer is stored.

The same domain API should power:
- MCP tools and resources;
- the command-line interface;
- the Rust SDK;
- the desktop application's own automation and macro features.

## 2. Design rules for tools

Every exposed tool should follow these rules.

### Semantic
Use domain language. Prefer `create_asset`, `define_component`, `refine_silhouette`, `apply_relief_pattern`, `inspect_geometry`, and `validate_asset` over mouse clicks, viewport coordinates, or generic `execute_script` calls.

### Typed and bounded
Inputs must have explicit schemas, units, valid ranges, defaults, and target IDs. Avoid ambiguous free-form parameter blobs when a typed structure is possible.

### Discoverable
A tool description should say what it does, when to use it, what it modifies, required preconditions, expected output, and important limitations.

### Inspectable
Agents must be able to ask what exists, what an operation changed, what failed, and what evidence supports an inference.

### Reversible
Prefer preview + apply workflows, transactional edits, stable history, and undo/compensation.

### Composable
A sophisticated workflow should be built from small operations and reusable pipeline steps. Do not hide every feature inside one opaque `generate_3d_asset` tool.

### Context-efficient
Return concise summaries by default, with stable IDs and optional detail expansion. Do not return millions of vertices or entire texture buffers to the model.

## 3. Interface surfaces

### MCP

MCP is the preferred general connection for external language-model agents. VRE should expose:
- tools for actions and queries;
- resources for project, scene, asset, operation, and diagnostic context;
- prompt templates only where they provide reusable workflows.

Keep MCP as a transport adapter over the VRE agent service. Business rules belong in Rust domain services, not in MCP handlers.

### CLI

The CLI provides deterministic automation and a human-debuggable escape hatch. It should support:
- project inspection;
- imports and exports;
- pipeline invocation;
- operation execution from JSON;
- diagnostic report generation;
- task status and cancellation.

Command output should support JSON mode and concise human-readable mode.

### Rust SDK

The SDK should expose typed data structures and operations for native Rust integrations. It should not require an MCP server to be running.

### Desktop

The desktop UI is for human review, art direction, visual inspection, and direct editing. It should expose the same operations and history system, not a parallel undocumented state model.

## 4. Tool families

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
| Delivery | [Measure a revision or preview with `delivery`, then write a checked GLB with `export_glb`](delivery.md#agent-contract). Portable packaging is planned. |

These names are conceptual. Final tool names and schemas should be established by the first protocol implementation and tested with multiple agent clients.

## 5. Read-before-write workflow

Agents must be able to inspect a project before changing it.

A recommended default loop:

1. **Discover:** obtain project summary, tool capabilities, and relevant resource IDs.
2. **Inspect:** retrieve only the scene, asset, or geometry context needed for the task.
3. **Plan:** create a proposed sequence of operations with dependencies and expected impact.
4. **Preview:** execute expensive or high-risk steps in preview mode where supported.
5. **Apply:** apply operations to explicit targets and parameters.
6. **Inspect result:** read the operation summary, diagnostic outputs, and changed IDs.
7. **Iterate:** make targeted corrections, not blind whole-project regeneration.
8. **Commit revision:** name a meaningful state or checkpoint.
9. **Validate and deliver:** run quality checks and export.

An agent should be able to request a plan without modifying the project. Preview and apply must be separate when an operation is destructive, costly, stochastic, or difficult to reverse.

### VCL declarations and spatial queries

An agent expresses editable construction in the [VRE Creative Language](decisions/0002-vcl-and-inspection.md). The first representation uses versioned JSON with typed parameters and references. A declaration says how to build a feature. An operation records a specific change to a project. An agent should be able to inspect the compiled operations, affected IDs and validation errors before applying a declaration.

For example, when a ring hides an engraving, identify the camera, selected pixel or region and scene revision. Query the nearest visible part and occluded candidates, then inspect separation, contact or intersection in project units. Return stable part IDs and a view reference. After changing one parameter, render the same view to check visibility and inspect another to detect collisions. Reject ambiguous targets or request a better view.

## 6. Proposed operation envelope

Every operation request should have a stable envelope. The exact serialization will be versioned, but the conceptual shape is:

```json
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
```

This is illustrative, not the final schema. Units and numeric ranges must be explicit, and the system must not silently reinterpret invalid values.

An operation result should include:
- status and stable operation ID;
- changed object IDs;
- concise summary of what changed;
- diagnostics and warnings;
- preview or artifact references;
- elapsed time and task ID for long jobs;
- rollback or undo reference when available.

## 7. Plan, preview, apply

Operations should support one or more of these stages:

- **Plan:** validate inputs and return intended effects, dependencies, cost estimate, and risk.
- **Preview:** calculate a non-committing result or temporary artifact where practical.
- **Apply:** commit the operation to the project.
- **Inspect:** return a structured report and visual artifacts.
- **Undo:** reverse or compensate for the committed operation.

Do not pretend every operation can be perfectly reversible. For operations that cannot be replayed deterministically, preserve source data and checkpoints and provide explicit limitations.

## 8. Context architecture

Model context is limited. VRE must make useful project information available progressively.

### Default compact summary
A project summary should include:
- project and scene IDs;
- scene hierarchy overview;
- asset names and roles;
- bounding boxes and scale;
- reference count and status;
- active revision;
- pending tasks;
- warnings and unresolved uncertainty.

### On-demand detail
Agents can request:
- one asset's component tree;
- geometry statistics;
- material assignments;
- topology report;
- reference evidence;
- specific operation history;
- render captures;
- a selected region's detail.

### Stable resources
Use stable IDs and addressable resources. Never require an agent to rely on changing list indices or viewport coordinates as the identity of an object.

### Visual context
Provide render captures, turntables, crops, diagnostic images, and camera metadata as separate artifacts with descriptive IDs. Include the view configuration used to create each capture.

### Large outputs
Keep large geometry buffers, images, and textures in project assets. Return resource handles, summaries, hashes, and bounded previews rather than embedding massive payloads in tool responses.

## 9. Creative workflows as reusable recipes

Expose recipes as transparent compositions of underlying operations. A recipe should remain inspectable and editable, not become an opaque magic button.

Example: `create_stylized_fantasy_relic`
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

### From a recipe to an agent-created tool

An agent could package the Observatory Gate's border as a tool taking an arch path, motif, width and clearance. The tool should expose its version, typed inputs and limits, required capabilities, VCL composition, expected outputs, tests and undo behavior. Inspect the expanded plan before applying it to another surface.

Check the tool against a valid span, a span too short for the motif and an exhausted budget. Limit nesting, geometry growth and work per invocation. A composition inherits the caller's permissions and quotas. Reject cycles and unsupported operations. Roll back failed edits and explain the failing step. Reuse requires a passing fixture and a traceable version.

### Private creative memory and shared knowledge

Keep the reasons behind accepted and rejected revisions with the project. Attach each memory to its author, scope, revision and supporting comparison. An artist can inspect, amend or delete it. Verify that opening another project cannot retrieve the first project's private notes.

A separate knowledge base can provide licensed examples and principles of architecture, anatomy, fabrication, natural growth and materials. Return source, version, license and relevant excerpt or reference with each suggestion. Treat suggestions as hypotheses subject to the current brief. A general rule about arch construction cannot override measurements from the current site. Check publication rights before packaging any source.

## 10. Asynchronous tasks

Reconstruction, remeshing, high-resolution sculpting, baking, and rendering may take longer than a single tool call.

Long-running work should:
- return a stable task ID;
- expose progress and current stage;
- allow safe cancellation;
- report partial outputs without presenting them as final;
- resume from checkpoints where feasible;
- preserve project consistency if cancelled or failed.

Keep task status separate from operation success. A task may complete successfully while emitting quality warnings that require review.

The prototype implements the first four points and the last, as [ADR 0016](decisions/0016-progress-cancellation-and-background-tasks.md) records. Long tools report their stage and progress, MCP progress notifications included, and stop at their next step when cancelled. In the MCP server, `start`, `task` and `cancel` run read-only tools in the background under a stable task ID. A finished task reports whether the project has moved on since its result. Partial outputs and checkpoints remain to be built.

## 11. Human approval and risk

Not all edits need confirmation. However, the system should make risk explicit.

Examples of higher-risk operations:
- deleting or replacing major scene branches;
- destructive remeshing without preserving source data;
- overwriting linked source assets;
- high-cost jobs that consume significant resources;
- exporting over an existing target file.

Support explicit apply policies such as automatic, preview-required, or approval-required. The project owner or host agent decides the policy.

## 12. Model independence

In the [native multi-view test](native-multiview.md), the host agent supplies interpretation and chooses edits. Supply stable view IDs, crop transforms, camera assumptions, part correspondences and per-view error summaries on demand. A fit task accepts only construction views. A separate evaluation task scores the frozen revision. Both must work with external model adapters disabled.

Do not hard-code tool behavior around one model provider or one agent framework.

- Use JSON-schema-compatible typed contracts.
- Keep tool outputs concise and deterministic where possible.
- Include examples and meaningful error messages.
- Support standard MCP transport and a local CLI.
- Do not require proprietary model calls for core geometry operations.
- Allow the host agent to supply its own vision-language models, planning models, or code models.

VRE should be useful with different hosted and local agents.

## 13. Evaluation with real agents

The agent API is not successful merely because an MCP client can list its tools.

Build repeatable evaluation tasks:
- create a designed asset from a written brief;
- reconstruct a simple object from multiple views;
- inspect and refine an existing asset;
- fix a geometry validation issue;
- create a scene with spatial relationships;
- compare revisions and explain the differences.

Measure:
- task completion rate;
- number of tool calls and context tokens;
- unnecessary retries;
- invalid operation rate;
- time and resource cost;
- visual quality at multiple scales;
- percentage of results that remain editable and exportable.

A smaller toolset that agents can use reliably is better than a huge tool catalog that produces inconsistent results.
