---
title: Agent capability matrix
status: implemented
source:
  - scripts/capability-matrix/matrix.json
  - scripts/capability-matrix/discover.ps1
  - scripts/capability-matrix/run-scenario.ps1
  - scripts/capability-matrix/check_matrix.py
tests:
  - scripts/tests/test_check_matrix.py
related:
  - OUM-35
last_updated: 2026-12-26
---

# Agent capability matrix

This document is the versioned OUM-35 capability matrix for the five priority
agents on Windows: Codex, Antigravity, Cursor, GitHub Copilot and OpenCode. It
records what each installed surface exposed to local, reproducible probes on
2026-12-26 and gives an explicit fallback for every capability that is not
verified. It is a research and design artifact for the mobile-agent work; it is
not wired into the CLI, runner, desktop app, relay or mobile app.

The structured source of truth is
[`scripts/capability-matrix/matrix.json`](../../scripts/capability-matrix/matrix.json).
The section between the generated markers below is rendered from that JSON by
`check_matrix.py`; the checker fails when the document drifts.

<!-- capability-matrix:generated:start -->
### Capability overview

| Agent | Surface | Version | observe | start | resume | message | interrupt | approve |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| OpenAI Codex | Codex CLI and app-server | `0.180.0-alpha.5.1` | `limited` | `verified` | `verified` | `verified` | `limited` | `limited` |
| OpenCode | OpenCode CLI and local server API v2 | `2.5.1` | `limited` | `verified` | `limited` | `verified` | `limited` | `limited` |
| Cursor | Cursor Desktop with bundled CLI, hooks and agent host | `3.36.4` | `limited` | `limited` | `unavailable` | `limited` | `unavailable` | `limited` |
| GitHub Copilot | VS Code GitHub Copilot Chat extension | `0.73.0` (host Visual Studio Code 1.145.3) | `limited` | `unavailable` | `unavailable` | `unavailable` | `unavailable` | `limited` |
| Google Antigravity | Antigravity Desktop App | `2.39.0` | `limited` | `unavailable` | `unavailable` | `unavailable` | `unavailable` | `limited` |

Totals: 5 installed surfaces, 30 ratings (verified 5, limited 15, unavailable 10, unverified 0).

### OpenAI Codex — Codex CLI and app-server

Version: `0.180.0-alpha.5.1`; surface kind: `cli+app-server`.

Installed: Installed as the OpenAI.Codex MSIX package (package version 26.1218.6710.0); the bundled codex.exe reports codex-cli 0.180.0-alpha.5.1 and exposes exec, resume, queue and app-server.

| Capability | Status | Evidence | Fallback |
| --- | --- | --- | --- |
| `observe` | `limited` | Live app-server stdio probe in a temporary CODEX_HOME received thread/started, turn/started, item/started, item/completed, thread/status/changed and error notifications; an earlier ephemeral-thread run also received turn/completed. The generated ServerNotification schema lists turn/started, turn/completed, item/started, item/completed and error. A normal signed-in model turn with tool activity was not exercised in isolation, and the persistent-thread probe emitted no turn/completed because the credential-less turn failed immediately. | Native Codex CLI/terminal UI and codex exec --json output. |
| `start` | `verified` | app-server initialize returned version and platform data; thread/start returned a thread object and turn/start returned a turn object, with thread/started and turn/started notifications. In the isolated temp CODEX_HOME the credential-less model turn then emitted error notifications, so control-plane start and instruction submission were exercised without a completed model turn. | Native Codex CLI/terminal session. |
| `resume` | `verified` | In a temporary CODEX_HOME, a persistent thread ran a turn, wrote a rollout JSONL file under the isolated sessions directory, and after app-server was stopped and restarted against the same temp home, thread/resume returned the same thread. The generated ClientRequest schema lists thread/resume and thread/read, and CLI help lists resume. | Native codex resume in the terminal. |
| `message` | `verified` | After the first credential-less turn settled, a follow-up turn/start with a second user input on the same thread returned a turn result. The generated ClientRequest schema also lists turn/steer for active turns. | Native Codex terminal input. |
| `interrupt` | `limited` | The generated ClientRequest schema lists turn/interrupt. In repeated isolated persistent-thread runs, turn/interrupt returned an error because the credential-less turn had already failed; one earlier ephemeral-thread probe accepted turn/interrupt with a result and emitted turn/completed. Cancellation of a live model turn was therefore not verified. | Native Codex terminal interrupt key (Esc/Ctrl+C). |
| `approve` | `limited` | The generated app-server ServerRequest schema lists item/commandExecution/requestApproval, item/fileChange/requestApproval, item/permissions/requestApproval and item/tool/requestUserInput; the combined generated protocol schema and per-method files also include applyPatchApproval and execCommandApproval. No real approval request was delivered because the isolated profile has no signed-in model turn. | Native Codex terminal approval prompt; never auto-approve on the agent's behalf. |

