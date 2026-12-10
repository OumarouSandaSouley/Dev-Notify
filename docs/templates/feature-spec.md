---
title: <Feature name>
status: implemented | library-only | partial | planned | deprecated
surface: cli | library | cli+library
source:
  - crates/...
tests:
  - crates/...
related:
  - OUM-000
last_updated: YYYY-MM-DD
---

# <Feature name>

## Purpose

One short paragraph: the problem this feature solves for the user.

## Current behavior

The observable contract. Prefer bullet points or tables over prose. Include
defaults, ordering, and exact output when it matters.

## Inputs and configuration

| Input | Where | Default | Effect |
|---|---|---|---|

## Edge cases and invariants

- What must always hold.
- What happens on failure, empty input, missing OS capability, or cancellation.

## Limitations and gaps

Honest list of what does not work yet. Link Linear issues when they exist.

## Related docs

- Module: <!-- link: ../../modules/<crate>/<module>.md -->
- Architecture: [overview](../architecture/overview.md)
