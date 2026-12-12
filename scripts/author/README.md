# Regenerate the VCL examples

The files under [examples](../../examples/) are independently editable VCL sources. Opening, editing, rendering and exporting them only requires VRE. The Python scripts in this directory record how to author each assembly, with fixed seeds for the maple and ivy.

Run the commands below from the repository root with Python 3.9 or newer. Each script **replaces the corresponding example JSON**. Save any local edits first. The scripts leave the matching camera files alone.

```sh
cargo build --release --locked --bin vre
for model in relic gate guardian automaton sanctuary plume
do
    python3 "scripts/author/$model.py"
done
cargo run --release --locked --example gallery
```

The Guardian script exports the skull alone to a temporary GLB with VRE. It samples the nearest front-facing surface along the viewing axis so the swept trim and rivets follow the sculpt. Set `VRE_BIN` to the absolute path of a compatible VRE executable if you use a custom Cargo target directory. The scripts use the Python standard library.

The three-dimensional forms, unseen faces and proportions are design choices. To inspect topology, run `target/release/vre inspect examples/sanctuary.json`. The shrine uses two-sided open sheets for leaves, flower petals and roof corners. Inspect intersections separately before using these assembled shells for fabrication.

The [brooch exercise](../../docs/refinement.md) keeps the earlier 11 mm target in `docs/artwork/plume-target.png`. Regenerate that target only from a separate working copy with `jewel` set to 0.011 and `examples/plume.target.json` as its camera. The accepted example uses 0.0105. The gallery command covers the original five assemblies.
