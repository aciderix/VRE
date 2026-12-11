# ADR 0002: Versioned JSON native project document

- **Status:** Accepted for the foundation milestone
- **Date:** 2026-12-11
- **Scope:** Initial native VRE project persistence

## Context

VRE needs an editable project format that preserves semantic scene structure and is understandable to both developers and agents. The project format must support explicit schema evolution, deterministic validation, and safe persistence without prematurely designing a complex package/archive system.

The first implementation needs to round-trip projects containing stable identifiers, scenes, component hierarchies, transforms, and geometry.

## Decision

1. The first native project uses a human-readable JSON document with the `.vre` extension.
2. Every document declares a format identifier and an explicit schema version.
3. The first schema stores project metadata, scenes, semantic nodes, transforms, and triangle mesh data.
4. Unknown fields are rejected in the current schema to avoid silently accepting incompatible data.
5. Entity identifiers are serialized as non-zero unsigned integers and checked for project-wide uniqueness on load.
6. Project files have a configured maximum size and scene/mesh invariants are checked before a loaded project is accepted.
7. Save validates and serializes before writing a temporary file in the destination directory. Replacement uses a platform-specific safe strategy.
8. Schema changes require explicit migration code and round-trip/fixture tests.

## Consequences

### Positive
- Easy to inspect and debug without proprietary tooling.
- Natural fit for structured AI inspection and code review.
- Schema versions and strict deserialization make incompatibilities visible.
- Initial implementation has a small dependency footprint.

### Trade-offs
- JSON is not optimal for very large geometry buffers or textures.
- Large projects may require a package directory, asset blobs, or binary sidecars.
- Strict unknown-field rejection makes schema migration explicit rather than permissive.
- The first format does not yet include materials, textures, references, previews, or durable operation history.

## Future evolution

Keep the project identity and schema version in the manifest. Move large immutable resources into content-addressed asset blobs or package entries when profiling shows that JSON size or load time becomes limiting. Preserve the existing semantic contracts when adding external resources.

Do not switch to a binary/opaque project format solely for performance assumptions; benchmark real asset workloads first.
