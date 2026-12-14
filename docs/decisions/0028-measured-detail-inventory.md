# ADR 0028 — Build details from a measured inventory

Accepted for the workshop prototype. Opens step 13 of the [roadmap](../roadmap.md#next-steps). It builds on the view workspace ([ADR 0017](0017-reference-workspace.md)), masks ([ADR 0018](0018-view-masks-and-outlines.md)) and the comparison tools ([ADR 0024](0024-compare-with-reference-views.md), [ADR 0027](0027-paired-image-features.md)).

## Context

The [relic test](../../references/generated/README.md#test-on-the-relic) showed the limit of the current loop.

- The hand-built relic matches its original's outline at an IoU of 0.876. A probe that rectified the original's dial from one fitted ellipse found errors that no global measure had reported:
  - the original has 16 sunburst spikes, while the model has 32, in two crowns of 16;
  - the original sets its stone in a wide engraved band, while the model uses a thin bezel with four claws;
  - the model's stone is about a quarter too large.
- The tools measure overall resemblance: outline overlap, edge recall, part shifts. They correct parts that already exist. They never enumerate what the image contains, so the agent supplies the details by eye.
- An agent's vision works on reduced images, about a thousand pixels across. A three-pixel engraving is invisible to it, but code sees it at full resolution.
- Generated views disagree with each other about hidden proportions. A local depth model ranks relief weakly on these images ([ADR 0026](0026-relative-depth.md)).

## Decision

1. **Measure, never estimate.** An agent builds a detail only from a measured record. Each record states its value, unit, method, source view, uncertainty and status: observed, or inferred and from what. Each built detail is checked against its record. The agent may point at an example and name it. Code measures positions, sizes, counts, spacing and heights.
2. **The original decides.** Records come first from the original images. Generated views are witnesses: the same measurements on them are scored against the original wherever it shows the detail. Their content stays a labelled hypothesis wherever the original shows nothing.
3. **Code before models.** Deterministic geometry comes first:
   - rectifying planar faces;
   - unwrapping them around a centre or along a band;
   - rotational orders and repeated spots;
   - heights from parallax;
   - outline profiles;
   - engraving traces.

   Light models are optional adapters behind the same records, used where code fails: segmentation from a point, surface normals, learned edges, and colour separated from shading. They run locally on a CPU, through ONNX Runtime, with pinned weights and a checked licence. They never measure alone. Image upscaling and text descriptions from vision-language models never produce measurements.
4. **Five steps, each with a tested tool:**
   1. measure a visible face;
   2. compare record by record with the render under the same camera;
   3. trace relief and engravings;
   4. segment parts and complete hidden repeats by symmetry, labelled as such;
   5. score generated views as witnesses for hidden faces.
5. **First tool: `measure_face`.** It is a read-only workspace tool for faces bounded by circles: dials, bezels, rosettes, wheels.
   - The agent points at a coloured ring of the face. The tool fits that colour region's boundary ellipses by RANSAC, with angular coverage.
   - It rectifies the face by stretching the ellipse's minor axis. Under a parallel camera this recovers the face plane up to its sign.
   - In the rectified face it reports:
     - the radii of rings from the radial edge profile;
     - the rotational order of each annulus from its angular power spectrum;
     - for each centre the agent names, a refined centre that maximises that order;
     - the offset of that centre from the face's centre, which gives a height by parallax;
     - spots of one colour grouped into rings, with their expected but unseen positions.
   - Construction views only: a holdout view is refused.
6. **Catalog budget.** The catalog with workspace tools may grow from 80 to 84 KiB. The default MCP catalog keeps its 72 KiB.

## Consequences

- Detail errors become numbers an agent can act on: a count, a radius as a fraction of the face, an angle, a height. Repeated elements are counted from every instance that can be seen, and a hidden instance is reported where the spacing predicts it.
- The first tool covers only circular planar faces seen under a near-parallel projection. It needs one hint from the agent: a point on a coloured ring. Relief heights carry the plane's twofold sign ambiguity: elements on the same side of a face share a sign.
- Records are returned, not stored. Storing them, with stable identities for the comparison in step 2, needs a workspace format change and its migration.
