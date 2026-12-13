# Artistic authoring pipeline

## 1. Purpose

The Authoring Engine turns an idea, a rough blockout, or a reconstructed scene into a deliberate 3D asset.

Its purpose is not to produce a plausible-looking object with the fewest operations. It is to give an agent control over the artistic decisions that make an asset feel designed: shape language, proportions, silhouette, construction, layered detail, material identity, and presentation.

The system should support stylized, fantasy, architectural, organic, hard-surface, and hybrid assets. It must not be limited to low-poly primitives or a single procedural style.

## 2. The design brief

Before creating geometry, an agent should be able to define or extract a brief containing:

- subject and intended use;
- style and visual references;
- intended viewing distance and camera;
- silhouette and proportion constraints;
- primary, secondary, and tertiary shape characteristics;
- material families and color palette;
- construction logic;
- detail density and focal areas;
- what must be preserved from references;
- what may be freely redesigned;
- technical delivery requirements.

The brief should remain attached to the asset. It becomes a source of context for later critique and refinement.

### Art direction from a part to a world

Record required shapes, forbidden choices and areas where the agent may explore freely. For the Observatory Gate, a brief might require deep radial cuts above the opening, reserve metal for the focal point and exclude repeating emblems on the piers. Check those constraints in the blockout and again after detail passes.

At scene scale, define common proportions, materials, motifs, environmental conditions and historical events. Allow documented local exceptions. In the Abandoned Sanctuary, a repaired stair can use a newer stone while retaining the original course height. Trace each exception to its location, rationale and revision.

## 3. Design language and shape hierarchy

VRE should expose controls that correspond to artistic intent.

### Primary forms
Large masses, overall proportions, silhouette, center of gravity, and negative spaces.

### Secondary forms
Major components, transitions, supports, plates, ribs, armor shells, structural bands, and layered assemblies.

### Tertiary forms
Bevels, seams, panel lines, trim, engravings, decorative motifs, small structural features, and surface relief.

### Micro detail
Fine surface grain, roughness variation, pores, subtle wear, tiny scratches, and material breakup.

The agent should be able to allocate a detail budget across the asset. Important focal areas may receive more geometric detail; hidden or distant areas should not consume unnecessary complexity.

### Shape vocabulary

Useful artistic controls include:
- angular versus rounded;
- heavy versus delicate;
- organic versus mechanical;
- regular versus irregular;
- symmetric versus intentionally asymmetric;
- smooth versus faceted;
- restrained versus ornate;
- clean versus weathered.

These should influence geometry operations and design evaluation, not simply be converted to random noise parameters.

## 4. Construction and semantic components

Assets should be built as meaningful assemblies.

Examples:
- a fantasy blade: blade, fuller, edge, guard, grip, bindings, pommel, ornamental inlays;
- a stone gateway: foundations, piers, arch ring, voussoirs, keystone, capitals, relief panels, trim;
- a creature bust: skull volume, jaw, horns, ears, facial planes, surface folds, and material regions.

The scene graph should preserve component identity, relationships, and material assignments. The agent should be able to replace a guard, deepen a carving, widen a column, or alter one material without regenerating the entire asset.

## 5. Hybrid geometry

The engine must choose geometry representations by task.

### Mesh and subdivision
Use explicit meshes for controlled surfaces, sharp hard-surface construction, detailed topology, and export. Support mesh operations, bevels, creases, remeshing, decimation, normals, and component separation.

### SDF and volumetric sculpting
Use SDF/volume methods for organic masses, blending forms, boolean-like composition, and sculpting. Preserve resolution and conversion metadata. Remeshing to a production surface should be explicit and inspectable.

### Curves and profile-based geometry
Use curves for cables, trim, borders, seams, decorative paths, architectural moldings, and repeated profiles. Support controlled thickness, taper, twist, spacing, attachment, and profile variation.

### Parametric and procedural construction
Use parameters and feature graphs for repeated construction, symmetry, radial patterns, architectural systems, measured forms, and editable assemblies.

