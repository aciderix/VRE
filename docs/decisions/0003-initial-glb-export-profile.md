# ADR 0003: Initial binary glTF 2.0 export profile

- **Status:** Accepted for the foundation milestone
- **Date:** 2026-12-11
- **Scope:** First external 3D delivery format

## Context

The native `.vre` format preserves VRE project semantics and editable data, but assets must also be usable in existing viewers and 3D production tools. The first exporter should preserve scene structure and transforms without pretending the current mesh model already has a full material, UV, or texture pipeline.

## Decision

1. Implement binary glTF 2.0 (GLB) as the first structured interchange target.
2. Preserve semantic scene-node hierarchy and stable VRE entity IDs through node structure and `extras` metadata.
3. Preserve local translation, quaternion rotation, and scale on nodes rather than flattening meshes into world space.
4. Export mesh-backed components as indexed triangle primitives.
5. Convert vertex positions and transforms to float32 with explicit range checks.
6. Generate area-weighted vertex normals from triangle geometry until authored vertex normals become part of the VRE mesh model.
7. Use unsigned 32-bit indices and aligned binary buffer views.
8. Do not invent materials or UVs: omit those attributes until the VRE model can preserve them.
9. Test the GLB header, chunk lengths, JSON structure, hierarchy, local transforms, and invalid numeric ranges.

## Consequences

### Positive
- Interoperable delivery while preserving VRE's semantic hierarchy.
- No requirement to flatten parent/child transforms.
- Deterministic output from the same scene data.
- A small implementation that can be validated independently.

### Limitations
- Materials, UVs, textures, morph targets, skinning, animation, and cameras are not exported by this first profile.
- Generated smooth vertex normals may not preserve all intended hard edges.
- GLB is a delivery format; it does not replace the richer native `.vre` project.
- Import and full metadata round-tripping remain future work.

## Revisit when

Revisit this ADR when the mesh model includes authored normals, UVs, material assignments, texture resources, or when external conformance tools expose interoperability gaps.
