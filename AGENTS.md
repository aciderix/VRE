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

In this codebase, that means:
- Add agent-facing operations to the `vre::tools` catalog with a typed input schema, a description and accurate read-only, destructive and idempotent hints. The MCP server and `vre call` must stay thin adapters over it.
- Return a bounded summary by default. Offer pages (`detail`, `offset`, `limit`) and an explicit `full` detail for large reports. Keep default responses on the largest example under 16 KiB.
- Fail with a `vre_core::Error` whose code matches the cause and whose `target` names the item at fault. Never ask clients to parse messages.
- Write project files only through `ProjectFile`, so every writer takes the lock. Never read, modify and replace a project or library without it.
- Declare the unit, range and purpose of every control in example documents, and reject out-of-range values rather than clamping them.

## Reconstruction requirements

For reference-based work, start by drawing and measuring the subject in the source images. Record the camera assumptions, matched features and unresolved areas that guide construction. Use [blueprint](docs/blueprint.md) for registered curves and surface strips where applicable. Keep subsequent render comparisons separate from construction evidence.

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

## Change discipline

- Read the relevant docs before changing architecture.
- For major decisions, add an ADR under `docs/decisions/`.
- Keep implementation and documentation in sync.
- Do not claim a capability is implemented unless it exists and is tested.
- Prefer a small vertical slice with working tests over broad unconnected scaffolding.
- Report known limitations explicitly.
- Never silently break the project schema; use explicit migrations. Add a migration step and a fixture of the older format under `tests/fixtures/` for every format change.

## Handing work over between agents

Several agents work on this repository, one at a time on a given branch.

- Before anything else, read `HANDOFF.md` at the repository root if it exists. It states the goal, what is done and what is not, the branch and last pushed commit, the next steps in order, the commands that verify the work and the decisions already taken. Follow it unless the person says otherwise.
- Fetch the branch and merge what another agent pushed before you change anything. Never rewrite or force-push history another agent pushed.
- When you stop before a task is finished, bring the work to a consistent point, commit and push it, and rewrite `HANDOFF.md` for the next agent, who knows nothing of your conversation. Delete it in the commit that finishes the task.

### Codex usage warning

In a trusted checkout, review the two project hooks in Codex with `/hooks` (or Settings → Hooks). They need Python 3 and Git. On a prompt or after a tool call, [the hook](scripts/codex_usage.py) reads up to 2 MiB from the tail of the current session transcript. It checks Codex's primary and secondary account windows independently. At 10% remaining or less, it alerts the user and agent once per session, window and reset. Only empty deduplication markers are stored in ignored `out/codex-usage/`. No network requests or credentials are needed. To inspect a known rollout manually, run `python3 scripts/codex_usage.py --check PATH.jsonl`.

At the warning, checkpoint the current task and refresh `HANDOFF.md` before starting more work. The hook itself never commits or pushes. Some hosted sessions lack hooks, a transcript or current rate-limit events. An expired window is ignored. Silence gives no assurance of remaining quota. Keep a recoverable checkpoint at each milestone even then. Never infer account quota from context tokens.

## Repository status

The project begins as a design foundation. If a feature is not implemented yet, treat documentation as a plan, not as evidence of existing functionality.