# ADR 0010: Agent task lifecycle and recovery contract

- Status: Accepted for the transport-independent agent domain API
- Date: 2026-12-11

## Context

The MCP server exposes synchronous semantic operations, but the roadmap requires
long-running geometry and reconstruction work to report progress, support safe
cancellation, and recover after an executor or host process stops. Defining those
semantics inside MCP would bind the domain model to one transport and make the CLI,
desktop host, and future SDK implement different task behavior.

The current project format does not yet include a task journal. A task lifecycle
contract must therefore be independently serializable and explicitly distinguish
a recoverable checkpoint from a guarantee that work can be resumed.

## Decision

Add a transport-independent AgentTaskRegistry to vre-agent.

The first contract provides:

- stable monotonically allocated task IDs and a bounded registry;
- explicit queued, running, cancellation-requested, paused, interrupted, and
  terminal states;
- progress with bounded stage labels and non-regressing completed units within
  one stage;
- cooperative cancellation, acknowledged by the executor at a safe point;
- bounded opaque checkpoints with a sequence number and session revision;
- pause only after a checkpoint has been written;
- deterministic serializable snapshots for host-managed persistence;
- restoration that converts running or cancellation-requested tasks to
  interrupted, retaining progress and the last checkpoint.

The registry is associated with an AgentSession, but it does not spawn threads,
schedule dependencies, or perform domain work. Executors remain host-owned and
must inspect task kind, checkpoint schema, and session revision before resuming.
A checkpoint is not proof that external side effects were committed atomically.

## Limits and follow-up

The snapshot is not embedded in .vre files and is not automatically written to
disk. The first implementation therefore supports recovery only when a host
adapter persists the snapshot. MCP task creation/status/cancellation tools,
worker scheduling, operation-batch execution, durable storage, and transactional
rollback remain follow-up slices.

## Consequences

- CLI, MCP, desktop, and SDK adapters can share one lifecycle contract.
- Long-running work has a defined cancellation and checkpoint boundary without
  pretending that synchronous operations are asynchronous.
- Recovery is explicit: unfinished work is reported as interrupted, and executor
  policy decides whether a checkpoint is compatible and safe to resume.
- Registry and checkpoint size limits keep task context bounded.
