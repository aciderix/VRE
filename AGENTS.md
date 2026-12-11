# Instructions for coding agents

This repository defines VRE: a Rust-first, AI-native 3D reconstruction and artistic authoring environment.

Before making architectural changes, read:
- `README.md`
- `docs/vision.md`
- `docs/architecture.md`
- `docs/agent-interface.md`
- `docs/reconstruction.md`
- `docs/artistic-pipeline.md`
- `docs/roadmap.md`

## Product invariants

1. VRE is designed for AI agents as first-class creators, not as a thin scripting layer over a human-oriented editor.
2. Artistic quality is a core goal. Do not reduce the product to primitive generation, random displacement, or texture-only detail.
3. Reconstruction and artistic authoring are complementary engines sharing one editable project and scene model.
4. A point cloud, depth map, Gaussian representation, or attractive render is not automatically a production-ready editable asset.
5. Preserve semantic parts, relationships, source evidence, and uncertainty.
6. Never label guessed hidden geometry as observed fact.
7. Use hybrid geometry representations where appropriate; do not force every operation into polygon meshes.
8. Agent operations must be typed, discoverable, bounded, inspectable, and reversible where practical.
9. The Rust core owns domain logic. External model workers are replaceable adapters.
10. The desktop UI, MCP server, CLI, and SDK must use the same domain operations.

## Rust engineering rules

- Keep core domain crates independent from UI, transport, and model-specific code.
- Avoid circular dependencies.
- Define units, coordinate conventions, IDs, and serialization contracts explicitly.
- Prefer typed operations and structured errors over stringly typed commands.
- Validate imported geometry and worker outputs at trust boundaries.
- Keep long-running jobs cancellable and project writes atomic.
- Use deterministic seeds for stochastic operations whenever possible.
- Add tests for geometry invariants, serialization, migrations, and operation history.
- Do not introduce a dependency before checking its maintenance, license, platform support, and actual fit.
- Do not create a crate for every file. Split on stable domain boundaries.

## AI-facing feature requirements

Every new agent-facing operation should document:
- purpose and appropriate use;
- input schema, units, valid ranges, and defaults;
- preconditions and target identity;
- side effects and destructive impact;
- preview behavior;
- result schema and stable IDs;
- diagnostics and failure modes;
- undo or compensation behavior;
- one realistic example.

Prefer semantic operations such as “apply a relief motif to this selected surface region” over UI-coordinate automation or giant opaque generation calls.

## Reconstruction requirements

- Distinguish relative depth from metric depth.
- Track camera assumptions and calibration status.
- Preserve reference image IDs and provenance.
- Localize uncertainty to claims, components, or regions.
- Separate observed, inferred, completed, designed, and imported content.
- Report failure conditions such as insufficient overlap, reflective surfaces, or missing scale.

## Artistic quality requirements

- Consider silhouette and large forms before fine detail.
- Build secondary structure and semantic components before micro detail.
- Do not use texture noise to hide weak geometry.
- Use geometry for details that affect silhouette, relief, shadow, or close-up readability.
- Make repeated motifs coherent and surface-aware.
- Inspect assets from multiple views and at intended camera distances.
- Keep artistic review separate from technical validation.

## Interchange and project format

- Keep the native `.vre` project as the editable source of truth.
- Treat GLB/OBJ and future interchange formats as explicit derived exports.
- Preserve semantic node hierarchy, local transforms, and stable VRE identifiers wherever the target format permits.
- Validate numeric ranges and format limits before writing binary output.
- Test container headers, chunk lengths, buffer alignment, accessor ranges, hierarchy, and transforms.
- Never silently omit unsupported properties; document export limitations and produce diagnostics.
- Version native project schema changes and include migration/round-trip tests.

## Change discipline

- Read the relevant docs before changing architecture.
- For major decisions, add an ADR under `docs/decisions/`.
- Keep implementation and documentation in sync.
- Do not claim a capability is implemented unless it exists and is tested.
- Prefer a small vertical slice with working tests over broad unconnected scaffolding.
- Report known limitations explicitly.
- Never silently break the project schema; use explicit migrations.

## Repository status

The project begins as a design foundation. If a feature is not implemented yet, treat documentation as a plan, not as evidence of existing functionality.