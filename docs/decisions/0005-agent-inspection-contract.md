# ADR 0005: Versioned agent inspection and diagnostic views

- Status: Accepted for the first agent-facing read path
- Date: 2026-12-11

## Context

Agents need reliable scene context before issuing creative operations. A plain text summary omits hierarchy transforms, geometry scale, and spatial bounds. Returning complete vertex buffers is wasteful and makes responses unbounded. A viewer-only inspection path would force MCP and SDK adapters to duplicate domain logic.

The first visual viewport is a deterministic CPU reference renderer. Its camera and rasterization can be used headlessly, but it is not a production PBR renderer.

## Decision

Introduce a transport-independent Rust crate named vre-agent. Its first public service is project inspection:

- validate the project before producing a report;
- return stable numeric project, scene, node, and parent IDs;
- preserve semantic node kind and local transforms;
- expose complete row-major affine world transforms and world positions;
- summarize mesh counts, local/world bounds, surface area, and degenerate triangle counts;
- declare the coordinate convention explicitly: meters and Z-up;
- keep vertex and index buffers out of the default response;
- serialize a versioned JSON-compatible report.

The same crate exposes four deterministic solid diagnostic views: front, right, top, and three-quarter. Each view returns camera metadata, render statistics, and a separate RGBA frame. The CLI adapter saves frames as PNG artifacts and returns their paths and coverage metrics in the JSON envelope.

The default report is read-only. It does not modify the project or persist camera state. View output is bounded by the existing viewport dimension and pixel limits.

## Contract

The CLI envelope uses format identifier vre.agent_inspection and schema version 1. Its nested inspection report also has schema version 1. The machine-readable compatibility contract is published in `schemas/agent-inspection-v1.schema.json`. IDs are stable project identifiers, not list indices. World transforms are row-major 4x4 affine matrices; local transforms remain TRS values.

The optional render size is supplied as WIDTHxHEIGHT. When omitted, the CLI uses 512x512. The renderer enforces its existing maximum dimension and pixel count. Captures contain simple reference shading; they are not evidence of PBR material quality or final production appearance.

## Consequences

- MCP, CLI, desktop automation, and Rust SDK adapters can share the same inspection contract.
- Agents can reason about object identity, hierarchy, scale, and bounds without receiving raw geometry.
- Visual feedback can be attached to a specific camera configuration and compared reproducibly.
- The report schema is a compatibility surface and must be versioned when fields or semantics change.
- CPU renderer clipping, shading, and performance limitations remain visible and documented.
- This is an inspection service, not yet an MCP server, editing API, task scheduler, or reconstruction worker.
