# Handoff · Visual measurement and local inspection

Work on `work/vre-creative-workshop`. Fetch and fast-forward before any changes. Leave `main` alone. Implementation commit `5abfbd6` follows Claude's `1cab21c`. The diagnostic follow-up adds the five-run colour sensitivity study. The user requested pushes.

## Goal and decisions

The user wants agents to recover detailed, editable geometry from evidence with as little visual guesswork as possible. Prioritise the software over polishing example scenes. Original images decide observable claims. Generated views carry hypotheses. Keep a working native CPU route with no model downloads. One RGB image cannot establish hidden volume, scale or reflectance.

Read [ADR 0028](docs/decisions/0028-measured-detail-inventory.md), [ADR 0029](docs/decisions/0029-measurement-controls.md), the [replay and evidence](docs/metrology.md) and [roadmap step 13](docs/roadmap.md). The earlier [ChatGPT research proposals](https://github.com/aciderix/VRE/blob/1cab21c/HANDOFF.md#proposals-from-a-chatgpt-discussion-added-at-the-users-request-14-december-2026) remain available. Gemini's dependency suggestions were screened against crates.io metadata and prioritised in ADR 0029. No external weights, new runtime or dependency. No project or workspace format change.

## Done

- Fixed ellipse refinement bias when support is identical, the angular location of flat peaks and weak spot acceptance. Height is null below 6° or without refinement. Added independent tilted dial controls to the release CI job.
- `compare_face` pairs radial windows named by the caller under one fixed camera. Check the source and render planes before using phase, radius or centre residuals. Missing or competing candidates get null deltas. The chosen inner edges have opposite polarity. Heights remain inferred in each plane, with sign ambiguity.
- `inspect_details` scans a fit view in full-resolution tiles and measures colour and contrast differences. A surface probe identifies the visible mesh. A part filter also gives whole-mesh measurements, material, topology and projected component centres. The known-box test exercises a single changed pixel, integrity, region, pagination, cancellation and volume.
- [Relic workspace](references/relic.views.json) uses the original image, step-4 outline and a pose estimate. [Paired inputs](examples/metrology/compare.json) use separate render seeds from projected mesh IDs for the setting and rays. A single shared centre missed one layer in the earlier attempt. The original shows 7 spots and predicts an eighth. Both faces return order 16. The compiled model contains two 16-island layers. The original's tilt spread is 4.8°. Source and model setting centres differ by about 79 px under this pose. Check the registration first. No model was edited.

## Next steps

1. **Check sensitivity first.** [The five enamel thresholds](docs/metrology.md#sensitivity-to-the-enamel-colour-threshold) yield tilts from 21.8° to 38°, different predicted gaps and one order-15 band. At 17 the requested spot family disappears. Reject unstable claims and test independent plane constraints. Test pose and profile fitting on known noncircular geometry, including cropped views, partial occlusion and independent landmarks. Extend the existing bounded fit to polygon/profile parameters with contact and clearance checks. For the relic, test multiple landmark poses and seeds before attributing shifts to geometry. Report per-spot discrepancies only where angular correspondence is unique.
2. Trace the setting and engraved curves in an unwrapped band. Validate centreline, width and curvature at native resolution on a known specimen. Separate shadows and paint from relief using another angle. Keep unobserved relief unknown.
3. Persist an inventory with identities, evidence, uncertainty, source/pose invalidation and a tested migration. Bind candidate changes to records, rerender locally and globally under a fixed frame, protect neighbouring parts and verify undo.
4. Proceed to segmentation and symmetry completion, then test generated witnesses against original evidence. Evaluate optional CPU workers for segmentation and normals on the same known controls. [Depth](docs/depth.md) has been weak on generated images. Keep worker licences and weight provenance separate.
5. Preserve the [accepted cube and oriented trial](docs/cube-assembly.md), their freezes and the unapplied [hub proposal](docs/evidence/cube-oriented.json). Isolate side assignment and seek independent views. The already inspected obliques cannot be a blind benchmark. The [five generated sheets](references/generated/README.md) remain hypotheses.

## Verify

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --release --lib face::
cargo test --locked --release --test artwork -- --ignored
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
cargo +1.89.0 check --locked --workspace --all-targets --all-features
cargo build --locked --bin vre
uv run --with 'mcp==1.29.0' scripts/mcp_smoke.py
```

See [the exact calls](docs/metrology.md#replay) for the diagnostic PNGs and reports. The full-resolution tests are compute intensive. Stick to release for the synthetic dial corpus and artwork acceptance.
