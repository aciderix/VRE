# ADR 0003 – Turntable timing and reusable relative depth

Accepted for VRE 0.2.

## Decision

Keep the user-provided angular extent and orthographic axis as explicit priors. Estimate a candidate yaw curve from patch displacement rather than uniform frame spacing. Never overwrite an existing recipe. Reuse the same calibration response as CLI input with a source hash check. Timing is ambiguous for repeating geometry, pauses and moving components. The caller can still choose measured angles.

Keep relative depth inference in a local adapter and make its output an immutable, independently reusable bundle. A CPU-compatible ONNX conversion of Depth Anything V2 Small fits this machine. Pin the model by hash. Rust owns image selection, validation, alignment, fusion and export. Python is isolated to ONNX Runtime and input preparation. The worker is launched from embedded code, never from a path specified by the video or a project. This is a trusted dependency, not an OS sandbox. The CUDA option requires the provider explicitly, and some kernels can still execute on the CPU.

The version 1 worker receives fixed-size RGB files with a crop list and returns little-endian 518×518 float32 relative inverse-depth arrays plus provider metadata. The adapter verifies layout, finite values, magnitude, count and model identity. A failed stage aborts the transaction. A bundle records input RGB hashes, source video, model, runtime, device and output SHA-256 values.

Fit a robust affine approximation from neural proximity to relative distance toward the camera. Preserve high-frequency single-view predictions as separate open surfaces. Move shared surface vertices only with multi-view agreement. Reserve one neural prediction in five as a consistency diagnostic. Those images still participate in the initial visual hull and stereo. They cannot establish true metric accuracy.

## Compatibility and alternatives

Project schema 1 remains readable. A fused revision appends fuse.v1 and adds optional maps and diagnostics. The original source, surface and appearance remain available in the previous directory. No conversion of previous projects is needed. A bare monochrome image without pose, scale and provenance is insufficient for this operation. A larger joint camera and depth model remains an alternative to evaluate on suitable hardware.

ONNX Runtime 1.23.2 is maintained by Microsoft and licensed under MIT. The adapter uses the existing NumPy and Pillow libraries for tensor packing and bicubic resampling, under BSD and HPND-style licenses respectively. The model repository declares Apache-2.0. No new Rust dependency. Validated with Python 3.12 and Linux x86-64 CPU.
