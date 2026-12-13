# Check the whole assembly

`assembly` measures how the parts of a compiled scene meet. It reports which mesh parts touch or cross, which parts stand on the ground, and which groups float with no chain of contacts down to it. Use it after a structural edit, before a review and before delivery. A floating leaf or a hem that misses its banner can pass every image comparison and still look wrong in close-up or in print.

With [VCL 4](decisions/0013-assembly-contacts-and-relations.md), agents can compare measured joints with the author's intent, including on an uncommitted edit.

## Request

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `tolerance_m` | m, 0–0.05 | 0.002 | Two surfaces closer than this distance touch. |
| `preview` | optional edit | current scene | Measure a proposed revision without writing. A stale revision fails with `stale_revision`. |
| `detail` | `summary`, `parts` or `full` | `summary` | `parts` adds a page of mesh parts with the IDs they touch and cross. `full` lists every part, contact and floating group. |
| `offset`, `limit` | from 0; 1–200 | 0; 25 | The page of mesh parts in `parts` detail, in scene order. |

Run `vre assembly PROJECT [QUERY]`, `vre call PROJECT assembly QUERY`, the MCP tool `assembly` or Rust `vre::assembly::Request::check` (use `analyze` for an already compiled scene). The operation is read-only and idempotent. It returns `revision` and `preview` and leaves nothing to undo. A value out of range fails with `out_of_range`, and `target` names the field.

## How it measures

1. Each mesh part becomes a set of world-space triangles under a bounding-volume tree. Degenerate triangles are skipped and counted in `skipped_triangles`.
2. A sweep along X keeps the pairs whose bounding boxes lie within the tolerance. Their triangles decide. If an edge of one part strictly pierces a face of the other, the pair is a `crossing`. Otherwise a pair with points within the tolerance is a `touch`. Each pair may visit up to 200,000 box pairs and test up to 100,000 triangle pairs. Beyond that limit it is `undetermined`. An undetermined pair joins the graph only if a point within the tolerance was found first.
3. The ground is the lowest point of the assembly, with +Y up. A part whose lowest point lies within the tolerance of it is `grounded`.
4. Touches and crossings join parts into connected components. A component with a grounded part is anchored. Every other component is a floating group. For each group shown, the four nearest outside parts by bounding box are measured exactly. `nearest` gives the closest of them and the gap in metres.

One analysis tests at most 40 million triangle pairs. Pairs beyond that budget are reported as undetermined, and `work.limit_reached` is true.

## Result

- `ground_y_m`, `mesh_parts`, `grounded_parts`.
- `contacts`: `candidates` passed the box test. Of these, `pairs` met within the tolerance: `touch`, `crossing` and `undetermined`.
- `components`: `count`, of which `anchored`.
- `floating`: `parts` and `groups`. `largest` lists up to eight groups, unexplained groups first and then largest first within each class. Each group has `count`, up to eight part IDs, `bounds` and `nearest` (`id`, `from`, `gap_m`).
- `crossings` and `undetermined`: the first eight pairs, with a witness point in metres.
- `work`: triangle pairs tested and whether the budget ran out.
- `parts` in `parts` and `full` detail. Each entry has the part's `id`, `grounded`, `anchored`, the number of `contacts`, and up to eight IDs per kind.

On the gate and sanctuary the default response stays under 6 KiB, and a page of 25 parts under 12 KiB.

## Declare the intended joints

VCL 4 adds three optional fields to a node. Older documents keep their version and geometry. To migrate, include `{"op":"upgrade","version":4}` and the edited `put` declarations in one transaction at the current revision. Undo restores the previous document and version. The project wrapper stays at format 3. See [the VCL 3 fixture](../tests/fixtures/assembly-vcl3.json) and [migration tests](../crates/vre-core/tests/vcl4.rs).

A mesh can have up to 16 relations. These fields are part of the node, so fetch it with `source` before using `put`. Here is an excerpt from the gate's west hem.

```json
{
  "role": "banner hem",
  "provenance": {"kind":"designed","evidence":"Authored interpretation of references/gate.png"},
  "relations": [
    {"kind":"attached_to","target":"west_sash"},
    {"kind":"attached_to","target":"west_point"},
    {"kind":"attached_to","target":"west_rod"},
    {"kind":"attached_to","target":"west_tassel"}
  ]
}
```

