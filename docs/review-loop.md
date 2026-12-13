# Close the review loop

A review that is forgotten cannot catch a regression. VRE stores each critique with the project, compares it with the last accepted one and bounds the corrections that answer it. Four tools carry the loop of [ADR 0007](decisions/0007-reference-to-asset-loop.md), steps 6 and 7:

| Tool | Writes | Purpose |
|---|---|---|
| `review` | a record, no new revision | Store a critique of the current revision. `accept` makes it the baseline. |
| `reviews` | nothing | List stored reviews and passes, or read one review in full with its cameras. |
| `repair` | one revision, or a record | Try one hypothesis with one or two changes on a blocked cell of the latest review. |
| `revert` | one revision | Restore the accepted review's state after a regression. |

Grades remain the judgment of an agent or an artist. VRE checks their thresholds, compares them with the accepted review and measures geometry and pixels; it never assigns a grade. The [decision record](decisions/0009-stored-reviews-and-repair-passes.md) explains the choices.

## Walk through the loop on the portal

The [portal](../examples/portal.json) is a VCL version 2 doorway whose keystone is sized from the lintel. The commands below run from the repository root with the debug build and `jq`.

```sh
cargo build --locked --bin vre
v=target/debug/vre
d=$(mktemp -d)
p="$d/portal.vre"
"$v" open examples/portal.json "$p"
"$v" review "$p" examples/portal.review.json
```

The [first review](../examples/portal.review.json) grades three features against the `delivery` standard, which requires at least 2 in every cell. The keystone's identity gets 1. Because that grade is below the standard, the judgment is a located critique: a `region` in the front view, the `reference` fact from the brief, the `observation` of the visible difference and the next `edit`. VRE checks that the region shows the keystone and reports what it contains: 1,118 lintel pixels and 946 keystone pixels. The answer gives the review number, the status `needs_work`, the verdict `first`, the accepted baseline and `first_repair`, the blocked cell to address first.

A repair pass names that cell, a hypothesis and one or two changes. Try one that narrows the opening:

```sh
jq '.edit.label = "Narrow the opening"
  | .edit.changes = [{"op":"set","key":"opening","value":1.0}]
  | .hypothesis = "A narrower passage gives the keystone more weight."' \
  examples/portal.repair.json > "$d/narrow.json"
"$v" repair "$p" "$d/narrow.json"
```

The piers belong to another reviewed feature, so they are protected. Narrowing the opening moves them: the `protected` check fails and names `east_pier` and `west_pier`. The pass is recorded as rejected and the project stays at revision 0. The [second pass](../examples/portal.repair.json) raises the lintel, which enlarges the keystone and leaves the piers alone:

```sh
"$v" repair "$p" examples/portal.repair.json
```

All six checks pass and the change becomes revision 1. Only `keystone` and `lintel` changed. The keystone covers 1,758 pixels instead of 946 in the front view and 1,278 instead of 699 in the three-quarter view. The pass budget shows two of three passes used.

Grade the result from the same fixed views. `reviews` returns the stored cameras of the first review; reuse them so that grades and regions refer to the same pixels:

```sh
"$v" reviews "$p" '{"number":1}' | jq '.review.cameras' > "$d/cameras.json"
jq '.[0]' "$d/cameras.json" > "$d/front.json"
"$v" render "$p" "$d/front.png" "$d/front.json"
jq --slurpfile cameras "$d/cameras.json" '.assessment.revision = 1
  | .assessment.cameras = $cameras[0]
  | .assessment.features[1].ratings.identity = {"grade": 2,
      "observation": "The keystone now spans 47 by 41 pixels, most of the lintel height, and reads as its central stone."}' \
  examples/portal.review.json > "$d/review2.json"
"$v" review "$p" "$d/review2.json"
```

The second review fills each `previous` grade from the first. Its verdict is `improved`, with one improvement from 1 to 2, and its status is `meets_rubric`. It is accepted and becomes the baseline. The front render also shows what fixed cameras do not follow: the lintel top now sits 4 pixels below the frame edge. Before the asset grows further, accept a review with wider cameras.

Now thin the wall and review again:

```sh
"$v" set "$p" depth 0.3
jq '.assessment.revision = 2 | .accept = false
  | .assessment.features[0].ratings.volume = {"grade": 1,
      "observation": "With the wall thinned to 30 cm the side faces of the piers narrow in the three-quarter view, and the doorway reads as a screen rather than an opening in a wall.",
      "region": {"view": 1, "bounds_px": [250, 100, 300, 360]},
      "reference": "The brief describes a stone doorway through a wall.",
      "edit": "Restore the wall depth to 0.4 m."}' \
  "$d/review2.json" > "$d/review3.json"
"$v" review "$p" "$d/review3.json"
"$v" revert "$p"
"$v" reviews "$p"
```

The portal's volume fell from 2 to 1 on a changed document, so the third review's verdict is `regressed`. With `accept` set it fails with `precondition` and lists the regression in `details`. Recorded without it, it suggests `revert`, which restores the accepted state as revision 3: the lintel at 0.44 m and the wall at 0.4 m. `undo` would reverse the revert. The final listing shows the baseline as current, three reviews and two passes, one of them rejected.

## Tools

### review

Store a critique of the current revision with the project.

