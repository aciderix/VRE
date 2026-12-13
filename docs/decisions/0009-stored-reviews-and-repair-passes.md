# ADR 0009 — Stored reviews, the accepted baseline and repair passes

Accepted for the workshop prototype. Implements steps 6 and 7 of the loop in [ADR 0007](0007-reference-to-asset-loop.md) and extends the assessment of [ADR 0004](0004-reference-review.md).

## Context

`assess` checked a critique and forgot it. A reviewer typed the previous grade of each cell by hand to detect a regression, and nothing tied a correction to the critique it answered. [Checkpoints](../registration.md#save-and-reopen-a-review) preserve evidence in folders that only the host can write, outside the project. An agent could not ask VRE which revision was last accepted, nor restore it, and nothing bounded a repair attempt.

## Decision

1. **Reviews belong to the project.** Project format 3 stores reviews, repair passes and the baseline: the number, revision and document of the last accepted review. Formats 1 and 2 migrate on load with a journal entry; a [format 2 fixture](../../tests/fixtures/project-v2.vre) tests the step. The project keeps the 32 most recent reviews plus the baseline review, and the 128 most recent passes, and counts what it drops. Recording a review or a rejected pass changes no document and no revision, but adds a journal event of kind `review` or `repair`; a locked update saves whenever an event was recorded.
2. **Located critique.** Every grade below the standard or below its previous grade must name a `region` (a pixel rectangle in one of the two views), the `reference` fact and the next `edit`; its `observation` is the visible difference. VRE checks that the region shows a part of the criticized feature. `assess` reports whether each blocker is located but does not require it; `review` refuses to store an unlocated one.
3. **Baseline and regressions.** Accepting a review copies the current document into the baseline. Later reviews and `assess` fill each omitted `previous` grade from the baseline, matching features by name; an explicit `previous` must agree. A grade below the baseline's on a different document is a regression: the review is recorded with the verdict `regressed`, and acceptance is refused. On the baseline's own document lower grades revise the baseline instead, so a reviewer can correct an earlier judgment.
4. **Repair passes.** A pass addresses one blocked cell of the latest review with a hypothesis and one or two typed changes. Before anything is committed, VRE renders the review's two fixed cameras before and after the change and checks that parts of the other features keep their geometry and material, keep at least 90% of their visible pixels in each view, that the target stays visible, that something visible changes, that no changed part gains open or conflicting edges, and that up to four declared contacts stay within tolerance without a witnessed crossing. When every check passes, the changes become one revision; otherwise the attempt is recorded with the failed checks and the document stays in its last good state. A review allows 1 to 8 passes, 3 by default, counting rejected ones; when they are spent, another review is required.
5. **Revert.** `revert` commits the baseline document as a new revision. It is ordinary history: `undo` reverses it.
6. **Cameras in the core.** The camera definition moved from the renderer to `vre-core`, because a stored review owns its views. A review stores them with fixed framing, so later passes and reviews compare the same pixels.

## Consequences

An agent can run the loop with typed operations: record a located critique, try a bounded correction, see it refused when it touches a protected neighbour, review again and restore the accepted state after a regression. The [review loop guide](../review-loop.md) walks through it on the portal, and a test runs the same sequence through the CLI and MCP and compares every answer.

Grades remain judgments supplied by an agent or an artist. The checks measure geometry and part-ID pixels: a change confined to lighting or to shading behind the same visible part shows only through the pixels of the changed part, and parts that no feature names are not protected. Regions are rectangles in the pixels of a review's cameras; reviews that use other cameras cannot be compared region by region, so later reviews should reuse the stored cameras. Features match by name, so renaming one breaks its comparison. The baseline adds one document to the project file. Studio does not show reviews yet. Format 3 files are rejected by older builds with `unsupported_version`.

## Not decided here

Several reviewers and their disagreements, blind comparison of revisions, links between stored reviews and checkpoint folders, and a review panel in Studio.
