---
title: Shell wrappers
status: implemented
surface: cli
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

# Shell wrappers

## Purpose

Run `npm install` and get a notification without typing `devnotify` first.
Wrappers are **subcommand-scoped**: `npm install` is wrapped, bare `npm` is not.
Ten unrelated `npm` invocations should not each fire a notification.

## Enabling

```bash
# Print the script without touching anything
devnotify init bash

# Install the managed block into the shell profile
devnotify init bash --install

# Use the generated script for one session only
eval "$(devnotify init zsh)"
```

```powershell
# Print or install
devnotify init powershell
devnotify init powershell --install

# One session only (the join is required: PowerShell returns the block as lines)
Invoke-Expression ((& devnotify init powershell) -join "`n")
```

Bare `devnotify init` starts an interactive wizard. It needs a terminal; in a
non-interactive shell it exits `2` with guidance instead of blocking.

The wizard prints a welcome that explains what the setup does, then uses arrow
keys, space to toggle, and enter to confirm:

1. **Shells.** Only shells found on this computer are listed: `bash` and `zsh`
   when those programs are on `PATH` (or named by `SHELL`), Windows PowerShell
   when `powershell` is on `PATH`, PowerShell 7 when `pwsh` is on `PATH`, and
   Command Prompt when `cmd` is on `PATH`. Every listed shell starts checked.
   If none can be found, the wizard exits `2` and tells you to pass a shell.
   Confirming with none selected asks again. A profile that cannot be resolved
   prints the error and asks for shells again. The same tools are installed
   into every selected shell.
2. **Tools.** One checkbox each for `npm`, `pnpm`, `yarn`, `cargo`, `docker`,
   and `make`. The label is the command, then a description and the wrapped
   subcommands in parentheses, such as `cargo (Rust: build, test, run, check, clippy, bench, install)`.
   A checked tool installs every built-in rule for that command. A box starts
   checked when that command appears in the resolved rules (all six when there
   is no config file).
3. **Other config commands.** When the resolved rules include a command outside
   those six, one extra checkbox keeps them. It does not list their names and
   starts checked.

Enter on the tool list installs the startup file, or updates it when that file
already contains a DevNotify block. Escape cancels and exits `2`.
`devnotify init <shell> --install` is unchanged and still honors `--profile`,
`--wrap`, and the config file as-is.

## Supported shells

| Shell | Profile | Notes |
|---|---|---|
| bash | `~/.bashrc` | POSIX function syntax; works with bash 3.2+ |
| zsh | `${ZDOTDIR:-~}/.zshrc` | Same body as bash |
| powershell | `$PROFILE` queried from the shell | Prefers `pwsh` when installed, else Windows PowerShell 5.1 |
| pwsh | `$PROFILE` of `pwsh` | Fails if `pwsh` is not on `PATH` |
| cmd | `%APPDATA%\devnotify\cmd-autorun.cmd` | Windows only. Registers `HKCU\...\Command Processor\AutoRun` without removing an existing AutoRun command. `doskey` macros call `cmd-hook.cmd` in the same folder |

`init powershell` asks the detected PowerShell for `$PROFILE` (so OneDrive-moved
Documents folders work), falling back to the documented default location when
the shell cannot be queried. `init pwsh` requires PowerShell 7+.

`--profile <path>` overrides the profile used by `--install`. A leading `~/` or
`~\` is expanded to the home directory. Print mode has no target file, so it
ignores `--profile`. The interactive wizard does not take `--profile`; it
installs into the profile of the shell you select.

## Rules

A rule is an **argv prefix**: a list of literal tokens matched against the start
of the command line.

```text
npm install        matches: npm install, npm install express, npm install --save
                   does not match: npm, npm run install, npm installx
make *             same as "make": matches bare make and any make target
```

- Tokens are whitespace-separated; there is no shell quoting inside a rule.
- A trailing `*` is accepted as an explicit "any arguments after" marker. It is
  the only allowed use of `*`.
- No internal globs, brace expansion, or regular expressions.
- At most 8 tokens per rule.
- Tokens may contain letters, digits, `_`, `.`, `+`, `-`, and `@`. They cannot
  start with `-`, `+`, or `@` (so rules describe commands, not flags).
- The first token becomes the wrapper function name and must be a plain command
  name; paths such as `./gradlew` are not supported.

Rules are normalized before rendering: exact duplicates are removed, and a rule
already covered by a shorter prefix rule is dropped (`npm` makes `npm install`
redundant).

### Built-in defaults

| Command | Subcommands |
|---|---|
| `npm`, `pnpm`, `yarn` | `install`, `i`, `ci`, `add`, `run`, `test`, `publish` |
| `cargo` | `build`, `test`, `run`, `check`, `clippy`, `bench`, `install` |
| `docker` | `build`, `pull`, `push`; `compose up`, `compose build`, `compose pull` |
| `make` | any target (single `make` rule) |

`docker run` is intentionally excluded: `devnotify` pipes stdout/stderr, which
breaks `docker run -it` TTY allocation.

## Configuration file

Wrapper rules live in their own TOML file. This is **separate from**
`NotifyConfig` (desktop/sound/suppression flags).

### Location

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\devnotify\config.toml` |
| Linux/macOS | `$XDG_CONFIG_HOME/devnotify/config.toml`, else `~/.config/devnotify/config.toml` |
| Override | `DEVNOTIFY_CONFIG=<exact file path>` |

