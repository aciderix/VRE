# Product vision

## The ambition

VRE exists to make high-quality 3D creation a native capability of AI agents.

Today, an agent is commonly placed outside a traditional 3D application and asked to operate it through scripts, generated code, remote UI controls, or a handful of specialized generation endpoints. These approaches can be useful, but they inherit the assumptions and limitations of tools designed around human interaction.

VRE starts from the opposite direction. Its internal model, operations, inspection methods, feedback, and automation interfaces should be designed for agents first, while remaining understandable and controllable by human artists.

The ambition is not a text prompt that returns a finished mesh. It is an **AI-operated 3D workshop** in which an agent can think in terms of design intent, scene structure, components, shape language, sculpting, materials, and quality — then carry out and inspect that work through reliable operations.

## The problem to solve

A visually convincing 3D asset is not just a set of vertices and a texture. It is the result of multiple connected decisions:

- What is the object, and what is its design intention?
- What are its primary masses, proportions, silhouette, and negative spaces?
- How is it assembled? Which parts are separate, layered, attached, or inset?
- Which details are structural, which are sculptural, and which belong in a texture?
- What materials are present, and how do they behave under light?
- What should be visible from the intended camera distances?
- Is the topology usable? Are normals, UVs, and exports valid?
- How do we know whether the result is good, and what should be improved next?

A generator that returns one opaque mesh cannot give an agent reliable control over all these dimensions. A low-level scripting interface can technically expose many operations, but forces the agent to rediscover workflows and manage too much implementation detail.

VRE should provide the missing conceptual layer between artistic intent and geometry.

## What success looks like

An agent should be able to receive a brief such as:

> Create a richly detailed ancient fantasy observatory gate. It should feel monumental, ceremonial, and old, with layered stone construction, restrained metallic ornament, readable silhouettes, deep relief carving, and convincing material variation. Use the supplied references for visual direction, but do not copy them literally.

The agent should be able to:

1. inspect references and extract a visual brief;
2. define the object or scene hierarchy and principal components;
3. establish scale, proportions, silhouette, and composition;
4. create the primary geometry;
5. design secondary forms and construction details;
6. author tertiary details such as reliefs, engravings, seams, chipped edges, and ornament;
7. assign materials based on physical and artistic intent;
8. inspect the result from multiple cameras and lighting setups;
9. identify weak areas and perform targeted refinements;
10. validate and export the asset.

The result should not depend on the agent manually manipulating hundreds of vertices or writing thousands of lines of mesh-generation code. VRE should make the right operations discoverable and compose them into a coherent process.

## Twelve capabilities to develop

These are product goals. The [roadmap](roadmap.md) sets the test for each stage and the [quickstart](quickstart.md) lists the available prototype commands.

| Capability | What an agent should be able to do |
|---|---|
| Declarative VRE Creative Language (VCL) | Express how an assembly depends on named parameters, then revise one of them. |
| Agent-created tools | Turn a successful sequence into a tested, bounded tool another agent can inspect. |
| Spatial perception | Identify the part behind a pixel, check clearance and explain what hides a detail. |
| Sketch-to-Geometry | Turn a drawn contour into an editable feature on the intended surface. |
| Multiresolution sculpting | Change the mass of a statue while preserving a protected engraving. |
| Art direction | Keep a visual hierarchy, a motif vocabulary and deliberate exclusions across an asset or a whole world. |
| Autonomous critique | Find a specific weakness, propose a correction and show whether the result improved. |
| Parallel exploration | Compare several genuinely different constructions under the same brief. |
| Creative memory | Recall why this project rejected a design and let its owner correct that memory. |
| Visual causality | Test whether a lost relief comes from its depth, material response or lighting. |
| Inverse design | Work backward from a desired silhouette or shadow to editable geometry. |
| Knowledge base | Retrieve attributed guidance on construction, anatomy or materials and judge its relevance to the brief. |