Probe: Isolated app-server stdio JSON-RPC initialize, thread/start, turn/start, turn/interrupt, follow-up turn/start, restart with thread/resume, and generated schema inspection. Isolation: Temporary CODEX_HOME; no user Codex configuration is read or written.

Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent codex`

### OpenCode — OpenCode CLI and local server API v2

Version: `2.5.1`; surface kind: `cli+local-server`.

Installed: The installed opencode CLI reports opencode v2.5.1 and exposes serve, run, session, api and plugin commands.

| Capability | Status | Evidence | Fallback |
| --- | --- | --- | --- |
| `observe` | `limited` | Isolated opencode serve with temporary XDG directories and per-run Basic auth: GET /api/event returned 200 text/event-stream and delivered the initial server.connected event, and GET /api/session/{id} returned the created session. OpenAPI lists event and session routes, but turn-completion, error and permission events were not emitted because the isolated profile has no model provider credentials. | Native OpenCode TUI session view and opencode run output. |
| `start` | `verified` | Live isolated server: POST /api/session returned 200 and created a session; POST /api/session/{id}/prompt with text returned 200 and an accepted user-message payload. | Native OpenCode TUI new session. |
| `resume` | `limited` | The OpenAPI prompt request schema includes resume and delivery fields, GET /api/session/{id} returned the created session, and opencode run --help exposes --session and --continue. Continuing an existing conversation through a real model turn was not exercised without provider credentials. | Native OpenCode session picker or opencode --continue. |
| `message` | `verified` | Live isolated server: two POST /api/session/{id}/prompt calls on the same session (initial and follow-up text) returned 200 and accepted user-message payloads. | Native OpenCode TUI message input. |
| `interrupt` | `limited` | POST /api/session/{id}/interrupt returned 200 with interrupted true on the live server, but no model turn was active in the isolated profile, so cancellation of an in-flight turn was not observed. | Native OpenCode TUI abort/escape control. |
| `approve` | `limited` | POST /api/session/{id}/permission returned 200 with an allow-effect rule; the pending list was empty and replying to that non-pending rule returned 404. OpenAPI exposes GET /api/permission/request and POST /api/session/{id}/permission/{requestID}/reply with decision once/always/reject, but no live pending permission request could be raised without a model tool turn. | Native OpenCode TUI permission prompt; never auto-approve. |

Probe: Isolated opencode serve on loopback with temporary XDG dirs and per-run auth; OpenAPI route inspection, session create, prompt, follow-up prompt, interrupt, permission create/list/reply, event stream headers, delete, and CLI help flag checks. Isolation: Temporary XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME and XDG_STATE_HOME; per-run server credential stays in memory; loopback only.

Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent opencode`

### Cursor — Cursor Desktop with bundled CLI, hooks and agent host

Version: `3.36.4`; surface kind: `desktop+bundled-cli`.

Installed: Cursor 3.36.4 (commit 5bc9968f8fd296fb222e9752a5194c9ae05aa760, x64) from the bundled CLI version output; bundled cursor-agent-host extension and out/cli.js were inspected read-only.

Absent or untested surfaces: Standalone cursor-agent/agent CLI was not found on PATH; the bundled CLI exposes only the agent, tunnel and other app subcommands..

