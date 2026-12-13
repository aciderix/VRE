# Build and use the VRE prototype

VRE runs locally. The Rust CLI, SDK and MCP server share the same project evaluator and CPU renderer. [VRE Studio](studio.md) adds an optional native window. A model, GPU, Python environment and network access are all optional after the Rust dependencies have been installed.

![Five examples rendered by VRE](gallery.png)

From left to right, the [Celestial Relic](../examples/relic.json), [Observatory Gate](../examples/gate.json), [Stone Guardian](../examples/guardian.json), [Ancient Automaton](../examples/automaton.json) and [Abandoned Sanctuary](../examples/sanctuary.json) are editable VCL programs. Run `cargo run --release --locked --example gallery` from the repository root to regenerate the strip, [portraits and profile study](benchmarks.md).

## First session

Use a stable Rust toolchain with Cargo, rustfmt and Clippy. The manifests declare Rust 1.89 as the minimum. CI builds and tests on Linux, macOS and Windows and checks the minimum version. Start in the repository root with a fresh directory for each run.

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

The command `vre open examples/gate.json gate.vre` makes a working copy. A bare VCL file is also a valid input. **Applying an edit, setting a control, undoing or redoing writes project history into the input path.** Keep authored examples unchanged by editing copies. Creation commands require a new destination. Render and export commands replace their named outputs.

