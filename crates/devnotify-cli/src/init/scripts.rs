//! Shell and PowerShell wrapper script generation.
//!
//! Both renderers encode the same contract:
//!
//! - Universal passthrough for `-h`, `--help`, `-v`, `--version`.
//! - Prefix matching against the configured rules.
//! - Bypass when `DEVNOTIFY_DISABLED` is `1`, `true`, or `yes` (any case).
//! - Real commands are invoked through `command` / the resolved application so
//!   the wrapper functions never recurse.

use std::collections::BTreeMap;

use super::installer::{markers_for, CMD_HOOK_FILE};
use super::rules::RuleSet;
use super::Shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Posix,
    PowerShell,
    Cmd,
}

impl Shell {
    fn family(self) -> Family {
        match self {
            Self::Bash | Self::Zsh => Family::Posix,
            Self::Powershell | Self::Pwsh => Family::PowerShell,
            Self::Cmd => Family::Cmd,
        }
    }
}

#[derive(Debug, Default)]
struct TrieNode {
    terminal: bool,
    children: BTreeMap<String, TrieNode>,
}

fn build_trie(rules: &RuleSet) -> TrieNode {
    let mut root = TrieNode::default();
    for rule in rules.rules() {
        let mut node = &mut root;
        for token in rule.tokens() {
            node = node.children.entry(token.clone()).or_default();
        }
        node.terminal = true;
    }
    root
}

/// Renders a marker-delimited block for `shell` using `rules` and `newline`.
///
/// The block is pure ASCII so it survives `Invoke-Expression` and
/// `eval "$(devnotify init bash)"` on every supported shell.
#[must_use]
pub fn render_block(shell: Shell, rules: &RuleSet, newline: &str) -> String {
    render_block_with_telegram(shell, rules, newline, false)
}

pub(super) fn render_block_with_telegram(
    shell: Shell,
    rules: &RuleSet,
    newline: &str,
    telegram: bool,
) -> String {
    let (start, end) = markers_for(shell);
    let comment = if matches!(shell, Shell::Cmd) {
        "rem"
    } else {
        "#"
    };
    let mut lines = vec![
        start.to_owned(),
        format!(
            "{comment} Managed by devnotify init. Re-run it to update this block, or delete the block to uninstall."
        ),
        format!(
            "{comment} Bypass temporarily with DEVNOTIFY_DISABLED=1, true, or yes."
        ),
    ];
    if matches!(shell, Shell::Cmd) {
        lines.insert(0, "@echo off".to_owned());
    }

    match shell.family() {
        Family::Posix => lines.extend(posix_lines(rules, telegram)),
        Family::PowerShell => lines.extend(powershell_lines(rules, telegram)),
        Family::Cmd => lines.extend(cmd_autorun_lines(rules)),
    }

    lines.push(end.to_owned());

    let mut block = lines.join(newline);
    block.push_str(newline);
    block
}

fn posix_lines(rules: &RuleSet, telegram: bool) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        "_devnotify_wrapper_enabled() {".to_owned(),
        "  case \"${DEVNOTIFY_DISABLED-}\" in".to_owned(),
        "    1 | [Tt][Rr][Uu][Ee] | [Yy][Ee][Ss])".to_owned(),
        "      return 1".to_owned(),
        "      ;;".to_owned(),
        "  esac".to_owned(),
        "  return 0".to_owned(),
        "}".to_owned(),
        String::new(),
        "_devnotify_should_wrap() {".to_owned(),
        "  case \"${2-}\" in".to_owned(),
        "    '-h' | '--help' | '-v' | '--version')".to_owned(),
        "      return 1".to_owned(),
        "      ;;".to_owned(),
        "  esac".to_owned(),
    ];

    let trie = build_trie(rules);
    render_posix_node(&trie, 1, 2, &mut lines);

    lines.push("  return 1".to_owned());
    lines.push("}".to_owned());

    for root in rules.roots() {
        lines.push(String::new());
        lines.push(format!("{root}() {{"));
        lines.push(format!(
            "  if _devnotify_wrapper_enabled && _devnotify_should_wrap {root} \"$@\"; then"
        ));
        let options = if telegram { "--telegram -- " } else { "" };
        lines.push(format!("    command devnotify {options}{root} \"$@\""));
        lines.push("  else".to_owned());
        lines.push(format!("    command {root} \"$@\""));
        lines.push("  fi".to_owned());
        lines.push("}".to_owned());
    }

    lines
}

