# ADR 0008 — VCL expressions, derived quantities and the dependency graph

Accepted for the workshop prototype. Extends [ADR 0002](0002-vcl-and-inspection.md) and completes the part of [ADR 0006](0006-reliable-foundations-for-agents.md) it left open.

## Context

VCL version 1 accepts a literal, `"$key"` or `{"param": key, "scale": s, "offset": o}` wherever it needs a number. One control can therefore drive a dimension only linearly, and no dimension can combine two controls. Widening a doorway should move both piers and lengthen the lintel: the lintel's length is the opening plus two piers, which version 1 cannot state. The [editability baseline](../editability.md#baseline-of-the-examples) shows the consequence: the examples kept their construction logic in Python generators and exposed three to five controls for hundreds of parts.

ADR 0002 also promised a compiled dependency graph. The compiler resolved references directly to meshes, and an agent could only learn what a control affected by previewing a change.

## Decision

1. **Expressions.** Wherever VCL accepts a number, a string starting with `=` is an expression: numbers, names, `+ - * /`, parentheses, and `min`, `max`, `abs`, `sqrt`, `clamp`, `floor`, `ceil`, `round`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `hypot`, `pow`, `lerp` and `pi()`. Trigonometric functions use degrees, like every rotation in VCL. The language has no assignment, loops, side effects or I/O. An expression holds at most 512 bytes and 256 terms and nests at most 64 levels. A non-finite result fails with `out_of_range`. Names contain letters, digits and underscores; `-` is always subtraction. Infix text was chosen over a JSON syntax tree because it is several times shorter and is how agents and people already write arithmetic.
2. **Derived quantities.** A document may declare `derived` quantities computed from controls and other derived quantities, each with an expression, an optional unit, an inclusive range and a description. They are evaluated in dependency order; a cycle fails with the names involved. A derived quantity cannot be set: `set` fails with `precondition` and names its inputs. A range turns it into a constraint checked at every compilation, so an edit that pushes `height / opening` below 1.3, for example, fails with `out_of_range` targeting the constraint.
3. **Edits.** `derive` inserts or replaces a derived quantity, `undefine` removes a control or derived quantity that nothing reads, and `upgrade` raises a document from version 1 to 2.
4. **Version 2.** Expressions and derived quantities need `"version": 2`. Every version 1 document is a valid version 2 document and keeps its exact serialized form. A version 1 document that uses the new features fails with a hint to add an `upgrade` change, and an older VRE rejects a version 2 document with a version error instead of misreading it.
5. **Dependency graph.** VRE reads which names each node's transform, shape, recipe arguments and modifiers use, follows derived quantities, and propagates to descendants only through transforms: a parent's transform moves its children, its shape does not. `affects` reports, before any preview, the derived quantities and parts a change reaches. A release test checks the graph against compiled geometry on every control of the six examples and finds no changed part it failed to predict.

## Consequences

An agent can express construction relationships in the document and ask what a change will reach without compiling. The [portal example](../../examples/portal.json) derives the lintel span, the pier axes and a proportion constraint, and passes the editability budget.

Recipe bodies still see only their local parameters; a call passes document values through its arguments. Derived quantities carry a unit for documentation only: VRE does not check dimensional consistency. The graph is static: a reference whose effect is null, such as a zero factor, still counts until probing shows otherwise. Compilation remains a full recomputation; the graph does not yet drive incremental rebuilds.

## Not decided here

Loops and repetition with an index variable, symmetry declarations and attachment of parts to surfaces are separate steps toward rebuilding the Observatory Gate in VCL.
