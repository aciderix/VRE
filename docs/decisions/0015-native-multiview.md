# ADR 0015 — One host agent and native multi-view tools

Accepted as a development direction. Extends [ADR 0001](0001-rust-first-core-and-replaceable-inference.md) and [the reference loop](0007-reference-to-asset-loop.md). The [cube study](../native-multiview.md) is planned.

## Context

An agent can interpret a sheet of related views, name the components and decide which differences matter. It needs precise measurements, editable geometry and feedback from several projections. The original implementation order put a model-worker protocol ahead of those tools.

## Decision

Use the host agent for semantic interpretation, design choices and artistic critique. VRE will perform image measurements, projection, silhouette intersection, constrained search, authoring, rendering and diagnostics locally in Rust. Run the entire reference-to-GLB benchmark with the host agent and the CPU tools alone. VRE must require no additional model, weights, inference service, subscription, dedicated GPU or external editor for that path. The host agent may itself be local or hosted.

Keep progress, cancellation and safe recovery first. Then deliver the [native sequence](../roadmap.md#next-steps). Preserve the earlier worker boundary for optional research after the native baseline. An experiment needs explicit opt-in, separate provenance and its own comparison against that baseline. Never silently send source images to a service or use an adapter to pass the native benchmark.

## Consequences

- Exercise the same domain operations from the CLI and MCP. Check that the VRE process can replay an agent's recorded choices without networking or a worker installed.
- Preserve the original sheet and per-view uncertainty. Register before comparing. Keep camera calibration, geometry fitting and independent evaluation separate.
- A visual hull estimates the outer envelope. The agent still authors recesses, resolves contradictory evidence and reviews the result. Unresolved regions stay visible in the report.
- Keep the original M0–M8 milestones and five art studies. The cube adds a test of one object seen from several directions. Single images, video, prepared depth and original design briefs remain supported goals.
