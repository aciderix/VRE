# Quality and evaluation

## 1. Why quality needs its own system

VRE is intended to help agents create assets that are artistically convincing, structurally editable, and technically usable.

These are different kinds of success. A mesh can be technically valid but visually weak. A render can look impressive while hiding broken topology. A reconstruction can be visually plausible while inventing unseen surfaces without admitting it.

VRE must report these dimensions separately and give agents enough evidence to decide what to improve.

## 2. Quality dimensions

### Artistic direction
- The result communicates the requested concept.
- The visual language is coherent across components.
- Primary forms and focal areas are intentional.
- The asset does not look like a collection of unrelated procedural effects.

### Form and silhouette
- The object reads from expected viewing distances.
- Primary proportions and negative spaces are coherent.
- Important forms remain legible in silhouette-only renders.
- Components transition and intersect convincingly.

### Construction
- Parts have plausible thickness, supports, joints, and attachments.
- Repeated structures align and maintain deliberate variation.
- Assembly logic is consistent with the brief.

### Detail
- Secondary and tertiary details have hierarchy and purpose.
- Relief, carving, engraving, and ornament read under different lighting.
- Fine detail does not overwhelm the primary form.
- Micro detail is not used as a substitute for missing geometry.

### Surface and materials
- Materials are distinguishable by response, not only color.
- Roughness, metallic response, normal detail, and color variation support the material identity.
- Texture scale is appropriate to the asset scale and camera distance.

### Technical quality
- Geometry is valid for its intended representation.
- Normals and tangents are consistent.
- Topology is suitable for the target workflow.
- UVs and texture sets meet the delivery requirements.
- Exported assets preserve intended transforms, hierarchy, material slots, and scale.

### Reconstruction integrity
- Observed geometry is not confused with inferred or completed geometry.
- Camera and scale assumptions are explicit.
- Cross-view consistency and source coverage are reported.
- Uncertainty is localized and traceable.

### Agent usability
- Tools are discoverable and their schemas understandable.
- The agent can inspect before editing.
- Operations return actionable diagnostics.
- The workflow does not require unnecessary retries or excessive context.

## 3. No single quality score

