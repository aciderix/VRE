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

A weighted aggregate may be shown for convenience later, but it must not hide critical failures or replace the underlying dimensions.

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

Every benchmark task should define:
- task brief;
- input references and licenses/provenance;
- expected deliverable type;
- hard constraints;
- optional artistic direction;
- evaluation camera set;
- known ambiguity or uncertainty;
- technical validation rules;
- human review rubric.

Store output projects, previews, logs, operation history, and diagnostics. Do not retain only a final beauty render.

For agent comparisons, record:
- model and version;
- tool/API version;
- prompt and brief version;
- tool calls and retries;
- total context sent/returned;
- elapsed time and compute usage;
- final technical and artistic review.

## 10. Release quality gates

A release candidate should not proceed when:
- projects can be corrupted by cancellation or failed operations;
- semantic IDs are unstable;
- model outputs can silently overwrite source geometry;
- critical export errors are not detected;
- agent operations have undocumented destructive side effects;
- uncertainty is lost during reconstruction-to-authoring conversion.

The goal is not to eliminate all artistic subjectivity. It is to make the creation process understandable, inspectable, repeatable, and improvable.