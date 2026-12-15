# ADR 0002 – A bounded turntable reconstruction operation

Accepted for the first reconstruction prototype.

## Context

The supplied subjects rotate on a mostly neutral background. Speed varies and some clips pause. Geometry, specular highlights, and hidden details can change between generated frames. Neither calibrated poses nor real dimensions are available. The project needs an inspectable CPU baseline for these clips.

## Decision

Use one Rust package with a library for domain operations and a CLI client. FFmpeg and ffprobe provide video I/O. Use an explicit orthographic turntable prior with optional frame and yaw anchors, bounded silhouette registration, trimmed silhouette distance fusion, surface nets and a conservative local stereo correction. Keep relative units throughout.

Store an immutable project per operation. Keep the shared surface, named selections, texture view IDs, reference frames and camera model. Export GLB with projected UV patches for review and PLY with shared indices for further geometry work. Per-view rasterization yields aligned depth and evidence maps. An agent can unproject one pixel using the same camera convention. Keep the original video linked by name and SHA-256. A changed recipe is a new revision in a new directory.

## Alternatives and consequences

Free-camera SfM would support more input types but depends on stable correspondences. The constrained model also works with weak texture, at the cost of missing concavities. A learned depth worker could supply an independent prior in future. Mixing incompatible view-relative predictions without calibration could change proportions. The baseline intentionally exposes failures and carries all source views forward. A single per-triangle image choice retains high spatial frequencies and can introduce seams. Surface nets can have saddle ambiguities, so the extractor resolves checkerboard faces and reports edge incidence before material splits. This check is insufficient to certify a solid.

## Dependencies and validation

Cargo metadata and declared compiler and license requirements were checked for the locked direct dependencies. They are maintained Rust packages published under MIT or dual MIT/Apache-2.0 terms. The single Linux CPU build uses serde and serde_json for versioned records, glam for vectors, rayon for independent data loops, png for 16-bit image I/O, sha2 for provenance, thiserror for typed errors and ctrlc for cooperative cancellation. No GUI or inference runtime is required. Other platforms have not been tested. The integration fixture uses FFmpeg with libx264rgb. See the [operator guide](../turntable.md) for supported inputs, tests and limitations.
