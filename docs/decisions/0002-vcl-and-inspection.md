# ADR 0002 — Declarative VCL and headless inspection

**Accepted for the first prototype.** This decision follows [ADR 0001](0001-rust-first-core-and-replaceable-inference.md).

## Context

An agent needs to change a specific design choice, predict the affected parts and see the result. A list of triangles loses construction intent. Separate implementations of modeling commands in each client would make changes difficult to reproduce.

## Decision

- Start with a typed, versioned JSON representation of the VRE Creative Language (VCL). Preserve stable identities, authoring parameters, references and dependencies across edits.
- Compile declarations in `vre-core` into concrete, inspectable geometry operations. Check references and detect dependency cycles before applying a change. Use the same validation, execution and history path for all callers.
- Keep CLI and MCP adapters thin. Use deterministic CPU inspection and GLB export to exercise the loop on a machine without a graphics window. Keep the editable source and project history alongside derived results.

## Consequences

Test a parameter change through compilation, inspection, undo, project reload and export. Verify affected and untouched component identities. Include invalid references, cycles and unsupported schema versions in failure tests. Compare output using the same camera and rendering settings. Keep the native project authoritative when an export format cannot express a dependency.

## Open questions

Use the [benchmark projects](../quality-and-evaluation.md#benchmark-projects) to decide which operations deserve first-class syntax. The complete grammar, execution optimizations, interactive renderer, geometry libraries and model runtimes remain open. Record later choices with evidence from prototypes.