### Precise surface methods
Keep room for NURBS or patch-based surfaces where smooth controlled transitions and precise geometry justify the complexity.

### Representation transitions
Every conversion should record:
- source and destination representations;
- resolution or tessellation settings;
- approximation error where measurable;
- source retention policy;
- generated object IDs;
- warnings and limitations.

A point cloud or Gaussian scene representation may support reconstruction preview, but should not be silently treated as a finished, editable mesh.

### Sketch-to-Geometry

Store the original stroke with its camera, scene revision, intended surface and mask. Cast rays through the drawing and check visibility against that surface. Split the stroke at occlusions, flag ambiguous depth and request another view where needed. Additional views constrain the same 3D feature. Keep the correspondence available for revision.

On the Observatory Gate, preview a projected band as a curve with adjustable relief depth and width. Inspect it from the side for drift or unintended penetration. Keep hidden faces protected and require a new projection if the target has changed since capture.

## 6. Sculpting as an expressive system

Sculpting must support more than generic add/subtract/smooth brushes.

Candidate brush and field operations:
- draw/drag and controlled mass addition;
- subtract and carve;
- smooth and relax;
- pinch, crease, and sharpen;
- inflate, flatten, and plane;
- scrape and trim;
- mask, isolate, and protect regions;
- layer-based sculpting;
- surface-constrained strokes;
- curve-guided deformation;
- symmetry with controlled deviations;
- depth-limited and curvature-aware effects.

Brushes should expose meaningful parameters such as radius, falloff, strength, spacing, orientation, symmetry, and target representation.

Where a sculpt is semantically tied to a component, preserve that identity through remeshing and refinement where possible.

### Multiresolution editing

Use coarse levels for proportions, intermediate levels for anatomy and fine levels for carving. Preserve the correspondence between resolutions, protected regions and source geometry. Before remeshing, preview any loss of correspondence and retain the original. Report regions where a detail transfer failed.

For the Stone Guardian, broaden the shoulders at coarse resolution and verify at close range that protected facial carving survives. Compare silhouette, normals and mask boundaries after conversion to the delivery mesh.

## 7. Designed detail operations

This is a major differentiator for VRE.

The agent should be able to create details as authored structures, not merely ask for “more texture.” Examples include:

- engraved bands following a curved surface;
- raised relief motifs on stone or metal;
- ornamental filigree with controlled thickness;
- repeated runes or panels aligned to a surface;
- carved grooves with adjustable width and depth;
- seams following object boundaries;
- layered armor plates with believable overlap;
- bevel systems with variable width and wear;
- ornamental borders following curves;
- stylized cracks and chipped edges with controlled placement;
- folds and creases guided by form and material;
- bolts, rivets, hinges, clasps, and mechanical joints;
- masonry blocks, joints, arches, and carved architectural trim.

Detail operations must understand the target surface, local orientation, curvature, scale, and boundary constraints. They should support masks and regions of interest so a model can focus detail where it matters.

### Pattern and motif system

Motifs should support:
- parameterized source geometry;
- spacing, scale, rotation, and alignment;
- repetition along curves, surfaces, or selected regions;
- controlled variation;
- symmetry and intentional asymmetry;
- boundary clipping and seam handling;
- depth/height and material assignment;
- conversion to mesh or retention as procedural features.

A motif is not simply a repeated texture stamp. It may become real geometry when its relief, silhouette, or close-up presence requires it.

## 8. Detail levels and rendering distance

A production asset may combine:
- macro geometry for silhouette and primary form;
- meso geometry for relief, seams, and structural surface features;
- micro geometry or normal/displacement textures for fine material detail.

VRE should help the agent decide where each belongs. A carved symbol that changes the silhouette or casts a strong shadow may need geometry; subtle stone grain usually belongs in material detail.

Detail must be evaluated at target camera distances. An asset intended for close inspection needs different topology and texture budgets from a distant background object.

## 9. Materials and surface design

Material authoring should expose physical parameters and artistic controls.

Core PBR properties:
- base color;
- metallic;
- roughness;
- normal;
- ambient occlusion where appropriate;
- height/displacement where supported;
- emissive;
- opacity/transmission where supported by the renderer/export path.

