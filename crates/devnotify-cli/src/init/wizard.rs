//! Interactive `devnotify init` wizard (no arguments given).

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use super::installer;
use super::rules::RuleSet;
use super::{resolve_rules, InitError, InitOptions, Shell};

const MAX_ATTEMPTS: usize = 3;

pub(super) fn run(
    shell: Shell,
    options: &InitOptions,
    interactive: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, InitError> {
    if !interactive {
        return Err(InitError::Usage(format!(
            "`devnotify init` with no arguments needs an interactive terminal; use \
             `devnotify init {shell}` to print the script or \
             `devnotify init {shell} --install` to install it"
        )));
    }

    let (rules, config_path) = resolve_rules(options)?;
    let profile = shell.profile()?;

    writeln!(out, "devnotify init").map_err(write_error)?;
    writeln!(out, "  shell:   {shell}").map_err(write_error)?;
    writeln!(out, "  profile: {}", profile.display()).map_err(write_error)?;
    if let Some(path) = &config_path {
        let state = if path.exists() { "found" } else { "not found" };
        writeln!(out, "  config:  {} ({state})", path.display()).map_err(write_error)?;
    }
    writeln!(out).map_err(write_error)?;

    if rules.is_empty() {
        writeln!(
            out,
            "  No wrapper rules are configured, so nothing would be wrapped."
        )
        .map_err(write_error)?;
    } else {
        writeln!(out, "  Rules (argv prefixes that get wrapped):").map_err(write_error)?;
        for rule in rules.rules() {
            writeln!(out, "    {rule}").map_err(write_error)?;
        }
        writeln!(out).map_err(write_error)?;
        for (sample, wrapped) in examples(&rules) {
            let verdict = if wrapped { "wraps" } else { "passes through" };
            writeln!(out, "    {sample}  ->  {verdict}").map_err(write_error)?;
        }
    }

    writeln!(out).map_err(write_error)?;
    write!(
        out,
        "Install the managed block into {}? [y/N] ",
        profile.display()
    )
    .map_err(write_error)?;
    out.flush().map_err(write_error)?;

    match confirm()? {
        Some(true) => {
            let outcome = installer::install(&profile, shell, &rules)?;
            writeln!(out).map_err(write_error)?;
            if outcome.changed {
                writeln!(
                    out,
                    "Installed in {}. Restart {shell} or source the profile to activate.",
                    outcome.path.display()
                )
                .map_err(write_error)?;
            } else {
                writeln!(out, "{} is already up to date.", outcome.path.display())
                    .map_err(write_error)?;
            }
            if let Some(backup) = outcome.backup {
                writeln!(out, "Backup saved to {}.", backup.display()).map_err(write_error)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(false) => {
            writeln!(out).map_err(write_error)?;
            writeln!(
                out,
                "Nothing installed. Print the script with `devnotify init {shell}` or install \
                 later with `devnotify init {shell} --install`."
            )
            .map_err(write_error)?;
            Ok(ExitCode::SUCCESS)
        }
        None => {
            let _ = writeln!(err, "devnotify: no answer received; nothing installed");
            Ok(ExitCode::from(2))
        }
    }
}

fn confirm() -> Result<Option<bool>, InitError> {
    let stdin = io::stdin();
    let mut input = stdin.lock();

    for _ in 0..MAX_ATTEMPTS {
        let mut line = String::new();
        let read = input.read_line(&mut line).map_err(|error| InitError::Io {
            action: "read",
            path: std::path::PathBuf::from("<stdin>"),
            source: error,
        })?;
        if read == 0 {
            return Ok(None);
        }

        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(Some(true)),
            "n" | "no" => return Ok(Some(false)),
            "" => return Ok(Some(false)),
            _ => continue,
        }
    }

    Ok(None)
}

fn examples(rules: &RuleSet) -> Vec<(String, bool)> {
    let mut samples: Vec<(String, bool)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for rule in rules.rules().iter().take(4) {
        let mut sample: Vec<String> = rule.tokens().to_vec();
        sample.push("example".to_owned());
        let text = sample.join(" ");
        if !seen.contains(&text) {
            seen.push(text.clone());
            samples.push((text, rules.matches(&sample)));
        }
    }

    for root in rules.roots().iter().take(2) {
        let sample = vec![(*root).to_owned()];
        let text = sample.join(" ");
        if !seen.contains(&text) {
            seen.push(text.clone());
            samples.push((text, rules.matches(&sample)));
        }
    }

    samples
}

fn write_error(error: io::Error) -> InitError {
    InitError::Io {
        action: "write",
        path: std::path::PathBuf::from("<stdout>"),
        source: error,
    }
}
