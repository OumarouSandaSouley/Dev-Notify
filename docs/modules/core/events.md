---
title: devnotify-core::events
status: library-only
crate: devnotify-core
module: events
source:
  - crates/devnotify-core/src/events.rs
  - schemas/events/v1/event.schema.json
  - schemas/events/v1/examples/
tests:
  - crates/devnotify-core/tests/events.rs
related:
  - OUM-36
last_updated: 2026-12-25
---

# devnotify-core::events

## Responsibility

Owns the versioned agent-control event protocol: the `EventEnvelope` wire type,
the nine typed payloads, semantic validation, the reference per-session sequence
tracker, and slice ordering. It does not run commands, emit events from the
runner, persist events, or talk to a relay or mobile client.

## Public API

| Item | Kind | Contract |
|---|---|---|
| `CURRENT_SCHEMA_VERSION` | const `u16` | `1`; the only accepted version |
| `MAX_ID_CHARS` | const `usize` | `128` |
| `MAX_OUTPUT_CHARS` | const `usize` | `65_536`, measured in characters |
| `EventEnvelope` | struct | Wire envelope; `body` is flattened into `type` + `payload` |
| `EventEnvelope::validate` | fn | Checks version, IDs, source, timestamps, sequence, and payload rules |
| `EventBody` | enum | Nine event variants with `#[serde(tag = "type", content = "payload")]` |
| `EventBody::event_type` | const fn | Wire name of the variant |
| `EventBody::is_terminal` | const fn | `true` for run/approval terminal events; never closes a session |
| `RunStartedPayload` | struct | `title`, `command`, `cwd` (all optional) |
| `RunOutputPayload` | struct | `channel`, `encoding` (default `utf8`), `data`, `truncated` (default `false`) |
| `RunProgressPayload` | struct | `elapsed_ms`; optional `expected_ms`, `percent`, `is_slowdown`, `stage` |
| `RunCompletedPayload` | struct | `exit_code` (must be `0`), `duration_ms` |
| `RunFailedPayload` | struct | `duration_ms`; optional non-zero `exit_code`, `error`, `failure_excerpt` |
| `RunInterruptedPayload` | struct | Optional `reason`, `duration_ms` |
| `ApprovalRequestedPayload` | struct | `approval_id`, `action`; optional `details`, `expires_at` |
| `ApprovalResolvedPayload` | struct | `approval_id`, `decision` |
| `ApprovalExpiredPayload` | struct | `approval_id` |
| `OutputChannel` | enum | `Stdout`, `Stderr` (`stdout`, `stderr`) |
| `OutputEncoding` | enum | `Utf8` (default), `Base64` (`utf8`, `base64`) |
| `ApprovalDecision` | enum | `Approved`, `Denied` (`approved`, `denied`) |
| `EventValidationError` | enum | Semantic validation failures; implements `Display` + `Error` |
| `SequenceTracker` | struct | Per-session dedup, sequence, and gap tracker |
| `SequenceError` | enum | Wrong session, zero sequence, ID conflict, sequence conflict |
| `SequenceStatus` | enum | `InOrder`, `Duplicate`, `Gap { expected, received }` |
| `sort_events_by_sequence` | fn | Sorts by `session_id`, `sequence`, then `event_id` |

All types above except the constants are re-exported from the crate root.

### `EventEnvelope` fields

`schema_version`, `event_id`, `device_id`, `session_id`, `run_id`, `source`,
`occurred_at`, `sequence`, and `body` (flattened to `type` and `payload` on the
wire).

### Payload serde defaults

- `RunOutputPayload::encoding` defaults to `Utf8`; `truncated` defaults to
  `false` and is skipped when false.
- `RunStartedPayload`, `RunProgressPayload`, `RunFailedPayload`, and
  `RunInterruptedPayload` skip `None` optionals on serialization.
- `RunProgressPayload` derives `Default` (all numeric fields zero, optionals
  `None`); `RunStartedPayload` and `RunInterruptedPayload` also derive `Default`.

## Behavior and invariants

### Validation

`EventEnvelope::validate` returns the first violated rule:

1. `schema_version == 1`, otherwise `UnsupportedSchemaVersion`.
2. `event_id`, `device_id`, `session_id`, `run_id` are 1–128 chars in
   `[A-Za-z0-9_-]`, otherwise `InvalidId`.
