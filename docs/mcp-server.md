# VRE MCP server

The vre-mcp package exposes the VRE agent domain service to MCP clients over
the standard stdio transport. It is an adapter, not a second geometry or scene
engine: inspection, validation, semantic operations, and history all delegate
to vre-agent.

## Build and launch

Build the server:

    cargo build --release -p vre-mcp

Launch it with one existing native project:

    ./target/release/vre-mcp /absolute/path/to/project.vre

The executable speaks MCP JSON-RPC on stdin/stdout. It does not print startup
messages to stdout; startup and fatal errors are written to stderr. A client
normally launches it as a subprocess.

Example Claude Desktop configuration (replace both paths):

    {
      "mcpServers": {
        "vre": {
          "command": "/absolute/path/to/VRE/target/release/vre-mcp",
          "args": ["/absolute/path/to/project.vre"]
        }
      }
    }

## Tools

| Tool | Purpose |
|---|---|
| get_project_inspection | Versioned semantic project and geometry report |
| get_operation_schema | Authoritative JSON Schema for valid semantic operation documents |
| get_session_status | Current revision, saved revision, undo/redo depth, dirty state |
| preview_operation | Validate an operation document without mutation |
| apply_operation | Apply an operation to the live in-memory session |
| undo_last_operation | Revert the most recent session operation |
| redo_last_operation | Replay the most recently undone operation |
| save_project | Explicitly persist the current session to the launch-time project path |

Call get_operation_schema to retrieve the exact versioned contract before
constructing an operation document. preview_operation and apply_operation
accept a document object matching that schema. It remains the source of truth
for operation request fields and bounds. Coordinates and
dimensions are in meters.

Tool results currently return compact JSON documents in MCP text content.
The server does not expose raw vertex buffers.

## Session and persistence rules

- Each server process opens exactly one project and owns one in-memory AgentSession.
- Every edit is serialized through the session mutex; clients cannot mutate the
  project outside AgentSession.
- Preview does not modify the project, increment the revision, or allocate IDs.
- Apply, undo, and redo advance the session revision.
- Changes are not written automatically. Call save_project explicitly with
  expected_revision equal to the latest value returned by get_session_status.
- Saving targets only the project path supplied at process launch. It uses
  ProjectStore::save, which validates and atomically replaces the file.
- A stale expected_revision is rejected. This prevents a caller holding an
  old session snapshot from silently saving over newer edits.
- Operation history is process-local and is not serialized in .vre yet.
  Restarting the process reloads the saved project and starts a fresh history.

## Resources and resource templates

The server also exposes read-only JSON resources:

| URI | Content |
|---|---|
| `vre://project/summary` | Compact project identity, scene counts, geometry totals, and session revision |
| `vre://project/inspection` | Complete versioned semantic inspection report |
| `vre://schemas/agent-operation-v1` | Authoritative operation JSON Schema |

Two resource templates provide focused context without requiring the full
project report:

- `vre://scenes/{scene_id}` returns one scene and its semantic nodes.
- `vre://nodes/{node_id}` returns one asset/component, its parent, transforms,
  world position, and available geometry metrics.

Scene and node identifiers are stable project IDs, not list indexes. IDs can
be obtained from the project inspection or summary resources. Invalid or
unknown IDs return a resource-not-found error.

Each serialized resource is capped at 1,000,000 bytes. When a complete project
or scene report exceeds this bound, read the narrower scene or node resources
instead. The compact project summary uses `vre-agent::summarize_project`: it
validates the project and counts semantic nodes and mesh sizes without
calculating world transforms, bounds, or surface areas. The full project
resource uses `vre-agent::inspect_project`. Scene and node templates use the
validated session's targeted `inspect_scene` and `inspect_node` methods, so
unrelated scenes and meshes are not geometrically inspected.

Task progress/cancellation, persistent operation journaling, multiple
sessions, and network transports remain later milestones.

## Rust compatibility

The MCP adapter uses the official rmcp 3.13 SDK. That SDK requires Rust 1.88
or newer, so the workspace minimum Rust version is raised to 1.88. CI uses the
stable toolchain and validates the server as part of the full workspace build.
