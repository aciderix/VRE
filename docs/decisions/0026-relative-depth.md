# 0026 · Relative depth as optional evidence

Accepted for the comparison experiment.

## Context

Silhouettes constrain the envelope. They rarely distinguish an inset from a painted detail. A monocular estimate can suggest an ordering within a view. Its scale, offset and response to lighting vary between views.

## Decision

Keep the native reconstruction path independent of model workers. A separate local adapter may read construction windows and emit an explicit bounded map. Model downloads require an explicit action. Verify the pinned conversion before inference. Keep source images, estimates, project and comparison reports separate. CLI and MCP share one read-only Rust comparison using visible ranks, spatial pairs and named mesh regions. No new project fields or dependencies in Rust.

## Consequences

The [replay](../depth.md) can be audited without distributing weights. The Rust operation verifies source bytes and records the supplied map digest. It cannot certify who ran an estimator. A discrepancy invites inspection across views. Editing, calibration, holdout evaluation and physical scale remain separate decisions.
