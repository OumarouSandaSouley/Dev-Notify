# Runner events

`run_command` collects local v1 lifecycle events by default. The process-local
`local_event_buffer()` holds up to 1,024 events and can be drained by library
callers. Oldest events are evicted when full; `dropped()` reports the count.
Events are not printed to the terminal, persisted, or sent over the network.
The default device ID lasts for the process. Each invocation gets a new session
and run ID. A persistent device identity belongs to the future local service.

`run_command_with_events` accepts an `EventBuffer` and `RunEventOptions`.
Supply a `RunEventContext` to control IDs. Use `next_run` to share the session
sequence across runs. Separate contexts with the same session ID do not share
sequence state. IDs must satisfy the [v1 event contract](event-protocol.md).

Successful spawning emits `run.started`. After both streams drain, the runner
emits `run.completed` or `run.failed`. A spawn or execution error emits
`run.failed` without an exit code. The command result and existing output sink
retain their normal behavior. A nonzero exit, including signal termination as
represented by the runner, is reported as failure.

Arguments, paths, error text and failure excerpts are omitted from events.
`include_output` explicitly opts in to raw local `run.output` events. Binary
chunks use base64 when they cannot be decoded as UTF-8. Raw output can contain
secrets and remains in memory until drained or evicted. Do not forward it to a
remote destination without the filtering planned in OUM-42. Durable storage and
network synchronization are outside this module.

The two stream readers serialize event insertion with a short in-memory lock.
There are no external callbacks or network operations in that lock. Eviction can
leave sequence gaps, including a missing start event. Consumers should monitor
`dropped()` and account for gaps. Invalid injected IDs cause events to be
discarded by validation; supply valid identifiers to observe the run.
