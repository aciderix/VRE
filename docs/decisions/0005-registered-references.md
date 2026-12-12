# ADR 0005 — Registered PNGs and portable review checkpoints

Accepted for the workshop prototype. Extends [ADR 0004](0004-reference-review.md).

## Context

An external concept and a VRE study can have the same subject and different proportions. The camera, object and lighting can all cause a visible offset. A mutable path cannot establish which image an earlier review used. Linear undo can also discard a previously accepted revision.

## Decision

Bind each registration to an asset ID and the original PNG's SHA-256. Keep annotations in versioned JSON beside the source. Solve an orthographic pose from explicit part correspondences. Record unused check points separately, keep a fixed camera for subsequent comparisons and retain any regression. RustCrypto's portable SHA-2 implementation provides file identity under the project's Rust 1.88 minimum.

Keep a checkpoint as a self-contained folder with its own native project, reference, settings, renders and reviewer decision. Publish its manifest last. Restore into a new path only after integrity checks. Keep MCP path selection with the host. Existing VCL and project formats remain unchanged.

## Consequences

The [registration study](../registration.md) can be replayed offline. Changes to reference bytes require an explicit new digest. Annotations depend on the evaluated world bounding boxes and can drift after deformation. A single view leaves perspective and hidden geometry uncertain. Checkpoints duplicate some data and require deliberate retention by the host. Future work includes shared storage by digest, multi-view constraints and comparisons across accepted reviews.
