---
title: devnotify-core::commands
status: library-only
crate: devnotify-core
module: commands
source:
  - crates/devnotify-core/src/commands.rs
  - schemas/commands/v1/command.schema.json
  - schemas/commands/v1/examples/
tests:
  - crates/devnotify-core/tests/commands.rs
related:
  - OUM-37
last_updated: 2026-12-26
---

# devnotify-core::commands

## Responsibility

Owns the versioned agent-control command contract: the `ControlCommand` wire
type, the five typed payloads, semantic validation, the reference in-memory
`CommandLedger` for lifecycle, replay, deadlines, and approval decisions. It
does not run commands, open sockets, authenticate callers, persist records, or
talk to a relay or mobile client.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `COMMAND_SCHEMA_VERSION` | const `u16` | `1`; the only accepted version |
| `MAX_PROMPT_CHARS` | const `usize` | `16_384` |
| `MAX_MESSAGE_CHARS` | const `usize` | `16_384` |
| `MAX_CWD_CHARS` | const `usize` | `1024` |
| `MAX_REASON_CHARS` | const `usize` | `128` |
| `MAX_AGENT_CHARS` | const `usize` | `64` |
| `ControlCommand` | struct | Wire envelope; `body` is flattened into `type` + `payload` |
| `ControlCommand::validate` | fn | Checks version, ids, timestamps, deadline, and payload rules |
| `CommandBody` | enum | Five command variants with `#[serde(tag = "type", content = "payload")]` |
| `CommandBody::command_type` | const fn | Wire name of the variant |
| `StartCommand` | struct | `agent`; optional `prompt`, `cwd` |
| `ResumeCommand` | struct | Optional `prompt`; derives `Default` |
| `MessageCommand` | struct | Required `text` |
| `InterruptCommand` | struct | Optional `reason`; derives `Default` |
| `DecisionCommand` | struct | `approval_id`, `decision`; optional `reason` |
| `CommandValidationError` | enum | Semantic validation failures; implements `Display` + `Error` |
| `CommandState` | enum | `Received`, `Executed`, `Rejected`, `Expired` |
| `CommandRejection` | enum | Rejection codes; `Display` prints snake_case wire names |
| `DecisionSource` | enum | `Local` or `Remote` |
| `CommandRecord` | struct | `command`, `state`, optional `rejection` |
| `CommandReceipt` | enum | `Received`, `Duplicate`, `Rejected`, `Expired`; `record()` returns the stored record |
| `CommandOutcome` | enum | `Executed`, `Rejected`, `Expired`; `record()` returns the stored record |
| `ApprovalResolution` | struct | `approval_id`, `decision`, `source`, optional `command_id` |
| `CommandLedger` | struct | Reference in-memory tracker; `new`, `receive`, `execute`, `reject`, `expire_due`, `record_local_decision`, `get`, `approval_resolution` |
| `CommandLedgerError` | enum | Invalid command, id/idempotency conflicts, unknown command, invalid transition, resolved approval, invalid approval id; implements `Display` + `Error` |

All items above are re-exported from the crate root (`lib.rs`).

### `ControlCommand` fields

`schema_version`, `command_id`, `idempotency_key`, `owner_id`, `device_id`,
`session_id`, optional `run_id`, `issued_at`, `expires_at`, and `body`
(flattened to `type` and `payload` on the wire). `run_id` is skipped on
serialization when absent; payload optional fields are also skipped when absent.

## Behavior and invariants

### Validation

`ControlCommand::validate` returns the first violated rule:

1. `schema_version == 1`, otherwise `UnsupportedSchemaVersion`.
2. `command_id`, `idempotency_key`, `owner_id`, `device_id`, and `session_id`
   are 1–128 chars in `[A-Za-z0-9_-]`; `run_id`, when present, uses the same
   rules (`InvalidId`).
3. `issued_at` and `expires_at` are RFC 3339 UTC timestamps ending in `Z`
   (`InvalidTimestamp`), and `expires_at > issued_at`
   (`DeadlineNotAfterIssuedAt`).
