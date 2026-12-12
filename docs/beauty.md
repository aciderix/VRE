# Inspecting form and finish

An agent can change a light, compare two finishes from one camera, and pick a highlighted component to edit. The CPU renderer works without a window. The same camera schema is available from `vre schema`, the MCP `vre://schema` resource and the Rust `vre::render::Camera` type. In [Studio](studio.md) select **Beauty** after choosing a view.

![VRE presentation renders of the five editable assets](gallery.png)

![Oblique clay views of the same five assemblies showing their depth](artwork/profiles.png)

## Reproduce a view

Run from the checkout root. The release build is recommended for large scenes.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
"$v" render examples/automaton.json "$d/owl.png" examples/automaton.camera.json > "$d/report.json"
"$v" pick examples/automaton.json 600 600 examples/automaton.camera.json
"$v" views examples/automaton.json "$d/diagnostics.png"
"$v" export examples/automaton.json "$d/owl.glb"
```

The render command replaces its output PNG and returns a report with `camera`, coverage and per-part bounds inside `report`. The MCP `render` tool accepts the camera with an optional uncommitted edit. Reuse the reported camera, including target and span, to compare revisions. The report and picks use the nearest triangle at the pixel center, even on antialiased edges and glass. The returned normal is the geometric triangle normal. Rendering leaves the project untouched. Remove the derived files to discard them.

To inspect the effect of lighting alone, save this camera as `light.json` and pass it as the final argument to `render`. Move the key from the right to the left by changing the first component's sign. Keep the same zoom and geometry.

```json
{
  "mode": "beauty", "width": 960, "height": 960,
  "yaw": -32, "pitch": 3, "zoom": 1.045,
  "key_light": [0.66, 0.62, 0.45], "exposure_ev": 0.35,
  "ground_shadow": true
}
```

- The default mode remains `shaded`. The extra lighting controls affect only `beauty`. Width and height each accept 1–2,048 pixels. See [camera settings](quickstart.md#see-correct-and-compare).
- `key_light` points from the surface toward the main light in camera coordinates (right, up, toward the eye). The default is `[-0.49, 0.68, 0.59]`. Use a finite nonzero vector that can be normalized.
- `exposure_ev` accepts –4 to +4 stops and defaults to zero. One positive stop doubles the linear radiance before tone mapping.
- `ground_shadow` defaults to false. With the eye and key above the object, it projects a shadow on an unpickable virtual plane at the lowest world Y coordinate. Leave it off for a hanging object.
- Errors such as invalid framing, an empty scene or excessive overlapping triangle coverage abort the capture. Reduce the resolution or inspect overlapping geometry.

## Transparent cutouts

Set `"transparent":true` in a camera to omit the backdrop and ground shadow. The default is false. Beauty averages only the covered radiance samples and writes straight PNG alpha from coverage in four subpixel samples. Shaded and clay use binary coverage. A glass material still occupies the silhouette. Diagnostic modes ignore this option to preserve their native pixel encoding. Picks always refer to the pixel center, even at partially covered edges. Use the same camera and alpha threshold for [reference comparison](refinement.md).

## Choose a palette

Use names in the document's `materials` map and refer to them by ID in each part. For example, the following map describes a curved gold rim and a faceted stone.

```json
{
  "gold": {"color":[0.98,0.65,0.27],"metallic":0.85,"roughness":0.24,"grain":0.22,"smooth":true},
  "stone": {"color":[0.015,0.8,0.82],"metallic":0.08,"roughness":0.12,"transmission":0.64}
}
```

| Material field | Default | Effect |
|---|---|---|
| `color` | [0.7, 0.7, 0.7] | Three sRGB components |
| `metallic`, `roughness` | 0, 0.6 | Metallic response and broadening of highlights |
| `smooth` | false | Average angle-weighted normals across connected edges up to 40°. Indexed seams and sharper edges stay distinct. |
| `transmission` | 0 | Tint light passing through a closed dielectric. Keep it low on metals. |
| `emission` | 0 | Illuminate the surface in its base color. Nearby objects receive no extra light. |
| `grain` | 0 | Vary color, gloss and shading normal at fixed scales in world metres. Moving the object through the field changes the pattern. |
| `double_sided` | false | Show both sides of an open sheet in glTF viewers. VRE's diagnostic and studio views already draw both sides. |

Numeric channels are finite values from zero to one. A `material` edit replaces the named definition for every referencing part. Preview first, then apply at the current revision. Use `undo` to restore the previous palette. For a change on one part, define another material and put the revised part in the same edit. [GLB delivery](delivery.md#glb-profile) describes which properties other viewers can display.

## Limits of the preview

Beauty combines four subpixel samples, a filtered shadow map, nearby depth samples for ambient occlusion and reflections of studio lights. A ray entering a closed transmissive part follows its other facets with a fixed refractive index of 1.55 and up to two internal reflections. It samples the studio environment on exit. Open surfaces and paths beyond the traversal budget use an approximation. Light paths through several objects, caustics, diffuse interreflection, cast light from emissive surfaces and off-screen occlusion remain outside the preview. Use [clay and silhouette views](quickstart.md#see-correct-and-compare) to judge the shape independently.
