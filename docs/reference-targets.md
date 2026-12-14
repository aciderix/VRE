# Visual targets and source inventory

The five external images set the intended level of craftsmanship for VRE. Each shows a different subject. Treat them as independent design briefs. A comparison of camera views needs several views of the **same** subject.

## Five art targets

[Five inferred sheets and 15 individual views](../references/generated/README.md) extend the briefs with a front elevation, a right-facing profile and an overhead view for each subject. Only the original images count as supplied observations. The new views are synthetic construction guides.

The table follows the original presentation order. Each row links to the VRE study, the **original PNG** and the agent's landmark settings. The five PNGs were copied byte for byte from `objectifs.zip` (archive SHA-256 `68707477e4323c02ca8c4253ce9483e0937832985baaa5af591d1657de27ec63`). The filenames in the archive have a different numbering order. Match by subject and file hash.

| Target ID and VRE study | What gives the reference its character | First test for the tools |
|---|---|---|
| 01 · [Celestial Relic](artwork/relic.png) · [Original](../references/relic.png) · [Landmarks](../references/relic.json) | A turquoise compass jewel, open gold scrollwork between crossing orbits, dark enamel, a blue hanging drop. | Resize the stone. Inspect the seat and prongs in profile, retain the openings between the wires and check the reflected light on the facets. |
| 02 · [Ancient Automaton](artwork/automaton.png) · [Original](../references/automaton.png) · [Landmarks](../references/automaton.json) | An alert owl with glass eyes, a curved beak, stepped metal feathers, exposed brass clockwork and gripping feet. | Adjust the head and wing pose. Check the gaze at thumbnail size, then the feather overlaps, shoulder clearance and toe contacts from the side. |
| 03 · [Observatory Gate](artwork/gate.png) · [Original](../references/gate.png) · [Landmarks](../references/gate.json) | A monumental arch around an open passage, a sun dial and suspended crystal, stone joints, fabric and climbing ivy. | Change the arch proportions and fold a banner. Preserve the passage, the suspension and the carved border on its visible support. |
| 04 · [Stone Guardian](artwork/guardian.png) · [Original](../references/guardian.png) · [Landmarks](../references/guardian.json) | A dark feline bust with an expressive turquoise gaze, tall ears, whiskers, a gold halo and a layered Egyptian collar. | Reshape the cheek and brow. Inspect eyelid contact, muzzle continuity and the collar in clay. Keep the fine inlay and expression through the edit. |
| 05 · [Abandoned Sanctuary](artwork/sanctuary.png) · [Original](../references/sanctuary.png) · [Landmarks](../references/sanctuary.json) | A red maple frames a curved tiled pavilion, bell, lanterns and broken stone steps surrounded by flowing water. | Change the tree and water level independently. Inspect branch taper, leaf grouping, the bell opening and the continuity of the pool edges and falls. |

Use the [source documents and cameras](benchmarks.md) to reproduce the current baseline. The [camera registration experiment](registration.md) reports landmark errors for all five. No study has passed an artistic benchmark against the supplied images.

## Multi-view target

The [Mechanical Cube](native-multiview.md) adds several views of one subject. Its [reference workspace](views.md), [views.json](../references/cube/views.json), holds nine views on two sources. Each view has a window and landmarks in source pixels, an orientation and a role: six for construction, two held out, one unused. It is separate from the single-image registration records. The [original sheet](../references/cube/sheet.png) and a [three-quarter view](../references/cube/hero.png) were copied byte for byte from `cube.zip`, archive SHA-256 `f9b32aa9…57322`. The workspace checks their digests on every read.

## What travels with a clone

| Material | Repository coverage |
|---|---|
| Five project studies | [Editable VCL and cameras](../examples/), [authoring scripts](../scripts/author/README.md), five portraits, [gallery](gallery.png) and [oblique views](artwork/profiles.png). |
| Projection test | [Source, edit and comparison](inlay.md) with two renders. |
| Feather brooch | [Source, settings, procedure and four renders](refinement.md), plus a [review record](evidence/plume-review.json). Its target is another render of this brooch. |
| External visual briefs | The [references directory](../references/) contains five originals and five registration records with source labels, rights notes, pixel dimensions, SHA-256 digests, crops and landmarks. It also holds the cube's eight-view sheet, a three-quarter view and their view record. These are project inputs. No separate reuse license was supplied. |
| SVG & 3D Design and the accompanying analysis | Archive identity and a synthesis below. The third-party package and the original discussion are external inputs. VRE runs independently of them. |
| GLB exports and work sessions | Derived locally under the ignored `out/` directory. Keep VCL and native projects when editing. See [delivery](delivery.md) for the limits of the GLB round trip. |

For additional references, retain the original bytes and record the target ID, source, SHA-256, usage rights, dimensions and intended use. Keep the source separate from crops and masks. Record each derivative's transform, camera assumptions and unobserved areas. Link an approved repository copy or a controlled external location. A missing reference leaves that comparison unevaluated.

## What SVG & 3D Design contributes

The supplied `svg-3d-design.zip` identifies itself as **SVG & 3D Design 0.1.2**. Its SHA-256 is `1d61789ce95719a7140cd9c84e82da3241d9500b954b9c9334da588b8c642232`. Inspection found 14 files totaling 61,923 uncompressed bytes. All 13 entries in the enclosed integrity manifest matched. This checks internal consistency. It cannot authenticate the publisher. The archive contained no explicit redistribution license.

The package describes a design and review process. Its Python utilities inspect SVG size and image transparency. It contains no 3D engine, inference model or MCP server. The five-criterion rubric concerns SVG fidelity. **Its application to 3D, the contact constraints and the implementation in Rust are VRE design choices.**

| Review principle | Available in VRE | Open work |
|---|---|---|
| Start with mass, overlap and a defining feature | [Named parts, profiles and patches](geometry.md), [vector relief and tapered wire](vector.md), [multiview inspection](quickstart.md#see-correct-and-compare) | Extract landmarks and part relations from images, then preserve them during broad shape edits. |
| Compare at matched scale and inspect another angle | [Fixed-camera PNG comparison](refinement.md#compare-a-png), silhouettes, depth, normals, visibility and alternate views | Validate the [single-image lens estimates and spans](perspective.md) with independent views of the same subject. |
| Prioritize a specific failure | [Review of individual features](refinement.md#assess-the-artwork) under two cameras and [surface distance](refinement.md#measure-a-contact) for selected pairs | Establish the visual cause under alternate lighting and inspect unknown joints, containment and hidden surfaces. |
| Retain the last accepted version | [Preview, apply and undo](quickstart.md#first-session), protected regions, [review checkpoints](registration.md#save-and-reopen-a-review) and reviewer-supplied prior grades | Link grades across checkpoints and recheck a trial across all approved views. |
| Prove the source and delivery remain usable | [Editable examples](benchmarks.md), [static GLB round trip](delivery.md) and [full-resolution tests](../tests/artwork.rs) | Repeat independent import and material checks on a wider range of assets. |

The [brooch experiment](refinement.md) illustrates the distinction between evidence and judgment. A trial matched every target pixel and crossed the bezel. The selected alternative preserved the protected region and improved the measured image discrepancy. The reviewer still recorded unresolved construction and volume problems. The [next steps](roadmap.md#next-steps) address these gaps. [ADR 0007](decisions/0007-reference-to-asset-loop.md) adopts the remaining principles of the package as a reference-to-asset loop: reference authority and readiness, located critiques, repair passes of at most two changes, an editability budget, measured requirements and an honest delivery report.
