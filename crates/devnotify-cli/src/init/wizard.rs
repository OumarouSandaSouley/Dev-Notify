//! Interactive `devnotify init` wizard (no arguments given).
//!
//! A short welcome explains the setup. Arrow-key menus then pick one or more
//! shells and the tools to wrap. Confirming the tools installs each profile, or
//! updates it when a setup is already there.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dialoguer::theme::ColorfulTheme;
use dialoguer::MultiSelect;

use super::installer;
use super::rules::{Rule, RuleSet};
use super::{resolve_rules, InitError, InitOptions, Shell};

struct Family {
    root: &'static str,
    description: &'static str,
    details: &'static str,
}

const FAMILIES: &[Family] = &[
    Family {
        root: "npm",
        description: "Node.js packages",
        details: "install, i, ci, add, run, test, publish",
    },
    Family {
        root: "pnpm",
        description: "pnpm packages",
        details: "install, i, ci, add, run, test, publish",
    },
    Family {
        root: "yarn",
        description: "Yarn packages",
        details: "install, i, ci, add, run, test, publish",
    },
    Family {
        root: "cargo",
        description: "Rust",
        details: "build, test, run, check, clippy, bench, install",
    },
    Family {
        root: "docker",
        description: "images and Compose",
        details: "build, pull, push, compose up, compose build, compose pull",
    },
    Family {
        root: "make",
        description: "Makefiles",
        details: "any target",
    },
];

const CUSTOM_LABEL: &str = "Other commands from your config (kept as configured)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Family(&'static str),
    Custom,
}

struct ToolChoice {
    kind: ToolKind,
    label: String,
    checked: bool,
}