| Capability | Status | Evidence | Fallback |
| --- | --- | --- | --- |
| `observe` | `limited` | The bundled cursor-agent-host bundle contains the hook engine and lifecycle events including afterAgentResponse, afterAgentThought, beforeSubmitPrompt, afterFileEdit, afterShellExecution, afterMCPExecution, subagentStop and preCompact. CLI help lists the terminal agent subcommand. No hook was installed or executed live, and no running desktop agent thread was observed. | Native Cursor desktop agent UI and user-configured Cursor hooks. |
| `start` | `limited` | Bundled CLI help lists an agent subcommand (Start the Grok Build agent in your terminal), but no standalone cursor-agent or agent CLI is on PATH and help shows no non-interactive session-start option, so it was not exercised. | Native Cursor desktop or terminal agent launched by the user. |
| `resume` | `unavailable` | Bundled CLI help and the Desktop Bridge source expose no resume command or flag, and hooks do not resume sessions. | Native Cursor session history and chat picker. |
| `message` | `limited` | Bundled out/cli.js contains the feature-gated Desktop Bridge (desktop ls and desktop send <thread> [text...] with --force, --stdin and --json) for threads live in a running desktop app. CLI help does not list the desktop command on this host, and the bridge was not exercised live because it requires a running desktop app with the bridge enabled. | Native Cursor desktop message input. |
| `interrupt` | `unavailable` | The Desktop Bridge source supports only ls and send; send --force submits a message immediately and interrupts an active turn only as a side effect. No standalone interrupt command was found. | Native Cursor stop/escape control in the desktop or terminal UI. |
| `approve` | `limited` | Bundled hook code supports synchronous permission gates: preToolUse and beforeShellExecution hooks return permission values allow, deny or ask, with fail-closed handling for tool hooks. No API was found to fetch or answer a pending native approval request asynchronously, and hooks were not executed live. | Native Cursor approval prompt; never auto-approve from DevNotify. |

Probe: Read-only version and help probe of bundled cursor CLI plus marker scan of out/cli.js and cursor-agent-host hook bundle; no desktop GUI is launched. Isolation: Read-only inspection of installed application files; no user config or hooks modified; no temp config written.

Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent cursor`

### GitHub Copilot — VS Code GitHub Copilot Chat extension

Version: `0.73.0` (host Visual Studio Code 1.145.3); components: Visual Studio Code `1.145.3`, GitHub Copilot Chat extension `0.73.0`, Bundled @github/copilot package `1.0.73`; surface kind: `ide-extension`.

Installed: VS Code 1.145.3 contains the bundled GitHub Copilot Chat extension 0.73.0 and bundled @github/copilot package 1.0.73. The PATH copilot command is only the VS Code shim and exits 127 because standalone Copilot CLI is not installed.

Absent or untested surfaces: Standalone GitHub Copilot CLI is not installed; the PATH copilot shim reports that Copilot CLI was not found and exits 127..

| Capability | Status | Evidence | Fallback |
| --- | --- | --- | --- |
| `observe` | `limited` | The VS Code 1.145.3 workbench includes the agent hooks engine (chat.useHooks, chat.hookFilesLocations, locations including .github/hooks and ~/.copilot/hooks) with a github-copilot event map covering sessionStart, userPromptSubmitted, preToolUse, postToolUse, agentStop, errorOccurred, subagentStart, subagentStop and permissionRequest. Bundled Copilot Chat 0.73.0 contains session, permission and tool event strings. Hooks were not installed or executed, and live chat observation requires the VS Code UI. | Native VS Code Copilot Chat UI and user-configured VS Code hooks. |
| `start` | `unavailable` | No standalone Copilot CLI is installed (PATH copilot is the VS Code shim, exit 127) and the bundled extension exposes only VS Code UI commands and palette actions. No supported local non-GUI API to start a Copilot chat session was found. | Native VS Code Copilot Chat UI. |
| `resume` | `unavailable` | No standalone CLI or supported local session-control API is available; resuming a Copilot chat is a native VS Code UI and command-palette flow. | Native VS Code chat history/session picker. |
| `message` | `unavailable` | No supported local CLI or API for sending a message into an existing Copilot chat session was found; bundled commands are UI actions inside VS Code. | Native VS Code Copilot Chat message input. |
| `interrupt` | `unavailable` | No supported local CLI or API to cancel a running Copilot chat turn was found; stop control is native to the VS Code chat UI. | Native VS Code stop button/shortcut. |
| `approve` | `limited` | The workbench hook map includes PermissionRequest mapped to permissionRequest for github-copilot, and the tool invocation path handles preToolUse permissionDecision (for example deny). Hook-based permission policy exists only when hooks are configured in VS Code and was not executed live; no async pending-approval reply API was found. | Native VS Code Copilot approval prompt; never auto-approve. |

Probe: Read-only version probe of VS Code, Copilot Chat extension and bundled @github/copilot package, standalone CLI shim exit-code check, and marker scan of the VS Code workbench hooks engine and Copilot extension bundle. Isolation: Read-only inspection of installed application files and CLI version output; no VS Code window, user config or hooks modified.

Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent copilot`

