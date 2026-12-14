# 0029 · Test measurements against known shapes and expose local discrepancies

Accepted for roadmap step 13. Extends [the detail inventory](0028-measured-detail-inventory.md).

The same angular order can come from several overlapping layers. A large colour difference can come from a camera error. An agent needs evidence for the specific change it proposes.

1. Exercise the detector on an independently projected object with known radius, relief and counts. Keep an additional real example where the hidden geometry is unknown. A fit example cannot serve as a blind benchmark.
2. Keep the original and the model in separate coordinate frames. Report image-space differences under a fixed camera. Give a named pair a residual only when exactly one candidate matches each supplied search window. Preserve weak or contradictory evidence, including reversed edge polarity.
3. Inspect image structure at native resolution. Record sampling support and neighbourhood size. Link probes to visible model surfaces. Keep whole-part mesh integrals distinct from projected colour observations.
4. Retain the request alongside results. Names belong to that request. A persistent inventory with stable feature IDs across edits still needs versioned storage, migration, provenance and invalidation on source or camera changes.

The [relic case](../metrology.md) exercises the first two stages of ADR 0028. Both operations are read-only. The agent still supplies the registration, feature identity hypotheses and seeds. A second angle, contact constraints or an independent scale are necessary to resolve many possible 3D interpretations.

## Candidates for later experiments

The Gemini research notes supplied by the user suggest these experiments, in order. Registry declarations are listed below. A source and dependency review is still required. This decision adds no dependency, service or weights.

| Question | Candidates | Test before adoption |
|---|---|---|
| Can an editable polygon, profile or joint fit improve under bounds? | Compare native `fit_views` and `fit_ovals` with `basin` | Measure landmark error in pixels, clearance, regressions on neighbours, repeatability and CPU cost. Keep a withheld view. |
| Can a narrow engraving be cut along a measured path? | `cavalier_contours`, `curvo`, then `boolmesh` or `manifold-csg` | Measure centreline and width error on known arcs, test self-intersections, manifold edges, material and part identity through an edit. |
| Can a local model disambiguate relief? | Optional segmentation and normals adapters via `ort` or `tract` | Test known occlusion, specular surfaces and disagreements between views. Compare with the native detector and the [depth baseline](../depth.md) on CPU. Keep uncertainty and weight hashes. |
| Which later bottleneck justifies extra code? | `vello_cpu` overlays, `fidget` fields, `xatlas-rs` UVs, `meshopt-pure` LOD | Profile first. Measure overlay alignment, surface error, UV stretch and glTF round trip separately. |

For every candidate check maintenance, source and model licences, transitive native dependencies, offline builds, Rust 1.89 and supported operating systems. Keep the core workflow usable without a learned model.

### Registry check on 2026-12-14

For each crate, read the matching version's `license` and `rust_version` in the [crates.io API](https://crates.io/api/v1/crates/basin). Empty Rust fields give no compatibility guarantee. A declared minimum below 1.89 only qualifies a crate for a build trial.

| Crate and version | Declared licence | Rust minimum |
|---|---|---|
| [basin 4.1.0](https://crates.io/crates/basin/4.1.0) | MIT OR Apache-2.0 | 1.87.0 |
| [cavalier_contours 0.9.0](https://crates.io/crates/cavalier_contours/0.9.0) | MIT OR Apache-2.0 | 1.88 |
| [curvo 0.4.0](https://crates.io/crates/curvo/0.4.0) | MIT | Unspecified |
| [boolmesh 0.2.3](https://crates.io/crates/boolmesh/0.2.3) | MPL-2.0 | 1.88 |
| [manifold-csg 0.5.1](https://crates.io/crates/manifold-csg/0.5.1) | Apache-2.0 | 1.85 |
| [ort 2.0.0-rc.15](https://crates.io/crates/ort/2.0.0-rc.15) | MIT OR Apache-2.0 | 1.92 |
| [tract 0.23.11](https://crates.io/crates/tract/0.23.11) | MIT OR Apache-2.0 | 1.91 |
| [vello_cpu 0.5.0](https://crates.io/crates/vello_cpu/0.5.0) | Apache-2.0 OR MIT | 1.89 |
| [fidget 0.5.1](https://crates.io/crates/fidget/0.5.1) | MPL-2.0 | 1.95 |
| [xatlas-rs 0.1.3](https://crates.io/crates/xatlas-rs/0.1.3) | MIT | Unspecified |
| [meshopt-pure 1.3.0](https://crates.io/crates/meshopt-pure/1.3.0) | MIT | 1.88 |

The listed releases of `ort`, `tract` and `fidget` exceed the core minimum. Evaluate a separate worker toolchain for inference. If testing older versions, `ort` 2.0.0-rc.13 declares 1.88 and `fidget` 0.4.2 declares 1.87. Check security and maintenance before pinning. An inference runtime's terms do not cover the model weights.
