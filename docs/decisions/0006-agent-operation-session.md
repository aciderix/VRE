# ADR 0006: Semantic agent operation sessions

- Status: Accepted for the first bounded editing surface
- Date: 2026-12-11

## Context

Inspection alone lets an agent understand an asset but not create or refine one. The next increment needs to prove a safe edit loop without exposing raw scene mutations or coupling the model to desktop UI automation.

## Decision

Add a transport-independent `AgentSession` in `vre-agent`. The session owns a validated `Project`, exposes the project read-only, and is the only route for edits within that session.

Supported operations in schema version 1:

- `create_asset`: create a named root asset;
- `create_component`: create a mesh-backed component under an existing asset/component;
- `rename_node`: rename a semantic node;
- `translate_node`: translate in parent-local meters;
- `set_transform`: replace local TRS.

Geometry recipes are intentionally bounded: centered cuboids, convex XY profiles extruded along local Z, and constant convex profiles swept along open 3D polylines. Agent requests are limited to 128 cross-section points and 256 path stations; dimensions and coordinates are bounded to 10,000 meters; names are limited to 128 UTF-8 bytes. The geometry layer independently bounds direct profile processing to 4096 points and rejects self-intersections and non-finite polygon arithmetic. Scene and project validation remain authoritative in the domain crates.

Every request has a read-only `preview` and an explicit `apply`. Preview validates parameters, target IDs, transforms, composed world matrices, and the resulting geometry without mutating state or allocating entity IDs. Apply repeats validation, creates or changes the scene, validates the entire project, increments a session revision, and returns a receipt with stable IDs.

The session stores inverse actions for undo and replays the original request for redo. Created node IDs are preserved during redo. New edits clear the redo stack. History is capped at 128 entries per direction and remains in memory only.

The CLI supports:
- `preview-op PROJECT REQUEST.json`: emit a JSON plan without saving changes;
- `apply-op PROJECT REQUEST.json OUTPUT.vre`: apply one operation and save the result to the explicitly supplied output path.

The JSON request contract is published as `schemas/agent-operation-v1.schema.json`.

## Consequences

- Agents can create a basic semantic asset hierarchy using domain operations, not clicks or raw vertex arrays.
- Previews provide geometry measurements before mutation.
- IDs are project-unique within the session; receipts include revisions and affected IDs.
- The CLI demonstrates a single-operation request/application flow.
- Undo/redo is available through the live Rust API, but the history is not persisted in `.vre` files and a CLI process cannot carry it into the next invocation.
- MCP transport, persistent operation journaling, richer geometry recipes, and destructive-operation approval policies remain future work.
