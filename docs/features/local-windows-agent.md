# Local Windows agent

The `devnotify-agent` binary runs once per Windows user. It exposes a local
named pipe for status and graceful shutdown. The pipe rejects remote clients
and its DACL grants access to the current account. A named mutex prevents
duplicate instances across Windows sessions for that account.

## Build and run

```powershell
cargo build -p devnotify-agent
./target/debug/devnotify-agent.exe run
```

From a second terminal:

```powershell
./target/debug/devnotify-agent.exe status
./target/debug/devnotify-agent.exe stop
```

## Start at sign-in

Run `devnotify-agent install` from the executable's permanent location to
register it under the current user's Windows Run key. Run
`devnotify-agent uninstall` from the same location to remove the entry.
Neither command requires administrator privileges. Existing entries pointing
to a different executable are preserved. Uninstalling does not stop a running
agent, so use `stop` first when removing the binary.

## Local protocol and scope

Requests and responses are newline-delimited JSON, bounded to 4096 bytes.
Version 1 accepts `status` and `stop` requests with a `version` and
`action` field. Invalid messages are rejected. The agent does not log
request payloads or open a network listener.

Event persistence, cloud synchronization and output redaction are tracked
separately in OUM-40 and OUM-42. They are not implemented by this process.

## Validation

```powershell
cargo test -p devnotify-agent
cargo clippy -p devnotify-agent --all-targets -- -D warnings
```

The Windows lifecycle test uses isolated pipe and mutex names. Run it with a
normal Windows user token when a restricted sandbox prevents access to
Windows named objects.