| Kind | Fields | Measurement |
|---|---|---|
| `rests_on` | `target`, optional `tolerance_m` | The lowest Y of the part and the highest Y of the target differ by at most the tolerance. A vertical line through both surfaces must also witness that gap. This allows rounding or a shallow overlap within tolerance. |
| `attached_to` | `target`, optional `tolerance_m` | Surfaces touch or cross in any direction. |
| `inset_into` | `target` | An edge strictly pierces a face. A tangency is insufficient. |
| `free` | none | The component has no path to ground at the graph tolerance. Declare this alone. A possible connection through unresolved pairs gives an undetermined result. |

Each joint tolerance defaults to 0.002 m and accepts 0–0.05 m independently of the graph. Targets must resolve to distinct mesh parts. A missing target fails with `not_found`, a self-link, group endpoint or duplicate with `invalid_document`, excess declarations with `limit_exceeded`, and an invalid tolerance with `out_of_range`. Targets follow only the repetitions and reflections shared with their source. A generated ID written explicitly is absolute. For example, `east_hem` binds to `east_sash` while a floor outside the mirrored subtree keeps its ID. Changing a repeat count cannot silently delete a referenced instance.

A node may carry an author-defined `role` of 1–80 UTF-8 bytes without surrounding whitespace or control characters. Optional part `provenance` records a `kind` of `observed`, `inferred`, `completed`, `designed` or `imported` with 1–512 bytes of nonblank `evidence`. Cite the source and what it establishes. VRE checks structure only. Generated copies inherit the declaration's role and evidence. Children have their own fields. `inspect` groups topology flags by role and includes the resolved metadata on part pages. `assess` and `review` count graded shortfalls per distinct role in each feature. These fields survive the [static GLB round trip](delivery.md#glb-profile).

## Interpret the results

`relations` gives counts of `declared`, `met`, `failed` and `undetermined` checks, plus `by_role` for the first eight roles. `findings` samples eight issues, with failed and unresolved joints ahead of `undeclared_crossing` pairs. An unlisted crossing warrants inspection only when at least one endpoint declares relations. The gate has 159 such pairs, including leaf and decorative contacts. These do not count as failed requirements. Use `detail:"full"` for every finding and every declared check, including the resolved IDs, evidence, optional witness point and signed `vertical_gap_m` for seats.

`floating` splits its totals into `intended_parts`, `intended_groups`, `unexplained_parts` and `unexplained_groups`. A group marked `intended_free` contains at least one `free` declaration. Check `relations.undetermined` before relying on any absence of contact. The global graph and the individual joint tests share a triangle budget. Nearest-gap hints have separate distance limits.

Structural errors prevent compilation. Physical findings remain inspectable on unfinished models. A direct `apply` can commit them. [Repair passes](review-loop.md) protect existing requirements against regressions, including a change that deletes or relaxes a declaration.

## Example: the gate

```sh
cargo build --release --locked --bin vre
v=target/release/vre
"$v" assembly examples/gate-v2.json
"$v" assembly examples/gate-v2.json '{"tolerance_m":0.02,"detail":"full"}'
```

All 24 declared checks pass at the default controls. To reproduce an eight-joint regression on the two banners, preview a 13 cm shift of a single mirrored template.

```sh
f=examples/gate-v2.json
q=$(jq -c '{preview:{revision:0,label:"Lift one hem template off its banner",changes:[{op:"put",part:(.parts[]|select(.id=="west_hem")|.position[2]=0.13)}]}}' "$f")
"$v" assembly "$f" "$q" | jq '.relations.findings'
```

The analysis of the [gate revision](gate-v2.md) takes about one second on the test machine. Thirteen of the 852 mesh parts rest on the ground. The piers, towers, steps, arch, dial, meridian and their braces and bearings form one anchored component. 4,683 pairs pass the box test, and 1,999 of them meet. Of these, 1,833 cross, mostly where a carved detail is embedded in its stone. Six classifications remain undetermined. The 21 floating vine leaves form 17 groups at 2 mm. At 20 mm five clematis leaves remain isolated. These leaves need attachment to their stems. Gravity would take them away from the vines.

### Correct a floating part

The first analysis found two more groups. Both banner hems, `west_hem` and `east_hem`, floated 17.8 mm from their embroidery, a construction defect, since a hem belongs to its cloth. The gilt cord ran 2 to 3 cm in front of the wavy cloth and 1.5 cm in front of the point. Its recipe now gives each line the depth of the cloth beneath it, sampled on the compiled banner, plus the cord's radius. A short ramp climbs onto the thicker point. `assembly` reports both hems anchored. They touch the point and cross the cloth by less than a millimetre where it slopes. The east hem follows because the pier is mirrored.

