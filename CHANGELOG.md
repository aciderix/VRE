# Changelog

All notable changes to VRE are recorded here.

The project is in early development. Versioned release notes will be generated from merged pull requests and tags.

## Unreleased

### Added
- Bounded semantic extrusion authoring in vre-agent, with clone-based preview, atomic apply, stable caller-supplied IDs, and a 256-point profile limit.
- Rejection of self-intersecting polygons by the convex extrusion geometry builder.
- Transport-independent vre-agent crate with a versioned JSON inspection report for project identity, hierarchy, affine world transforms, geometry metrics, and local/world bounds.
- Four deterministic diagnostic captures (front, right, top, and three-quarter) with camera metadata and pixel-coverage statistics.
- CLI inspect-agent command with optional JSON file output and bounded PNG capture generation.
- CI validation for the agent inspection contract and diagnostic image artifacts.
- First read-only desktop viewport with semantic hierarchy, property inspection, orbit/pan/zoom, solid/wireframe/normal diagnostics, and depth-tested component picking.
- Headless viewport verification and PNG preview export for CI and visual review.
- Initial Rust workspace with core identifiers, affine transforms, validated mesh primitives, semantic scene graph, and undo/redo operations.
- Versioned JSON native project storage with validation and safe replacement.
- CLI demonstration scene, native project lifecycle commands, OBJ smoke-test export, and initial hierarchical GLB 2.0 export.
- GitHub Actions formatting, Clippy, tests, cross-platform validation, documentation checks, and tag-based release pipeline.
