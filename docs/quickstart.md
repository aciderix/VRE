# Build and use the VRE prototype

VRE runs locally. The Rust CLI, SDK and MCP server share the same project evaluator and CPU renderer. [VRE Studio](studio.md) adds an optional native window. A model, GPU, Python environment and network access are all optional after the Rust dependencies have been installed.

![Five examples rendered by VRE](gallery.png)

From left to right, the [Celestial Relic](../examples/relic.json), [Observatory Gate](../examples/gate.json), [Stone Guardian](../examples/guardian.json), [Ancient Automaton](../examples/automaton.json) and [Abandoned Sanctuary](../examples/sanctuary.json) are editable VCL programs. Run `cargo run --release --locked --example gallery` from the repository root to regenerate the strip, [portraits and profile study](benchmarks.md).

## First session

Use a stable Rust toolchain with Cargo, rustfmt and Clippy. The manifests declare Rust 1.88 as the minimum. The development build was tested with Rust 1.100.1 on Linux. Start in the repository root with a fresh directory for each run.

```sh
cargo build --locked
v=target/debug/vre
d=$(mktemp -d)
echo "$d"
"$v" demo "$d/relic.vre"
"$v" inspect "$d/relic.vre" > "$d/inspection.json"
"$v" views "$d/relic.vre" "$d/views.png" > "$d/views.json"
"$v" critique "$d/relic.vre" > "$d/review.json"
"$v" preview "$d/relic.vre" examples/refine.json "$d/preview.png"
"$v" apply "$d/relic.vre" examples/refine.json
"$v" render "$d/relic.vre" "$d/detail.png" examples/detail.json
"$v" undo "$d/relic.vre"
"$v" redo "$d/relic.vre"
"$v" export "$d/relic.vre" "$d/relic.glb"
```

Open the GLB in a glTF 2.0 viewer. Keep the native project to edit it later. The sample edit deepens the raised ornament and narrows the central stone, revealing more of its setting. Check the edges of the stone in the detail view. Seven parts change and the triangle count stays at 64,496. For a comparison of alternative corrections see the [review protocol](review.md).

The command `vre open examples/gate.json gate.vre` makes a working copy. A bare VCL file is also a valid input. **Applying an edit, setting a control, undoing or redoing writes project history into the input path.** Keep authored examples unchanged by editing copies. Creation commands require a new destination. Render and export commands replace their named outputs. Use one writer per project.

## Author a component

Save this program as `petal.json`. All transforms are local to the parent. Lengths are metres, the frame is right-handed, Y points up and the front camera sits on +Z.

```json
{
  "version": 1,
  "id": "garden",
  "name": "Sun garden",
  "brief": "Six brass leaves around an open centre",
  "parameters": {"rise": 0.006},
  "materials": {"brass": {"color": [0.82, 0.53, 0.21], "metallic": 0.7}},
  "parts": [{
    "id": "bloom", "name": "Petal ring", "material": "brass",
    "shape": {
      "kind": "radial", "count": 6,
      "motif": {
        "kind": "extrude", "depth": "$rise",
        "profile": [[0,0.02],[0.012,0.04],[0,0.075],[-0.012,0.04]]
      }
    }
  }]
}
```

```sh
target/debug/vre open petal.json garden.vre
target/debug/vre set garden.vre rise 0.012
target/debug/vre turntable garden.vre garden.png
target/debug/vre source garden.vre edited.json
```

- A document is one named assembly. Part IDs use 1–80 ASCII letters, digits, underscores or hyphens. Groups omit `shape`. Use `parent` to attach descendants. Rotation uses local XYZ degrees. Scale components must be positive.
- Numeric dimensions accept literals, `"$key"` and linear expressions such as `{"param":"rise","scale":2,"offset":0.001}`. Named recipes declare local defaults and a shape. Call one with `{"recipe":"leaf","args":{"depth":"$rise"}}`. Only declared arguments are accepted. See [shapes and modifiers](geometry.md), [vector relief](vector.md) and [worked assemblies](benchmarks.md).
- `vre schema` emits JSON Schemas for VCL, concrete shapes, edits, capture data, cameras and other inputs. Validation resolves expressions before checking each concrete shape. Scene compilation checks references and geometry. An invalid edit leaves the current project intact.
- `vre new FILE ID NAME` starts an empty assembly. An [edit](../examples/refine.json) carries the current revision, a label and 1–512 ordered operations. Use `define` for a new control, `set` for its value, `put` for a named node, `remove` for deletion, `material` or `recipe` for a definition and `brief` to revise the brief. Changes validate together, so descendants can be reparented in the same edit.
- `vre history FILE` lists up to 32 states. Revision numbers increase on commit, undo and redo. An edit after undo replaces the abandoned future. Writes use a synced sibling file followed by rename. Inputs and saved history have a 32 MiB limit. `source` extracts the active VCL document. Unknown schema versions are rejected.

## See, correct and compare

