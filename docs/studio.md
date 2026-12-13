# VRE Studio

Use a native desktop to inspect the same VCL documents and saved projects used by the CLI.

```sh
cargo run --locked --features studio --bin studio
cargo run --locked --features studio --bin studio -- examples/relic.json
```

With no argument, Studio opens the built-in Celestial Relic. Pass a local JSON path to open a different project. Studio uses egui and wgpu to present the shared deterministic CPU renderer. On Linux it needs an X11 display, including XWayland, and a working graphics driver. If Vulkan is unavailable, try `WGPU_BACKEND=gl`.

## Review a change

1. Drag to orbit, scroll to zoom, or use a preset. Enable [**Perspective**](perspective.md) for a pinhole view. The vertical field starts at 35° and accepts 5° through 110°. Reset restores parallel projection. Choose [**Beauty**](beauty.md) for a material review and adjust exposure or ground shadows. Dragging uses the faster shaded pass until release. Switch to **Clay**, **Silhouette**, **Wireframe**, **Depth**, **Normals** or **Ids** to inspect form and construction. The viewport coalesces camera updates during rendering.
2. Select a part in the hierarchy or click a visible surface once rendering completes. The inspector shows the stable ID, triangle count and material values.
3. In **Parameters**, choose `jewel` and enter `0.013` to shrink the central stone. The panel shows the declared range and purpose of the selected control; a value outside the range is refused. Choose **Preview edit**. Switch between **Before** and **Preview** at the same camera angles, then **Apply** or **Discard**. Inspect the gap at the inner setting before deciding whether to keep the smaller jewel.
4. Use **Undo** and **Redo** to navigate committed edits. **History** marks the current state. Applying a change after an undo replaces the redo branch.
5. Choose **Save as…** for an editable JSON project with history or **Export GLB…** for a static mesh. Relative paths resolve from the working directory. Projects are only written on explicit save, under the same lock as other writers. Existing output paths display a replacement warning. The journal attributes Studio edits to `studio`.

The current workspace edits existing numeric parameters. Define assemblies, materials and new controls with VCL. The optional Studio build includes tests for preview isolation, validation, undo and redo. Run them with `cargo test --locked --features studio --bin studio`.

## Recovery

To keep a separate checkpoint after each accepted change, start Studio with a fresh recovery path.

```sh
mkdir -p out
cargo run --locked --features studio --bin studio -- examples/relic.json --recovery out/session.vre
```

A recovery file persists after closing the application. Open it as a normal project to resume. Choose a new recovery path for the next session. Pending previews stay in memory. An existing recovery file prevents startup with that destination. Studio remembers the fingerprint of the snapshot it last wrote. If another writer changes the file, Studio reports a `conflict` and stops updating it rather than overwriting the change. Use **Save as…** to preserve subsequent edits.
