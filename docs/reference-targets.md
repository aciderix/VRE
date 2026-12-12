# Visual targets and source inventory

The five external images set the intended level of craftsmanship for VRE. Each shows a different subject. Treat them as independent design briefs. A comparison of camera views needs several views of the **same** subject.

## Five art targets

The table follows the original presentation order. The links open **VRE renders**. The descriptions preserve the direction of the external images. Their original files are absent from this checkout, so no pixel comparison or benchmark pass against them is recorded.

| Target ID and VRE study | What gives the reference its character | First test for the tools |
|---|---|---|
| 01 · [Celestial Relic](artwork/relic.png) | A turquoise compass jewel, open gold scrollwork between crossing orbits, dark enamel, a blue hanging drop. | Resize the stone. Inspect the seat and prongs in profile, retain the openings between the wires and check the reflected light on the facets. |
| 02 · [Ancient Automaton](artwork/automaton.png) | An alert owl with glass eyes, a curved beak, stepped metal feathers, exposed brass clockwork and gripping feet. | Adjust the head and wing pose. Check the gaze at thumbnail size, then the feather overlaps, shoulder clearance and toe contacts from the side. |
| 03 · [Observatory Gate](artwork/gate.png) | A monumental arch around an open passage, a sun dial and suspended crystal, stone joints, fabric and climbing ivy. | Change the arch proportions and fold a banner. Preserve the passage, the suspension and the carved border on its visible support. |
| 04 · [Stone Guardian](artwork/guardian.png) | A dark feline bust with an expressive turquoise gaze, tall ears, whiskers, a gold halo and a layered Egyptian collar. | Reshape the cheek and brow. Inspect eyelid contact, muzzle continuity and the collar in clay. Keep the fine inlay and expression through the edit. |
| 05 · [Abandoned Sanctuary](artwork/sanctuary.png) | A red maple frames a curved tiled pavilion, bell, lanterns and broken stone steps surrounded by flowing water. | Change the tree and water level independently. Inspect branch taper, leaf grouping, the bell opening and the continuity of the pool edges and falls. |

Use the [source documents and cameras](benchmarks.md) to reproduce the current baseline. A reviewer can evaluate a study against its written brief now. To claim fidelity to a specific external image, identify that image and the conditions of comparison.

## What travels with a clone

| Material | Repository coverage |
|---|---|
| Five project studies | [Editable VCL and cameras](../examples/), [authoring scripts](../scripts/author/README.md), five portraits, [gallery](gallery.png) and [oblique views](artwork/profiles.png). |
| Projection test | [Source, edit and comparison](inlay.md) with two renders. |
| Feather brooch | [Source, settings, procedure and four renders](refinement.md), plus a [review record](evidence/plume-review.json). Its target is another render of this brooch. |
| External visual briefs | Five descriptions above. Original bytes, source hashes and redistribution terms remain unavailable here. Never register the study renders as those originals. |
| SVG & 3D Design and the accompanying analysis | Archive identity and a synthesis below. The third-party package and the original discussion are external inputs. VRE runs independently of them. |
| GLB exports and work sessions | Derived locally under the ignored `out/` directory. Keep VCL and native projects when editing. See [delivery](delivery.md) for the limits of the GLB round trip. |

When an original becomes available, retain its bytes and record the target ID, source, SHA-256, usage rights, dimensions and intended use. Keep the source separate from crops and masks. Record each derivative's transform, camera assumptions and unobserved areas. Link an approved repository copy or a controlled external location. A missing reference leaves that comparison unevaluated.

## What SVG & 3D Design contributes

The supplied `svg-3d-design.zip` identifies itself as **SVG & 3D Design 0.1.2**. Its SHA-256 is `1d61789ce95719a7140cd9c84e82da3241d9500b954b9c9334da588b8c642232`. Inspection found 14 files totaling 61,923 uncompressed bytes. All 13 entries in the enclosed integrity manifest matched. This checks internal consistency. It cannot authenticate the publisher. The archive contained no explicit redistribution license.

The package describes a design and review process. Its Python utilities inspect SVG size and image transparency. It contains no 3D engine, inference model or MCP server. The five-criterion rubric concerns SVG fidelity. **Its application to 3D, the contact constraints and the implementation in Rust are VRE design choices.**

| Review principle | Available in VRE | Open work |
|---|---|---|
| Start with mass, overlap and a defining feature | [Named parts, profiles and patches](geometry.md), [vector relief and tapered wire](vector.md), [multiview inspection](quickstart.md#see-correct-and-compare) | Extract landmarks and part relations from images, then preserve them during broad shape edits. |
| Compare at matched scale and inspect another angle | [Fixed-camera PNG comparison](refinement.md#compare-a-png), silhouettes, depth, normals, visibility and alternate views | Estimate framing, report ambiguous matches and test the same correction against another reference view. |
| Prioritize a specific failure | [Review of individual features](refinement.md#assess-the-artwork) under two cameras and [surface distance](refinement.md#measure-a-contact) for selected pairs | Establish the visual cause under alternate lighting and inspect unknown joints, containment and hidden surfaces. |
| Retain the last accepted version | [Preview, apply and undo](quickstart.md#first-session), protected image regions, comparison with a prior grade supplied by the reviewer | Associate the approved renders, settings, grades, rejected edits and explanations with a durable revision. |
| Prove the source and delivery remain usable | [Editable examples](benchmarks.md), [static GLB round trip](delivery.md) and [full-resolution tests](../tests/artwork.rs) | Repeat independent import and material checks on a wider range of assets. |

The [brooch experiment](refinement.md) illustrates the distinction between evidence and judgment. A trial matched every target pixel and crossed the bezel. The selected alternative preserved the protected region and improved the measured image discrepancy. The reviewer still recorded unresolved construction and volume problems. The [next experiments](roadmap.md#next-experiments) address these gaps.