A missing file is not an error: built-in defaults apply.

### Format

```toml
version = 1

wrap = [
  "npm install",
  "npm run",
  "cargo build",
  "docker compose up",
  "make *",
]
```

| Key | Required | Meaning |
|---|---|---|
| `version` | no | Must be `1` when present |
| `wrap` | no | Complete rule list; replaces the defaults |

- Unknown keys are rejected, so typos surface instead of silently doing nothing.
- `wrap = []` is valid and wraps nothing (the generated script only contains the
  bypass helpers).
- An invalid rule (for example `npm * install`) makes `init` exit `2` with the
  file path and the reason.

### Precedence

```text
--wrap (repeatable)  >  config file  >  built-in defaults
```

When at least one `--wrap` is given, the config file is not consulted and the
`--wrap` values become the entire rule set. A single `--wrap` value may also
contain a comma-separated list.

```bash
devnotify init bash --wrap "npm install" --wrap "make *" --install
devnotify init bash --wrap "npm install, cargo build, make *" --install
```

## Bypass

| Method | Example |
|---|---|
| Environment | `DEVNOTIFY_DISABLED=1` (also `true`/`yes`, any case) |
| bash/zsh | `command npm install` |
| PowerShell | `Get-Command npm -CommandType Application \| Select-Object -First 1` then invoke its `.Source` |

`DEVNOTIFY_DISABLED=0` (or any other value) does **not** disable wrapping.

## Universal passthrough

When the first argument after the command is `-h`, `--help`, `-v`, or
`--version`, the wrapper passes through without notifying:

```text
npm --help                 passed through
npm install --help         wrapped (the help flag belongs to the subcommand)
make --version             passed through
```

This is implemented inside the generated matcher, not by special-casing each
command.

## Generated script

The block is delimited and safe to evaluate:

```text
# >>> devnotify >>>
# Managed by 'devnotify init'. Re-run it to update this block, or delete ...
...
# <<< devnotify <<<
```

Guarantees:

- Pure ASCII, so the block survives PowerShell parsing and `eval` unchanged.
- bash/zsh body uses only `case`, functions, `command`, and `${n-}` (safe under
  `set -u`). No arrays, no `${var,,}`, no bash-4-only syntax.
- PowerShell resolves the real command with
  `Get-Command -Name <cmd> -CommandType Application -All`, preserving `PATH`
  order while preferring executable extensions (`.exe`, `.com`, `.cmd`, `.bat`).
  This avoids the wrapper function and non-executable extensionless files.
- Wrapping calls `command devnotify <cmd> …` (bash/zsh) or resolves `devnotify`
  explicitly (PowerShell), so a shadowing function cannot recurse.
- Exit codes propagate through `$LASTEXITCODE` (PowerShell) or the function's
  last command status (bash/zsh).

## Installation

`--install` performs a guarded, idempotent edit:

1. Read the profile if it exists.
2. Render the block using the profile's newline style (`\r\n` if present,
   otherwise `\n`).
3. If the markers exist, replace the block in place. Otherwise append it with
   one blank separator line.
4. If the file existed and changed, copy it to
   `<name>.devnotify-backup-<unix-seconds>` (adding `-2`, `-3`, … on collision).
5. Write the file, creating parent directories as needed.
6. Re-running with unchanged rules writes nothing and creates no backup.

A start marker without an end marker is reported as a usage error rather than
guessed at. POSIX permissions of the profile are preserved by writing in place
(`fs::write` truncates; it does not replace the file).

## Exit codes

| Situation | Code |
|---|---|
| Printed, installed, already up to date | `0` |
| Unknown shell, invalid rule, invalid config, malformed block | `2` |
| Bare `init` without a terminal | `2` |
| Profile read/write/backup failure | `1` |

## Limitations

- Configuration is read when the block is generated, not at shell runtime.
  Editing `config.toml` requires re-running `devnotify init <shell> --install`.
- Wrappers only apply to interactive shells that source the profile; scripts and
  CI jobs do not read `.bashrc`/`$PROFILE` unless they source it.
- Only command names on `PATH` are wrapped; relative paths and aliases are not.
- No `uninstall` flag: delete the managed block, or reinstall with `wrap = []`.
- No fish or nushell support.

## Related docs

- [CLI surface](cli.md)
- [Configuration](configuration.md)
- [init module](../modules/cli/init.md)
- [Command wrapping](command-wrapping.md)
