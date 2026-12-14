# Visual reconstruction pipeline

## 1. Objective

The Reconstruction Engine turns visual evidence into a structured, editable 3D interpretation.

Inputs may include:
- one image;
- separate views or a contact sheet of the same object, including design illustrations and photographs;
- a turntable sequence;
- a video;
- a collection of scene photographs;
- annotated references with known dimensions or camera information.

The goal is not merely to generate a depth map, a point cloud, or a visually plausible radiance representation. The goal is to create a semantic scene or asset that can be inspected, edited, refined, and passed into the Authoring Engine.

## 2. The information problem

A 2D image does not uniquely determine a 3D world.

A single photograph may reveal:
- visible contours and surface regions;
- relative depth cues;
- shadows and reflections;
- partial object boundaries;
- material and lighting hints;
- some recognizable object parts.

It generally does not reveal:
- hidden sides and occluded geometry;
- exact physical scale without a known reference;
- true depth from every pixel;
- material properties independent of lighting;
- exact camera parameters in all situations;
- whether a visible feature is geometry, paint, shadow, or reflection.

VRE must not silently convert missing information into false certainty.

## 3. Input analysis

The current [registration prototype](registration.md) pairs a PNG with a VCL study using explicit 2D and 3D correspondences. Reuse its estimated camera for image comparison. Reconstructing geometry from prepared depth observations is a [separate operation](quickstart.md#reconstruct-from-measured-or-estimated-depth).

Every reference should be registered as a project resource with:
- source URI or stored asset reference;
- image/video dimensions and format;
- capture metadata where available;
- known camera or lens information where available;
- user annotations and known measurements;
- source grouping (same object, same scene, related design reference);
- licensing/provenance notes when provided.

Initial analysis tasks:
1. image normalization and quality checks;
2. object and region segmentation;
3. object/component labeling;
4. material and appearance hypotheses;
5. camera and perspective analysis;
6. depth estimation;
7. reference grouping and overlap analysis.

Keep original images immutable. Derived masks, crops, depth maps, camera hypotheses, and previews must be separate versioned artifacts.

## 4. Single-image reconstruction

Single-image mode is an inference problem, not a complete geometric measurement.

Proposed flow:
1. segment the target object and important subregions;
2. estimate monocular depth;
3. estimate camera model and likely perspective;
4. identify symmetry, repeated structure, and object category where possible;
5. infer a coarse volume;
6. separate directly observed surfaces from hidden or ambiguous regions;
7. generate one or more editable hypotheses;
8. expose uncertainty and ask for another view when necessary.

A monocular depth model may provide relative depth. Metric-depth variants or external scale references are needed when physical dimensions matter. Even metric depth at visible pixels does not automatically reconstruct hidden surfaces or exact object boundaries.

The native path accepts agent annotations and geometric image analysis. An [optional local Depth Anything V2 Small adapter](depth.md) produces relative maps from construction views. The Rust `compare_depth` tool compares ordering with the visible mesh and reports discrepancies by part. The native benchmark remains independent of this experiment. Segmentation workers remain future work.

### One-image output policy

The system should create:
- visible-surface observations;
- a provisional coarse geometry;
- inferred back/hidden regions with confidence and provenance;
- unresolved questions;
- a list of the most useful additional reference views.

If a complete object is required, the agent may request or artistically design the missing regions. That transition must be explicit.

## 5. Multi-view reconstruction

The [Mechanical Cube study](native-multiview.md) is the first planned native multi-view test. Start with agent-confirmed view labels, masks and landmarks. Fit compatible projections, intersect silhouette cones or parallel prisms and preserve a support map. Fit named controls across views, keeping the held-out observations separate. A view sheet may contain inconsistent drawings of the same part. Surface these conflicts before fusing anything.

The following broader capture pipeline also covers photographs, video and prepared observations.

Candidate steps:
1. group images by object and capture sequence;
2. match visual features or use learned multi-view correspondences;
3. estimate camera intrinsics/extrinsics where possible;
4. establish a common coordinate frame;
5. estimate depth/point maps per view;
6. align and fuse observations;
7. detect inconsistent regions and occlusion conflicts;
8. produce a point cloud or surface hypothesis;
9. convert relevant geometry to editable components;
10. preserve view-to-surface evidence links.

Optional research backends after the native baseline include
- **VGGT** for feed-forward multi-view camera, point-map, depth, and track inference;
- **COLMAP** for traditional Structure-from-Motion and Multi-View Stereo workflows;
- depth and segmentation models as complementary sources of evidence.

A backend may fail on reflective, transparent, textureless, repetitive, deforming, or poorly overlapping views. Failures must be surfaced as diagnostics.

## 6. Video input

Video can provide many viewpoints, but consecutive frames are highly correlated and may contain motion blur, camera shake, exposure changes, rolling shutter, and moving objects.

The pipeline should:
- sample frames based on view novelty and image quality;
- avoid treating every frame as an independent useful observation;
- track the same object/part across views;
- separate camera motion from object motion when possible;
- flag dynamic scenes that violate static-scene assumptions;
- select representative frames for reconstruction;
- retain timestamps and frame provenance.

For a rotating object on a turntable, the expected capture model differs from a moving camera around a static object. Treat these as explicit capture patterns when known.

## 7. Depth, scale, and camera model

Store depth with its semantics:
- relative depth;
- metric depth with stated unit and reference;
- sparse depth;
- fused depth;
- estimated or user-provided depth.

Never store a dimensionless relative depth map as if it were meters.

Camera data should include:
- projection type;
- intrinsics or field of view;
- extrinsic transform;
- image dimensions;
- estimated/known status;
- calibration source and confidence.

Scale may come from:
- user-supplied physical dimensions;
- known calibration targets;
- reliable metadata;
- a recognized object with a declared uncertainty;
- a user-approved arbitrary scene scale.

When no scale is known, preserve relative scale and state that limitation.

## 8. Semantic scene reconstruction

A scene should be represented as a graph of objects and their relationships, not a single fused point cloud.

Candidate information:
- object identity and category hypotheses;
- semantic components;
- transforms and bounding volumes;
- attachment and support relationships;
- containment, adjacency, alignment, and relative orientation;
- material regions;
- cameras and lighting estimates;
- source observations and confidence.

Example: a reference of a stone archway should become a structure with left pier, right pier, arch ring, voussoirs, keystone, decorative relief, surrounding wall, ground, and visible openings where supported by evidence.

Not every scene requires the same decomposition. Semantic parts should be created when useful for editing, not just to maximize node count.

## 9. Evidence and uncertainty model

Every reconstructed property should be traceable to evidence.

Suggested provenance classes:
- **Observed:** directly visible in source data.
- **Geometrically inferred:** supported by multi-view geometry or depth fusion.
- **Semantically inferred:** predicted based on object/category knowledge.
- **Completed:** generated to fill unseen or missing regions.
- **Designed:** intentionally authored by an agent or human.
- **Imported:** taken from an external asset.

Confidence should be attached to a specific claim, region, or transform, not assigned as one global quality number.

A useful uncertainty record may include:
- target node or geometry region;
- property (depth, boundary, camera, material, component identity, etc.);
- evidence sources;
- confidence or uncertainty interval, when meaningful;
- assumptions;
- competing hypotheses;
- recommended next action.

Avoid fabricated numerical precision. If a model does not provide calibrated confidence, store a qualitative confidence label and its source.

## 10. Active view acquisition

When uncertainty materially limits the result, VRE should be able to recommend the most informative next image.

Example requests:
- capture the rear face;
- move the camera 30–45 degrees to the left;
- photograph the top surface;
- include a ruler or known-size reference;
- capture a close-up of the joint between two components;
- use diffuse lighting to reduce glare.

The system should rank suggested views by expected information gain, current uncertainty, and practical capture effort. This is a later capability, but the evidence model should be designed to support it from the start.

## 11. From reconstruction to editable geometry

A reconstruction output can pass through several forms:

1. source images and annotations;
2. segmentation masks and depth maps;
3. camera poses and point maps;
4. point cloud or volumetric fusion;
5. surface hypothesis;
6. semantic component graph;
7. editable geometry representations;
8. art-directed final asset.

Do not force all information into a final mesh too early. Keep the evidence and intermediate reconstructions available so later refinement can revisit uncertain areas.

The output of this engine should be a normal VRE project/scene with geometry, semantic structure, references, provenance, and diagnostics. That is what allows the Authoring Engine to improve it.

### Inverse design

A user may supply a desired silhouette, a shadow or a composition alongside the observed geometry. Keep this design goal separate from evidence. Record the target cameras, known scale, permitted parameters, tolerances and protected properties. Search within those limits, render each candidate and compare its residual error across views. Keep several solutions when the target is ambiguous. Report incompatible constraints instead of altering protected parts.

Start with a bounded search over editable parameters. Test differentiable rendering against that baseline on identical targets and budgets. Check a held-out view to catch solutions that work from only one angle. The [sanctuary experiment](quality-and-evaluation.md#benchmark-projects) illustrates a lighting-dependent goal.

### World logic and historical interpretation

For each environmental intervention, record the physical cause, spatial extent and evidence status. A stain below a broken gutter may support a runoff hypothesis. A story about when the gutter broke is a design choice unless supported by evidence. Compare predicted exposure, gravity, contact, movement and repair patterns against the scene. Bind wear and vegetation to affected surfaces so that moving a wall allows the agent to revisit dependent decisions. Preserve the original reconstruction.

## 12. Quality checks

Reconstruction diagnostics should include:
- camera/reprojection consistency where measurable;
- point-cloud alignment and outlier rate;
- depth discontinuities and missing regions;
- cross-view consistency;
- surface holes and non-manifold regions after meshing;
- scale status;
- uncertainty coverage;
- source evidence coverage;
- semantic segmentation conflicts;
- regions that are inferred or completed rather than observed.

A good reconstruction is not automatically a good production asset. Geometry quality, art direction, and production readiness require separate authoring and validation passes.

## 13. Evaluation datasets and fixtures

Build a small, version-controlled fixture set with:
- single-view objects with hidden-region ambiguity;
- multi-view objects with overlapping views;
- textureless and reflective objects;
- repeated architectural structures;
- simple indoor/outdoor scenes;
- known scale and camera calibration cases.

Store reference images, camera data, expected relationships, and known limitations. Evaluate not only pixel or point-cloud error but also semantic decomposition, editability, uncertainty calibration, and downstream authoring success.
