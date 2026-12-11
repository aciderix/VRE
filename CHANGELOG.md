# Changelog

All notable changes to VRE are recorded here.

The project is in early development. Versioned release notes will be generated from merged pull requests and tags.

## Unreleased

### Added
- Transport-independent vre-agent crate with a versioned JSON inspection report for project identity, hierarchy, affine world transforms, geometry metrics, and local/world bounds.
- Four deterministic diagnostic captures (front, right, top, and three-quarter) with camera metadata and pixel-coverage statistics.
- CLI inspect-agent command with optional JSON file output and bounded PNG capture generation.
- CI validation for the agent inspection contract and diagnostic image artifacts.
- Transport-independent AgentSession with read-only preview, apply, undo, and redo for asset/component creation, rename, translation, and transform replacement.
- Bounded cuboid, convex-profile extrusion, and swept-profile geometry recipes, stable project-wide IDs, revision receipts, and a versioned operation request schema.
- Piecewise-linear profile sweeps with transported cross-section frames, capped ends, bounded path stations, and rejection of degenerate/reversing paths.
- CLI preview-op and apply-op commands; applied results are written to an explicit output .vre file.
- First read-only desktop viewport with semantic hierarchy, property inspection, orbit/pan/zoom, solid/wireframe/normal diagnostics, and depth-tested component picking.
- Headless viewport verification and PNG preview export for CI and visual review.
- Initial Rust workspace with core identifiers, affine transforms, validated mesh primitives, semantic scene graph, and undo/redo operations.
- Versioned JSON native project storage with validation and safe replacement.
- CLI demonstration scene, native project lifecycle commands, OBJ smoke-test export, and initial hierarchical GLB 2.0 export.
- GitHub Actions formatting, Clippy, tests, cross-platform validation, documentation checks, and tag-based release pipeline.
