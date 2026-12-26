---
title: Control commands
status: library-only
surface: library
source:
  - schemas/commands/v1/command.schema.json
  - schemas/commands/v1/examples/
  - crates/devnotify-core/src/commands.rs
tests:
  - crates/devnotify-core/tests/commands.rs
related:
  - OUM-37
last_updated: 2026-12-26
---

# Control commands

## Purpose

Define the versioned command contract the mobile app and relay will use to ask
the local DevNotify agent on a workstation to start, resume, message,
interrupt, or decide an agent approval. It binds every command to one owner,
device, session, deadline, and idempotency key.

## Current state

Implemented and tested in `devnotify-core` as a **library-only** contract, with
a versioned JSON Schema and validated examples under `schemas/commands/v1/`.

Not wired yet: the CLI, local service, relay, or mobile app do not send,
receive, authorize, or execute these commands. The event protocol remains a
separate contract (`schemas/events/v1/`).

## Command envelope

Every command is a JSON object with these fields:

| Field | Type | Rules |
|---|---|---|
| `schema_version` | integer | Must be `1`; any other value is rejected |
| `command_id` | string | Globally unique opaque id; 1–128 chars from `[A-Za-z0-9_-]` |
| `idempotency_key` | string | Same id rules; scoped to `owner_id`; replays return the stored record |
| `owner_id` | string | Authenticated user who issued the command; same id rules |
| `device_id` | string | Target workstation; same id rules |
| `session_id` | string | Target session; same id rules |
| `run_id` | string | Optional target run inside the session; same id rules; required for `interrupt` |
| `issued_at` | string | RFC 3339 UTC timestamp ending in `Z` |
| `expires_at` | string | RFC 3339 UTC deadline ending in `Z`; must be strictly later than `issued_at` |
| `type` | string | One of the five command types below |
| `payload` | object | Type-specific payload; see below |

Identifiers are opaque. Callers may use ULIDs, but no ULID format is required.
Unknown extra fields in the envelope or payload are ignored by both the JSON
Schema and serde, so v1 consumers accept additive fields from newer v1
producers.

## Command types

| Type | Required payload fields | Optional payload fields |
|---|---|---|
| `start` | `agent` (lowercase slug, 1–64 chars, `[a-z0-9][a-z0-9._-]*`) | `prompt` (1–16384 chars), `cwd` (1–1024 chars) |
| `resume` | — | `prompt` (1–16384 chars) |
| `message` | `text` (1–16384 chars) | — |
| `interrupt` | — (envelope `run_id` required) | `reason` (1–128 chars) |
| `decision` | `approval_id` (id rules), `decision` (`approved` or `denied`) | `reason` (1–128 chars) |

Optional text fields must be non-empty when present; limits are characters.
`interrupt` targets one run: a missing or invalid `run_id` is rejected.

## Lifecycle

The reference in-memory `CommandLedger` tracks each command in one state:

| State | Meaning |
|---|---|
| `Received` | Accepted and waiting to run on the workstation |
| `Executed` | Ran successfully on the workstation |
| `Rejected` | Refused before execution; the record carries a rejection code |
| `Expired` | The deadline passed before execution |

- `Received` can move to exactly one terminal state (`Executed`, `Rejected`,
  or `Expired`); terminal records never change again.
- `execute` moves a received command to `Executed`, unless the deadline passed
  (moves to `Expired`) or a decision conflicts (moves to `Rejected`).
- `reject` refuses a received command with a caller-supplied
  `CommandRejection`.
- `expire_due` moves every received command whose deadline is at or before the
  supplied time to `Expired` and returns those records.
- Deadlines are exclusive: a command received or executed at
  `now >= expires_at` does not execute.

Rejection codes:

| Code | Meaning |
|---|---|
| `ConflictWithLocalDecision` | A decision was already made on the workstation, or was made locally while this command was pending |
| `ApprovalAlreadyResolved` | The approval already has a resolution or another remote decision is pending |
| `UnsupportedCapability` | The target adapter does not declare the requested capability |
| `TargetMismatch` | The device, session, or run does not match the command target |
| `Unauthorized` | The owner or device is not authorized for the target |

## Replay, replay conflicts, and decisions

- Idempotency keys are scoped by `owner_id`; different owners may use the same
  key independently.
- Replaying an identical command (same owner, key, and canonical content)
  returns `Duplicate` with the current stored record and never executes twice.
- Reusing the same owner and key with a changed target (device, session, run),
  payload, deadline, or command id is an `IdempotencyConflict`; the original
  record is unchanged.
- Reusing a `command_id` with another idempotency key is a `CommandIdConflict`.
- A decision is resolved at most once per `approval_id`:
  - If the workstation recorded a local decision first, an incoming remote
    decision is stored as `Rejected` with `ConflictWithLocalDecision`.
  - If a remote decision is pending and the workstation resolves locally, the
    pending command becomes `Rejected` with `ConflictWithLocalDecision`, and
    `record_local_decision` returns its command id.
  - The first remote decision received reserves the approval; another pending
    or later decision is rejected with `ApprovalAlreadyResolved`.
  - Executing a remote decision records a `Remote` resolution; later local or
    remote decisions fail or reject.

All deadline checks take `now` as a parameter; the ledger never reads the
system clock and is deterministic.

## Schema and examples

- `schemas/commands/v1/command.schema.json` is the JSON Schema (draft 2020-12)
  contract for the envelope, payloads, and conditional payload rules.
- `schemas/commands/v1/examples/` holds five fixtures, one per command type.
- The Rust module `devnotify-core::commands` is the programmatic contract. Tests
  validate every example against both the JSON Schema and
  `ControlCommand::validate`, then round-trip each example through serde.

## Edge cases and invariants

- Unsupported schema versions, unknown types, bad identifiers, invalid
  timestamps, and non-`Z` timestamps are rejected.
- `start.agent` must be a lowercase slug; it is not a closed enum so new agents
  can be added without a schema change.
- `interrupt` without `run_id` is rejected by both schema and validator.
- `expires_at <= issued_at` is rejected by the validator (JSON Schema cannot
  compare timestamps).
- Validation failures are returned as errors and are not stored in the ledger.
- Commands past their deadline are stored as `Expired` so replays remain
  deterministic.

## Limitations and gaps

- No service, IPC, relay, or mobile wiring; no authentication, authorization,
  or transport enforcement beyond carrying `owner_id` and `device_id`.
- `CommandLedger` is in-memory only: no persistence, replay across restarts,
  pruning, quotas, or audit log storage.
- `TargetMismatch` and `Unauthorized` are caller-supplied rejection codes; the
  ledger does not itself verify a connection's identity or target.
- `CommandRejection` is not yet serialized on the wire; status responses for
  the relay and mobile client are not defined here.
- No property-based or fuzz tests yet; coverage is example- and case-driven.

## Related docs

- Module: [commands](../modules/core/commands.md)
- [Event protocol](event-protocol.md)
- [Architecture overview](../architecture/overview.md)
- [Testing](../architecture/testing.md)
