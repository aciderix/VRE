# Inspecting and delivering an asset

Run these commands from the repository root with a fresh output directory.

```sh
cargo build --locked
mkdir -p out/delivery
target/debug/vre inspect examples/relic.json
target/debug/vre export examples/relic.json out/delivery/relic.glb
target/debug/vre bake examples/relic.json out/delivery/accessibility.png 512 0.02
target/debug/vre import out/delivery/relic.glb out/delivery/imported.vre
target/debug/vre export out/delivery/imported.vre out/delivery/roundtrip.glb
cmp out/delivery/relic.glb out/delivery/roundtrip.glb
```

All operations read the selected asset at the current revision. Inspect the JSON report and [render a diagnostic view](quickstart.md) before export. Export and bake only replace the requested artifact. Import creates a new project at an unused path. Preserve the editable source if you need to revise the design, recover history or repeat a bake. Discard or regenerate derived outputs to reverse a delivery.

## Inspection

`inspect` reports a bounded summary by default: triangle and vertex counts, aggregate bounds in metres, the root nodes with their triangle counts, the parts with open edges, non-manifold edges or winding conflicts, and sample contacts. Pass `'{"detail":"parts"}'` for pages of 25 per-part entries with bounds, surface area, topology, material ID and nearest neighbour, filtered with `parts` and paged with `offset` and `limit`. Pass `'{"detail":"full"}'` for the complete report, which includes every material definition and can exceed 600 KiB on the largest example. Open edges may be intentional on a reconstructed surface. Connectivity is evaluated by source index. Two vertices at the same position can belong to distinct shells.

Distances and contact candidates use axis-aligned bounding boxes. The result includes a total count and at most 64 candidate pairs. Check actual surfaces before relying on a contact. The report does not determine self-intersections or artistic merit.

## GLB profile

`vre::delivery::glb` emits one static, self-contained glTF 2.0 scene. Node names and hierarchy survive delivery. Node and scene `extras.vre_id` preserve identity. Transforms are baked into right-handed, Y-up positions in metres. A mesh has one material with linear base color, roughness and metallic factors. Each unindexed triangle has an isolated UV chart and flat normals by default. With `smooth`, normals are angle-weighted across connected faces up to a 40° fold. The custom `_VRE_VERTEX` attribute carries original vertex indices across normal and UV seams.

VCL 4 parts export their declared role, evidence and resolved joints in node `extras.vre_role`, `extras.vre_provenance` and `extras.vre_relations`. Evidence text travels with the archive. Keep confidential notes outside that field. Missing fields are omitted for older scenes. Import validates the reconstructed declarations and uses VCL 4 when needed. Copies are static and their targets are absolute scene IDs. The 2 MiB JSON descriptor limit applies in both directions.

The [material controls](beauty.md#choose-a-palette) use glTF `emissiveFactor`, `doubleSided` and optional `KHR_materials_transmission`. The studio environment and procedural grain are specific to VRE. Material extras preserve the source sRGB, smooth flag, grain and emission strength for the native round trip. Omitted controls keep the legacy encoding. On import, parts with identical finishes share a palette entry named after the first part with that finish.

The validator rejects empty deliveries, invalid references, cycles, non-finite vertices, zero-area triangles and invalid material channels. The limits are 1,024 parts and 500,000 vertices and triangles each.

`import_glb` accepts this implementation's exact static profile. It verifies the reconstructed scene by re-encoding and comparing bytes. Editing an archive in another package, adding transforms or binding textures can make it incompatible. Each mesh returns as an editable surface with imported provenance. The source recipes, references, parameters and history stay in the original project. Import limits include 64 MiB per archive, 2 MiB of JSON metadata, 150,000 faces per part and the normal 32 MiB VCL expansion and project save limits. A large imported mesh may fill most of the history budget in one revision. Retain the compact parametric project for ongoing edits.

## Ambient accessibility

`bake PROJECT OUTPUT.png SIZE DISTANCE` samples the scene in world space. SIZE is a power of two from 256 to 4096 pixels per side. DISTANCE is the maximum ray length in metres and must be positive and finite. For the pendant, 0.02 tests geometry within two centimetres. Smaller distances isolate local contacts.

The output is a separate linear grayscale PNG for the exported GLB's `TEXCOORD_0`. Use the red channel as occlusion with nearest sampling, where white means fully exposed. Keep the GLB and PNG from the same revision. Editing the part order or tessellation can change chart placement. VRE leaves the material bindings in the GLB unchanged.

The CPU prototype measures 16 deterministic cosine-weighted rays from each triangle centroid. Every chart is filled with that face's estimate, including padding. This works best with finely tessellated geometry. Increasing texture size improves padding but does not add samples within a triangle. Large faces, smooth surfaces and distant mip levels may show discontinuities. The bake treats all faces as two-sided blockers. It has a [500,000-triangle limit](ao.md), requires at least two pixels per UV tile on both axes and rejects excessive traversal cost on highly overlapping geometry.

Run `cargo test --locked --lib delivery` to check UV alignment, distance cutoffs, hierarchy, material conversion, topology and malformed input handling.
