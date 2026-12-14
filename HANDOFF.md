# Handoff · Construct from images first

Use branch `work/vre-creative-workshop`. Fetch and fast-forward before changes, keep `main` untouched. Previous turntable handoff at [2ca2f30](https://github.com/aciderix/VRE/blob/2ca2f30/HANDOFF.md). Answer the user in French and write repository material in English.

## Direction

The user clarified that VRE should combine orthographic drawing with photogrammetry. References should directly determine the drawing and construction. Starting with an eyeballed 3D approximation and then chasing silhouette scores missed the objective. Preserve the previous asset as a baseline. The abandoned local `scripts/author/bastet.py` draft, if present, is unrelated to the new tool and uncommitted. Do not use it as input. The original turntable import automation remains deferred.

## Current milestone

[Blueprint](docs/blueprint.md) and [ADR 0032](docs/decisions/0032-reference-drawing.md) are the first slice. No input mesh. CLI and MCP share a Rust tool for drawing registered rows, refining marks, extracting a colour strip, triangulating, rejecting conflicts and proposing editable VCL. An optional local map can now be sampled before modelling. Relative depth is advisory. No model weights are checked in.

The [Guardian test](references/turntable/guardian/README.md) has 27 construction views and nine evaluation views. They are generated witnesses. The new study covers only the central section of one brow inlay in y000/y030/y050. Local registration uses a pupil and assumed scale. On y010, held out from that local construction only, vertical residual RMS is 0.577 px at predicted columns. The wider trace including y350 still conflicts. No full Guardian reconstruction or new nine-view evaluation has taken place. Never extrapolate this result to a whole asset.

## Next steps

Follow [roadmap item 14](docs/roadmap.md#next-steps). First solve shared registration from multiple distributed landmarks and estimate uncertainty, including camera errors for generated views. Verify the registration on separate marks. Then automate matching along the projected epipolar lines and compare image evidence across thresholds. Keep the brow control and conflict examples as regression checks. Build registered drawings for the rest of the eye and its support before creating more geometry. Keep construction tracks, source provenance and designed joins distinct. Preserve all nine evaluation views for the frozen final candidate and note the prior inspection caveat in the turntable README.

## Verification

Run the following from the repository root. Choose a new output directory for each replay.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
python3 -B -m unittest discover -s scripts -p test_depth_anything.py
cargo build --release --locked --bin vre
python3 scripts/guardian_blueprint.py out/brow
```

Local tests passed, including the default workspace suite (287 passed, 25 ignored). The optional Depth Anything V2 Small q8 run used local weights. Geometry was byte-identical with and without those fields. The indexed GLB reopened in VRE and passed Khronos validation. The separate ignored artwork suite was not run locally.
