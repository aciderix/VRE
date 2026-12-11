# ADR 0004: Headless reference viewport and separate desktop shell

- **Status:** Accepted for the first viewport milestone
- **Date:** 2026-12-11
- **Scope:** Initial camera, inspection renderer, and native desktop viewer

## Context

VRE needs a visual inspection surface early, but camera and selection correctness must also be testable in CI without opening a native window or requiring a GPU. Coupling scene math to a UI toolkit would make the renderer harder to reuse from headless jobs and future agent-facing tools.

## Decision

1. Implement a small headless reference renderer in the `vre-viewport` crate.
2. Keep camera controls, projection, viewport settings, render statistics, and entity picking independent of the desktop UI.
3. Use a deterministic CPU triangle rasterizer as the first correctness/reference backend. It has a bounded maximum frame area and depth-tested component picking.
4. Implement a separate native `vre-viewer` application using eframe/egui. It loads native `.vre` projects and displays the renderer output as a texture.
5. Keep the first desktop viewer read-only. Scene editing and save actions must be added only through validated, reversible domain operations.
6. Provide a headless `--check-project` mode so CI can load a real project and exercise rendering without opening a window.
7. Do not treat this reference renderer as the final performance solution. A GPU mesh backend and material pipeline remain explicit follow-up work.

## Consequences

### Positive
- Camera, projection, z-buffer, and component picking can be unit tested without a display server.
- The GUI does not own geometry or scene behavior.
- Future agent tools can request headless previews using the same view contract.
- The read-only viewer limits accidental mutation while inspection semantics are established.

### Trade-offs
- CPU rasterization is not suitable for dense production meshes or high frame rates.
- Initial shading is a simple per-component palette and directional light, not PBR.
- The first version does not support face/edge/vertex selection, gizmos, or edit operations.
- The software renderer's conservative near-plane handling may omit triangles crossing the near plane.

## Revisit when

Revisit the rendering backend after collecting performance fixtures from representative VRE assets. A GPU backend should preserve the existing camera/settings/picking contracts and add explicit image regression tests.
