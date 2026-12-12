# ADR 0004 — Reference evidence and local review

Accepted for the agent review prototype.

## Context

A controlled trial on the [quill](../refinement.md) gave identical outer silhouettes for several different stone sizes. The closest photographic match crossed its setting. Mesh counts, one image comparison or a single averaged artistic score would all miss important defects.

## Decision

Keep three distinct operations in the Rust SDK, CLI and MCP. A registered PNG and fixed camera support image comparison. A minimum-distance query checks selected pairs on the evaluated geometry. A separate assessment records observations supplied by the reviewing agent or artist at the level of a whole model and named features. Visibility and grade requirements are checked independently for every cell.

Treat reference PNGs and assessment records as caller-managed evidence identified by a source label. The SDK takes bytes. Only the CLI reads a reference path selected by its caller. The MCP request contains the PNG bytes inline and has no path access. A comparison can propose an ordinary revision-bound edit. The agent retains control of preview, apply, undo and the decision to keep a revision.

Retain vector contours as path data in VCL. Interpret a bounded subset of SVG path syntax without parsing XML, loading external assets or invoking a separate editor.

## Consequences

The [procedure](../refinement.md) is reproducible with local files and no external model. Registration, attribution of visual causes and artistic grades remain reviewer responsibilities. One view cannot establish hidden structure. Contact constraints apply only to named pairs. Future work includes tracking references across multiple cameras, structured review history and verification of surface attachment after shape changes.