![Left, the west banner with its hem floating in front of the cloth; right, the corrected hem, same parallel view](artwork/gate-hem.png)

Against the concept, the silhouette, opening and landmark measures are unchanged. The weighted loss falls from 0.40914 to 0.40909, and the gradient disagreement rises from 0.8526 to 0.8528. The trial losses move by at most 0.0001.

The first study, [gate.json](../examples/gate.json), has 149 floating parts in 123 groups.

The [sanctuary](../examples/sanctuary.json) shows why the measurement alone is not a verdict. Its 62 floating parts include intended ones: 17 leaves falling through the air, 20 water drops leaving their rills and 3 grains of pollen above the blooms. The 22 unexplained parts form 13 groups. Another ten intended airborne pieces have an unexpected path to ground, four leaves and six drops. These are failed `free` checks. The unexplained groups include
- a pendulum 43 cm from any part;
- an offering and its lamp 6.8 cm from their votive;
- two lilies with their buds and blooms, 2 and 16 cm from the nearest part;
- eight drifts 2 to 34 mm above the steps.

The relic, guardian, automaton, plume and portal each form a single anchored component.

## Lower floating parts onto their support

`settle` turns a floating part into a proposed correction for any model. Pass up to 32 declared part IDs, for example from `floating.largest`. Each part moves with its descendants along −Y until its first contact with another mesh part. The drop is computed exactly from the triangles: where a vertex of one lies above or below the other, and where their edges cross in plan.

| Field | Unit, range | Default | Meaning |
|---|---|---|---|
| `parts` | 1–32 IDs | required | Declared parts to lower. |
| `max_drop_m` | m, above 0 up to 1 | 0.1 | A part with nothing below within this distance stays. |
| `clearance_m` | m, 0–0.01 | 0.0005 | Gap left above the support, a touch for `assembly` at its default tolerance. |

Run `vre settle PROJECT SETTINGS`, `vre call PROJECT settle SETTINGS` or the MCP tool `settle`. The result holds an `edit` to preview and apply. Undo reverses it. For example, on a copy of the gate before the correction, the following query selects two crossing leaves.

```sh
vre settle gate.vre '{"parts":["west_bed_leaf_35","west_bed_leaf_71"]}'
```

Select disjoint subtrees. When selected subtrees already cross, the tool merges them transitively into a rigid group and finds its first external support. All members share one world-space drop, converted to each parent's coordinates. Where one selection rests on another, the lower one settles first. The tool measures again above a moving support. Each entry in `moved` gives the declaration ID, drop, group gap, support and contact point after settling the support. A position given as an expression or a `$key` retains its control and gains a constant offset. Recheck contact after changing controls.

`skipped` explains each unchanged declaration. A crossing with an unselected part blocks the whole group (`touching`). A selection containing a declared `free` part is skipped as `free`. Other reasons are `resting`, `no_support`, `no_mesh`, `interlocked` (a cycle of supports or its dependants), and `repeated` (multiple copies cannot be moved independently). An unknown ID fails with `not_found`, an invalid distance with `out_of_range`, and duplicate or overlapping selections with `invalid_document`. Each error names the target. A shared budget of 40 million candidate triangle pairs includes rescans. Exhaustion returns `limit_exceeded` without a partial proposal.

The gate had 56 floating fallen leaves, including ten crossing pairs. Two proposals (29 west, 27 east) lowered all 56 by 2.5–52.4 mm onto 23 supports. One leaf, `west_bed_leaf_50`, followed another moving leaf. Both proposals were previewed and applied on a project copy, then the resulting positions were transferred to [the editable source](../examples/gate-v2.json). A repeat pass proposes no moves. All 152 bed leaves have a path to ground at 2 mm. The measurement of the whole gate changes from 77 floating parts in 63 groups to 21 in 17 groups. Weighted reference loss remains 0.4091 rounded to four places.

## Limits

- A part wholly inside another has no surface contact and reports as floating. Containment is untested.
- A hanging or mounted asset reports its lowest parts as grounded. The relic's pendant counts as grounded at its lowest point.
- A touch only shows that no edge strictly pierces a face. Grazing contacts through an edge or a vertex count as touches. Penetration depth is not measured.
- `rests_on` measures flat seats along world Y. It can miss a part seated in a recess below the highest point of a support. It does not evaluate stability, load or friction.
