# Register a visual reference and keep a review checkpoint

An agent can identify a feature in the original PNG, link it to a mesh in an editable assembly and ask VRE to fit an orthographic or [perspective camera](perspective.md). Withhold a few landmarks to check the estimate. The image defines a visual goal. Real dimensions, the pose of hidden parts and the cause of a mismatch remain open questions.

![Owl concept and fitted VRE model with annotated displacements](artwork/automaton-landmarks.png)

The **left** panel shows the reference. The **right** panel shows VRE's render. Rings mark annotated positions, crosses mark projected model positions and lines connect them. Cyan points influence the fit. Amber points are reserved for checking it. Inspect the eyes and the winder at the base separately. A camera that aligns one can still leave the other displaced.

## Five independent trials

These are the initial orthographic results with a border applied after fitting. See the [follow-up experiment](perspective.md) for a constrained border, seven perspective choices and measured distances between landmarks.

The [original files and annotations](reference-targets.md) pair each study with a different image. An agent marked correspondences by eye in each supplied PNG. The seed uses each study's existing camera settings at the PNG dimensions. Both columns report root mean square distance in original pixels before and after the fit. The control points belong to the same image and share its perspective. They do not measure performance on a second photograph.

| Study and settings | Fit points | Fit RMS, px | Check points | Check RMS, px | Follow up |
|---|---:|---:|---:|---:|---|
| [Pendant](../references/relic.json) | 6 | 54.1 → 27.9 | 2 | 71.2 → 40.1 | Inspect the central stone and its depth above the dial. |
| [Owl](../references/automaton.json) | 7 | 77.1 → 45.9 | 3 | 87.3 → 37.3 | Check brow jewel height and the winder's offset. |
| [Arch](../references/gate.json) | 7 | 82.5 → 57.6 | 3 | 80.1 → 43.8 | The solver reached its pitch bound. Recheck the two banners and tower heights. |
| [Feline](../references/guardian.json) | 6 | 69.0 → 30.2 | 3 | 53.6 → 44.3 | Check the nose and brow against the eyes in profile. |
| [Sanctuary](../references/sanctuary.json) | 7 | 146.8 → 138.4 | 3 | 141.5 → 146.9 | **Rejected framing.** The eastern lantern is about 182 px from its mark. Inspect the size of the pavilion relative to the island. |

The full-assembly border costs some precision at the focal feature. The table retains that cost. The sanctuary demonstrates why a lower fitting error alone cannot justify adopting a camera. The four remaining fits are working baselines. These results concern projection only. The VCL models are unchanged and have no automatic artistic grade.

## Reproduce the owl study

Run from the checkout root with Rust and `jq`. Change `a` to any study ID in the table's linked JSON filenames.

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
a=automaton
"$v" register "examples/$a.json" "references/$a.png" "references/$a.json" "$d/marks.png" > "$d/fit.json"
jq '{seed_rms_px,fit_rms_px,seed_check_rms_px,check_rms_px,warnings}' "$d/fit.json"
jq '.comparison' "$d/fit.json" > "$d/compare.json"
"$v" compare "examples/$a.json" "references/$a.png" "$d/compare.json" > "$d/report.json"
jq '.baseline.first_check' "$d/report.json"
```

Check the proposed framing visually. Keep the same `compare.json` for later geometry trials. Refitting on every revision would allow camera motion to hide a geometry change. The supplied opaque concepts use `frame` mode. It includes the background. Ignore silhouette IoU in that mode. The comparison regions provide a way to inspect localized color and edge differences.

## Registration contract

Use `vre register PROJECT REFERENCE.png REGISTRATION.json [SHEET.png]`, MCP `register` or Rust `vre::reference::register`. Rust `diagnose` also returns a plain render and an annotated sheet. The MCP request contains `settings`, `png_base64` and optional `include_sheet` (default false). PNG bytes travel inline without a path. The whole request must fit the 8 MiB line limit. The `registration` schema is part of `vre schema` and `vre://schema`.

