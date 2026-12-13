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

## Measuring a proposed delivery

Use the [gate query](../examples/gate-v2.delivery.json) to try a brief without changing the source. It asks for a passage of at least 3.40 m, a height between 8.95 and 9.10 m, all declared joints, at most 225,000 triangles and a 10,000,000-byte download. These thresholds apply only to this example.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
q=examples/gate-v2.delivery.json
"$v" delivery examples/gate-v2.json "$q" "$d/proof.png" > "$d/preview.json"
jq '{status, checks, sha256}' "$d/preview.json"

# Save the same edit on a separate project after reviewing the proof.
"$v" open examples/gate-v2.json "$d/gate.vre"
jq '.preview' "$q" > "$d/edit.json"
"$v" apply "$d/gate.vre" "$d/edit.json"
"$v" delivery "$d/gate.vre" '{"profile":"atlas"}'
"$v" export "$d/gate.vre" "$d/gate.glb" indexed > "$d/export.json"
jq -s -e '.[0].sha256 == .[1].sha256' "$d/preview.json" "$d/export.json"
```

The measured passage is 3.408 m and all 24 declared joints pass. Setting `opening` to 3.50 in a preview brings the closest surfaces to 3.368 m and blocks the `passage` check. The atlas edition exceeds the download budget. Both versions retain all 223,392 triangles.

| Gate v2 profile | Draw vertices | GLB bytes | UV atlas |
| --- | ---: | ---: | --- |
| `atlas` (default) | 670,176 | 24,784,072 | Yes |
| `indexed` | 277,873 | 9,820,680 | No |

![Native gate detail, reopened geometry without procedural grain, and amplified difference](artwork/gate-delivery.png)

Left to right, the native beauty render, the reopened GLB with VRE grain disabled, and the absolute RGB difference amplified eight times. The wall loses much of its surface variation. Both renders use the same camera and VRE lighting. The sheet isolates one loss. Other viewers can also change the appearance of glass, metals and illumination.

### Defining a brief

Use an explicit `{"op":"upgrade","version":5}` on older documents and an edit of the form below. `requirements` replaces the entire set. Use `{"op":"clear_requirements"}` to remove it. Preview reports `requirements_changed` and `version_changed`. Apply, undo and redo use the existing project revision and journal. Repair passes cannot edit the requirements.

```json
{"op":"requirements","requirements":{
  "intent":"style_preserving_enhancement",
  "viewing_distances_m":[1.5,12],
  "exclusions":["Rigging and animation"],
  "checks":{
    "passage":{"kind":"gap","a":"west_column","b":"east_column","min_m":3.4},
    "download":{"kind":"bytes","max":10000000}
  }
}}
```

Choose `faithful_reconstruction`, `style_preserving_enhancement`, `redesign` or `partial_preservation`. Optional viewing distances (up to four positive values in metres) and exclusions (up to eight nonblank strings of at most 160 bytes each) default to empty lists. These guide manual review. Give each of 1–16 checks a stable ID of 1–80 ASCII letters, digits, underscores or hyphens. Target absolute mesh IDs after mirror and repeat expansion. Unknown targets prevent compilation. Unmet thresholds allow draft edits.

| Kind | Inputs and measurement |
| --- | --- |
| `extent` | World span on `axis` (`x`, `y`, `z`) of one optional `part` or the whole asset, inclusive `0 <= min_m <= max_m`. |
| `gap` | Unsigned minimum surface distance between distinct meshes `a` and `b`, at least positive `min_m`. Containment needs independent inspection. |
| `triangles`, `bytes` | Total triangles or actual encoded file size, at most positive integer `max`. |
| `joints` | At least one declared relation and all declarations satisfied. See [assembly](assembly.md). |
| `floating` | At most `max` unexplained floating parts (integer, zero allowed). Ground at the lowest point, contact tolerance 2 mm. |
| `uv_atlas` | Require the `atlas` profile for a separate accessibility bake. |

Integer maxima fit unsigned 32-bit values. The existing scene, contact and traversal limits still apply.

### Agent contract

`vre delivery PROJECT [QUERY [PROOF.png]]` accepts inline JSON or a query file. The read-only `delivery` tool uses the same optional `profile`, revision-bound `preview` edit and `proof_camera` fields. Omitting the edit measures the current revision. A stale edit returns `stale_revision`. A CLI proof path requests a beauty sheet, using the default camera when omitted. Provide the path when supplying a camera. Each panel is 1–1024 pixels per axis. MCP returns the PNG as a second content block. See `vre://schema/requirements` and `vre://schema/delivery`.