The [five benchmark projects](quality-and-evaluation.md#benchmark-projects) progress from a single relic to a whole sanctuary. They test whether these capabilities lead to more distinctive work that can still be edited and delivered.

The [five visual targets](reference-targets.md#five-art-targets) set an artistic standard for the tools. An agent should be able to explain why an owl's gaze, a feline's expression or a stone setting looks wrong, change the relevant geometry and show what happened at a second angle. Test each improvement on another design to establish that the capability transfers. Keep the approved source, renders and observations together so a later agent can resume the work.

## Two complementary creative modes and their combination

### Reconstruction-led creation

The [mechanical cube](native-multiview.md) defines a new autonomy test. One agent should be able to interpret multiple views, make design decisions and correct the resulting model with VRE alone. Rust performs the repeatable measurements and geometric search. Additional vision models remain optional.

The user supplies one or more photographs, concept images, screenshots, or a video. VRE analyzes what is visible, infers the 3D structure, and produces an editable scene or asset.

Reconstruction-led creation should preserve evidence and uncertainty. The system should not silently invent hidden geometry and label it as reconstructed truth.

### Intent-led creation

The user supplies a written or visual brief without requiring a faithful reconstruction. The agent designs a new object or scene and uses VRE to build it.

Intent-led creation should support visual exploration: alternatives, silhouettes, proportions, motifs, construction styles, and materials. The agent should be able to compare several designs before committing to one direction.

### Hybrid creation

An agent starts from a real reference or reconstructed base and intentionally redesigns it. It may preserve the overall silhouette while changing materials, adding ornament, correcting construction, or stylizing parts.

VRE must distinguish fidelity constraints from artistic freedom so an agent knows which properties may change.

## The creative quality model

Quality must be evaluated at several levels. VRE should provide tools and diagnostics for each level rather than relying on one opaque “quality score.”

### 1. Design quality
- Is the concept legible?
- Is there a consistent visual language?
- Do the parts belong to the same design?
- Is the detail hierarchy intentional rather than uniformly noisy?

### 2. Form quality
- Is the silhouette distinctive and readable?
- Are primary and secondary proportions balanced?
- Are important volumes convincing?
- Are negative spaces and transitions designed?

### 3. Construction quality
- Do parts have believable thickness and attachment?
- Are joins, recesses, layered elements, and supports coherent?
- Do repeated elements align and relate consistently?

### 4. Detail quality
- Are details purposeful and scale-appropriate?
- Does surface relief read in silhouette and under changing light?
- Are ornamental motifs coherent, aligned, and properly integrated?
- Do close-up views withstand inspection?

### 5. Surface quality
- Are materials distinguishable?
- Do roughness, metallic response, normal detail, color, and wear make sense together?
- Does the material support the design rather than obscure it?

### 6. Production quality
- Is geometry valid and sufficiently clean for the intended use?
- Are normals consistent?
- Are UVs and texture resolution appropriate?
- Are LODs, collisions, and export data correct when required?

A beautiful image can hide a poor asset. A technically valid mesh can still be aesthetically weak. VRE must report these dimensions separately.

## The AI-native experience

The agent should work with a compact but expressive set of concepts:

- **Project:** the editable workspace and its history.
- **Scene:** a hierarchy of assets, components, references, cameras, lights, and relationships.
- **Asset:** a designed object or group with purpose, identity, and production intent.
- **Part:** a semantic component such as a blade, guard, arch, keystone, shell, handle, hinge, or ornament.
- **Design brief:** intent, style, constraints, references, and evaluation criteria.
- **Operation:** a typed, reversible or explicitly destructive change.
- **Inspection:** a structured view of geometry, design, materials, uncertainty, or quality.
- **Revision:** a named state or meaningful change set.
- **Evidence:** the source that supports a reconstructed or inferred property.

An agent should not need to understand GPU buffers, vertex offsets, UI coordinates, or undocumented internal state to create a carved column. It should be able to request a semantic operation such as applying a controlled relief motif to a selected stone capital, inspect the preview, and refine its scale or depth.

Low-level geometry access remains available for advanced agents and specialized algorithms, but it should not be the only interface.

## Who VRE is for

- AI agents that create 3D content autonomously or collaboratively.
- Technical artists who want repeatable, inspectable AI-assisted workflows.
- 3D artists who want to use an agent for reference analysis, variants, repetitive construction, or refinement.
- Developers building tools and workflows on top of a stable Rust API.
- Research and production teams that need image-to-scene reconstruction with editable outputs.

## What VRE is not

- Not merely a text-to-3D endpoint.
- Not a wrapper around a human-oriented editor.
- Not a collection of unrelated procedural primitive generators.
- Not a texture generator that disguises weak geometry.
- Not a claim that one image contains enough information to recover every hidden surface.
- Not a replacement for every existing DCC tool on the first release.
- Not a project to train a new foundation model before a useful creation environment exists.

VRE should interoperate with established tools and formats. Its differentiation is the agent-native creative workflow, not isolation from the wider 3D ecosystem.

## Product rule

Every major subsystem should answer one question:

**Does this make it easier for an agent to create, understand, inspect, or improve a genuinely good 3D result?**

If a feature only adds complexity without improving that loop, it should not be prioritized.