### Google Antigravity — Antigravity Desktop App

Version: `2.39.0`; surface kind: `desktop`.

Installed: Per-user Antigravity app 2.39.0 read from package.json inside resources/app.asar; bundled resources/bin/language_server.exe is present.

Absent or untested surfaces: Antigravity CLI (agy) is not on PATH and not in common install directories.; Antigravity SDK package google.antigravity is not installed in the Python environment..

| Capability | Status | Evidence | Fallback |
| --- | --- | --- | --- |
| `observe` | `limited` | Installed language_server.exe contains hook markers (.agents/hooks, hooks.json, PreToolUse). The documented hook contract defines SessionStart, PreToolUse, PostToolUse, PreInvocation, PostInvocation and Stop events with JSON stdin/stdout. Hooks were not configured or executed live, and no CLI or SDK observation surface is installed. | Native Antigravity app UI and user-configured hooks. |
| `start` | `unavailable` | No Antigravity CLI (agy) or Python SDK package is installed, and the bundled language server exposes only internal server flags rather than an agent-control CLI. No supported third-party local API to start a session was found; Remote Control is a first-party app/CLI feature. | Native Antigravity app or first-party Remote Control. |
| `resume` | `unavailable` | No supported third-party local API or CLI to resume an Antigravity conversation was found; session resume stays in native Antigravity clients. | Native Antigravity app session history or first-party Remote Control. |
| `message` | `unavailable` | No supported third-party local API or CLI to message an active Antigravity conversation was found; hooks are synchronous policy/observation callbacks, not a message channel. | Native Antigravity app input or first-party Remote Control. |
| `interrupt` | `unavailable` | No supported third-party local API or CLI to interrupt an Antigravity turn was found; stop control is native to the app or first-party Remote Control. | Native Antigravity app stop control. |
| `approve` | `limited` | Installed language_server.exe contains hook markers, and the documented PreToolUse hook contract returns decisions including allow, auto_approve, ask, force_ask, deny and deny_unless_prior_grant. Hooks are synchronous tool policy gates and were not configured or executed live; no API to answer a pending native approval request from another client was found. | Native Antigravity permission prompt; never auto-approve. |

Probe: Read-only app.asar version parse, marker scan of bundled language_server.exe, and CLI/SDK presence checks; no desktop GUI is launched. Isolation: Read-only inspection of installed application files; no user hooks or app data modified.

