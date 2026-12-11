# ADR-0012: Capped profile revolution for rotational geometry

- **Status:** Accepted
- **Date:** 2026-12-11
- **Decision owners:** VRE project

## Context

The first geometry recipes cover cuboids, convex polygon extrusion, and polygon sweeps along a path. They do not provide a direct, deterministic way to create rotationally symmetric forms such as columns, shafts, pedestal bases, turned handles, or vase-like silhouettes. Asking an agent to approximate these forms with unrelated primitives creates unnecessary scene complexity and makes proportions harder to refine.

## Decision

Add a native mesh constructor and agent geometry recipe named `revolved_profile`.

- A profile is an ordered list of meridian stations `[radius, z]`, measured in meters in the component's local XY/Z frame.
- The profile is revolved around local +Z.
- Radii must be finite and strictly positive. Heights must be finite and strictly monotonic in either direction.
- The first and last profile rings receive planar caps.
- Circumferential tessellation is explicit and bounded to 3–256 segments.
- Profile size is bounded to 2–128 stations at the agent boundary (the geometry constructor permits up to 256).
- Creation uses the existing typed `CreateComponent` operation, so preview, apply, stable IDs, revisions, undo, redo, inspection, and export follow the existing path.
- The mesh is validated before it can enter the scene.

## Rationale

A meridian profile is a compact, editable description of rotational geometry. It lets an agent express silhouette changes directly instead of composing many generic primitives. Explicit tessellation keeps output deterministic and gives the caller control over the geometry budget.

## Consequences and limitations

- The first implementation creates a closed capped mesh; it does not support profiles that meet the axis, pointed poles, open surfaces, or variable tessellation.
- Heights must be strictly monotonic, so profiles cannot fold back along the axis.
- The output is a triangle mesh, not a retained parametric feature. Changing the profile currently means replacing the component geometry through a later authoring operation.
- Smooth shading, crease control, lathed surface materials, and non-destructive feature history are future work.
- The operation schema remains version 1 because this is an additive geometry variant with no change to the operation envelope.
