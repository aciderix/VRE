# Finish the Mechanical Cube source inventory

Branch `work/vre-creative-workshop`. The last pushed plan commit is `3d0fbc7`. Fetch and fast-forward before making changes.

The user asked to add the native multi-view design and their eight-view cube sheet to the existing plan. [ADR 0015](docs/decisions/0015-native-multiview.md), the [roadmap](docs/roadmap.md) and [study](docs/native-multiview.md) are updated. The host agent uses native VRE tools. External inference stays optional. The next engineering task is cancellation and progress.

Only the original image remains outstanding. The inline preview was visible but no source file was mounted. The user has been asked to attach it as a file or ZIP. The five images in `objectifs.zip` are different subjects.

1. When supplied, verify the sheet shows the same eight views. Save the original bytes under `references/cube/`. Record the filename, SHA-256 and source dimensions in `views.json`. Its existing windows and landmarks are manual annotations in a 1280 × 960 display frame. Check framing and record any coordinate transform needed.
2. Check the eight windows against the original. Preserve the six fit and two evaluation roles. Link the original in `docs/native-multiview.md` and `docs/reference-targets.md` and remove both pending notices. Keep the two obliques out of fitting.
3. Verify with `sha256sum references/cube/<filename>`, `jq -e '(.views | length) == 8 and ([.views[] | select(.role == "holdout")] | length) == 2' references/cube/views.json` and `git diff --cached --check`. Remove this handoff when complete, commit and push to the same branch.
