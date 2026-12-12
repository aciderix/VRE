# Local creative memory

`vre remember PROJECT LIBRARY.json CARD.json` appends one card to the named file, under a lock so concurrent appends do not overwrite each other. `vre recall LIBRARY.json QUERY` searches only that file. Neither command changes the project. Opening a project does not load a library or publish its contents.

## Reuse a design

From the repository root, build the CLI with `cargo build --locked`. The following example uses `jq` to prepare an edit. It extracts the rising orbit of the [Celestial Relic](../examples/relic.json), then narrows its wire to one millimetre in a fresh project.

```sh
work=$(mktemp -d)
cat > "$work/card.json" <<'JSON'
{
  "id": "orbit",
  "kind": "recipe",
  "part": "ascending",
  "note": "Check the gaps in the filigree at the target scale.",
  "source": "VRE examples/relic.json v1, ascending",
  "license": "Private study"
}
JSON
target/debug/vre remember examples/relic.json "$work/library.json" "$work/card.json"
target/debug/vre recall "$work/library.json" "orbit" > "$work/hits.json"
target/debug/vre new "$work/study.vre" study "Orbit study"
jq '{revision:0, label:"Wire study", changes:(.matches[0].changes + [
  {op:"put", part:{id:"band",name:"Orbit",shape:{recipe:"orbit",args:{wire:0.001}}}}
])}' "$work/hits.json" > "$work/edit.json"
target/debug/vre preview "$work/study.vre" "$work/edit.json" "$work/preview.png"
```

Check the preview and the original source and license before using the recipe. A recipe change replaces an existing recipe under the same ID. Apply the edit with `target/debug/vre apply "$work/study.vre" "$work/edit.json"`. To reverse the project edit use `target/debug/vre undo "$work/study.vre"`. The library stays intact.

## Scope and limits

- A library holds either reusable `recipe` and `knowledge` cards or one project's private `feedback`, `correction` and `style` cards. A private entry records the source document ID. Distinct projects may reuse an ID. Keep their files separate and use filesystem permissions to restrict access. Anyone with read access to a file can query it.
- `source` should credit the author and identify the revision and supporting comparison. `license` records the declared terms. VRE cannot verify rights. Include no sensitive paths or credentials in these fields.
- A `recipe` requires a part ID with an inline shape. The card captures the shape and only the control values it references. Transforms, materials, modifiers and calls to other recipes are outside this capture. Other cards may reference a part without copying geometry. Every supplied part must exist.
- IDs use 1–80 ASCII letters, digits, underscores or hyphens. `note`, `source` and `license` are required and allow up to 2048, 512 and 128 UTF-8 bytes respectively. Library version 1 allows 256 entries of up to 16 KiB each. Duplicate card IDs and failed recipe compilation reject the append. To amend or remove a card, edit its entry in a copy of the JSON file and run recall before replacing the original.
- Queries take 1–128 bytes. Every space-separated term must match a substring of the ID, kind, project, part, attribution or note, ignoring case. Results include up to eight matches in insertion order, each with `project`, `card` and proposed `changes`. Check `truncated` and narrow the query as needed. Try `target/debug/vre recall examples/library.json silhouette` for the supplied recipe and guidance.