Several processes can edit one project. Each writer holds a lock on a `.NAME.vre-lock` file beside the project while it reads, changes and replaces it, so concurrent edits are applied one after another. A writer that waits more than ten seconds fails with `busy`. An edit prepared at an older revision fails with `stale_revision`: read the summary and plan again. The lock file stays in place and is ignored by Git.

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
- `vre schema` emits JSON Schemas for VCL, concrete shapes, edits, capture data, cameras, errors and other inputs. Validation resolves expressions before checking each concrete shape. Scene compilation checks references and geometry. An invalid edit leaves the current project intact.
- `vre new FILE ID NAME` starts an empty assembly. An [edit](../examples/refine.json) carries the current revision, a label and 1–512 ordered operations. Use `define` for a new control, `set` for its value, `describe` for its unit, range and purpose, `derive` for a [derived quantity](#compute-from-other-controls), `undefine` to remove an unused control or derived quantity, `upgrade` to raise the VCL version, `put` for a named node, `remove` for deletion, `material` or `recipe` for a definition and `brief` to revise the brief. Changes validate together, so descendants can be reparented in the same edit.
- `vre history FILE [LIMIT]` lists the retained states and the latest journal entries, 32 by default. The undo window keeps 32 states and the journal 256 events; `dropped_states` and `dropped_events` count what each has discarded. Revision numbers increase on commit, undo and redo. An edit after undo replaces the abandoned future. Writes use a synced sibling file followed by rename. Inputs and saved history have a 32 MiB limit. `source` extracts the active VCL document.
- Projects use format 3. VRE migrates projects in formats 1 and 2 on load and writes format 3 on the next save. This version stores reviews, repair passes and an accepted baseline. Newer or unknown versions fail with `unsupported_version`.

### Declare a control

A parameter can be a bare number, as above, or an object that tells an agent what it changes and which values make sense. Every control of the example assemblies is declared this way.

```json
"parameters": {
  "rise": {"value": 0.006, "unit": "m", "min": 0.002, "max": 0.02,
           "description": "Thickness of the six brass leaves, in metres."}
}
```

`unit` is `m`, `deg`, `ratio` or `count`, which takes whole numbers in VCL version 3. `min` and `max` are inclusive. A `set`, an `explore` branch or a `fit` bound outside the range fails with `out_of_range` and the declared range in `details`; VRE never clamps silently. To widen a range, apply `{"op":"describe","key":"rise","unit":"m","min":0.001,"max":0.03}`. A `describe` replaces the whole declaration, so repeat the fields to keep, and keeps the value, which must lie inside the new range. `define` accepts the same optional fields for a new control.

### Compute from other controls

VCL version 2 lets one dimension combine several controls. Wherever a number is accepted, a string starting with `=` is an expression, and `derived` declares named quantities computed from controls. The [portal](../examples/portal.json) derives the length of its lintel from the opening and the piers, and refuses a doorway wider than it is tall:

```json
"derived": {
  "span": {"expr": "opening + 2 * pier", "unit": "m", "description": "Length of the lintel."},
  "axis": {"expr": "(opening + pier) / 2", "unit": "m", "description": "Distance from the centre line to each pier."},
  "proportion": {"expr": "height / opening", "unit": "ratio", "min": 1.3, "max": 3.0, "description": "Keeps the doorway upright."}
}
```

A pier then sits at `"position": ["=-axis", 0, "=-depth / 2"]`, and the lintel calls a shared recipe with `"args": {"w": "$span", "h": "$lintel", "d": "=depth + 0.04"}`.

```sh
target/debug/vre open examples/portal.json portal.vre
target/debug/vre call portal.vre affects '{"key":"opening"}'
target/debug/vre set portal.vre opening 1.5
target/debug/vre set portal.vre opening 1.9
target/debug/vre set portal.vre span 2
```

`affects` lists, before any preview, the derived quantities and parts a control reaches: here `span`, `axis` and `proportion`, the two piers and the lintel. Setting the opening to 1.9 fails with `out_of_range` on `proportion`; setting `span` fails with `precondition` because it is derived from `opening` and `pier`.

- Expressions accept numbers, names, `+ - * /`, parentheses and `min`, `max`, `abs`, `sqrt`, `clamp`, `floor`, `ceil`, `round`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `hypot`, `pow`, `lerp` and `pi()`. Angles are degrees. An expression holds at most 512 bytes. Names use letters, digits and underscores; `-` always subtracts.
- Derived quantities are evaluated in dependency order. A cycle fails with the names involved. A derived quantity with a range acts as a constraint on the controls it reads. Recipe bodies see only their own parameters; pass document values as arguments.
- To add [relations, roles and part provenance](assembly.md#declare-the-intended-joints), add `{"op":"upgrade","version":4}` to the edit on an older document. Inspect the result with `assembly` and its optional `preview` edit.
- A version 1 document must add `{"op":"upgrade","version":2}` to the edit before using expressions or `derive`. Version 1 documents without them are unchanged. [ADR 0008](decisions/0008-vcl-expressions-and-derived-quantities.md) records the design.

### Read errors

A failed command exits with status 1 and prints `{"error": {...}}` on stderr. MCP tools return the same object as the text of an error result.

```json
{"error":{"code":"out_of_range","message":"change 0: rise = 0.05 is outside its declared range [0.002, 0.02] m","target":"rise","hint":"choose a value inside the range, or widen it with a describe change","details":{"value":0.05,"min":0.002,"max":0.02,"unit":"m"}}}
```

Branch on `code`: `invalid_input`, `invalid_document`, `not_found`, `already_exists`, `out_of_range`, `limit_exceeded`, `stale_revision`, `conflict`, `busy`, `precondition`, `unsupported_version`, `integrity`, `io`, `internal` or `cancelled`. `target` names the part, parameter, material, recipe, tool or path at fault when one is known. Treat a code you do not recognize like `invalid_input`.

## See, correct and compare

| Command after `target/debug/vre` | Result |
|---|---|
| `inspect PROJECT [QUERY]` | Geometry summary: totals, bounds, roots, open or conflicting topology and sample contacts. Pass `'{"detail":"parts","parts":["bell"],"offset":0,"limit":25}'` for per-part pages or `'{"detail":"full"}'` for the complete report. |
| `critique PROJECT [QUERY]` | Technical and visibility findings: counts by kind and the first findings of each. `detail` `parts` pages through all findings with `offset` and `limit`. |
| `editability PROJECT [QUERY]` | [Measure the source](editability.md): explicit triangle data, parts driven by controls, duplicated shapes and inert controls against a budget. `'{"probe":true}'` builds every control at its bounds. |
| `call PROJECT TOOL [ARGUMENTS]` | Run any [agent tool](#connect-an-agent) with the same JSON arguments as MCP, for example `call PROJECT source '{"parts":["star"]}'`. Prints `{"data": ...}` and any images as base64. |
| `render PROJECT image.png [CAMERA.json]` | PNG plus a JSON visibility report with reusable camera settings. The report lists the 24 parts covering most pixels. |
| `views PROJECT sheet.png` | Front, three-quarter and side rows. Columns show shaded, clay, silhouette and wireframe modes. |
| `turntable PROJECT orbit.png` | Twelve shaded views at 30° intervals with constant magnification. |
| `pick PROJECT 384 344` | Visible part, triangle, world position and normal at a pixel. |
| `stroke PROJECT 384 344 0.02 0.001` | Proposed edit displacing vertices near the hit along its normal. Redirect to JSON and preview before applying. |
| `inlay PROJECT examples/inlay.json` | Propose an editable [raised trim](inlay.md) along a visible pixel path on the gate. |
| `register PROJECT REFERENCE.png REGISTRATION.json [SHEET.png]` | [Estimate framing](registration.md), [test fields of view](perspective.md) and measure errors on withheld landmarks and named spans. |
| `checkpoint PROJECT PNG REGISTRATION.json DECISION.json NEW_DIRECTORY` | [Preserve the editable revision](registration.md#save-and-reopen-a-review), reviewer decision, source and camera views. |
| `restore DIRECTORY NEW.vre` | Check the stored evidence and recover the project in a new file. |
| `compare PROJECT REFERENCE.png SETTINGS.json [SHEET.png]` | [Compare a registered reference](refinement.md), test proposed changes and protect approved regions. |
| `clearance PROJECT SETTINGS.json` | Measure the nearest surface points of two named mesh parts in metres. |
| `delivery PROJECT [QUERY [PROOF.png]]` | [Test a delivery brief](delivery.md#measuring-a-proposed-delivery), reopen the archive in memory and optionally compare surface grain. |
| `export PROJECT OUTPUT.glb [PROFILE]` | Check and write the saved revision. Use `atlas` (default) for UVs or `indexed` for compact untextured meshes. |
| `views WORKSPACE TOOL [ARGUMENTS [OUTPUT.png]]` | Run a [reference views](views.md) tool on a workspace: `views`, `detect_views`, `view_image` or `views_edit`. |
| `assembly PROJECT [QUERY]` | [Check contacts and VCL 4 relations](assembly.md) in the current scene or in an edit preview. |
| `settle PROJECT SETTINGS` | [Propose lowering](assembly.md#lower-floating-parts-onto-their-support) up to 32 floating parts along −Y onto the first surface below, as an edit to preview and apply. |
| `assess PROJECT ASSESSMENT.json` | Check an agent or artist's five-criterion critique in two views. |
| `review PROJECT REVIEW.json` | [Store a located critique](review-loop.md) with the project and compare it with the accepted review. |
| `repair PROJECT PASS.json` | Try one hypothesis with one or two changes on a blocked cell of the latest review. It commits only if its checks pass. |
| `reviews PROJECT [QUERY]` · `revert PROJECT` | List stored reviews and passes · restore the accepted review's state as a new revision. |
| `fit PROJECT examples/fit.json` | A coarse-to-fine search for the jewel radius, with silhouette overlap before and after. Put the returned changes in a revisioned edit. |
| `explore PROJECT examples/search.json` | Up to eight independent parameter variants at fixed cameras. Review the [comparison metrics](review.md) before selecting a candidate. |
| `lod PROJECT light.vre 0.4` | A separate project with reduced tessellation. The ratio is a target. Explicit surfaces, controls and repetition counts remain intact. |
| `age PROJECT examples/aging.json` | Proposed material edits for the [sanctuary](aging.md), based on rain exposure and dampness. |

QUERY and ARGUMENTS are inline JSON starting with `{` or the path of a JSON file. Fractional numbers in results carry `f32` precision, about seven significant digits.

Camera JSON accepts width and height from 1 to 2048 pixels, yaw and pitch in degrees, zoom, optional target and vertical span in metres. Omit `fov_y_deg` for parallel projection or set it to 5–110° for [perspective](perspective.md). Modes are `shaded`, [`beauty`](beauty.md), `clay`, `silhouette`, `wireframe`, `depth`, `normals` and `ids`. Pixel coordinates start at the upper left. Pass the same camera file as the final argument to render, pick and stroke. Strokes act on existing vertices in the selected component. Subdivide coarse faces before making a small mark. See [delivery](delivery.md) for UVs, baking and GLB round trips.

## Reconstruct from measured or estimated depth

```sh
target/debug/vre reconstruct examples/reconstruction.json capture.vre
target/debug/vre inspect capture.vre
target/debug/vre render capture.vre capture.png
target/debug/vre set capture.vre offset_rim 0.02
```

The [fixture](../examples/reconstruction.json) supplies labeled masks, optical-axis depths, intrinsics and camera poses. VRE triangulates supported rays from the first camera and fuses consistent observations from overlapping views. It retains the capture, per-vertex support, unknown areas and suggestions for the next view. Each region becomes a named surface with a world-Z adjustment control. Relative depth accepts one view and requires an arbitrary display scale. It cannot establish physical size. Metric input requires a scale reference. The adapter accepts up to eight views of 16,384 pixels each. The current CLI consumes prepared observations. Raw photo and video inference, camera recovery without annotations and unseen-side completion are [future work](reconstruction.md).

## Connect an agent

Run `target/debug/vre mcp PROJECT [OUTPUT.glb] [--views WORKSPACE]` as a child process using MCP over stdio. The host chooses both paths; tool arguments never contain paths. A missing project can be initialized with the `create` tool. An existing project opens on the first query. Supplying the export path enables `export_glb`. `--views WORKSPACE` adds the four [reference views](views.md) tools on that workspace. The process accepts one JSON-RPC message per line, up to 8 MiB. One worker answers requests in arrival order, so an edit commits before a later call reads. Meanwhile `ping` is answered at once. A `notifications/cancelled` stops a long tool call at its next step, or before it starts, and the cancelled call gets no answer. A call that carries a `progressToken` receives `notifications/progress` as its work advances. `compare` with trials, `explore`, `assembly` and `editability` with `probe` report steps.

The server returns short workflow instructions at initialization and marks each tool with MCP hints: read-only, destructive or idempotent. Begin with `summary`, which lists the declared parameters. Read only what you need: `inspect` and `critique` return bounded summaries; ask `detail` `parts` with `offset` and `limit` for pages and `full` only when necessary. `source` returns selected VCL nodes, materials, recipes and derived quantities with a page of the outline; fetch a node before replacing it with `put`. `affects` tells which derived quantities and parts a control reaches before you preview a change. Preview an edit, then call `render` with that edit in `preview` to see an uncommitted PNG. Apply at the same revision. After `stale_revision` read the summary and plan again; after `busy` or `conflict`, retry. `history` shows the retained states and the journal. To close the [review loop](review-loop.md), `review` stores a located critique, `repair` tries a bounded correction, and `revert` restores the accepted state after a regression.

Run long read-only work in the background with `start` (`{"tool":"compare","arguments":{...}}`). It returns a `task_id` at once. `task` reports its stage and progress. Once the task finishes, `task` returns the result, the revision it read and `stale` if the project has moved on, and it can wait up to 30 seconds with `wait_ms`. `cancel` stops the task at its next step, and nothing is written. Task IDs last as long as the server process. [ADR 0016](decisions/0016-progress-cancellation-and-background-tasks.md) records the design.

| Resource | Content |
|---|---|
| `vre://schema`, `vre://schema/{name}` | All input schemas, or one of them: `vcl`, `shape`, `edit`, `camera`, `error` and the operation settings |
| `vre://part/{id}` | The VCL declaration of one part |
| `vre://source` | The complete active document, which can be large |
| `vre://history` | Undo states and recent journal entries |

The journal attributes MCP edits to `mcp:CLIENT/VERSION` from the client's `clientInfo`, CLI edits to `VRE_ACTOR` or `cli`, and Studio edits to `studio`. On the largest example every default response stays under 16 KiB. `vre call PROJECT TOOL ARGUMENTS` runs the same tools from a shell, and a test checks that both surfaces return the same data. Add an output path to write the tool's first image instead of returning it in base64, and `--views WORKSPACE` for tools such as [`compare_views`](views.md#compare-the-project-with-its-views) that also read a reference workspace.

The [Python smoke test](../scripts/mcp_smoke.py) drives the server with the official SDK on disposable paths: discovery, hints including those of the review tools, resources, creation, registration, preview, picking, comparison, assessment, structured errors, undo, redo, attribution, delivery proofs, export digest checks, progress notifications and a background task. CI runs it on every push.

```sh
python3 -m venv /tmp/vre-client
/tmp/vre-client/bin/python -m pip install 'mcp==1.29.0'
/tmp/vre-client/bin/python scripts/mcp_smoke.py
```

Set `VRE_LOG` to `error`, `warn`, `info`, `debug` or `trace` to log on stderr. At `info`, each tool call reports its name, actor, duration, response size and outcome; storage reports project updates, lock waits and conflicts. Stdout stays reserved for results and MCP messages.

Recipes and local feedback are opt-in. The [library guide](library.md) covers attribution, storage and transfer between projects. For native integration see [the Rust gallery example](../examples/gallery.rs) and `vre::tools`. Generate local API documentation with `cargo doc --workspace --locked --no-deps`.

## Verify a change

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --release --locked --test artwork -- --ignored
```

The default tests include property tests on geometry invariants, declared parameters, errors and history; raise `PROPTEST_CASES` for a longer search. The ignored release tests build the seven artwork examples at full resolution, check every declared parameter at both ends of its range and bound the default agent responses. CI also checks Rust 1.89, runs the tests on macOS and Windows, validates both GLB profiles on eight examples with the Khronos glTF-Validator through [`scripts/validate_gltf.mjs`](../scripts/validate_gltf.mjs) and runs the MCP smoke test.

The [roadmap](roadmap.md#implementation-status) tracks the remaining milestones. The prototype uses full recomputation, bounded linear history, local operations and two static GLB profiles. Inspect assembly intersections beyond the [measured pairs](refinement.md#measure-a-contact). A reviewing agent or artist supplies the [artistic judgments](refinement.md#assess-the-artwork).
