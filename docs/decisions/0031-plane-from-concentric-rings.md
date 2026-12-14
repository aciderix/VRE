# 0031 · Find a round face's plane from its concentric rings

Accepted for roadmap step 13. Follows [ADR 0030](0030-check-face-stability.md), which showed that the colour fit's plane depends on its threshold.

## Context

`measure_face` fits the boundary of one colour region. On the relic original, changing that threshold by one unit moved the tilt between 21.8° and 38°. Every measurement in units of R0, every height from parallax and every predicted gap inherits that error. A rendered calibration dial reproduces the failure: the colour fit is off by up to 3.2° and 24 px. That dial has textured enamel crossed by ticks and a decoy ring of a close shade.

## Decision

- Add `"plane": "rings"` to `measure_face` and `check_face`, and keep `colour` as the default.
- The ring plane uses luminance edges, not the colour region. Under the right plane, a face's circles fall at single radii. The method:
  - bins edges whose normals point along the radius by rectified radius, per polarity;
  - scores a plane by the mean number of edges sharing an edge's bin;
  - searches every tilt up to 65° and every direction;
  - computes the centre for each candidate where the edge normals cross, then refines locally.
- The radial band scales with the face's outline, between 0.45 and 0.97 of it. It leaves out raised central parts, which have their own centres, and the outline, where a tilted case shows its side.
- R0 is the outer edge of the band the seed lies on, measured in the final plane.
- Test it on a dial rendered by VRE with known pose, radius and occlusion, independent of the detector. The release tests check tilt within 1°, centre within 4 px and R0 within 4 px, and a tilt span of at most 0.5° across colour tolerances 12–20.

## Consequences

- On the rendered dial, eight parallel views fall within 0.4° and 2.8 px. Colour tolerances 12–20 move the tilt by 0.1°, against 10.3° for the colour fit.
- Perspective is not modelled. One of four views with a 35° field of view is 3.1° off.
- The search takes about 5 s for 640 × 640 px and about 50 s for a five-trial `check_face` on the relic.
- On the relic the tilt range narrows from 16.2° to 5.9° and every trial finds 16 rays. The plane still fails the stability screen: the generated image's rings do not imply a single tilt. That plane stays unresolved until another view or independent rim evidence constrains it.
