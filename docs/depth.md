# Local relative depth from a reference

[Depthue](https://depthue.com/tools/depth-map-generator/) identifies its model as **Depth Anything V2 Small**, with Transformers.js in the browser, WebGPU or WebAssembly. VRE can run the same model family and size locally via [a pinned ONNX conversion](https://huggingface.co/onnx-community/depth-anything-v2-small/tree/4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx). The browser weights, precision and pixels may differ. The [upstream licence](https://github.com/DepthAnything/Depth-Anything-V2#license) for Small is Apache-2.0. Base, Large and Giant use CC BY-NC 4.0. No weights ship with VRE.

The [optional adapter](../scripts/depth_anything.py) produces one greyscale PNG and one request per construction crop. After installation, inference runs on CPU using local files with ONNX Runtime telemetry disabled. Neither the adapter nor VRE needs to upload images, start a service or use an account. Rust handles comparison and works independently of Python and the estimator. See [ADR 0026](decisions/0026-relative-depth.md).

For a new asset, [sample depth directly from reference drawings](blueprint.md#optional-relative-depth-before-modelling) with `--blueprint` before any geometry exists. The comparison workflow below uses an existing model.

## Replay

From the repository root with Rust, uv, curl and jq. Only installation and the explicit download below need network access. The adapter verifies the SHA-256 of the entire model before loading. For the larger control experiment substitute `model.onnx` for `model_quantized.onnx` and use separate paths for the weights and maps.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
p=examples/cube/oriented.json
w=references/cube/oriented.json
d=out/depth-replay
mkdir -p "$d"
uv venv --python 3.12 "$d/py"
uv pip install --python "$d/py/bin/python" "numpy>=2,<3" "pillow>=12,<14" "onnxruntime==1.23.2"
rev=4472b7362082ad9968fee890ca0f1e5aca36b93d
curl -fL "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/$rev/onnx/model_quantized.onnx" -o "$d/q8.onnx"

"$v" call "$p" compare_views "$(jq '.detail="parts"' examples/cube/compare.json)" "$d/fit.png" --views "$w" > "$d/compare.json"
"$d/py/bin/python" scripts/depth_anything.py --weights "$d/q8.onnx" --workspace "$w" \
  --comparison "$d/compare.json" --out "$d/maps" front rear side_a side_b top base
for t in front rear side_a side_b top base; do
  "$v" call "$p" compare_depth "$d/maps/$t.json" "$d/$t.png" --views "$w" > "$d/$t-report.json"
done
```

Choose a new maps directory for each run. Interrupt the adapter with Ctrl-C and discard an incomplete directory. It accepts 1–16 distinct complete fit views with approved silhouettes and camera hints from a saved comparison. A plain local PNG beside the workspace must match its recorded size and digest. Source limit 16 MiB and 67,108,864 pixels. Transparent pixels composite over white. Each crop is resampled bicubically with a 518 px short edge, long edge capped at 980, rounded to 14 px patches. RGB uses ImageNet normalization. Resize predictions to the original window and map the full range linearly to 0–255. Each view has its own arbitrary scale.

## Agent contract

`compare_depth` is read-only through MCP and CLI with a project and `--views`. See `vre://schema/compare_depth` and the [implementation](../src/likeness/depth.rs). Supply all fields in the request file.

- Copy `view`, absolute half-open `window_px` in original source pixels, `source_sha256` and `workspace_sha256` from the workspace and saved comparison. Crop sides must each be 16–1024 pixels. Only a complete fit view is eligible.
- Use the view's native-size `render_camera` from `compare_views` with detail `parts`. Target and span are required. The tool checks dimensions and the workspace yaw and pitch. The caller owns framing and lens assumptions. VRE renders depth without ground shadow.
- Supply `near_white_u8` as standard base64 of one unsigned byte per pixel in row-major order from upper left, larger values nearer. Supply an `estimator` label of 1–160 UTF-8 bytes and 64 hex digits for `weights_sha256`. These two fields declare provenance. Only the adapter checks weights. VRE independently hashes the map and verifies the workspace and source.
- Stale hashes or changed windows fail integrity checks. Invalid payloads, holdouts, missing framing, fewer than 64 shared pixels or constant depth fail explicitly. Progress and cancellation cover rendering and ranking stages. The tool returns a report and PNG. No edit, history change, preview or undo is involved.

Only pixels inside both the approved silhouette and the rendered foreground count. The two depth fields are separately ranked from 0 to 1 with average ranks for ties. The report gives coverage, document and map digests, camera, Spearman correlation and mean absolute rank difference. Up to 12 visible parts with at least 16 pixels are ordered by total absolute difference. Positive mean delta means nearer in the estimate. Large parts can dominate.

`local_order` counts horizontal and vertical pairs 8 and 24 pixels apart within that overlap. Both rank differences must reach 0.05 for an informative vote. Agreement is the fraction with matching signs, or null without votes. Inspect the vote count, coverage and silhouette before interpreting it. Nearby pairs share pixels. These are exploratory scales chosen on this sheet.

## Mechanical Cube experiment

[Raw front map](artwork/cube-depth-raw.png) · [Side A diagnostic](artwork/cube-depth-side.png) · [Measurements and hashes](evidence/cube-depth.json) · [Geometry and cameras](cube-assembly.md#experimental-oriented-variant)

![Left relative estimate, centre rendered ranks, right orange nearer in estimate and cyan nearer in render](artwork/cube-depth-front.png)

Left to right, the estimated and rendered ranks and their difference. Orange is nearer in the estimate, cyan nearer in the render. Outside the shared foreground all three panels are blank.

| Fit view | Q8 Spearman | FP32 Spearman | Q8 votes / pairs at 8 px | Q8 agreement at 8 px | FP32 at 8 px | Q8 at 24 px |
|---|---:|---:|---:|---:|---:|---:|
| Front | .133 | .146 | 50397 / 203320 | 77.8% | 77.7% | 68.0% |
| Rear | .166 | .164 | 52871 / 198920 | 67.0% | 65.8% | 62.6% |
| Side A | −.021 | −.032 | 40655 / 186553 | 46.3% | 46.5% | 49.9% |
| Side B | .000 | −.014 | 40859 / 185639 | 47.6% | 47.8% | 48.7% |
| Top | .229 | .194 | 41728 / 171628 | 67.5% | 67.2% | 67.5% |
| Base | .153 | .172 | 39313 / 161321 | 63.8% | 62.3% | 57.0% |

On an AMD EPYC 9V74 cloud CPU, three inference threads, Python 3.12 and ONNX Runtime 1.23.2, the initial six-crop median after model load was 0.79 s for Q8 (27,258,801 bytes) and 1.07 s for FP32 (99,060,839 bytes). Timings include preprocessing and JSON output. A Q8 replay with PNG output under concurrent compilation took 2.05–3.10 s per crop and reproduced all six map hashes. Timings depend on machine and load.

Both versions pick out the rotor arms. They also show a broad top-to-bottom gradient and disagree with the side grilles. A shifted fin, reflections, camera error or the estimator itself can reverse local order. Agreement measures consistency with an experimental model. It gives no accuracy against physical ground truth. Check a proposed change in other construction views. Never turn these values directly into millimetres, infer unseen faces, or use these scores to accept a mesh.

## Control with known geometry

After the Q8 replay, run `"$d/py/bin/python" scripts/cube_depth_control.py "$d"` once. The [control script](../scripts/cube_depth_control.py) renders the same mesh at each saved camera, uses each new beauty PNG as the estimator input, and keeps the original mask translated into crop coordinates. It writes a new workspace and reports under `$d/control`. It rejects differences in camera, mesh digest, weights, view ID or overlap count.

| Input rendered by VRE | Front | Rear | Side A | Side B | Top | Base |
|---|---:|---:|---:|---:|---:|---:|
| Spearman | .630 | .786 | .678 | .627 | .851 | .808 |
| Agreement at 8 px | 86.2% | 88.9% | 90.7% | 90.1% | 92.2% | 94.0% |

[Control measurements](evidence/cube-depth-control.json) · [Side A control](artwork/cube-depth-control.png) · [Side A reference](artwork/cube-depth-side.png)

On the two side views the same estimator can recover the near/far order of many pairs when it sees the exact rendered model. The gap on the original sheet could come from geometry, projection, shading or their interaction. Next vary the lighting on a fixed mesh, then change fin pitch and recess depth separately. This control shares geometry and cameras with the comparison and cannot establish fidelity to the artist's design.
