# ADR 0007 — The reference-to-asset loop

Accepted as the direction for M2–M3 review work. Builds on [ADR 0004](0004-reference-review.md) and [ADR 0005](0005-registered-references.md). Steps 6 and 7 are implemented as described in [ADR 0009](0009-stored-reviews-and-repair-passes.md).

## Context

The SVG & 3D Design package 0.1.2 ([inventory](../reference-targets.md#what-svg--3d-design-contributes)) describes a working method for an agent that turns a visual reference into an editable asset. VRE adopted its five-criterion rubric, matched-framing comparison and protected regions. The [December 2026 audit](../audits/2026-12-12-audit.md#3-le-plug-in--svg--3d-design--012) found the rest of the method missing from the plan:

- preparing a reference that the target medium can carry, and recording whether the user supplied it or a model generated it;
- building one representative feature in context before repeating a technique;
- localized review notes and one or two changes per repair pass, with a return to the last good state;
- economy: the editable source must stay more compact and more meaningful than the geometry it produces;
- physical requirements that govern geometry while references only guide appearance;
- an honest delivery that lists what was checked and what was not.

The package is a third-party input without a redistribution licence. VRE paraphrases its principles and reuses none of its files.

## Decision

Organize review work around one loop, implemented with typed VRE operations rather than prompts alone:

1. **Brief and requirements.** A typed intent (faithful reconstruction, style-preserving enhancement, redesign or partial preservation), viewing distances, measured requirements and exclusions travel with the brief.
2. **Reference.** A reference record carries its authority (supplied, generated or derived), its intended relation to the asset, its views and a readiness review. VRE separates the design from capture artifacts such as glare or paper edges. Image generation, when used, stays in the host and is recorded as provenance.
3. **Blockout.** Silhouette, proportions and overlaps come first, inspected in silhouette and clay views.
4. **Representative feature.** One defining feature is built and reviewed in context before its technique is repeated.
5. **Matched comparison.** `register` and `compare` measure at fixed framing; measurements locate a defect but never grant fidelity.
6. **Located critique.** Each low grade cites a region, the reference fact, the visible difference and the next edit. Reviews are stored with the project, so regressions are detected against the last accepted review rather than entered by hand.
7. **Repair pass.** A pass holds a hypothesis and at most two typed changes, compares before and after at fixed cameras, rechecks neighbours and a second angle, and restores the last good state when a check regresses. It stops on acceptance, an exhausted budget or no improvement.
8. **Assembly integrity.** Floating parts, unintended interpenetration and declared contacts are checked across the assembly.
9. **Editability budget.** VRE reports the share of raw triangle data in the source, the share of parts driven by declared controls, controls without effect and the ratio of source size to triangles. Benchmarks set thresholds, in the spirit of the package's rule that an SVG must not exceed its PNG.
10. **Delivery report.** An export lists units, assumptions, the checks performed and those not performed, and renders what the delivery format cannot carry, such as VRE's procedural grain.

VRE also ships an agent skill: a short guide to this loop and the tool sequence, distributed with the MCP server instructions.

## Consequences

The [roadmap](../roadmap.md#next-steps) orders the work. Declared parameter ranges, structured errors and bounded responses from [ADR 0006](0006-reliable-foundations-for-agents.md) are prerequisites. The editability budget will expose that the current examples keep much of their construction logic in Python generators. Rebuilding the Observatory Gate in VCL is the first test of the loop on a real asset.

Artistic grades remain judgments supplied by an agent or artist. The loop structures how they are recorded and acted on; it does not compute them.
