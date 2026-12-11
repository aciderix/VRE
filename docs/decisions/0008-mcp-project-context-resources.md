# ADR 0008: Bounded MCP project context resources

- Status: Accepted for the first read-only MCP resource surface
- Date: 2026-12-11

## Context

The first MCP transport exposes project inspection and editing tools, but a
single large inspection response is not a good default context strategy for
large scenes. Agents need addressable, stable, progressively readable context.

The Rust agent service already produces the authoritative semantic inspection
report with stable project, scene, and node IDs. MCP resources should expose
that data without duplicating scene traversal or geometry calculations.

## Decision

Add read-only JSON resources to the existing vre-mcp server:

- vre://project/summary: compact project identity, scene summaries, geometry
  totals, and current session/save revisions;
- vre://project/inspection: the complete versioned vre-agent inspection;
- vre://schemas/agent-operation-v1: the authoritative operation JSON Schema.

Add resource templates:

- vre://scenes/{scene_id} for one scene and its semantic nodes;
- vre://nodes/{node_id} for one asset or component by stable project ID.

The compact project summary uses a dedicated vre-agent summarization service
that validates the project and counts nodes, meshes, vertices, and triangles
without calculating world transforms, bounds, or surface areas. Detailed
project, scene, and node resources use inspect_project. Resource endpoints are
not a second scene or geometry API. Scene and node IDs are numeric project IDs,
never list offsets or viewport coordinates.

Each serialized resource is limited to 1,000,000 bytes. Clients should begin
with the compact summary, then read one scene and specific nodes as needed.
When a full project or scene payload exceeds the limit, the client can use the
narrower resource template.

## Consequences

- MCP clients can progressively inspect project context without requesting
  every node's geometry data in every interaction.
- Resource URIs remain stable across scene ordering changes because they use
  persisted project IDs.
- The complete inspection is still available for small and medium projects.
- The byte limit prevents one response from flooding the model context.
- Resource content remains read-only. Mutations continue through typed
  preview/apply tools and AgentSession.
- Resource update notifications, subscriptions, pagination, persistent
  revision history, and multiple project sessions remain future work.
