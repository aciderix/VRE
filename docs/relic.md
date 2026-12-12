# The Meridian

[Open the VCL source](../examples/relic.json) to edit the pendant. Its 97 named nodes include groups and repeated motifs. The default assembly measures 202 × 288 × 61.4 mm and contains 64,496 triangles.

## Inspect the construction

From the repository root, render the [three-quarter view](../examples/relic.camera.json) and a neutral close-up of the stone.

```sh
cargo build --release --locked --bin vre
d=$(mktemp -d)
v=target/release/vre
"$v" open examples/relic.json "$d/relic.vre"
"$v" render "$d/relic.vre" "$d/pendant.png" examples/relic.camera.json
"$v" render "$d/relic.vre" "$d/mount.png" examples/detail.json
"$v" inspect "$d/relic.vre" > "$d/parts.json"
"$v" critique "$d/relic.vre" > "$d/review.json"
```

Look along the rim to check the bronze case, fluted gallery and inset enamel. Between the cardinal rays, two swept profiles arch over scrolls and a recessed train of eight wheels. The reverse exposes the interwoven wires and the pavilion of the central gem. The articulated appearance of the suspension comes from crossed rings. Wheel teeth and links are decorative. No motion, clearance or manufacturing fit has been verified. Repeated pieces remain separate shells and can intersect at joints.

## Make a targeted edit

| Control in metres | Starting value | What to inspect |
| --- | ---: | --- |
| `jewel` | 0.021 | Radius of `star`. Narrow it to 0.0195 to expose more of the bezel. |
| `relief` | 0.002 | Graduations, hour markers, inlay, ridge, compass stones and sunburst. Check the fine scrolls after changing the inlay height. |
| `wire` | 0.00145 | Tube radius on both rear orbits. |
| `orbit` | 0.002 | Opposing lifts of the two wires at their crossings. |

```sh
"$v" preview "$d/relic.vre" examples/refine.json "$d/proposal.png"
"$v" apply "$d/relic.vre" examples/refine.json
"$v" render "$d/relic.vre" "$d/alternative.png" examples/relic.camera.json
"$v" undo "$d/relic.vre"
```

The preview changes seven parts. Compare the fit of the talons, hour markers and raised enamel against the original before keeping the edit. The [review walkthrough](review.md) covers a separate one-part variation.

## Regenerate the example

Python is optional for authoring the source. Run `python3 scripts/author/relic.py` to replace `examples/relic.json` with the deterministic design from the [script](../scripts/author/relic.py). Save any direct edits first. Dimensions passed to the geometry helpers are in millimetres. Document parameters and serialized VCL dimensions are in metres. The Rust core generates and validates all meshes.
