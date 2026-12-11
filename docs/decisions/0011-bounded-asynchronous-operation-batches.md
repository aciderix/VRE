# ADR 0011: Bounded asynchronous MCP operation batches

- Status: Accepted for the first MCP worker integration
- Date: 2026-12-11

## Context

The agent task registry defines lifecycle state, but tools still execute one
semantic operation synchronously. An agent needs to submit a modest sequence of
operations and receive a task ID without holding the MCP request open for the
whole sequence.

The current AgentSession serializes mutations and owns its task registry. The
MCP host wraps the session in a mutex so inspection, edits, saves, and task
updates all observe one coherent in-memory state.

## Decision

Add an MCP operation-batch tool backed by a detached standard-library thread.
The worker uses the same shared AgentSession and applies documents sequentially.
The first slice is deliberately bounded:

- 1–16 operation documents per batch;
- no more than 32 KiB of serialized request input;
- at most two concurrent operation batches;
- all operation documents are decoded and schema-version checked before a
  task is created;
- semantic validation still occurs immediately before each apply;
- task progress and a checkpoint receipt ledger are updated after each success;
- get-task, list-tasks, and cancel-task tools expose the live task state;
- task resources expose compact lists and one full record by task ID.

The session mutex is acquired for one operation at a time, not for the whole
batch. The worker checks that the session revision matches the revision it
expects before each operation. If another writer changes the project between
steps, the batch fails rather than proceeding on a stale plan.

Cancellation is cooperative at operation boundaries. A currently running
operation is allowed to finish before the cancellation request is acknowledged.

## Partial-commit semantics

Each successful operation is a normal AgentSession commit with its own undo
entry and revision. If a later operation fails or cancellation is requested,
earlier successes remain in the in-memory session. The last checkpoint contains
their operation receipts. The task result contains all receipts on full success.
The caller must inspect the task and explicitly save the desired session revision.

## Limits

The worker is process-local and detached. Task snapshots are not yet persisted
automatically; restoring an interrupted task does not automatically restart its
operation batch. The current native project format does not persist session
revisions or operation history, so process-restart recovery requires a future
durable project journal and revision contract.

Batch operations are sequential rather than atomic. Undo remains available as
individual session history entries, but the first batch API does not expose a
transactional all-or-nothing rollback.

## Consequences

- MCP callers can launch a batch and poll task state without keeping the initial
  request open.
- The host bounds concurrent workers, operation count, and payload size.
- Concurrent writes cannot silently invalidate later operations in a batch.
- Partial results are observable and never represented as an atomic batch.
- CLI and SDK worker adapters can be added later on the same task contracts.
