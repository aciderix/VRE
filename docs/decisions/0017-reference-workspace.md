# ADR 0017 — A reference workspace for any number of views

Accepted for the workshop prototype. Implements step 8 of the [roadmap](../roadmap.md#next-steps) and the first stage of the [native multi-view sequence](../native-multiview.md#construction-and-checks). Follows [ADR 0015](0015-native-multiview.md).

## Context

The cube arrived as one sheet of eight panels and a separate three-quarter view. Other subjects will come as one image, several photographs, or sheets with unequal rows and missing panels. The first record described the cube's sheet in the coordinates of a reduced display and allowed exactly one sheet. The fitting and evaluation tools need, for every view, its original bytes, its window in those bytes, its role and the transform from any derived image back to the source.

## Decision

1. **A workspace file per subject.** A `vre-views-1` JSON file sits beside its images, apart from any project. One body of evidence can serve several candidate builds. Held-out views can live in a file that the builder never receives. The host chooses the file: `vre views WORKSPACE TOOL` from a shell, `vre mcp PROJECT [OUTPUT.glb] --views WORKSPACE` for an agent. Tool arguments name sources by ID and files only by plain names in the workspace's directory.
2. **Any number of sources and views.** A workspace holds up to 64 sources and 512 views. A source is a sheet or a single image, kept byte for byte with its SHA-256, size, rights and origin. Every read checks the bytes against the digest before using their pixels. A view is a window `[left, top, right, bottom)` in source pixels on one source. It carries a role, `fit`, `holdout` or `unused`, with no fixed count or split. It also has an optional free-text orientation, camera hypothesis, visibility, landmarks in source pixels, features, origin and note.
3. **Proposals, then edits.** `detect_views` estimates the backdrop from the outermost pixels, or uses alpha. It joins foreground regions closer than a gap, ignores specks, pads each object by a margin that stops halfway to its neighbour, and sorts the windows in reading order. It matches them to the existing views, so a missing panel or a stale view shows. It stores nothing. `views_edit` applies `add_source`, `put_view`, `remove_view` and `remove_source` at the workspace revision, all or none, under a lock, with an atomic write. It refuses empty, out-of-bounds and duplicate windows, windows that hold only backdrop, and landmarks outside their window. Its journal keeps what each change replaced, so a correction can be reversed with another edit.
4. **Derived images carry their transform.** `view_image` reduces a crop to at most `max_px` and reports the scale. Source pixels are the window's corner plus image coordinates divided by the scale. Landmarks round-trip exactly as numbers, and within one source pixel after rounding to a crop at least half size.

## Consequences

- The cube's record is converted to source pixels. It holds nine views on two sources: six for fitting, two held out, and the three-quarter view as unused, because it repeats the front oblique's viewpoint. `detect_views` finds the sheet's eight panels in reading order, and each matches its recorded view.
- Undo is a compensating edit built from the journal, not a project undo. Workspace edits never touch a project.
- Masks, contours, camera fitting and comparisons by view belong to the next steps. They read windows and roles from the workspace.

## Not decided here

- Panels that touch or overlap on a sheet, which one gap cannot separate. The agent then splits them with `put_view`.
- Video frames, depth images and calibrated camera records as sources.
- Exporting a builder's copy without its held-out views. Until then, keep held-out views in a separate workspace file.