pub(super) fn run(
    detected: Option<Shell>,
    options: &InitOptions,
    interactive: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, InitError> {
    if !interactive {
        let hint = detected
            .map(|shell| shell.name().to_owned())
            .unwrap_or_else(|| "<shell>".to_owned());
        return Err(InitError::Usage(format!(
            "`devnotify init` with no arguments needs an interactive terminal; use \
             `devnotify init {hint}` to print the script or \
             `devnotify init {hint} --install` to install it"
        )));
    }

    let (resolved, _) = resolve_rules(options)?;
    let theme = ColorfulTheme::default();
    let choices = tool_choices(&resolved);
    let shells = detected_shell_choices();
    if shells.is_empty() {
        return Err(InitError::Usage(format!(
            "could not detect a shell; pass one explicitly: {}",
            super::SUPPORTED_SHELLS
        )));
    }
    let saved_shells = super::config::saved_shells()?;
    let mut shell_checks: Vec<bool> = shells
        .iter()
        .map(|(shell, _)| match &saved_shells {
            Some(tokens) => tokens.iter().any(|token| token == shell.token()),
            None => true,
        })
        .collect();

    write_welcome(err)?;

    loop {
        let labels: Vec<&str> = shells.iter().map(|(_, label)| *label).collect();
        let Some(picked) = choose_many(
            &theme,
            "Which shells should DevNotify set up?",
            &labels,
            &shell_checks,
        )?
        else {
            return cancelled(None, err);
        };
        if picked.is_empty() {
            writeln!(err, "Select at least one shell.").map_err(write_error)?;
            writeln!(err).map_err(write_error)?;
            continue;
        }
        for (index, checked) in shell_checks.iter_mut().enumerate() {
            *checked = picked.contains(&index);
        }

        let mut targets: Vec<(Shell, &'static str, PathBuf)> = Vec::new();
        let mut failed = false;
        for index in &picked {
            let (shell, label) = shells[*index];
            match shell.profile() {
                Ok(path) => targets.push((shell, label, path)),
                Err(error) => {
                    writeln!(err, "devnotify: {error}").map_err(write_error)?;
                    failed = true;
                }
            }
        }
        if failed {
            writeln!(err).map_err(write_error)?;
            continue;
        }

        writeln!(err).map_err(write_error)?;
        writeln!(err, "Shells:").map_err(write_error)?;
        for (_, label, path) in &targets {
            writeln!(err, "  {label}").map_err(write_error)?;
            writeln!(err, "    {}", path.display()).map_err(write_error)?;
        }
        writeln!(err).map_err(write_error)?;

        let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
        let defaults: Vec<bool> = choices.iter().map(|choice| choice.checked).collect();
        let Some(picked_tools) = choose_many(
            &theme,
            "Which tools should notify you when they finish?",
            &labels,
            &defaults,
        )?
        else {
            return cancelled(Some(targets[0].0), err);
        };
        let selected: Vec<ToolKind> = picked_tools
            .iter()
            .map(|index| choices[*index].kind)
            .collect();
        writeln!(err, "Tools: {}", tool_summary(&selected)).map_err(write_error)?;
        for (shell, _, profile) in &targets {
            install_selected(*shell, profile, &resolved, &selected, out)?;
        }
        if selected.is_empty() {
            writeln!(
                out,
                "No tools were selected, so commands will not notify yet."
            )
            .map_err(write_error)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
}

fn write_welcome(err: &mut dyn Write) -> Result<(), InitError> {
    writeln!(err, "Welcome to devnotify init").map_err(write_error)?;
    writeln!(err).map_err(write_error)?;
    writeln!(
        err,
        "DevNotify tells you when a command finishes, even if this window is in the background."
    )
    .map_err(write_error)?;
    writeln!(
        err,
        "This setup teaches your shell to do that for commands such as npm install or cargo test,"
    )
    .map_err(write_error)?;
    writeln!(
        err,
        "without typing devnotify first. A plain command, such as npm or cargo on its own, stays normal."
    )
    .map_err(write_error)?;
    writeln!(err).map_err(write_error)?;
    writeln!(
        err,
        "Your choices are saved in the shell's startup file. Run init again whenever you want to update that setup."
    )
    .map_err(write_error)?;
    writeln!(err).map_err(write_error)?;
    writeln!(
        err,
        "Arrow keys move, space toggles a shell or a tool, enter confirms, escape cancels."
    )
    .map_err(write_error)?;
    writeln!(err).map_err(write_error)?;
    Ok(())
}

fn install_selected(
    shell: Shell,
    profile: &Path,
    resolved: &RuleSet,
    selected: &[ToolKind],
    out: &mut dyn Write,
) -> Result<ExitCode, InitError> {
    let rules = rules_for_selection(resolved, selected);
    let outcome = installer::install(profile, shell, &rules)?;
    let window = shell_window(shell);
    writeln!(out).map_err(write_error)?;
    if outcome.changed && outcome.backup.is_some() {
        writeln!(
            out,
            "Updated {}. Open a new {window} window to use it.",
            outcome.path.display()
        )
        .map_err(write_error)?;
    } else if outcome.changed {
        writeln!(
            out,
            "Installed in {}. Open a new {window} window to use it.",
            outcome.path.display()
        )
        .map_err(write_error)?;
    } else {
        writeln!(out, "{} is already up to date.", outcome.path.display()).map_err(write_error)?;
    }
    if let Some(backup) = outcome.backup {
        writeln!(out, "Backup saved to {}.", backup.display()).map_err(write_error)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn cancelled(shell: Option<Shell>, err: &mut dyn Write) -> Result<ExitCode, InitError> {
    let hint = shell.map(shell_token).unwrap_or("<shell>");
    let _ = writeln!(err, "devnotify: cancelled; nothing installed");
    let _ = writeln!(
        err,
        "Print the script with `devnotify init {hint}` or install later with \
         `devnotify init {hint} --install`."
    );
    Ok(ExitCode::from(2))
}

fn choose_many(
    theme: &ColorfulTheme,
    prompt: &str,
    items: &[&str],
    defaults: &[bool],
) -> Result<Option<Vec<usize>>, InitError> {
    let result = MultiSelect::with_theme(theme)
        .with_prompt(prompt)
        .items(items)
        .defaults(defaults)
        .report(false)
        .interact_opt();
    menu_result(result)
}

fn menu_result<T>(result: Result<Option<T>, dialoguer::Error>) -> Result<Option<T>, InitError> {
    match result {
        Ok(value) => Ok(value),
        Err(dialoguer::Error::IO(error)) if error.kind() == io::ErrorKind::Interrupted => Ok(None),
        Err(dialoguer::Error::IO(error)) if error.kind() == io::ErrorKind::NotConnected => {
            Err(InitError::Usage(
                "`devnotify init` with no arguments needs an interactive terminal; use \
                 `devnotify init <shell>` to print the script or \
                 `devnotify init <shell> --install` to install it"
                    .to_owned(),
            ))
        }
        Err(dialoguer::Error::IO(error)) => Err(InitError::Io {
            action: "read",
            path: PathBuf::from("<stdin>"),
            source: error,
        }),
    }
}

fn shell_catalog() -> Vec<(Shell, &'static str)> {
    let mut shells = Vec::new();
    if cfg!(windows) {
        shells.push((Shell::Powershell, "PowerShell (Windows PowerShell)"));
        shells.push((Shell::Pwsh, "pwsh (PowerShell 7)"));
        shells.push((Shell::Cmd, "cmd (Command Prompt)"));
    }
    shells.push((Shell::Bash, "bash (~/.bashrc)"));
    shells.push((Shell::Zsh, "zsh (~/.zshrc)"));
    if !cfg!(windows) {
        shells.push((Shell::Powershell, "PowerShell (Windows PowerShell)"));
        shells.push((Shell::Pwsh, "pwsh (PowerShell 7)"));
    }
    shells
}

fn detected_shell_choices() -> Vec<(Shell, &'static str)> {
    shells_for(|shell| super::shell_is_available(shell))
}

fn shells_for(available: impl Fn(Shell) -> bool) -> Vec<(Shell, &'static str)> {
    shell_catalog()
        .into_iter()
        .filter(|(shell, _)| available(*shell))
        .collect()
}

fn shell_window(shell: Shell) -> &'static str {
    match shell {
        Shell::Cmd => "Command Prompt",
        Shell::Powershell => "PowerShell",
        Shell::Pwsh => "PowerShell 7",
        Shell::Bash => "bash",
        Shell::Zsh => "zsh",
    }
}

fn tool_summary(selected: &[ToolKind]) -> String {
    if selected.is_empty() {
        return "none".to_owned();
    }
    selected
        .iter()
        .map(|kind| match kind {
            ToolKind::Family(root) => *root,
            ToolKind::Custom => "other config commands",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn shell_token(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash => "bash",
        Shell::Zsh => "zsh",
        Shell::Powershell => "powershell",
        Shell::Pwsh => "pwsh",
        Shell::Cmd => "cmd",
    }
}

fn tool_choices(resolved: &RuleSet) -> Vec<ToolChoice> {
    let mut choices: Vec<ToolChoice> = FAMILIES
        .iter()
        .map(|family| ToolChoice {
            kind: ToolKind::Family(family.root),
            label: format!(
                "{} ({}: {})",
                family.root, family.description, family.details
            ),
            checked: resolved
                .rules()
                .iter()
                .any(|rule| rule.root() == family.root),
        })
        .collect();
    if has_custom_rules(resolved) {
        choices.push(ToolChoice {
            kind: ToolKind::Custom,
            label: CUSTOM_LABEL.to_owned(),
            checked: true,
        });
    }
    choices
}

/// Built-in rules for each selected family, plus custom config rules when kept.
fn rules_for_selection(resolved: &RuleSet, selected: &[ToolKind]) -> RuleSet {
    let defaults = RuleSet::defaults();
    let mut rules: Vec<Rule> = Vec::new();
    for kind in selected {
        match kind {
            ToolKind::Family(root) => {
                rules.extend(
                    defaults
                        .rules()
                        .iter()
                        .filter(|rule| rule.root() == *root)
                        .cloned(),
                );
            }
            ToolKind::Custom => {
                rules.extend(
                    resolved
                        .rules()
                        .iter()
                        .filter(|rule| !is_family(rule.root()))
                        .cloned(),
                );
            }
        }
    }
    RuleSet::from_rules(rules)
}

fn has_custom_rules(resolved: &RuleSet) -> bool {
    resolved.rules().iter().any(|rule| !is_family(rule.root()))
}

fn is_family(root: &str) -> bool {
    FAMILIES.iter().any(|family| family.root == root)
}

fn write_error(error: io::Error) -> InitError {
    InitError::Io {
        action: "write",
        path: PathBuf::from("<stdout>"),
        source: error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(rules: &RuleSet) -> Vec<String> {
        rules.rules().iter().map(ToString::to_string).collect()
    }

    #[test]
    fn defaults_check_every_family_and_hide_custom() {
        let choices = tool_choices(&RuleSet::defaults());
        assert_eq!(choices.len(), FAMILIES.len());
        assert!(choices.iter().all(|choice| choice.checked));
        assert!(choices
            .iter()
            .all(|choice| matches!(choice.kind, ToolKind::Family(_))));
    }

    #[test]
    fn config_checks_only_present_families_and_offers_custom() {
        let resolved = RuleSet::from_strs(["cargo build", "gradle test"]).unwrap();
        let choices = tool_choices(&resolved);
        let checked: Vec<&str> = choices
            .iter()
            .filter(|choice| choice.checked)
            .map(|choice| match choice.kind {
                ToolKind::Family(root) => root,
                ToolKind::Custom => "custom",
            })
            .collect();
        assert_eq!(checked, ["cargo", "custom"]);
        assert!(choices.iter().any(|choice| choice.label.contains("Rust:")));
        assert_eq!(choices.len(), FAMILIES.len() + 1);
    }

    #[test]
    fn selected_family_installs_every_builtin_rule_for_that_root() {
        let resolved = RuleSet::from_strs(["npm install"]).unwrap();
        let rules = rules_for_selection(&resolved, &[ToolKind::Family("npm")]);
        let rendered = render(&rules);
        assert!(rendered.contains(&"npm install".to_owned()));
        assert!(rendered.contains(&"npm publish".to_owned()));
        assert!(rendered.iter().all(|rule| rule.starts_with("npm ")));
        assert_eq!(rendered.len(), npm_default_count());
    }

    #[test]
    fn custom_rules_are_kept_only_when_selected() {
        let resolved = RuleSet::from_strs(["npm install", "gradle test", "make *"]).unwrap();
        let with_custom =
            rules_for_selection(&resolved, &[ToolKind::Family("make"), ToolKind::Custom]);
        assert_eq!(render(&with_custom), ["gradle test", "make"]);

        let without_custom = rules_for_selection(&resolved, &[ToolKind::Family("make")]);
        assert_eq!(render(&without_custom), ["make"]);
    }

    #[test]
    fn empty_selection_wraps_nothing() {
        let resolved = RuleSet::from_strs(["gradle test"]).unwrap();
        let rules = rules_for_selection(&resolved, &[]);
        assert!(rules.is_empty());
    }

    #[test]
    fn tool_labels_describe_the_command_and_list_subcommands() {
        let choices = tool_choices(&RuleSet::defaults());
        for rule in RuleSet::defaults().rules() {
            let label = choices
                .iter()
                .find(|choice| matches!(choice.kind, ToolKind::Family(root) if root == rule.root()))
                .expect("family")
                .label
                .as_str();
            let detail = if rule.tokens().len() == 1 {
                "any target".to_owned()
            } else {
                rule.tokens()[1..].join(" ")
            };
            assert!(label.contains(&detail), "{label} should mention {detail}");
            assert!(label.contains('(') && label.ends_with(')'));
        }
        if shell_catalog()
            .iter()
            .any(|(shell, _)| *shell == Shell::Cmd)
        {
            let shells = shells_for(|shell| shell == Shell::Cmd);
            assert_eq!(shells.len(), 1);
            assert_eq!(shells[0].1, "cmd (Command Prompt)");
        }
    }

    #[test]
    fn only_available_shells_are_offered_and_all_start_checked() {
        let shells = shells_for(|shell| matches!(shell, Shell::Bash | Shell::Pwsh));
        let offered: Vec<Shell> = shells.iter().map(|(shell, _)| *shell).collect();
        let expected: Vec<Shell> = shell_catalog()
            .into_iter()
            .map(|(shell, _)| shell)
            .filter(|shell| matches!(shell, Shell::Bash | Shell::Pwsh))
            .collect();
        assert_eq!(offered, expected);
        assert_eq!(offered.len(), 2);
        assert!(vec![true; shells.len()].into_iter().all(|checked| checked));
        assert!(shells_for(|_| false).is_empty());
    }

    fn npm_default_count() -> usize {
        RuleSet::defaults()
            .rules()
            .iter()
            .filter(|rule| rule.root() == "npm")
            .count()
    }
}
