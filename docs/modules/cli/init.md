---
title: devnotify-cli::init
status: implemented
crate: devnotify-cli
module: init
source:
  - crates/devnotify-cli/src/init/mod.rs
  - crates/devnotify-cli/src/init/rules.rs
  - crates/devnotify-cli/src/init/config.rs
  - crates/devnotify-cli/src/init/scripts.rs
  - crates/devnotify-cli/src/init/installer.rs
  - crates/devnotify-cli/src/init/wizard.rs
tests:
  - crates/devnotify-cli/src/init/rules.rs
  - crates/devnotify-cli/src/init/scripts.rs
  - crates/devnotify-cli/src/init/installer.rs
  - crates/devnotify-cli/tests/init.rs
related:
  - OUM-22
last_updated: 2026-12-10
---

# devnotify-cli::init

## Responsibility

Implements `devnotify init`: parse its options, resolve rules, render a
shell-specific wrapper block, and optionally install it into a profile. It does
not run wrapped commands; once installed, the generated functions call
`devnotify <command> …`.

## Submodules

| File | Role |
|---|---|
| `mod.rs` | `Shell`, `InitOptions`, CLI parsing, shell/profile detection, rule resolution, orchestration, `InitError` |
| `rules.rs` | `Rule`, `RuleSet`, built-in defaults, prefix matching, normalization |
| `config.rs` | Config path resolution and TOML loading |
| `scripts.rs` | bash/zsh and PowerShell block renderers |
| `installer.rs` | Marker-delimited, backed-up profile edits |
| `wizard.rs` | Interactive no-argument flow: welcome, shell menu, tool checkboxes, then install or update |

## Public API (crate-internal)

| Item | Kind | Contract |
|---|---|---|
| `Shell` | enum | `Powershell`, `Pwsh`, `Bash`, `Zsh` |
| `Shell::parse` | fn | Case-insensitive name/alias parsing |
| `Shell::profile` | fn | Resolves the startup file |
| `InitOptions` | struct | Shell, install, profile override (install/wizard only), `--wrap` values, `bare` |
| `InitRequest` | enum | `Help` or `Run(InitOptions)` |
| `parse_args` | fn | Parses everything after `init`; `Err(String)` maps to exit 2 |
| `format_help` | fn | `init`-specific help |
| `run` | fn | Entry point used by `main` |
| `RuleSet` | struct | Normalized rules, prefix matching, and built-in defaults |
| `InitError` | enum | `Usage`/`Config` → 2, `Io` → 1 |

## Parsing

```text
devnotify init [<shell>] [--install|--yes] [--profile <path>] [--wrap <rule>]...
```

- `-h`/`--help` returns `InitRequest::Help`.
- `--install` and `--yes` are equivalent: install instead of print.
- `--profile` and `--wrap` consume the next argument; a missing value is a usage
  error. A `--wrap` value may be a comma-separated list, and `--wrap` may repeat.
- The first non-option token is the shell; a second one is rejected.
- Unknown `-…` options are rejected.
- `bare` is `true` only when no arguments were supplied. Bare mode is the wizard.

## Shell detection

1. `SHELL` containing `zsh` → zsh; containing `bash` → bash.
2. On Windows → PowerShell.
3. Otherwise `None`. For `init <shell>` and `--install` that is a usage error
   telling the user to pass a shell. Bare interactive `init` still opens the
   wizard so a shell can be selected.

Profile resolution:

| Shell | Strategy |
|---|---|
| bash | `$HOME/.bashrc` (or `%USERPROFILE%`) |
| zsh | `$ZDOTDIR/.zshrc`, else `$HOME/.zshrc` |
| PowerShell | Query `<exe> -NoProfile -NonInteractive -Command $PROFILE`; fall back to the documented profile path |
| `pwsh` | Same, but fails if `pwsh` is missing |
| `cmd` | `%APPDATA%\devnotify\cmd-autorun.cmd` on Windows, plus the AutoRun registry value. Fails on other platforms |

`init powershell` prefers `pwsh` when it is on `PATH`, so Windows users with
PowerShell 7 installed get the profile their terminal actually loads. Pass
`--profile` to target 5.1 explicitly, or use the fallback path.

## Rendering

`render_block(shell, rules, newline)` returns markers + body + trailing newline.
It is pure: no filesystem or environment access. The same rule trie drives both
renderers:

- bash/zsh: nested `case "${n-}"` statements; wrapper functions per root.
- PowerShell: nested `switch ([string]$Argv[n])` blocks; `function global:<root>`.

The trie means the generated code is proportional to the rule count, grouped per
first token, and deterministic (children are sorted).

## Installation

`installer::install`:

1. Reads the profile (missing file is fine).
2. Detects the newline style from existing content.
3. Renders the block and replaces the marker span, or appends it.
4. Returns `changed = false` when the file is already identical.
5. Backs up to `<name>.devnotify-backup-<stamp>[-n]` before writing a change.
6. Creates parent directories.

Marker detection is line-based (`# >>> devnotify >>>` must be a whole line), so
the markers can appear inside unrelated text only if they occupy their own line.

## Wizard

Bare `init` (`wizard.rs`):

1. Exits `2` when stdin is not a terminal, before any menu.
2. Prints a welcome describing what the setup does and that running it again
   updates the startup file.
3. `dialoguer` `MultiSelect` for shells that `shell_is_available` finds on
   `PATH` (`SHELL` also counts for bash and zsh). Every listed shell starts
   checked. An empty machine exits `2`. An empty selection asks again.
4. Resolves each selected profile and prints the paths. On failure, prints the
   error and shows the shell menu again.
5. `MultiSelect` for tool families. Each label is `name (description: subcommands)`.
   A family starts checked when its root is in the resolved rules. Selecting it
   installs every built-in rule for that root from `RuleSet::defaults()`.
6. When the resolved rules contain a root outside those families, one extra
   checkbox (`Other commands from your config (kept as configured)`) starts
   checked and keeps those rules without naming them.
7. Enter installs or updates each selected profile via `installer::install`.
   Escape installs nothing and exits `2`.

`RuleSet::matches` is covered by unit tests. Installed scripts use their own
rendered matchers.

## Tests

Unit (`#[cfg(test)]` inside the submodules):

- Rule parsing, rejection, prefix matching, normalization, passthrough.
- Renderer structure for both families, empty rule sets, CRLF blocks.
- Installer creation, replacement, backup, idempotency, malformed markers,
  CRLF preservation.
- Init argument parsing, shell aliases, `--wrap` precedence.
- Wizard family defaults, built-in expansion, and custom-rule retention. Arrow-key
  menus are not driven in CI.

Integration (`tests/init.rs`):

- Print mode for bash and PowerShell.
- Install into a custom profile twice: byte-identical, one backup.
- CRLF profile preservation.
- Config file and `--wrap` precedence.
- Invalid rule/version/shell/flag exit codes.
- `init --help` and bare non-interactive `init`.
- Explicit `pwsh` profile install.

Bash and PowerShell rendering is additionally smoke-tested by sourcing the
generated script against stub `devnotify`/command binaries; see
[Testing](../../architecture/testing.md).

## Related docs

- [Shell wrappers feature](../../features/shell-wrappers.md)
- [CLI surface](../../features/cli.md)
- [main module](main.md)