fn render_posix_node(node: &TrieNode, depth: usize, indent: usize, lines: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    let mut leaves: Vec<&str> = Vec::new();
    let mut branches: Vec<(&str, &TrieNode)> = Vec::new();

    for (token, child) in &node.children {
        if child.terminal {
            leaves.push(token);
        } else {
            branches.push((token, child));
        }
    }

    lines.push(format!("{pad}case \"${{{depth}-}}\" in"));

    if !leaves.is_empty() {
        let patterns = leaves
            .iter()
            .map(|token| format!("'{token}'"))
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("{pad}  {patterns})"));
        lines.push(format!("{pad}    return 0"));
        lines.push(format!("{pad}    ;;"));
    }

    for (token, child) in branches {
        lines.push(format!("{pad}  '{token}')"));
        render_posix_node(child, depth + 1, indent + 4, lines);
        lines.push(format!("{pad}    ;;"));
    }

    lines.push(format!("{pad}esac"));
}

fn powershell_lines(rules: &RuleSet, telegram: bool) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        "function global:_DevNotifyWrapperEnabled {".to_owned(),
        "  $value = $env:DEVNOTIFY_DISABLED".to_owned(),
        "  if ([string]::IsNullOrWhiteSpace($value)) { return $true }".to_owned(),
        "  switch ($value.Trim().ToLowerInvariant()) {".to_owned(),
        "    '1' { return $false }".to_owned(),
        "    'true' { return $false }".to_owned(),
        "    'yes' { return $false }".to_owned(),
        "  }".to_owned(),
        "  return $true".to_owned(),
        "}".to_owned(),
        String::new(),
        "function global:_DevNotifyResolveCommand {".to_owned(),
        "  param([string]$Name)".to_owned(),
        "  $candidates = @(Get-Command -Name $Name -CommandType Application -All -ErrorAction SilentlyContinue)".to_owned(),
        "  if ($candidates.Count -eq 0) { return $null }".to_owned(),
        "  foreach ($candidate in $candidates) {".to_owned(),
        "    if ($candidate.Extension -in @('.exe', '.com', '.cmd', '.bat')) { return $candidate }".to_owned(),
        "  }".to_owned(),
        "  return $candidates[0]".to_owned(),
        "}".to_owned(),
        String::new(),
        "function global:_DevNotifyShouldWrap {".to_owned(),
        "  param([string[]]$Argv)".to_owned(),
        "  if ($Argv.Count -eq 0) { return $false }".to_owned(),
        "  if ($Argv.Count -ge 2) {".to_owned(),
        "    $second = [string]$Argv[1]".to_owned(),
        "    if ($second -in @('-h', '--help', '-v', '--version')) { return $false }".to_owned(),
        "  }".to_owned(),
        "  switch ([string]$Argv[0]) {".to_owned(),
    ];

    let trie = build_trie(rules);
    render_powershell_node(&trie, 0, 4, &mut lines);

    lines.push("  }".to_owned());
    lines.push("  return $false".to_owned());
    lines.push("}".to_owned());

    for root in rules.roots() {
        lines.push(String::new());
        lines.push(format!("function global:{root} {{"));
        lines.push(format!(
            "  $target = _DevNotifyResolveCommand -Name '{root}'"
        ));
        lines.push("  if ($null -eq $target) {".to_owned());
        lines.push(format!(
            "    Write-Error \"devnotify: '{root}' was not found on PATH.\""
        ));
        lines.push("    return".to_owned());
        lines.push("  }".to_owned());
        lines.push("  $enabled = _DevNotifyWrapperEnabled".to_owned());
        lines.push(format!("  $argv = @('{root}') + $args"));
        lines.push("  $wrap = _DevNotifyShouldWrap -Argv $argv".to_owned());
        lines.push("  if ($enabled -and $wrap) {".to_owned());
        lines.push("    $devnotify = _DevNotifyResolveCommand -Name 'devnotify'".to_owned());
        lines.push("    if ($null -eq $devnotify) {".to_owned());
        lines.push(
            "      Write-Error \"devnotify: the 'devnotify' command was not found on PATH.\""
                .to_owned(),
        );
        lines.push("      return".to_owned());
        lines.push("    }".to_owned());
        let options = if telegram { "--telegram -- " } else { "" };
        lines.push(format!("    & $devnotify.Source {options}'{root}' @args"));
        lines.push("  } else {".to_owned());
        lines.push("    & $target.Source @args".to_owned());
        lines.push("  }".to_owned());
        lines.push("}".to_owned());
    }

    lines
}

fn cmd_autorun_lines(rules: &RuleSet) -> Vec<String> {
    let mut lines = vec![String::new(), format!("set \"HOOK=%~dp0{CMD_HOOK_FILE}\"")];
    for root in rules.roots() {
        lines.push(format!("doskey {root}=\"%HOOK%\" {root} $*"));
    }
    lines
}

/// Batch hook invoked by the Command Prompt `doskey` macros.
///
/// The first argument is the command name. Remaining arguments are the user's
/// argv. `where.exe` resolves the real executable so the macro does not recurse.
#[must_use]
#[cfg(test)]
pub fn render_cmd_hook(rules: &RuleSet, newline: &str) -> String {
    render_cmd_hook_with_telegram(rules, newline, false)
}