- **Input.** `assessment`: the same object `assess` accepts, without `preview`. `accept`: make the review the baseline, default false. `passes`: repair passes allowed before the next review, 1 to 8, default 3. Schema `review` in `vre schema`.
- **Critique.** The first feature covers the whole object with no parts; up to 15 more name 1 to 32 mesh IDs each. Names are unique, up to 80 bytes, and later reviews match features by name. Each graded cell needs an observation of 1 to 1,024 bytes. A cell below the standard or below its previous grade also needs `region` (`view` 0 or 1 and `bounds_px` `[left, top, right, bottom]`, right and bottom exclusive, inside that view), `reference` and `edit` (1 to 512 bytes each). A region must contain at least one pixel of the feature in that view; for the whole object, any part.
- **Comparison.** With an accepted review, VRE fills each omitted `previous` grade from it. An explicit `previous` must agree with it. A lower grade on a document other than the baseline's is a regression. On the baseline's own document, grades revise the baseline and the verdict is `revised`. Verdicts are `first`, `revised`, `regressed`, `improved` and `unchanged`.
- **Effects.** Stores the review with its two cameras, framing fixed, and adds a `review` journal event. The revision does not change. With `accept`, the current document becomes the baseline. The project keeps the 32 latest reviews plus the baseline review.
- **Result.** `review`, `revision`, `status`, `accepted`, `comparison` with `baseline`, `verdict`, `regressions` and `improvements`, the `baseline`, counts of `blockers` and `unreviewed` cells, `first_repair`, `passes_allowed` and a suggested `next` step.
- **Errors.** `stale_revision`; `invalid_input` targeting `FEATURE/CRITERION` for an unlocated critique, a region that misses its feature or a disagreeing `previous`; `out_of_range` for region bounds or `passes`; `not_found` for an unknown mesh part; `precondition` for `accept` with a regression, with the regressions in `details`.
- **Undo.** A review is a record. Accepting a later review replaces the baseline.

### reviews

Read stored reviews. Without arguments it lists the 8 latest reviews and passes, the baseline and whether it is current, and the pass budget of the latest review. `limit` takes 1 to 32. `number` returns that review in full, with its fixed cameras, grades and located critiques, and the passes that answered it. It writes nothing.

### repair

Try a correction of one blocked cell of the latest review.

- **Input.** `edit`: the same object `preview` accepts, with one or two changes; its label names the revision. `feature` and `criterion`: the cell. `hypothesis`: why the changes should correct it, 1 to 512 bytes. `protect`: names of features whose parts must not change, by default every feature except the target and the whole object, and none when the target is the whole object. `contacts`: up to four [clearance](refinement.md#measure-a-contact) requests. Schema `repair`.
- **Preconditions.** A stored review exists and its pass budget has room; the cell is graded below the standard or below its previous grade; the edit is at the current revision.
- **Checks.** VRE renders the review's two cameras as part IDs before and after the change:

| Check | Fails when |
|---|---|
| `protected` | A part of a protected feature changes geometry or material, appears or disappears |
| `occlusion` | A protected feature loses more than 10% of its visible pixels in either view |
| `visibility` | The target feature is no longer visible: in neither view, or for the whole object in one of them |
| `effect` | No pixel changes owner and no changed part is visible in either view |
| `topology` | A changed part gains open, non-manifold or inconsistently wound edges. Open edges are allowed on a double-sided material, which marks an intentional sheet. |
| `contacts` | A contact requested by the caller is beyond its tolerance or has a witnessed crossing |
| `relations` | When present, a [VCL 4 joint](assembly.md) was removed or changed, a new failure appeared, or a measurement is unresolved. Existing failures at the same endpoints can remain while a different defect is being fixed. The first eight affected endpoints are shown. |

- **Effects.** When every check passes, the changes become one revision with a `repair` journal event. Otherwise nothing changes but the record of the attempt and its failed checks, also journaled. Both count against the budget.
- **Result.** `pass`, `status` (`applied` or `rejected`), `review`, `feature`, `criterion`, `revision`, the `changed` part IDs (the first 32, with `changed_total`), every check with its evidence, per-view `changed_pixels` and `target_pixels` before and after, the `budget` and a `next` step.
- **Errors.** `precondition` without a review or for a cell that is not blocked; `limit_exceeded` when the budget is spent, until another review; `out_of_range` for more than two changes or four contacts; `stale_revision`; the errors of `preview`.
- **Undo.** `undo` reverses an applied pass. `revert` returns to the accepted state.

### revert

Restore the accepted review's document as a new revision. Takes the current `revision`; the CLI form `vre revert PROJECT` uses the current one. Fails with `precondition` without an accepted review or when the document is already the accepted one. `undo` reverses it.

### assess

`assess` still checks a critique without storing it, and accepts an uncommitted `preview`. It now reads previous grades from the accepted review, adds `baseline` and `comparison` to its report, and marks each blocker `located` with the parts in its region. It does not require located critiques.

When feature parts have semantic roles, `assess` and `review` return `shortfalls_by_role`. Each criterion below threshold contributes once to each distinct role in the feature. This grouping leaves feature grades and repair priority unchanged.

## Limits

- The checks compare part-ID renders and compiled parts. A change confined to lighting, or to shading behind the same visible part, shows only through the pixels of the part that changed.
- Parts that no feature names are not protected. Name the neighbours that matter as features.
- Regions are pixel rectangles in a review's cameras. Reuse the stored cameras in later reviews; a review with other cameras is compared by grade only.
- Features match by name between reviews. Renaming a feature breaks its comparison.
- The project file holds one more document, the baseline. Format 3 files open only in builds that know format 3; older ones fail with `unsupported_version`.
- Studio does not show reviews yet. [Checkpoints](registration.md#save-and-reopen-a-review) remain separate evidence folders.