4. Payload rules:
   - `start.agent` matches the lowercase source slug rule
     (`InvalidAgent`); `prompt` and `cwd` are bounded optional text.
   - `resume.prompt` is bounded optional text.
   - `message.text` is required non-empty bounded text.
   - `interrupt` requires envelope `run_id` (`MissingRunIdForInterrupt`) and
     bounds optional `reason`.
   - `decision.approval_id` must be a valid id and `reason` is bounded
     optional text.
   - Optional text fields, when present, must be non-empty (`EmptyField`) and
     within their character limit (`FieldTooLong`).

Deserialization rejects missing required fields, unknown command types, unknown
`decision` values, negative numbers for unsigned fields, out-of-range `u16`
versions, and non-object payloads. Unknown extra fields are ignored for forward
compatibility. Identifier, source-slug, and timestamp helpers are shared with
[`events`](events.md).

### `CommandLedger`

- The ledger stores commands by `command_id` and idempotency entries by
  `(owner_id, idempotency_key)`. It compares canonical serde JSON to detect
  identical replays versus changed targets or payloads.
- `receive(command, now)`:
  1. Validates the command (`Invalid` error, nothing stored).
  2. Existing owner + idempotency key with identical canonical JSON →
     `Duplicate(record)` carrying the current record state.
  3. Existing owner + key with different content → `IdempotencyConflict`.
  4. Existing `command_id` under another key → `CommandIdConflict`.
  5. `now >= expires_at` → stored as `Expired`, returns `Expired(record)`.
  6. Decision commands:
     - approval already resolved locally → stored as `Rejected` with
       `ConflictWithLocalDecision`;
     - approval already resolved remotely, or another remote decision is
       pending → stored as `Rejected` with `ApprovalAlreadyResolved`;
     - otherwise the approval is reserved for this pending command.
  7. Otherwise stored as `Received`.
- `execute(command_id, now)`:
  - Unknown id → `UnknownCommand`; state not `Received` →
    `InvalidTransition`.
  - Deadline passed → `Expired(record)`, releasing any pending approval
    reservation.
  - Decision whose approval was resolved meanwhile → `Rejected(record)` with
    `ConflictWithLocalDecision` or `ApprovalAlreadyResolved`.
  - Decision otherwise records a `Remote` approval resolution and executes;
    other commands execute.
- `reject(command_id, reason)` requires `Received` and stores `Rejected` with
  the supplied code, releasing any pending approval reservation.
- `expire_due(now)` moves all due `Received` commands to `Expired` and returns
  them sorted by `command_id`.
- `record_local_decision(approval_id, decision)`:
  - validates the approval id; an already resolved approval returns
    `ApprovalAlreadyResolved`;
  - rejects any pending remote decision command for that approval with
    `ConflictWithLocalDecision` and returns its id;
  - records a `Local` resolution.
- Deadlines are exclusive (`now >= expires_at` is expired). All time-dependent
  operations take `now` explicitly; the ledger is deterministic and does not
  read the system clock.

## Dependencies

- Internal: `events` for `ApprovalDecision` and shared id/source/timestamp
  validation helpers.
- External: `serde` (derive), `serde_json` (canonical replay comparison), `time`
  (timestamp parsing and comparisons).
- Dev-only: `jsonschema` `0.67` for validating the schema and examples in tests.

## Tests

`crates/devnotify-core/tests/commands.rs` contains 19 integration tests:

- Every example under `schemas/commands/v1/examples/` validates against
  `command.schema.json` and `ControlCommand::validate`, round-trips through
  serde, and covers all five command types.
- Unknown envelope/payload fields are accepted; optional fields are omitted on
  serialization when absent.
- Unsupported versions, invalid ids, invalid timestamps, non-positive deadline
  windows, invalid agents, empty/overlong text fields, interrupt without
  `run_id`, and structural schema violations are rejected.
- `CommandLedger`: receive/execute/reject/expire transitions, terminal
  immutability, deadline expiry via `expire_due` and `execute`, deterministic
  replay without duplicate execution, changed target/session/payload conflicts,
  command-id conflicts, owner-scoped idempotency keys, local-vs-remote decision
  races, single pending/executed decision per approval, and expiry releasing
  pending approvals.

Not covered: wire statuses for relay/mobile, persistence or restart replay,
authentication/target verification, property-based or fuzz testing.

## Related docs

- [Control commands feature](../../features/control-commands.md)
- [Event protocol module](events.md)
- [Core module map](lib.md)
- [Testing](../../architecture/testing.md)
