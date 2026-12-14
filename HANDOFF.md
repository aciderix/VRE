# Handoff · Mechanical Cube and local depth

Branch `work/vre-creative-workshop`. Rust implementation in `706f3ff`, followed by the synthetic depth control. Fetch and fast-forward before making changes. Leave `main` alone. The accepted cube was frozen at `3203713` and evaluated at `f4e76c3`. The trial was frozen at `2fcced3`. Its files were then moved to `oriented` paths to preserve the accepted assembly.

## Current state

- [Five inferred reference sheets](references/generated/README.md) and 15 PNG crops were generated from the original artworks at the user's request. The three views per workspace are uncalibrated hypotheses for construction only. Preserve the originals and avoid scoring fidelity against generated views as independent evidence.

- Keep [assembly](docs/cube-assembly.md) with workspace `references/cube/views.json` and `evaluate.json`. Both previously seen obliques score .912 IoU. Never use them for a blind claim. The hero duplicates one oblique.
- [Experimental variant](docs/cube-assembly.md#experimental-oriented-variant) uses `examples/cube/oriented.json`, `references/cube/oriented.json` and `examples/cube/oriented.evaluate.json`. Revision 3 reverses both side yaw signs. At fixed placement all six fit outlines improve. Mean IoU .963, RMS 3.327 px, edge F .296. Oblique IoUs .908 and .909 fail .910. Preserve both freezes, roles, 3 px proposal threshold and the original tests. Side assignment is inferred. Perspective trials reach limits and harm check marks.
- [fit_ovals](docs/views.md#fit-measured-ovals) fits measured dimensions in verified views. The [hub proposal](docs/evidence/cube-oriented.json) remains unapplied. Keep the six editable controls and one part per line. Recheck connectivity, intersections and exports through individual control endpoints.
- The user wants autonomous agents using native tools and asked about the model on Depthue. [Optional depth adapter and replay](docs/depth.md) run Depth Anything V2 Small locally, CPU only, explicit download, no uploads. VRE CLI and MCP expose read-only `compare_depth`. Q8 and FP32 both disagree with lateral relief. No depth signals were used for building or scoring the native benchmark. Weights stay outside Git. See [measurements](docs/evidence/cube-depth.json).

## Next work in order

1. Test the side assignment alone at unchanged geometry. Match grille edges, luminous recess and front projection in several construction views. Separate shoulder profile, sill and lens changes into independent trials. Check the right shell and remaining raised inserts.
2. The [synthetic control](docs/depth.md#control-with-known-geometry) scores over 90% local agreement on the rendered sides. Benchmark known recessed and raised parts independently. Vary highlights and camera tilt, test repeatability, compare with native edge and landmark measurements. Quantify false positives and coverage before using estimates in any edit. Avoid inferring metric depth or hidden surfaces.
3. Extend measured fits to repeated edges, contact and clearance constraints. Require protected neighbours and regression checks across views. Seek new calibrated views and a separate evaluator for an independent test and a second host agent for offline replay. The full artistic target remains open.

## Verification

Run the [accepted](docs/cube-assembly.md#oblique-consistency-check), [experimental](docs/cube-assembly.md#experimental-oriented-variant) and [optional depth](docs/depth.md#replay) commands separately. Follow [.github/workflows/check.yml](.github/workflows/check.yml). Locally passed 273 default Rust tests, 19 release artwork tests, 5 adapter boundary tests, MCP with 48 tools, formatting, Clippy, rustdoc, Rust 1.89 check and flat/indexed Khronos validation for the trial. Regenerate renders and reopen GLB after geometry changes. Record new candidate digests before each new evaluation.
