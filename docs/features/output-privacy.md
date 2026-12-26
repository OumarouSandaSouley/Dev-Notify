# Output privacy

The runner filters output before adding it to the local event buffer. Capture
is off by default. Known credential assignments, authorization headers,
common token formats and PEM private-key blocks are filtered. Each stream
buffers complete lines so credentials split across read chunks are checked
together. Quoted credentials spanning lines are suppressed. Invalid UTF-8
and oversized lines are discarded conservatively.

Filtering is best effort. Unknown formats, obfuscated secrets and arbitrary
multiline patterns can escape detection. Custom regular expressions match
complete lines. Review output before sharing it. The terminal still receives
the original output. Local command strings and arguments are retained for
history and retry and can contain secrets. New failure excerpts are filtered
before being written to history. Existing history is unchanged.

## Configuration

Place `privacy.toml` under the OS configuration directory in the
`devnotify` folder, or set `DEVNOTIFY_PRIVACY_CONFIG` to an explicit file.
On Windows the default is `%APPDATA%\devnotify\privacy.toml`.
Project keys are absolute canonical directory paths, with the Windows
extended-path prefix removed. Use the same spelling and case as the
canonical directory.

```toml
[default]
capture_output = false
cloud_sync_enabled = true
max_output_bytes = 65536
max_line_bytes = 16384
retention_seconds = 86400
redact_patterns = ['internal-[0-9]+']

[projects.'C:\work\private-project']
cloud_sync_enabled = false

[projects.'C:\work\public-project']
capture_output = true
max_output_bytes = 8192
redact_patterns = ['customer-[0-9]+']
```

Project patterns supplement the defaults. Disabling cloud sync suppresses
runner events for that project. An invalid configuration also suppresses
event collection. Output limits are shared across stdout and stderr.
Retention applies to the in-memory event buffer and is enforced on insertion
and draining. Durable queue retention and relay deduplication belong to the
subsequent synchronization work.

The filtered-output meter counts UTF-8 bytes after filtering and deduplicates
retries by event ID within a bounded in-memory window. Durable consumers must
persist their deduplication state with acknowledgments.
