# ADR 0009: Targeted scene and node inspection

- Status: Accepted for MCP resource templates
- Date: 2026-12-11

## Context

The MCP scene and node resource templates initially selected their requested
result from the complete project inspection report. That report calculates
world transforms, mesh bounds, and surface areas for every node. This made a
single-node resource request pay for geometry inspection across unrelated
scenes and meshes.

The MCP server owns one AgentSession. A session validates its project when
created, exposes only read-only project access, and validates every applied,
undone, or redone change before it is committed. This provides a validated
session invariant that can support narrower inspection methods without
revalidating the whole project for every resource read.

## Decision

Add targeted read methods to AgentSession:

- inspect_scene(scene_id) inspects only the requested scene and its nodes;
- inspect_node(node_id) locates a stable project node ID and inspects only
  that node, returning its containing scene ID.

Both methods reuse the same node inspection helper and geometry metrics as
inspect_project. They do not duplicate world-transform or mesh measurement
logic. They return None when a stable ID is not present.

Update the MCP resource templates:

- vre://scenes/{scene_id} delegates to AgentSession::inspect_scene;
- vre://nodes/{node_id} delegates to AgentSession::inspect_node.

The full project resource continues to use inspect_project, which validates
the supplied project and returns the complete report. The compact project
summary remains on summarize_project.

## Invariant and trust boundary

The targeted methods intentionally rely on the AgentSession invariant:
the project was validated when the session was created, the session never
exposes mutable project access, and all session mutations validate the
complete project before success. They are not a replacement for validation
when inspecting arbitrary externally supplied Project values. Callers with
an arbitrary project should continue to use inspect_project or
summarize_project.

## Consequences

- Scene and node resources compute geometry metrics only for the requested
  scene or node, rather than all meshes in the project.
- Targeted resource responses retain the same stable IDs, transforms, bounds,
  surface-area fields, and error semantics as the full report.
- MCP resources are now progressively efficient as well as progressively
  readable.
- The full project inspection contract is unchanged.
- Resource subscriptions, update notifications, and persistent revision
  snapshots remain later work.
