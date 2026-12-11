# ADR 0001: Rust-first core with replaceable inference workers

- **Status:** Accepted as the initial project direction
- **Date:** 2026-12-11
- **Scope:** Language ownership, domain architecture, and model integration boundary

## Context

VRE is intended to be a serious 3D creation environment whose core must be reliable, performant, scriptable, and usable without a desktop UI.

The project also needs to integrate modern vision and reconstruction models. Those models may be released with Python-first code, specialized CUDA dependencies, model-specific runtimes, or rapidly changing research interfaces.

Requiring every model to be reimplemented in Rust would delay useful reconstruction capabilities and couple VRE to research implementation details. Conversely, making a Python application the owner of the scene and geometry model would conflict with the project's Rust-first direction and weaken the core contract.

## Decision

1. **Rust owns the product core.** Project storage, scene graph, semantic data model, geometry orchestration, typed operations, history, validation, CLI, MCP server, SDK, and desktop host are implemented in Rust.
2. **Inference is capability-based.** The application requests capabilities such as segmentation, monocular depth, multi-view geometry, or camera estimation rather than calling a hard-coded model directly.
3. **Model integrations are replaceable adapters.** A capability may be implemented by an in-process runtime, an ONNX-compatible backend, a native library, or an external worker process.
4. **External workers use versioned contracts.** Worker inputs and outputs are typed, validated, and independent from the internal implementation details of a particular model.
5. **Python is permitted at the boundary.** A Python worker is acceptable when it is the most practical way to run a research model. Python must not become a required dependency for core project operations or the canonical scene model.
6. **Model outputs are evidence, not canonical truth.** All outputs must be converted into VRE-owned scene, geometry, provenance, and uncertainty structures before becoming part of the project.

## Consequences

### Positive
- Rust remains the owner of the product and its long-term data model.
- VRE can use existing research implementations without waiting for full reimplementation.
- Models can be replaced as quality, performance, licensing, or hardware support changes.
- The same scene and operation model works in desktop, CLI, and agent workflows.
- Model-specific failures are isolated from core project integrity.

### Costs and trade-offs
- The project must design and maintain worker protocols.
- Cross-process data transfer for large images, point maps, and geometry requires careful handling.
- Packaging and device/runtime discovery become additional engineering concerns.
- Model licensing and weight distribution must be reviewed independently.
- Some operations may initially have platform-specific capabilities or performance.

## Constraints

- Never let a model worker write arbitrary project files directly.
- Validate all returned schemas, dimensions, coordinates, and resource references.
- Use explicit units, coordinate conventions, model versions, and preprocessing metadata.
- Make worker tasks cancellable when possible.
- Keep source images and original geometry immutable unless the user explicitly requests replacement.
- Do not claim a capability is portable until it has been tested on the declared platforms.

## Revisit when

Revisit this ADR if:
- a high-quality native Rust inference backend becomes practical for a core capability;
- worker overhead materially harms interactive performance;
- deployment constraints require an integrated runtime;
- the project adopts a model format or execution standard that changes the adapter boundary.

This decision does not select a specific renderer, mesh library, GUI framework, or model runtime. Those require separate measured decisions.