pub(super) fn render_cmd_hook_with_telegram(
    rules: &RuleSet,
    newline: &str,
    telegram: bool,
) -> String {
    let mut lines = vec![
        "@echo off".to_owned(),
        "setlocal EnableExtensions".to_owned(),
        "if \"%~1\"==\"\" exit /b 1".to_owned(),
        "set \"ROOT=%~1\"".to_owned(),
        "set \"USER_ARGS=%*\"".to_owned(),
        "for /f \"tokens=1*\" %%A in (\"%USER_ARGS%\") do set \"USER_ARGS=%%B\"".to_owned(),
        "if /I \"%DEVNOTIFY_DISABLED%\"==\"1\" goto real".to_owned(),
        "if /I \"%DEVNOTIFY_DISABLED%\"==\"true\" goto real".to_owned(),
        "if /I \"%DEVNOTIFY_DISABLED%\"==\"yes\" goto real".to_owned(),
        "if /I \"%~2\"==\"-h\" goto real".to_owned(),
        "if /I \"%~2\"==\"--help\" goto real".to_owned(),
        "if /I \"%~2\"==\"-v\" goto real".to_owned(),
        "if /I \"%~2\"==\"--version\" goto real".to_owned(),
    ];
    lines.extend(cmd_match_lines(rules));
    lines.extend([
        "goto real".to_owned(),
        ":wrap".to_owned(),
        "call :find_real devnotify".to_owned(),
        "if errorlevel 1 goto missing_devnotify".to_owned(),
        if telegram {
            "call \"%FOUND%\" --telegram -- %ROOT% %USER_ARGS%"
        } else {
            "call \"%FOUND%\" %ROOT% %USER_ARGS%"
        }
        .to_owned(),
        "exit /b %ERRORLEVEL%".to_owned(),
        ":real".to_owned(),
        "call :find_real %ROOT%".to_owned(),
        "if errorlevel 1 goto missing_root".to_owned(),
        "call \"%FOUND%\" %USER_ARGS%".to_owned(),
        "exit /b %ERRORLEVEL%".to_owned(),
        ":missing_devnotify".to_owned(),
        "echo devnotify: the 'devnotify' command was not found on PATH. 1>&2".to_owned(),
        "exit /b 1".to_owned(),
        ":missing_root".to_owned(),
        "echo devnotify: '%ROOT%' was not found on PATH. 1>&2".to_owned(),
        "exit /b 1".to_owned(),
        ":find_real".to_owned(),
        "set \"FOUND=\"".to_owned(),
        "for /f \"delims=\" %%I in ('where.exe \"%~1\" 2^>nul') do (".to_owned(),
        "  if exist \"%%I\" (".to_owned(),
        "    set \"FOUND=%%I\"".to_owned(),
        "    goto found_one".to_owned(),
        "  )".to_owned(),
        ")".to_owned(),
        "exit /b 1".to_owned(),
        ":found_one".to_owned(),
        "echo \"%FOUND%\" | findstr /I /C:\"cmd-hook.cmd\" >nul".to_owned(),
        "if not errorlevel 1 (".to_owned(),
        "  set \"FOUND=\"".to_owned(),
        "  exit /b 1".to_owned(),
        ")".to_owned(),
        "exit /b 0".to_owned(),
    ]);

    let mut hook = lines.join(newline);
    hook.push_str(newline);
    hook
}

fn cmd_match_lines(rules: &RuleSet) -> Vec<String> {
    let trie = build_trie(rules);
    let mut lines = Vec::new();
    for (token, child) in &trie.children {
        if child.terminal && child.children.is_empty() {
            lines.push(format!("if /I \"%ROOT%\"==\"{token}\" goto wrap"));
            continue;
        }
        lines.push(format!(
            "if /I not \"%ROOT%\"==\"{token}\" goto skip_{token}"
        ));
        emit_cmd_checks(child, 2, &mut lines);
        lines.push(format!(":skip_{token}"));
    }
    lines
}

fn emit_cmd_checks(node: &TrieNode, arg_index: usize, lines: &mut Vec<String>) {
    for (token, child) in &node.children {
        if child.terminal {
            lines.push(format!("if /I \"%~{arg_index}\"==\"{token}\" goto wrap"));
            continue;
        }
        let skip = format!("skip_{arg_index}_{token}");
        lines.push(format!(
            "if /I not \"%~{arg_index}\"==\"{token}\" goto {skip}"
        ));
        emit_cmd_checks(child, arg_index + 1, lines);
        lines.push(format!(":{skip}"));
    }
}

