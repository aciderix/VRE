# Viewport and scene inspection

## Current implementation

VRE now has a first read-only desktop viewer backed by a headless reference renderer.

The implementation is split into two workspace packages:

- `vre-viewport`: camera math, perspective projection, triangle rasterization, depth testing, diagnostic shading, and pixel-to-entity picking. It has no windowing or graphics-driver dependency and can be tested headlessly.
- `vre-viewer`: native desktop UI built with eframe/egui. It loads a native `.vre` project, presents the semantic scene hierarchy, shows selected-node properties, and displays the renderer output as a texture.

The viewer is intentionally read-only in this milestone. It does not modify or save project data.

## Launch

Create a project with the CLI:

```bash
cargo run --release -p vre-cli -- create-demo ./AetherRelic.vre
```

Open it in the desktop viewer:

```bash
cargo run --release -p vre-viewer -- ./AetherRelic.vre
```

The viewer can also start without a project. Enter a path to a `.vre` file in the project field and choose **Open project**.

## Controls

| Input | Action |
|---|---|
| Left mouse drag | Orbit the camera around the target |
| Right or middle mouse drag | Pan the camera |
| Mouse wheel | Zoom toward or away from the target |
| Click a visible mesh | Select the component under the cursor |
| Scene hierarchy row | Select a named node |
| Frame all | Fit the camera to all mesh vertices |

The left panel displays the semantic asset/component tree. The right inspector shows the selected node's identity, parent, local transform, mesh counts, local bounds, and world position.

## Display modes

- **Solid:** deterministic per-component color with a single directional light and ambient term. The selected component is highlighted.
- **Wireframe:** depth-tested triangle edges over a dark surface fill.
- **Normals:** face-normal diagnostic coloring.
- **Grid:** optional world-space XY grid, with Z as the up axis.

Picking uses the same depth buffer as the visible geometry, so hidden surfaces do not steal selection from nearer components.

## Headless verification

The viewer exposes a non-windowed validation mode. It loads a project, frames its first scene, renders a small diagnostic image, and reports scene and geometry counts.

```bash
cargo run --release -p vre-viewer -- --check-project ./AetherRelic.vre
cargo run --release -p vre-viewer -- --render-preview ./AetherRelic.vre ./AetherRelic-preview.png
```

The preview command renders a 640×480 PNG using the same headless renderer and camera framing used by the desktop viewer. It is suitable for CI artifacts and visual review.

## Agent-facing inspection

The `vre-agent` crate shares the scene model and reference renderer without depending on the desktop UI. The CLI exposes the read-only contract:

```bash
cargo run --release -p vre-cli -- inspect-agent ./AetherRelic.vre
cargo run --release -p vre-cli -- inspect-agent ./AetherRelic.vre \
  --output ./inspection.json --render-dir ./inspection-views --size 512x512
```

The report contains stable project/scene/node IDs, semantic parent IDs, local TRS, full row-major affine world matrices, world positions, mesh counts, local/world bounds, and local/world surface area. Coordinates are declared in meters with Z-up. Raw vertex and index arrays are never embedded in the report.

When a render directory is requested, four PNGs are generated per scene (front, right, top, three-quarter). Their camera configuration, dimensions, triangle counts, covered pixels, and coverage ratio accompany the image paths in the JSON envelope. These are perspective orientation presets, not yet true orthographic camera projections. The operation is read-only. Report schema version 1 is documented in [ADR 0005](decisions/0005-agent-inspection-contract.md).

These captures are spatial diagnostics from the reference renderer, not PBR material previews. The CLI/agent service returns separate image files; the viewer still does not persist previews into the native project.

GitHub Actions runs both the check and PNG export on Linux, Windows, and macOS after creating a native test project. The primary Linux job uploads the PNG alongside the `.vre`, OBJ, and GLB artifacts. A small Python validator checks the PNG signature, chunk boundaries, checksums, RGBA format, and expected dimensions before the artifact is accepted.

## Current limitations

This is a reference viewport, not the final high-performance renderer:

- Triangle rasterization currently runs on the CPU. The eframe shell uses a native graphics backend to display the generated image.
- The intended workload is small and medium scenes. The renderer caps frame size at 2,097,152 pixels and does not yet have a GPU mesh pipeline.
- Solid shading is a simple directional light with per-component palette colors. There is no PBR material system, authored normals, UVs, texture sampling, shadows, or tone mapping.
- Near-plane clipping is conservative: a triangle is skipped if one of its vertices is behind the camera near plane.
- Selection is at scene-node level. There is not yet face/edge/vertex selection, manipulation gizmos, or edit tools.
- The CLI and Rust agent service expose deterministic scene captures, but there is not yet an MCP transport or a resource store for persistent preview artifacts.
- The viewer still does not save preview images or camera states into the native project.

The next renderer increment should add proper near-plane clipping, a GPU mesh backend, material IDs, and reproducible headless image fixtures. Editing and operation preview should only be introduced after those inspection results are stable.