- Set `version` to 1. Supply `source`, `rights` and `intent` as nonblank strings of at most 1,024 bytes each. A source label is never opened. Describe unknown terms explicitly.
- `review` uses the [PNG comparison settings](refinement.md#compare-a-png). Include the project `asset` ID, `reference_id`, lowercase `sha256` of the exact PNG file, initial camera, mask and optional crops. Supply no edit preview, candidates or nested tracking during registration. Add trials to the returned `comparison` later. VRE checks image identity on both calls. Wrong project, changed bytes, invalid masks and mismatched dimensions fail before evaluation.
- `search_deg` gives yaw and pitch half ranges about the seed, 0–90° and 0–60° respectively. Seed yaw must be within ±360° and the entire pitch interval within ±90°. Zero locks that angle. Optional nonnegative integer `padding_px` must be below half the shorter dimension. Omit it to permit cropping. The examples request 8 px around the entire assembly.
- Supply 4–64 landmarks with distinct model positions, image positions and nonblank names up to 80 bytes. Each `part` identifies an existing mesh. Each `fraction` specifies XYZ coordinates from 0 to 1 in its world-axis bounding box, defaulting to the center. For example, four stones on one repeated mesh use four different fractions. The point can lie in empty space. `visible_part_pixels` counts the mesh's visible pixels and cannot establish visibility of that exact point.
- `pixel` is a continuous coordinate from the top left. The first pixel center is [0.5, 0.5]. Set `check_only` to true to exclude a landmark from fitting. At least four fitting correspondences must remain and span a non-collinear shape on both sides.

Without `lens_trials_deg` or `review.camera.fov_y_deg`, VRE solves translation and positive uniform magnification by least squares. It searches up to 17 × 17 poses, then refines locally in 12 rounds. The optional border is applied at the selected pose by adjusting scale and translation. For perspective estimates or optional landmark `spans`, follow the [lens and tracking guide](perspective.md#register-and-track-a-feature). VRE does not estimate roll, segment the image, identify landmarks automatically or infer physical calibration. A poor annotation can bias the entire solution.

The report includes the revision, source and intent, fitted `comparison`, each observed and projected position, per-point errors, RMS values and warnings. Missing check points yield null check errors. Inspect boundary hits, competing coarse poses within 1 px RMS at least 10° apart, hidden parts and worsening errors. The search cannot certify a unique solution. Registration keeps the project untouched. Only an explicitly requested CLI sheet is replaced. Discard a fit to undo it.

## Save and reopen a review

```sh
cargo build --release --locked --bin vre
v=target/release/vre
d=$(mktemp -d)
"$v" checkpoint examples/relic.json references/relic.png references/relic.json examples/relic.decision.json "$d/review"
"$v" restore "$d/review" "$d/working.vre"
cmp "$d/review/project.vre" "$d/working.vre"
"$v" compare "$d/working.vre" "$d/review/reference.png" "$d/review/compare.json" > "$d/report.json"
```

The host controls filesystem operations through the CLI or Rust `vre::checkpoint::save` and `verify`. MCP agents can return a registration and request that the host retain it. They have no tool to choose storage paths.

- `checkpoint PROJECT PNG REGISTRATION.json DECISION.json NEW_DIRECTORY` fits the current revision and renders two views. The [decision](../examples/relic.decision.json) supplies the exact revision, a status (`baseline`, `accepted` or `rejected`), a nonblank note up to 2,048 bytes and a secondary camera at least 15° away with visible geometry. The schema is `checkpoint_decision`. Inspect the registration preview before saving. Acceptance records the reviewer's choice for this checkpoint. The [artistic assessment](refinement.md#assess-the-artwork) remains separate.
- A new folder receives the native project with history, original PNG, registration, alignment report, comparison settings, decision with frozen secondary camera, primary and secondary PNGs and landmark sheet. VRE returns the versioned manifest and writes it last. Each file has a SHA-256 entry. An interrupted write can leave an incomplete folder. Use a fresh destination for a retry.
- `restore DIRECTORY NEW.vre` reads only known regular files, checks all nine hashes, verifies the decision, asset identity, reference and revision, then writes a fresh working copy and returns the checkpoint metadata and project summary. Missing or corrupt evidence fails closed. Checksums cannot authenticate a replaced manifest. Retain the original folder for the rendered views and comparison settings. Copying the project alone omits these external records.
- Both operations refuse existing destinations. Discard the new copy or checkpoint to undo the operation. Ordinary saves and history edits leave separate checkpoints alone. Protect these folders like the project because they include the original source, history and notes.