3. `source` is 1–64 bytes, starts with `[a-z0-9]`, and continues with
   `[a-z0-9._-]`, otherwise `InvalidSource`.
4. `occurred_at` has `T` at byte index 10, ends in `Z`, and parses as RFC 3339
   via the `time` crate, otherwise `InvalidTimestamp`.
5. `sequence >= 1`, otherwise `ZeroSequence`.
6. Payload rules:
   - Optional text fields must be non-empty (`EmptyField`) and within their
     character limits (`FieldTooLong`).
   - `run.output.data` is required non-empty and at most `MAX_OUTPUT_CHARS`
     characters; base64 data must decode with the standard padded alphabet
     (`InvalidBase64`).
   - `run.progress.expected_ms` must be non-zero
     (`InvalidExpectedDuration`); `percent` must be at most `99`
     (`InvalidPercent`).
   - `run.completed.exit_code` must be `0`; `run.failed.exit_code`, when present,
     must not be `0` (`InvalidExitCode`).
   - `approval.requested` validates `approval_id` as an identifier and
     `expires_at` as a UTC timestamp when present.

Deserialization rejects missing required envelope/payload fields, unknown event
types, unknown enum values, negative numbers for unsigned fields, out-of-range
`u16` versions, and non-object payloads. Unknown extra fields in the envelope or
payloads are ignored by serde (forward compatibility).

Character limits: `title` 512, `command` 4096, `cwd` 1024, `stage` 256, `error`
2048, `reason` 128, `action` 512, `details` 16384, `failure_excerpt` 65536.

### `SequenceTracker`

- Constructed with `SequenceTracker::new(session_id)`; starts expecting
  sequence `1`. `session_id()` and `next_expected_sequence()` expose state.
- `accept(&event)` works as follows:
  1. Different `session_id` → `WrongSession`.
  2. `sequence == 0` → `ZeroSequence`.
  3. Known `event_id` with the same sequence and identical canonical JSON →
     `Duplicate` (state unchanged).
  4. Known `event_id` with a different sequence or content → `EventIdConflict`.
  5. A different `event_id` on an already used sequence → `SequenceConflict`.
  6. Otherwise the event is recorded. If `sequence > next_expected`, returns
     `Gap { expected, received }` and leaves `next_expected` unchanged.
  7. If `sequence == next_expected`, returns `InOrder` and advances
     `next_expected` past every contiguous recorded sequence.
- `accept` does not call `validate`; callers must validate envelopes separately.
- Finishing a run does not close a session or reset the tracker: a new
  `run.started` with another `run_id` continues the same sequence.
- Fingerprints hash the serde-serialized canonical JSON with
  `std::collections::hash_map::DefaultHasher`. They detect content changes in
  memory and are not cryptographic or persistent.
- `sort_events_by_sequence` ignores `occurred_at`; ties on the same session and
  sequence are broken deterministically by `event_id`.

## Dependencies

- `serde` with derive for the wire types.
- `serde_json` for canonical serialization used by fingerprints.
- `time` (`parsing`, `formatting`) for RFC 3339 validation.
- `base64` for standard base64 validation of `run.output`.
- Dev-only: `jsonschema` `0.67` for validating the schema and examples in tests.

## Tests

`crates/devnotify-core/tests/events.rs` contains 15 integration tests:

- Every example under `schemas/events/v1/examples/` validates against
  `event.schema.json` and `EventEnvelope::validate`, round-trips through serde,
  and covers all nine types and the base64 output variant.
- Unknown envelope and payload fields are accepted.
- Output defaults (`utf8`, `truncated: false`) are applied and omitted on
  serialization.
- Unsupported versions, unknown types/enums, missing required fields, invalid
  IDs, invalid sources, invalid timestamps, zero sequence, invalid base64,
  empty text, overlong text, percent `100`, zero `expected_ms`, and inconsistent
  exit codes are rejected.
- Tracker ordering, duplicates, ID conflicts, sequence conflicts, wrong-session
  errors, gaps and out-of-order resolution, multi-run sessions, and
  session/sequence sorting.

Not covered: runner/CLI/network/storage integration, persistence or replay of
tracker state, and property-based or fuzz testing.

## Related docs

- [Event protocol feature](../../features/event-protocol.md)
- [Core module map](lib.md)
- [Testing](../../architecture/testing.md)
