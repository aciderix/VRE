# ADR 0007: MCP stdio adapter over the agent domain service

- Status: Accepted for the first MCP transport
- Date: 2026-12-11

## Context

VRE has a transport-independent AgentSession with bounded inspection,
preview/apply, and in-memory undo/redo. MCP is the preferred general connection
for external language-model agents, but transport code must not duplicate
scene validation, geometry construction, project mutation, or operation rules.

The repository already has a Rust-native domain service and a JSON Schema for
agent operations. The next vertical slice should make that service usable from
an MCP client without adding a parallel API.

## Decision

Add crates/vre-mcp, a stdio MCP server built on the official Rust rmcp SDK. It
opens one validated .vre project per process and delegates to vre-agent.

The first tool surface is:
- get_project_inspection;
- get_operation_schema;
- get_session_status;
- preview_operation;
- apply_operation;
- undo_last_operation;
- redo_last_operation;
- save_project.

Operation tools accept the existing versioned operation document and use
AgentSession for all preview, apply, undo, and redo behavior. The published
agent-operation-v1 JSON Schema remains authoritative and is retrievable through
the get_operation_schema tool.

The process keeps one in-memory session. Changes require an explicit save to
the project path supplied at launch. Save requires the caller's expected
session revision and uses the existing validated, atomic ProjectStore::save.
There is no arbitrary path parameter on the save tool.

MCP transport and tool handlers are adapters only. Domain behavior remains in
vre-agent, vre-project, and lower-level domain crates.

## Compatibility

rmcp 3.13.0 requires Rust 1.88. The workspace rust-version therefore moves
from 1.85 to 1.88. The dependency is built without default features; only
macros, schema generation, server support, and stdio transport are used.

## Consequences

- MCP clients can inspect and edit a VRE project without desktop UI automation.
- Preview remains read-only and apply uses the same validation and stable IDs
  as the CLI/Rust API.
- Session mutations are serialized within one process.
- Explicit save and revision checking reduce accidental lost updates.
- The process is limited to one project and one in-memory history.
- MCP resources, network transport, persistent history, tasks, and cancellation
  are intentionally deferred; this ADR does not claim those capabilities.