Reproduce: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent antigravity`
<!-- capability-matrix:generated:end -->

## Status rubric

| Status | Meaning |
| --- | --- |
| `verified` | Capability was exercised live on this Windows host through a supported local interface of the installed version, and the observed result matches the capability definition. |
| `limited` | A supported interface, partial behavior, or documented local surface is present in the installed version, but the complete capability was not exercised live in isolation (signed-in model credentials, a running desktop app, or hook installation was required, or the surface is narrower than the capability). |
| `unavailable` | Probing the installed version and local environment found no supported third-party interface for the capability. |
| `unverified` | The agent is installed but probing was inconclusive or could not inspect the relevant surface. |

## Capability definitions

| Capability | Definition |
| --- | --- |
| `observe` | Receive session and turn lifecycle events (started, item/tool activity, completed, error) from a running agent. Approval requests are tracked under `approve`. |
| `start` | Create or start a new agent session and submit an initial user instruction programmatically. |
| `resume` | Reopen or continue an existing persisted session programmatically. |
| `message` | Send a follow-up user message to an existing session. |
| `interrupt` | Request cancellation of an active turn. |
| `approve` | Participate in native permission decisions (resolve a pending approval request or apply an approval policy via a supported hook). |

## Probing method

- `discover.ps1` performs read-only installation discovery: it resolves the
  Codex MSIX package, PATH and known per-user install locations, reads version
  information, and emits sanitized JSON with environment placeholders instead of
  personal paths. It installs nothing and changes no configuration.
- `run-scenario.ps1` runs one or all agent scenarios and emits only sanitized
  evidence (versions, booleans, method names, and safe counts).
  - **Codex** starts `app-server` over stdio with a temporary `CODEX_HOME`,
    performs initialize, thread creation, a turn, interrupt, a follow-up turn,
    a restart with `thread/resume`, and inspects generated app-server schemas in
    the temporary directory.
  - **OpenCode** starts `opencode serve` on loopback with temporary `XDG_*`
    directories and a per-run auth credential kept in memory. It checks auth
    enforcement, OpenAPI routes, event-stream headers, session creation, prompts,
    interrupt, permission endpoints, and session deletion. The server log is
    never printed or stored in the result.
  - **Cursor, Copilot and Antigravity** run read-only version and help probes
    and marker scans of installed application bundles. No GUI is launched, no
    hook is installed and no user configuration is edited.
- Every live scenario writes only to a fresh temporary directory and stops the
  process tree and removes the directory in a `finally` block.

## Reproduce

Run PowerShell with `-NoProfile -ExecutionPolicy Bypass` because the machine
policy blocks direct `.ps1` invocation:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/discover.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent all
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/capability-matrix/run-scenario.ps1 -Agent codex
python scripts/capability-matrix/check_matrix.py
python scripts/capability-matrix/check_matrix.py --update-docs
python -m unittest discover -s scripts/tests
```

`check_matrix.py` validates the matrix schema, the five agents, the six
capabilities, allowed statuses, non-empty evidence and fallback text, scenario
script references, forbidden secret/personal-path patterns, and that the
generated block in this document is in sync.

## Evidence boundaries

- **Codex** control-plane behavior was exercised live in an isolated temporary
  `CODEX_HOME`: session creation and instruction submission, follow-up message,
  and restart with resume of the same thread through app-server. In the
  persistent-thread flow the credential-less turn fails immediately, so no
  normal signed-in completion was observed and `turn/interrupt` returned an
  error after the turn had already failed; an earlier ephemeral-thread probe
  accepted the interrupt and emitted `turn/completed`, but cancellation of a
  live model turn was not verified. `observe` and `interrupt` therefore stay
  `limited`. Schema inspection confirms the approval request methods exist, but
  a real approval request was not delivered, so `approve` is also `limited`.
- **OpenCode** auth, API surface, session creation, prompt acceptance,
  follow-up prompt acceptance and the interrupt endpoint were exercised live
  against an isolated server. The temporary XDG profile has no model provider,
  so turn completion/error/permission events, continued model turns and
  cancellation of an in-flight turn were not exercised; those capabilities stay
  `limited`.
- **Cursor, Copilot and Antigravity** were inspected through installed
  read-only artifacts. Hook engines or hook markers are present in the bundled
  code (Cursor `cursor-agent-host`, VS Code workbench hooks, Antigravity
  `language_server.exe`), but hooks were not configured or executed live and
  GUI automation was excluded. Their hook-based observation and approval
  policy remain `limited`; unsupported control operations are `unavailable` on
  this host and fall back to the native client.
- On this host, the standalone GitHub Copilot CLI is absent (the PATH `copilot`
  command is the VS Code shim and exits 127), Antigravity CLI and the Python SDK
  package are absent, and no standalone `cursor-agent` or `agent` CLI is on
  PATH. Antigravity Remote Control is a first-party app/CLI feature and is not
  counted as a third-party integration surface.
- Hook runtime semantics (payloads, exit codes, fail-open/fail-closed behavior)
  still need end-to-end tests in disposable profiles when DevNotify starts
  installing hooks. Live model turns and real remote approvals need signed-in
  test accounts outside this isolation.
- Ratings apply to the recorded versions and Windows platform only. Re-run the
  scenarios and update the matrix when an installed agent changes version.

## Maintenance

Edit `matrix.json`, run `check_matrix.py --update-docs` to refresh the generated
block, then run `check_matrix.py` and the script unit tests. Do not paste
credentials, server logs, hostnames, personal paths, temporary paths or
session/message/permission IDs into the matrix or this document.