Higher-level controls can describe:
- polished versus oxidized metal;
- worn edges;
- layered paint;
- stone strata;
- wood grain direction;
- leather creasing;
- fabric weave;
- dirt accumulation;
- moisture and surface variation.

Material generators should use structured layers and masks rather than one opaque color/roughness texture. Geometry and material effects must remain distinguishable.

## 10. UVs, retopology, and baking

Production steps should be separate, inspectable operations:
- UV unwrap and seam suggestions;
- texel density analysis;
- island packing;
- normal and tangent validation;
- retopology or mesh reduction;
- high-to-low normal, AO, curvature, and other supported baking;
- texture resolution checks;
- material slot consolidation where appropriate.

Do not automatically destroy the high-resolution sculpt when creating a low-resolution delivery mesh. Keep source and derived assets linked.

## 11. Artistic inspection loop

The authoring engine should make visual critique actionable.

For every important asset, generate:
- front/side/top orthographic views;
- three-quarter views;
- silhouette-only render;
- neutral clay render;
- wireframe/topology view;
- normal and curvature diagnostics;
- material preview;
- close-up crops for focal details;
- a turntable or contact sheet.

A visual critique should refer to concrete regions and properties. For example:
- “The upper silhouette is too uniform.”
- “The guard-to-grip transition has insufficient visual separation.”
- “The relief loses depth under grazing light.”
- “The stone and metal roughness are too similar.”
- “The ornament competes with the main focal shape.”

The agent should then be able to target the relevant part or region and apply a specific refinement.

### Autonomous critique and visual causality

Run separate critiques of composition, construction, material response and delivery. Each finding should cite a camera, region, observed defect, hypothesis and proposed test. Preserve disagreements for the artist. Stop on acceptance, exhaustion of the agreed budget or lack of improvement. Keep the best reviewed revision available.

If a carving disappears, hold the camera fixed. Vary light direction, then restore it and vary roughness, then restore both and vary groove depth. Compare each intervention against the same baseline. Test the most promising explanation in another view and report interactions or unresolved alternatives. A scene dependency alone cannot establish the visual cause.

## 12. Creative exploration

VRE should support branching design alternatives:
- multiple silhouette proposals;
- alternate component proportions;
- different ornament densities;
- material palettes;
- stylization levels;
- controlled random seeds for variation;
- side-by-side previews.

A variant must remain editable and traceable to its parent state. The agent should be able to merge a promising component from one branch into another without replacing the whole asset.

For parallel exploration, give each branch a distinct hypothesis, common parent revision and bounded budget. For the Ancient Automaton, compare a low, broad assembly with a tall, suspended one under identical cameras. Review silhouette and joint clearance before ornament. Save rejection reasons in project memory. Merge a selected part only after checking references, attachment points and conflicts with intervening edits.

## 13. Asset quality contract

Before export, the asset should be reviewed against:
- design brief and visual constraints;
- silhouette and proportions;
- component completeness and relationships;
- detail readability;
- material differentiation;
- topology and normals;
- UV and baking status;
- scale and orientation;
- target platform budget;
- missing or uncertain regions.

A technically valid model can still fail an artistic review. A visually appealing render can still fail production validation. Keep these verdicts separate.

## 14. Reference-driven artistic refinement

For a [multi-view sheet](native-multiview.md), block out the common mass first. Trace a defining profile in one view, constrain its depth in another and protect adjoining surfaces. Test tangent continuity (G1) or curvature continuity (G2) where the intended join is smooth. Preserve deliberate creases. Use a clay pass to check the silhouette and recess depth before introducing emissive trim, brushed metal or patina.

When starting from a reference, the agent should state its intended relationship to the source:
- faithful reconstruction;
- style-preserving enhancement;
- redesign using reference as inspiration;
- partial preservation with explicit changes.

The system should be able to compare the result against reference views while also judging qualities that do not exist in the source, such as hidden-side completion or newly designed components.

The key principle: **VRE should help an agent make art, not only synthesize geometry.**