The report identifies the asset, base revision, preview flag, profile, SHA-256 digest, byte count, units, XYZ extents, draw vertices, triangles and part count. Each check has a rule and a status of `pass`, `fail` or `undetermined`, plus its measurement or a limit reason. Look at `blocked`, `performed`, `not_performed` and `assumptions` even when the command succeeds. A `ready` result covers only the named checks and static round trip. Review artistic fidelity, structural stability and external rendering separately.

`vre export PROJECT OUTPUT.glb [atlas|indexed]` and MCP `export_glb` with `{"revision":1,"profile":"indexed"}` measure the selected saved revision again. The host chooses the MCP destination. A failed or uncertain check yields `precondition` with the first check ID in `target` and all blockers in `details.blocked`. The previous file survives. Success replaces the destination atomically. Keep a separate copy for rollback. Project undo affects the editable brief and geometry only.

Rust callers use `vre::delivery::prepare(&project, &request)?` for the report and optional proof, then `package.into_export()?` for the approved report and bytes. Low-level scene encoders have no project brief.

## GLB profiles

`vre::delivery::glb` emits one static, self-contained glTF 2.0 scene. Node names and hierarchy survive delivery. Node and scene `extras.vre_id` preserve identity. Transforms are baked into right-handed, Y-up positions in metres. A mesh has one material with linear base color, roughness and metallic factors. The default `atlas` profile gives each unindexed triangle an isolated UV chart. Both profiles use flat normals by default. With `smooth`, normals are angle-weighted across connected faces up to a 40° fold. The custom `_VRE_VERTEX` attribute carries original vertex indices across normal and UV seams.

Use `glb_with_profile` with `Profile::Indexed` for untextured models. It shares matching source indices and normals within each mesh, preserves intentional splits, omits UVs and selects 16-bit or 32-bit indices per mesh. It leaves face order and tessellation intact. [ADR 0014](decisions/0014-delivery-requirements-and-indexed-glb.md) records the trade-offs.

VCL 4 parts export their declared role, evidence and resolved joints in node `extras.vre_role`, `extras.vre_provenance` and `extras.vre_relations`. A non-default material on a group without geometry travels in `extras.vre_group_material`. Evidence text travels with the archive. Keep confidential notes outside that field. Missing fields are omitted for older scenes. Import validates the reconstructed declarations and uses VCL 4 when needed. Copies are static and their targets are absolute scene IDs. The 2 MiB JSON descriptor limit applies in both directions.

The [material controls](beauty.md#choose-a-palette) use glTF `emissiveFactor`, `doubleSided` and optional `KHR_materials_transmission`. The studio environment and procedural grain are specific to VRE. Material extras preserve the source sRGB, smooth flag, grain and emission strength for the native round trip. Omitted controls keep the legacy encoding. On import, parts with identical finishes share a palette entry named after the first part with that finish.

The validator rejects empty deliveries, invalid references, cycles, non-finite vertices, zero-area triangles and invalid material channels. The limits are 1,024 parts and 500,000 vertices and triangles each.

`import_glb` accepts both exact static VRE profiles. It verifies the reconstructed scene by re-encoding and comparing bytes. Editing an archive in another package, adding transforms or binding textures can make it incompatible. Each mesh returns as an editable surface with imported provenance. The source recipes, references, parameters and history stay in the original project. Import limits include 64 MiB per archive, 2 MiB of JSON metadata, 150,000 faces per part and the normal 32 MiB VCL expansion and project save limits. A large imported mesh may fill most of the history budget in one revision. Retain the compact parametric project for ongoing edits.

## Ambient accessibility

`bake PROJECT OUTPUT.png SIZE DISTANCE` samples the scene in world space. SIZE is a power of two from 256 to 4096 pixels per side. DISTANCE is the maximum ray length in metres and must be positive and finite. For the pendant, 0.02 tests geometry within two centimetres. Smaller distances isolate local contacts.

The output is a separate linear grayscale PNG for the `atlas` GLB's `TEXCOORD_0`. Use the red channel as occlusion with nearest sampling, where white means fully exposed. Keep the GLB and PNG from the same revision. Editing the part order or tessellation can change chart placement. VRE leaves the material bindings in the GLB unchanged.

The CPU prototype measures 16 deterministic cosine-weighted rays from each triangle centroid. Every chart is filled with that face's estimate, including padding. This works best with finely tessellated geometry. Increasing texture size improves padding but does not add samples within a triangle. Large faces, smooth surfaces and distant mip levels may show discontinuities. The bake treats all faces as two-sided blockers. It has a [500,000-triangle limit](ao.md), requires at least two pixels per UV tile on both axes and rejects excessive traversal cost on highly overlapping geometry.

Run `cargo test --locked --lib delivery` to check UV alignment, distance cutoffs, hierarchy, material conversion, topology and malformed input handling.
