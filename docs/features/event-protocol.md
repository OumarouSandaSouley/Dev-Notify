---
title: Event protocol
status: library-only
surface: library
source:
  - schemas/events/v1/event.schema.json
  - schemas/events/v1/examples/
  - crates/devnotify-core/src/events.rs
tests:
  - crates/devnotify-core/tests/events.rs
related:
  - OUM-36
last_updated: 2026-12-25
---

# Event protocol

## Purpose

Define the versioned event contract that will connect the local DevNotify agent,
the relay, and mobile clients. The contract covers run lifecycle, bounded output,
progress, and approval hand-offs so agent control can be implemented on top of a
stable wire format.

## Current state

Implemented and tested in `devnotify-core`, with
versioned JSON Schemas and validated examples under `schemas/events/v1/`.

The runner collects local lifecycle events by default. See [runner events](runner-events.md).
The SQLite store and network layer do not yet consume these events.
The existing `devnotify emit` task events are a separate,
older format and are unchanged by this protocol.

## Envelope

Every event is a JSON object with these fields:

| Field | Type | Rules |
|---|---|---|
| `schema_version` | integer | Must be `1`; any other value is rejected |
| `event_id` | string | 1–128 chars from `[A-Za-z0-9_-]`; unique per event; ULID recommended; dedup key |
| `device_id` | string | Opaque device identifier, same character and length rules |
| `session_id` | string | Opaque session identifier, same character and length rules |
| `run_id` | string | Opaque run identifier, same character and length rules; identifies one run/turn inside the session |
| `source` | string | 1–64 chars from `[a-z0-9._-]`, starting with a letter or digit; e.g. `runner`, `codex`, `cursor`, `opencode` |
| `type` | string | One of the nine event types below |
| `occurred_at` | string | RFC 3339 UTC timestamp ending in `Z` (fractional seconds optional); informational, not used for ordering |
| `sequence` | integer | At least `1`; strictly increasing per session; continues across runs |
| `payload` | object | Type-specific payload; see below |

The identifiers are opaque strings. Callers may use ULIDs for `event_id`, but no
ULID format is required. A session is not closed when a run ends: after
`run.completed`, `run.failed`, or `run.interrupted`, another `run.started` with a
new `run_id` may continue the same `session_id` and sequence.

## Event types

| Type | Required payload fields | Optional payload fields |
|---|---|---|
| `run.started` | — | `title` (≤512), `command` (≤4096), `cwd` (≤1024) |
| `run.output` | `channel` (`stdout` or `stderr`), `data` (1–65536 chars) | `encoding` (`utf8` default, or `base64`), `truncated` (default `false`) |
| `run.progress` | `elapsed_ms` (≥0) | `expected_ms` (≥1), `percent` (0–99), `is_slowdown`, `stage` (≤256) |
| `run.completed` | `exit_code` (must be `0`), `duration_ms` (≥0) | — |
| `run.failed` | `duration_ms` (≥0) | `exit_code` (non-zero), `error` (≤2048), `failure_excerpt` (≤65536) |
| `run.interrupted` | — | `reason` (≤128), `duration_ms` (≥0) |
| `approval.requested` | `approval_id`, `action` (≤512) | `details` (≤16384), `expires_at` (RFC 3339 UTC `Z`) |
| `approval.resolved` | `approval_id`, `decision` (`approved` or `denied`) | — |
| `approval.expired` | `approval_id` | — |

`approval_id` follows the same character and length rules as the envelope
identifiers. Optional text fields must be non-empty when present; the per-field
limits above are characters and apply only when the field is present.

### `run.output` encoding

- `encoding` defaults to `utf8` when omitted; `data` then carries text directly.
- `encoding: "base64"` signals arbitrary bytes in standard padded base64
  (RFC 4648). Invalid base64 is rejected.
- `truncated: true` means the sender dropped part of the original output. The
  default `false` is omitted when serialized.
- `data` is capped at 65,536 characters of the encoded value per event.

## Schema and examples

- `schemas/events/v1/event.schema.json` is the JSON Schema (draft 2020-12)
  contract for the envelope, payloads, and conditional payload rules.
- `schemas/events/v1/examples/` holds ten fixtures: one per event type plus a
  second `run.output` using base64.
- The Rust module `devnotify-core::events` is the programmatic contract. Tests
  validate every example against both the JSON Schema and `EventEnvelope::validate`,
  then round-trip each example through serde.

## Ordering, sequencing, and deduplication

- Ordering is by `session_id`, then `sequence`. `occurred_at` is informational
  and may be skewed; it is never used to sort events.
- `sequence` starts at `1` for each session and increases by one per event.
  It continues across runs within the same session.
- Deduplication is by `event_id`:
  - Same `event_id` with the same sequence and content is a duplicate to ignore.
  - Same `event_id` with a different sequence or content is a conflict.
  - A different `event_id` claiming an already used sequence is a conflict.
- A sequence ahead of the next expected number signals missing events (a gap).
  The tracker reports the gap and fills it in when the missing events arrive.
- `SequenceTracker` is the reference in-memory implementation of these rules.
  `sort_events_by_sequence` orders slices by session, sequence, then `event_id`.

## Versioning and compatibility

- `schema_version` is `1` only. Unknown versions and unknown event types are
  rejected.
- Unknown extra fields in the envelope or payloads are ignored by both the JSON
  Schema and serde, so v1 consumers can accept additive fields from newer v1
  producers.
- The contract is JSON Schema draft 2020-12; breaking changes require a new
  schema version and a new schema directory.
- No `session.*` events exist in v1; sessions are identified only by
  `session_id` in the envelope.

## Edge cases and invariants

- `sequence: 0`, empty or overlong identifiers, invalid sources, and
  non-`Z`/invalid timestamps are rejected.
- `run.completed.exit_code` must be `0`; `run.failed.exit_code`, when present,
  must be non-zero.
- `run.progress.percent` is capped at `99`; a running run never reports `100`.
- `run.progress.expected_ms` must be at least `1` when present.
- Base64 `run.output.data` must use the standard padded alphabet.
- `run.completed`, `run.failed`, `run.interrupted`, `approval.resolved`, and
  `approval.expired` are terminal for their run or approval lifecycle, but never
  close the session.
- The JSON Schema covers the wire shape, limits, and conditional payload rules;
  `EventEnvelope::validate` is the authoritative runtime check and additionally
  verifies calendar-valid timestamps and decodes base64 output.

## Limitations and gaps

- The runner emits local lifecycle events; storage, relay, and mobile integration remain pending.
- `SequenceTracker` is in-memory only; no persistence, reconnection replay, or
  cross-device merge logic is included.
- Tracking state grows without bound for very long sessions; no eviction or
  checkpointing exists.
- Content fingerprints use the default non-cryptographic hasher over canonical
  JSON; they are for in-memory conflict detection only.
- The `source` value is a validated lowercase slug, not a closed enum; new agent
  sources can be added without a schema change.
- The payload limits bound encoded characters, not decoded bytes for base64
  output.
- No property-based or fuzz tests yet; coverage is example- and case-driven.

## Related docs

- Module: [events](../modules/core/events.md)
- [Core module map](../modules/core/lib.md)
- [Architecture overview](../architecture/overview.md)
- [Testing](../architecture/testing.md)
