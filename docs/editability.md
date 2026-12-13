# Measure how editable an asset is

A parametric source and a dump of triangles can render the same picture. Only the first lets an agent widen an arch or thin a wire. `editability` measures the source: how much of it is explicit triangle data, how many parts its controls reach, how often literal shapes are copied, and whether any control changes nothing. [ADR 0007](decisions/0007-reference-to-asset-loop.md) calls this the editability budget. It is the 3D counterpart of the SVG & 3D Design rule that an editable SVG must not be larger than its PNG.

The report measures; it does not judge. A beautiful asset can fail every check, and a perfect score says nothing about its art.

## Run it

```sh
cargo build --release --locked --bin vre
target/release/vre editability examples/gate.json
target/release/vre editability examples/gate.json '{"probe":true}'
```

The MCP tool `editability` takes the same arguments, and `vre call PROJECT editability` returns the same data. The report is read-only. `probe` builds every control at both ends of its declared range, or 10% either side of an undeclared value. A part counts as changed when its compiled geometry, material or placement differs from the current revision. Probing costs two compilations per control: under one second for the largest example in a release build.

## What it reports

| Field | Meaning |
|---|---|
| `raw` | Parts whose geometry includes explicit triangles: `surface` shapes, directly, nested in a repetition or inside a called recipe. `bytes` counts their JSON once per definition. |
| `controls` | The number of controls, how many declare unit, range and purpose, `unused` controls that no part refers to, and, with `probe`, `inert` controls that change no part. `mesh_parts_driven` gives the mesh parts each control can move or reshape. |
| `driven` | Mesh parts that at least one control reaches, and their share of the triangles. A part depends on a control when its position, rotation, scale, shape, recipe arguments or modifiers name it, directly or through [derived quantities](quickstart.md#compute-from-other-controls), or when the transform of an ancestor does. |
| `repetition` | Recipe calls, `radial` shapes, `path_arrays` and `array` modifiers, nodes that `repeat` or `mirror` and the parts they generate, and `duplicated_parts`: parts whose literal shape repeats another part's verbatim, with up to five example groups. |
| `bytes_per_triangle` | Compact source bytes per generated triangle. |
| `budget`, `failed` | Each check against its limit, and the names of the checks that fail. |

## Budget

The defaults are the benchmark limits. Pass `{"budget":{...}}` to use others.

| Check | Default | Why |
|---|---|---|
| `raw_share_max` | 0.05 | Explicit triangles cannot be redesigned by changing a control. Keep them for measured or reconstructed surfaces. |
| `driven_share_min` | 0.25 | A benchmark asset exposes its main proportions. Parts that no control reaches are fixed decoration. |
| `duplicate_share_max` | 0.10 | A shape copied verbatim should be a recipe, a `radial` shape or an `array` modifier, so one change reaches every copy. |
| `inert_controls_max` | 0 | A control that changes nothing misleads an agent. |
| `declared_share_min` | 1.0 | Every control declares its unit, range and purpose. |

## Baseline of the examples

Measured on 12 December 2026 with `probe`. Every control of every example changes at least one part, and every control is declared. All six studies fail at least one check, mostly because their construction logic lives in the Python [authoring scripts](../scripts/author/README.md), which write geometry as fixed numbers.

| Study | Mesh parts | Controls | Raw share | Driven parts | Duplicated parts | Bytes per triangle | Failed checks |
|---|---:|---:|---:|---:|---:|---:|---|
| [Celestial Relic](../examples/relic.json) | 91 | 4 | 4.2% | 9.9% | 0% | 0.59 | driven |
| [Observatory Gate](../examples/gate.json) | 773 | 4 | 28.5% | 3.8% | 3.8% | 1.61 | raw, driven |
| [Stone Guardian](../examples/guardian.json) | 299 | 3 | 27.8% | 11.0% | 18.7% | 0.69 | raw, driven, duplicate |
| [Ancient Automaton](../examples/automaton.json) | 456 | 5 | 45.8% | 73.5% | 21.5% | 0.76 | raw, duplicate |
| [Abandoned Sanctuary](../examples/sanctuary.json) | 934 | 4 | 2.0% | 18.4% | 30.0% | 0.74 | driven, duplicate |
| [Keeper's Quill](../examples/plume.json) | 219 | 3 | 0% | 8.2% | 29.2% | 1.20 | driven, duplicate |

The automaton passes the driven check because two controls rotate whole subassemblies: `spread` reaches 178 mesh parts through the wings and `tilt` 112 through the head. The gate's 417 raw parts come from recipes whose bodies are explicit triangles; 635 recipe calls reuse them.

The [gate revision](gate-v2.md) passes all five checks with 852 mesh parts, 23 active controls, 0.83% raw data, 94.1% driven parts, 4.46% duplicated parts and 1.21 compact bytes per triangle. The six path arrays replace explicit ornament data and add links to the two chains. Shared leaf and dial recipes retain explicit triangles. Their bytes count once per definition. Transform inheritance accounts for much of the high driven share.

The [VCL 3 rebuild](observatory.md) passes all five checks with 807 mesh parts generated from 175 declarations: 0% raw data, 0% duplicated shapes, 17 controls and 0.41 compact bytes per triangle. Every mesh part is driven, mostly because `span`, `courses` and `step_rise` move whole assemblies. `parts` reports `declared` nodes separately from the `total` scene parts.

The small [portal](../examples/portal.json) passes every check. Its five controls and three derived quantities reach all four mesh parts, and one recipe builds both piers and the lintel.

## Improve a failing check

- **Raw share.** Replace a `surface` with the construction it approximates: `lathe`, `profile_sweep`, `bezier_patch`, `vector_relief`, `relief` for faceted rays, gems and folded leaves, or `volume`. Keep explicit triangles for measured surfaces and mark their provenance.
- **Driven share.** Declare a control for each proportion a designer would change, and refer to it from every part that depends on it, or from their common parent.
- **Duplicates.** Turn a copied shape into a recipe called with arguments, a `radial` shape or an `array` modifier.
- **Inert or unused controls.** Remove them, or connect them to the parts they were meant to drive.

## Limits

Dependencies are read from the declarations. A reference counts even when its effect is null, such as a scale of zero; `probe` detects that case. A release test compiles every control of the six examples at both bounds and confirms that the graph never misses a changed part. The driven share counts parts, not their visual importance: a control that moves one focal stone weighs as much as one that moves a pebble. Raw share counts bytes, so a few dense surfaces weigh more than many small ones. Rebuilding the [Observatory Gate](roadmap.md#next-steps) in VCL is the first test of these limits on a real asset.
