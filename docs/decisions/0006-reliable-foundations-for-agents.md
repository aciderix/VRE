# ADR 0006 — Reliable foundations for agent clients

Accepted for the workshop prototype. Builds on [ADR 0002](0002-vcl-and-inspection.md) and [ADR 0005](0005-registered-references.md). The [December 2026 audit](../audits/2026-12-12-audit.md) records the problems this decision addresses.

## Context

The audit measured the prototype as an agent would use it. Two concurrent edits to one project both reported success while one was lost, in ten trials out of ten. Errors were free text, so a client could not tell a stale revision from a missing part without parsing prose. History kept snapshots and labels but not the operations, and dropped old states without saying so. Parameters were bare numbers with no unit or range. On the largest example a single `inspect` call returned about 640 KiB, enough to exhaust an agent's context. The CLI and the MCP server dispatched each operation separately, so their behaviour could drift.

## Decision

1. **Structured errors.** Every interface reports `vre_core::Error`: a stable snake_case `code`, a `message` and optional `target`, `hint` and `details`. Codes distinguish invalid input and documents, missing items, existing destinations, ranges, budgets, stale revisions, conflicts, busy locks, preconditions, unsupported versions, integrity failures, I/O and internal faults. A client branches on the code; the message explains it.
2. **Serialized writers.** A writer holds an exclusive advisory lock on a sidecar `.NAME.vre-lock` file while it reads, changes and atomically replaces a project. Creation refuses an existing file under the same lock. A long-lived editor keeps the SHA-256 of the bytes it loaded and reports `conflict` rather than overwriting outside changes. The lock file is never deleted, so two writers cannot lock different files with one name. Waiting longer than ten seconds reports `busy`. Standard library file locking sets the minimum Rust version to 1.89.
3. **Format 2 with a journal and explicit migrations.** Each commit, undo and redo appends an event with the revision, base revision, a compact summary of the operations, the actor and the time. The undo window keeps 32 states and the journal 256 events; both count what they drop. Format 1 projects migrate on load through a chain of tested JSON transformations. Newer or unknown versions fail with `unsupported_version`. The actor comes from `VRE_ACTOR` or `cli`, `studio`, or `mcp:CLIENT` from the MCP initialization.
4. **Declared controls.** A VCL parameter may declare its unit, inclusive range and purpose. Out-of-range values fail with `out_of_range` instead of being clamped. Bare numbers stay valid and round-trip unchanged, following the optional-field precedent of [ADR 0003](0003-editable-ornament-and-surface-review.md). The examples declare every control.
5. **One bounded tool layer.** `vre::tools` owns the catalog, input schemas, behaviour hints and dispatch. The MCP server is a transport over it and `vre call` runs the same tools from the shell. Read tools answer with a summary by default, per-part pages on request and complete reports only when asked. Default responses on the largest example stay under 16 KiB. Fractional numbers carry `f32` precision.
6. **Observable behaviour.** `VRE_LOG` enables logs on stderr. Each tool call reports its name, actor, duration, response size and outcome, which supplies call telemetry to agent evaluations.

## Consequences

Concurrent agents, Studio and scripts can share a project without silent loss. Tests reproduce the race with six processes. A failed edit writes nothing. Old binaries reject format 2 projects with a clear version error and cannot read declared parameters; [ADR 0003](0003-editable-ornament-and-surface-review.md) accepted the same trade-off for optional material fields. Lock files appear beside edited projects and are ignored by Git.

Agents read less and learn more per call. A complete report remains available but must be requested. Nested preview edits in the tool schemas point to the `preview` schema instead of repeating it.

New dependencies were checked for maintenance, licence and platform support: `sha2` in the core for fingerprints, `tracing` and `tracing-subscriber` (MIT, Tokio project) without default features, and `proptest` as a development dependency for property tests. CI now covers Linux, macOS, Windows, the minimum Rust version, the full-resolution tests, Khronos validation of the exported GLBs and the official MCP Python SDK.

## Not decided here

The journal records operations but cannot replay a session beyond the snapshot window. Branches, long tasks with cancellation and server-side staged edits remain open. VCL still compiles references directly to meshes: the dependency graph described in ADR 0002 is planned for a later VCL version, together with derived parameters.