| Command after `target/debug/vre` | Result |
|---|---|
| `render PROJECT image.png [CAMERA.json]` | PNG plus a JSON visibility report with reusable camera settings. |
| `views PROJECT sheet.png` | Front, three-quarter and side rows. Columns show shaded, clay, silhouette and wireframe modes. |
| `turntable PROJECT orbit.png` | Twelve shaded views at 30° intervals with constant magnification. |
| `pick PROJECT 384 344` | Visible part, triangle, world position and normal at a pixel. |
| `stroke PROJECT 384 344 0.02 0.001` | Proposed edit displacing vertices near the hit along its normal. Redirect to JSON and preview before applying. |
| `inlay PROJECT examples/inlay.json` | Propose an editable [raised trim](inlay.md) along a visible pixel path on the gate. |
| `register PROJECT REFERENCE.png REGISTRATION.json [SHEET.png]` | [Estimate framing](registration.md) and report errors on withheld landmarks. |
| `checkpoint PROJECT PNG REGISTRATION.json DECISION.json NEW_DIRECTORY` | [Preserve the editable revision](registration.md#save-and-reopen-a-review), reviewer decision, source and camera views. |
| `restore DIRECTORY NEW.vre` | Check the stored evidence and recover the project in a new file. |
| `compare PROJECT REFERENCE.png SETTINGS.json [SHEET.png]` | [Compare a registered reference](refinement.md), test proposed changes and protect approved regions. |
| `clearance PROJECT SETTINGS.json` | Measure the nearest surface points of two named mesh parts in metres. |
| `assess PROJECT ASSESSMENT.json` | Check an agent or artist's five-criterion critique in two views. |
| `fit PROJECT examples/fit.json` | A coarse-to-fine search for the jewel radius, with silhouette overlap before and after. Put the returned changes in a revisioned edit. |
| `explore PROJECT examples/search.json` | Up to eight independent parameter variants at fixed cameras. Review the [comparison metrics](review.md) before selecting a candidate. |
| `lod PROJECT light.vre 0.4` | A separate project with reduced tessellation. The ratio is a target. Explicit surfaces, controls and repetition counts remain intact. |
| `age PROJECT examples/aging.json` | Proposed material edits for the [sanctuary](aging.md), based on rain exposure and dampness. |

Camera JSON accepts width and height from 1 to 2048 pixels, yaw and pitch in degrees, zoom, optional target and vertical span in metres. Modes are `shaded`, [`beauty`](beauty.md), `clay`, `silhouette`, `wireframe`, `depth`, `normals` and `ids`. Pixel coordinates start at the upper left. Pass the same camera file as the final argument to render, pick and stroke. Strokes act on existing vertices in the selected component. Subdivide coarse faces before making a small mark. See [delivery](delivery.md) for UVs, baking and GLB round trips.

## Reconstruct from measured or estimated depth

```sh
target/debug/vre reconstruct examples/reconstruction.json capture.vre
target/debug/vre inspect capture.vre
target/debug/vre render capture.vre capture.png
target/debug/vre set capture.vre offset_rim 0.02
```

The [fixture](../examples/reconstruction.json) supplies labeled masks, optical-axis depths, intrinsics and camera poses. VRE triangulates supported rays from the first camera and fuses consistent observations from overlapping views. It retains the capture, per-vertex support, unknown areas and suggestions for the next view. Each region becomes a named surface with a world-Z adjustment control. Relative depth accepts one view and requires an arbitrary display scale. It cannot establish physical size. Metric input requires a scale reference. The adapter accepts up to eight views of 16,384 pixels each. The current CLI consumes prepared observations. Raw photo and video inference, camera recovery without annotations and unseen-side completion are [future work](reconstruction.md).

## Connect an agent

Run `target/debug/vre mcp PROJECT [OUTPUT.glb]` as a child process using MCP over stdio. The host chooses both paths. A missing project can be initialized with the `create` tool. An existing project opens on the first query. Supplying the export path enables `export_glb`. The process accepts one JSON-RPC message per line, up to 8 MiB. Requests are synchronous.

Discover tools through `tools/list`. Read `vre://schema` for input shapes and `vre://source` for the editable document. Begin with `summary` and request `inspect` for geometry. Preview an edit, then call `render` with that edit in `preview` to see an uncommitted PNG. Apply at the same revision. If another edit has changed it, read the current state and replan. The [optional Python smoke test](../scripts/mcp_smoke.py) exercises discovery, creation, preview, picking, undo, redo and export on disposable paths.

```sh
python3 -m venv /tmp/vre-client
/tmp/vre-client/bin/python -m pip install 'mcp==1.29.0'
/tmp/vre-client/bin/python scripts/mcp_smoke.py
```

Recipes and local feedback are opt-in. The [library guide](library.md) covers attribution, storage and transfer between projects. For native integration see [the Rust gallery example](../examples/gallery.rs). Generate local API documentation with `cargo doc --workspace --locked --no-deps`.

## Verify a change

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
```

The [roadmap](roadmap.md#implementation-status) tracks the remaining milestones. The prototype uses full recomputation, bounded linear history, local operations and a limited static GLB profile. Inspect assembly intersections beyond the [measured pairs](refinement.md#measure-a-contact). A reviewing agent or artist supplies the [artistic judgments](refinement.md#assess-the-artwork).
