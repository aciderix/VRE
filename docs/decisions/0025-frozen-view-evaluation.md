# 0025 · Fixed framing and held-out views

Accepted. Updates the framing and group rules in [0024](0024-compare-with-reference-views.md).

## Context

A preview that moves an extreme part also moves the bounding box. Refitting the frame can conceal a regression. A consensus computed on a subset of a group can move unrelated siblings. A camera fitted on a withheld silhouette would also make the evaluation partly a fit.

## Decision

- Compare previews in the original frame unless explicitly pinned. Return the reusable frame separately from its provenance.
- Count every expanded mesh under a node. Require all to support a group move, break equal-coverage ties in favour of the deepest group and compare the compiled preview against the original outside the allowed set. Keep contact checks separate.
- Keep construction views and evaluation on separate read-only paths. A comparison of the saved design returns SHA-256 digests of the serialized VCL document and workspace. Verify both digests, the complete holdout roles and all supplied poses before loading images. Check source bytes against the workspace before rendering.
- Accept fixed parallel projections with explicit scale and projected world origin. Reuse the comparison renderer and detectors. Disable part alignment and edit generation. Add the symmetric mean distance between inner mask boundaries, with equal weight per direction, alongside one-way outline RMS. Report border contact so a cropped render is visible.

## Limits

Hashes bind the input state under this serializer. They cannot establish who saw a reference, when the poses were chosen or how often someone reran the tool. A saved request in version control records the intended test. Report camera uncertainty and use fresh evidence after feedback. No claim of independent artistic validation follows from a silhouette score.

## First trial

Use the [frozen request](../../examples/cube/evaluate.json) for the edited assembly and the same poses for the baseline at `6155379`. Place world origin at each window midpoint, yaw 40° and 140°, pitch 24°, 250 pixels per metre. Use the complete approved masks with no exclusions or landmark targets. Keep the standard 1.5 pixel edge tolerance, contrast 22 and 1024 pixel render cap. Score both once without tuning. The full sheet was visible in the brief, so this is a consistency check. Camera error remains in the scores.