The [current artistic assessment](refinement.md#assess-the-artwork) evaluates composition, identity and contacts, color, volume and detail independently for the whole asset and named features. An agent or artist supplies each grade and observation. Delivery requires at least 2/3 in each cell. Benchmark review requires 3/3 in the first four, then at least 2/3 for detail or 3/3 when the detail defines the feature. Record unreviewed cells and regressions. Check the [reference inventory](reference-targets.md) before claiming external fidelity.

Do not compress all dimensions into one number.

A report should provide separate statuses such as:
- pass;
- warning;
- fail;
- not evaluated;
- not applicable.

Each finding should identify:
- affected asset, component, or region;
- relevant view or diagnostic artifact;
- reason for the finding;
- evidence and confidence;
- suggested remediation when known.

The weighted image discrepancy in [compare](refinement.md#compare-a-png) ranks candidate edits under fixed conditions. It cannot grant an artistic pass or override a failed contact constraint.

## 4. Inspection set

An asset review should be reproducible. Save the camera and rendering configuration for each diagnostic capture.

Recommended views:
1. front orthographic;
2. side orthographic;
3. top orthographic where relevant;
4. three-quarter view;
5. silhouette-only view;
6. neutral clay render;
7. wireframe/topology;
8. normal and curvature diagnostics;
9. material preview;
10. focal-region close-ups;
11. turntable/contact sheet.

The set can adapt to asset type, but the selected views must be recorded so revisions can be compared fairly.

## 5. Macro, meso, and micro review

Evaluate detail at three scales:

- **Macro:** overall silhouette, proportions, primary masses, composition.
- **Meso:** component boundaries, layered construction, ornaments, seams, relief, and medium-scale forms.
- **Micro:** fine edges, surface grain, small scratches, pores, and texture response.

An asset should not receive a strong score for micro detail while failing macro form. The inspection pipeline should surface macro failures first.

## 6. Agent critique format

The system should turn visual findings into localized, actionable feedback.

Example:

```text
Finding: Relief loses readability
Target: asset_02 / component_capital / region_front_panel
Severity: warning
Evidence: three-quarter clay render, grazing-light render
Observation: The carving is too shallow to create a readable shadow break.
Suggested action: Increase relief depth locally and widen the primary groove.
Constraints: Preserve panel boundary and outer silhouette.
```

This format is illustrative. Use stable IDs and structured schemas in the implementation.

## 7. Creativity evaluation

Creativity is not the same as random variation.

A useful evaluation should balance:
- **brief adherence:** required characteristics are present;
- **coherence:** forms, components, and materials belong together;
- **distinctiveness:** the result has a recognizable design identity;
- **controlled novelty:** it introduces thoughtful choices rather than generic defaults;
- **craft:** geometry, details, and surfaces are sufficiently refined;
- **editability:** the design can be changed without rebuilding everything.

Build diverse benchmark briefs instead of repeatedly testing one narrow fantasy style. Include architecture, hard-surface props, organic forms, stylized creatures, natural objects, and complete scenes.

Where human art review is required, use a repeatable rubric and retain annotated examples. Automated metrics should assist reviewers, not pretend to fully quantify artistic merit.

## 8. Regression and golden tests

Use several test categories:

### Geometry tests
- manifoldness and watertightness where required;
- finite coordinates and valid indices;
- expected bounds and scale;
- normal orientation and degenerate faces;
- boolean/remesh stability;
- representation conversion tolerances.

### Scene and project tests
- stable IDs across save/load;
- hierarchy and relationship integrity;
- migration from prior schema versions;
- atomic save and recovery;
- operation history and undo.

### Rendering tests
- deterministic diagnostic captures where supported;
- silhouette regression;
- camera and material regression;
- visual change reports for golden fixtures.

### Agent tests
- schema discoverability;
- valid and invalid tool requests;
- preview/apply semantics;
- operation result completeness;
- cancellation and recovery;
- bounded response size;
- end-to-end task completion.

### Reconstruction tests
- camera consistency;
- depth semantics and scale;
- multi-view alignment;
- evidence coverage;
- uncertainty localization;
- handling of ambiguous or missing views.

## 9. Benchmark protocol

### Benchmark projects

Retain the five original art briefs and add the mechanical cube for multi-view reconstruction. Each project adds a different artistic challenge. The table describes target exercises. Consult the [quickstart](quickstart.md) for available examples and the [roadmap](roadmap.md) for dependencies.

| Project | First milestone | Creative challenge | Evidence to collect |
|---|---|---|---|
| Celestial Relic | M1 | Assemble distinct, layered parts around a readable central silhouette. Make an ornament cast a real shadow. | Show a parameter change, a targeted correction, undo and an independently reopened GLB. |
| Observatory Gate | M2 | Give monumental stonework a coherent rhythm. Project relief along an arch while protecting its openings. | Compare the opening and relief in silhouette and grazing light. Show that a stroke leaves hidden faces untouched. |
| Stone Guardian | M2 | Combine organic volumes with carved stone. Keep expression legible when proportions change. | Compare coarse and fine sculpts, check protected regions and inspect the converted mesh. |
| Ancient Automaton | M3 | Develop distinct mechanical assemblies under a common brief. Make joints, weight and attachment legible. | Compare branches at equal scale. Check contacts and clearances, then edit a selected component independently. |
| [Mechanical Cube](native-multiview.md) | M4–M5 | Fit one editable assembly to six views without another model. | Freeze the candidate, report both obliques independently, test an infeasible edit and verify export. |
| Abandoned Sanctuary | M6 | Unify architecture, objects and natural growth through scale, construction, exposure, wear and lighting. | Compare several camera distances, explain a local weathering decision and verify delivery budgets. |

For the optional sanctuary solstice experiment, design apertures that project a constellation at a specified sun angle. Record the target, receiver, sun direction and tolerance before tuning. Compare the projected marks at the target angle and at neighboring angles. Report any ambiguity and the edits required to achieve the effect.

### Review procedure

Start this procedure at M1. Run only the checks supported by each milestone and mark the rest as unevaluated.

1. **Freeze the task.** Record the brief version, hard constraints, permitted variation, ambiguities, reference rights, viewing distances, camera and light settings, seeds, export target and resource limits. Agree on the review rubric before running the task. Save a baseline revision.
2. **Build a fair comparison.** Give the same model the same brief, references, time and compute budget with VRE and a conventional 3D workflow. Record versions, tool access, attempts and failures for both. Identify missing baselines explicitly.
3. **Inspect equivalent views.** Start with silhouettes, then multi-view clay renders, shaded views and close-ups under matched conditions. Inspect the wireframe and diagnostics separately. Retain the images and camera settings.
4. **Test improvement.** Write down a visible defect, its location, the proposed cause and a protected feature. Make one targeted edit. Compare before and after at fixed settings, check other angles for regressions and keep or undo the revision. Record unsuccessful attempts.
5. **Review blind.** Randomize and anonymize matched image sets, including revision order, before human review. Ask which design better serves the brief and why. Allow ties and record disagreement. For multiple alternatives, assess differences in silhouette, construction and focal hierarchy independently of color or seed changes.
6. **Check the asset.** Inspect hierarchy, editability, topology, materials, dimensions, provenance and export. Reopen the GLB with an independent reader. Reload the native project and run a targeted edit. Keep artistic judgments separate from technical pass or failure.
7. **Report cost and reproducibility.** Record agent family and version, tool and API versions, prompt, context size, calls, retries, elapsed time, memory, compute, completion and failures. Archive the native project, branches, logs, images, annotations, operation history and exported asset. Repeat under the recorded conditions before attributing a gain to a tool.

Report results by task and dimension. A pilot with one model or one brief supports a local finding only. Extend agent coverage at M3 and add the [reconstruction fixtures](reconstruction.md#13-evaluation-datasets-and-fixtures) at M4.

## 10. Release quality gates

A release candidate should not proceed when:
- projects can be corrupted by cancellation or failed operations;
- semantic IDs are unstable;
- model outputs can silently overwrite source geometry;
- critical export errors are not detected;
- agent operations have undocumented destructive side effects;
- uncertainty is lost during reconstruction-to-authoring conversion.

The goal is not to eliminate all artistic subjectivity. It is to make the creation process understandable, inspectable, repeatable, and improvable.
