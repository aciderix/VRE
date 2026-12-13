# ADR 0016 — Progress, cancellation and background tasks

Accepted for the workshop prototype. Implements step 7 of the [roadmap](../roadmap.md#next-steps) and the [asynchronous tasks](../agent-interface.md#10-asynchronous-tasks) of the agent interface. Precedes the [native multi-view sequence](0015-native-multiview.md).

## Context

A comparison with four trials of the gate takes about 18 seconds in a release build. The MCP server read one request, ran it and only then read the next. A client could not see how far a call had gone, could not stop it, and could not send a `ping` meanwhile. The [MCP specification](https://modelcontextprotocol.io/specification/2025-11-25) defines progress notifications and request cancellation. Its experimental tasks were later removed from the specification, and the Python SDK deprecates them. The client should not rely on them.

## Decision

1. **A control per call.** `vre_core::Control` carries a cancellation flag and an optional progress sink. A long operation calls `step(stage, done, total)` between units of work: before each render of `compare`, between pairs of `explore` variants, before each probed control of `editability`, and every 64 candidate pairs of `assembly`. After a cancellation the next step fails with the new error code `cancelled`. Operations write projects and files only atomically, after their work, so a cancelled operation leaves both as they were.
2. **The shared tool layer carries it.** `vre::tools::Host` holds the control, and the CLI, MCP, Studio and SDK reach the same instrumented operations. Every read-only result records the revision it read.
3. **MCP keeps order and stays responsive.** One worker answers requests in arrival order, so a later call never reads the project before an earlier edit commits. The reader answers `ping` at once and applies `notifications/cancelled` to the named call, whether it is running or still queued. A cancelled call gets no response. A call with a `progressToken` receives `notifications/progress` each time its work advances, with a total when known and the stage as message. At the end of input, the worker answers what is queued.
4. **Background tasks are tools.** In a long-lived host, `start` runs a read-only tool on its own thread and returns a task ID at once. `task` reports the stage and progress. Once the task finishes, it reports the result, the revision it read, the current revision and `stale` when they differ. `wait_ms` lets one call wait up to 30 seconds. `cancel` stops the task at its next step. A host runs at most four tasks and keeps the latest sixteen. Tools that write cannot start as tasks. The one-shot CLI refuses `start` with `precondition`.

## Consequences

- Any MCP client can run long work in the background, poll it and cancel it, with or without protocol-level progress support.
- A stale result is detected rather than silently applied: an edit planned on it still fails with `stale_revision`.
- Recovery is a rerun. Task IDs live as long as the host process and resolve to `not_found` afterwards, with a hint to start again. Nothing persists partial results.
- An operation without steps, such as `summary` or a single `render`, finishes once started. An interrupted CLI process leaves no partial output: the tests stop an export mid-run and find no file, then run it again.
- Results stay bounded as before. The `task` tool returns the tool's own bounded result.

## Not decided here

- A task graph with dependencies and resumable checkpoints, and partial results labelled as such.
- Progress inside a single render, a GLB export or a project write.
- Write operations as tasks, including repair passes that render at fixed cameras.