fn render_powershell_node(node: &TrieNode, index: usize, indent: usize, lines: &mut Vec<String>) {
    let pad = " ".repeat(indent);

    for (token, child) in &node.children {
        if child.terminal {
            lines.push(format!("{pad}'{token}' {{ return $true }}"));
            continue;
        }

        lines.push(format!("{pad}'{token}' {{"));
        lines.push(format!(
            "{pad}  if ($Argv.Count -lt {}) {{ return $false }}",
            index + 2
        ));
        lines.push(format!("{pad}  switch ([string]$Argv[{}]) {{", index + 1));
        render_powershell_node(child, index + 1, indent + 4, lines);
        lines.push(format!("{pad}  }}"));
        lines.push(format!("{pad}  return $false"));
        lines.push(format!("{pad}}}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_wrappers_pass_the_flag_for_each_shell_family() {
        let rules = RuleSet::from_strs(["cargo test"]).unwrap();
        for shell in [Shell::Bash, Shell::Zsh, Shell::Powershell, Shell::Pwsh] {
            assert!(render_block_with_telegram(shell, &rules, "\n", true).contains("--telegram --"));
            assert!(
                !render_block_with_telegram(shell, &rules, "\n", false).contains("--telegram --")
            );
        }
        assert!(
            render_cmd_hook_with_telegram(&rules, "\r\n", true).contains("--telegram -- %ROOT%")
        );
        assert!(!render_cmd_hook_with_telegram(&rules, "\r\n", false).contains("--telegram --"));
    }
    use crate::init::installer::{END_MARKER, START_MARKER};
    use crate::init::rules::RuleSet;

    fn defaults() -> RuleSet {
        RuleSet::defaults()
    }

    #[test]
    fn posix_block_scopes_rules_and_declares_wrappers() {
        let block = render_block(Shell::Bash, &defaults(), "\n");
        assert!(block.starts_with(START_MARKER));
        assert!(block.trim_end().ends_with(END_MARKER));
        assert!(block.contains("_devnotify_wrapper_enabled() {"));
        assert!(block.contains("case \"${1-}\" in"));
        assert!(block.contains("case \"${2-}\" in"));
        assert!(block.contains("'-h' | '--help' | '-v' | '--version')"));
        assert!(block.contains("_devnotify_should_wrap npm \"$@\""));
        assert!(block.contains("npm() {"));
        assert!(block.contains("command devnotify npm \"$@\""));
        assert!(block.contains("command npm \"$@\""));
        assert!(block.contains("'add' | 'ci' | 'i' | 'install' | 'publish' | 'run' | 'test'"));
        assert!(block.contains("'compose')"));
        assert!(block.contains("case \"${3-}\" in"));
        assert!(!block.contains('*'));
    }

    #[test]
    fn powershell_block_scopes_rules_and_declares_wrappers() {
        let block = render_block(Shell::Pwsh, &defaults(), "\r\n");
        assert!(block.contains("\r\n"));
        assert!(block.contains("function global:npm {"));
        assert!(block.contains("$second -in @('-h', '--help', '-v', '--version')"));
        assert!(block.contains("$argv = @('npm') + $args"));
        assert!(block.contains("switch ([string]$Argv[1]) {"));
        assert!(block.contains("switch ([string]$Argv[2]) {"));
        assert!(block.contains("& $devnotify.Source 'npm' @args"));
        assert!(block.contains("& $target.Source @args"));
    }

    #[test]
    fn cmd_block_registers_doskeys_and_scopes_subcommands() {
        let block = render_block(Shell::Cmd, &defaults(), "\r\n");
        let hook = render_cmd_hook(&defaults(), "\r\n");
        assert!(block.starts_with("@echo off"));
        assert!(block.contains("rem === devnotify start ==="));
        assert!(!block.contains(">>>"));
        assert!(block.contains("doskey npm=\"%HOOK%\" npm $*"));
        assert!(block.contains("doskey make=\"%HOOK%\" make $*"));
        assert!(block.contains(CMD_HOOK_FILE));
        assert!(hook.contains("if /I \"%ROOT%\"==\"make\" goto wrap"));
        assert!(hook.contains("if /I \"%~2\"==\"install\" goto wrap"));
        assert!(hook.contains("if /I not \"%~2\"==\"compose\" goto skip_2_compose"));
        assert!(hook.contains("if /I \"%~3\"==\"up\" goto wrap"));
        assert!(hook.contains("if /I \"%~2\"==\"--help\" goto real"));
        assert!(hook.contains("where.exe"));
    }

    #[test]
    fn empty_rule_set_emits_helpers_only() {
        let block = render_block(Shell::Zsh, &RuleSet::default(), "\n");
        assert!(block.contains("_devnotify_should_wrap() {"));
        assert!(!block.contains("_devnotify_should_wrap \"$@\""));
        assert!(!block.contains("command devnotify"));
    }
}
