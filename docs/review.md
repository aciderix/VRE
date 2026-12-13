# Critique and variant exploration

For a PNG target, see [reference comparison, surface contacts and feature assessment](refinement.md). To store a critique and correct it in bounded passes, see [the review loop](review-loop.md). The commands here measure visibility and variation from an existing design.

Both operations read one VCL asset or saved project. They leave the source and its history unchanged. Use [the review protocol](quality-and-evaluation.md#review-procedure) to decide which changes serve the brief.

## One change to the Celestial Relic

The setting around the central stone nearly disappears at thumbnail size. Test a smaller stone and preserve the surrounding ornament. From the repository root, build the CLI and use `jq` for JSON selection.

```sh
cargo build --locked --bin vre
vre=target/debug/vre
d=$(mktemp -d)
"$vre" open examples/relic.json "$d/relic.vre" > "$d/base.json"
"$vre" critique "$d/relic.vre" > "$d/review.json"
"$vre" explore "$d/relic.vre" examples/search.json > "$d/search.json"
jq --slurpfile base "$d/base.json" \
  '{revision:$base[0].revision,label:"Expose the bezel",changes:.variants[2].changes}' \
  "$d/search.json" > "$d/edit.json"
jq '.cameras[1] | .mode="clay" | .width=768 | .height=768' \
  "$d/search.json" > "$d/camera.json"
"$vre" render "$d/relic.vre" "$d/before.png" "$d/camera.json"
"$vre" preview "$d/relic.vre" "$d/edit.json"
"$vre" apply "$d/relic.vre" "$d/edit.json"
"$vre" render "$d/relic.vre" "$d/after.png" "$d/camera.json"
"$vre" critique "$d/relic.vre" | jq '.visibility.findings'
```

The third candidate changes the jewel radius from 21 to 19.5 mm. Preview identifies only `star` as changed. In the reference run the bezel gained enough visible width to clear the thin-detail check. The hour marks, spiral terminals and pendant cage still needed visual review. Compare both clay images, including the fit under the claws. Keep the edit only if the mounting reads better and the central stone still dominates. Use `"$vre" undo "$d/relic.vre"` to restore the previous geometry.

## Reading a critique

`vre critique PROJECT [QUERY]` uses four 192 × 192 orthographic component-ID views. The returned `cameras` preserve framing for front, three-quarter, side and rear views in that order. Change their mode to inspect the same composition in silhouette or clay. By default each section reports `counts` by kind and a `sample` of the first four findings of each kind. Pass `'{"detail":"parts","offset":0,"limit":50}'` to page through every finding, or `'{"detail":"full"}'` for the complete report.

- `technical` reports triangle and vertex totals, edge conflicts and open surfaces by stable part ID. Open reconstructed surfaces can be intentional. See the report's limitations.
- `visibility` reports projected pixel counts per camera and a suggested correction for each flagged component. Its best view has the largest visible area. An unseen part has zero visible pixels across all four cameras. A small projection covers fewer than 25 pixels at best. A thin projection has at least 25 visible pixels in its best view but no pixel surrounded by the same part on all four sides.
- `human_review` supplies questions by role and a checklist for documenting a decision. A reviewer evaluates composition, construction and materials. The status starts pending. An empty findings list gives no artistic verdict.

## Comparing branches

`vre explore PROJECT SEARCH.json` takes [a list of parameter maps](../examples/search.json). Supply one to eight variants, each setting one to eight existing controls in their declared units. Values must be finite. Every branch starts at the same document. Up to two compile concurrently. Results preserve input order and use zero-based indices.

The source must compile and render. Invalid list sizes fail the request. An unknown control, invalid geometry or failed render in one branch produces a branch error alongside the other results. Check `valid_count` and the selected index before extracting changes. Apply a candidate only against the revision used to generate it.

Each successful branch reports the proposed changes, triangle count, frame-edge contact and pixel differences across the four locked views. A silhouette pixel changes between object and background. A component swap changes which part occupies an already covered pixel. The nearest successful alternative minimizes the sum of those counts, with ties going to the earliest input. These measurements reveal near-duplicates and potential framing problems. They cannot detect changes confined to lighting, color or surface depth behind the same visible part.
