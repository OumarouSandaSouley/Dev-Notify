//! Wrapper rule parsing, normalization, and prefix matching.
//!
//! A rule is an argv prefix: `npm install` wraps `npm install` and
//! `npm install express`, but not bare `npm`. An optional trailing `*` is
//! accepted as an explicit "and any arguments after" marker.

use std::collections::BTreeSet;
use std::fmt;

/// Maximum number of tokens a single rule may contain.
pub const MAX_RULE_TOKENS: usize = 8;

/// Flags that are always passed through to the real command.
///
/// Generated scripts encode the same flags. [`RuleSet::matches`] is the tested
/// in-process contract and is not called while installing.
#[cfg_attr(not(test), allow(dead_code))]
pub const PASSTHROUGH_FLAGS: [&str; 4] = ["-h", "--help", "-v", "--version"];

/// Error raised while parsing a rule string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError(pub String);

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RuleError {}

/// One argv-prefix wrapper rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rule {
    tokens: Vec<String>,
}

impl Rule {
    /// Parses `raw` into a rule, rejecting globs, regex, and unsafe tokens.
    pub fn parse(raw: &str) -> Result<Self, RuleError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(RuleError("rule cannot be empty".to_owned()));
        }

        let mut tokens: Vec<String> = trimmed.split_whitespace().map(str::to_owned).collect();

        match tokens.as_slice() {
            [only] if only == "*" => {
                return Err(RuleError(
                    "a rule cannot be only '*'; name at least the command".to_owned(),
                ));
            }
            [.., last] if last == "*" => {
                tokens.pop();
            }
            _ => {}
        }

        if tokens.len() > MAX_RULE_TOKENS {
            return Err(RuleError(format!(
                "rule '{raw}' has more than {MAX_RULE_TOKENS} tokens"
            )));
        }

        for token in &tokens {
            validate_token(raw, token)?;
        }

        Ok(Self { tokens })
    }

    /// Literal tokens matched against the start of argv.
    #[must_use]
    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }

    /// First token, used as the wrapper function name.
    #[must_use]
    pub fn root(&self) -> &str {
        &self.tokens[0]
    }

    /// Returns `true` when `argv` starts with this rule's tokens.
    #[must_use]
    pub fn matches(&self, argv: &[&str]) -> bool {
        self.tokens.len() <= argv.len()
            && self
                .tokens
                .iter()
                .zip(argv.iter())
                .all(|(token, arg)| token == arg)
    }

    fn matches_rule(&self, other: &Self) -> bool {
        let other: Vec<&str> = other.tokens.iter().map(String::as_str).collect();
        self.matches(&other)
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.tokens.join(" "))
    }
}

fn validate_token(raw: &str, token: &str) -> Result<(), RuleError> {
    if token.contains('*') {
        return Err(RuleError(format!(
            "rule '{raw}' may only use '*' as a trailing token"
        )));
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-' | '@'))
    {
        return Err(RuleError(format!(
            "rule '{raw}' contains unsupported character(s) in '{token}'; \
             use letters, digits, '_', '.', '+', '-', or '@'"
        )));
    }
    if token.starts_with('-') || token.starts_with('+') || token.starts_with('@') {
        return Err(RuleError(format!(
            "rule '{raw}' token '{token}' cannot start with a symbol"
        )));
    }
    Ok(())
}

/// Normalized, ordered set of wrapper rules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleSet {
    rules: Vec<Rule>,
}

impl RuleSet {
    /// Built-in default rules.
    #[must_use]
    pub fn defaults() -> Self {
        let raw = [
            "npm install",
            "npm i",
            "npm ci",
            "npm add",
            "npm run",
            "npm test",
            "npm publish",
            "pnpm install",
            "pnpm i",
            "pnpm ci",
            "pnpm add",
            "pnpm run",
            "pnpm test",
            "pnpm publish",
            "yarn install",
            "yarn i",
            "yarn ci",
            "yarn add",
            "yarn run",
            "yarn test",
            "yarn publish",
            "cargo build",
            "cargo test",
            "cargo run",
            "cargo check",
            "cargo clippy",
            "cargo bench",
            "cargo install",
            "docker build",
            "docker pull",
            "docker push",
            "docker compose up",
            "docker compose build",
            "docker compose pull",
            "make *",
        ];
        let rules: Vec<Rule> = raw
            .iter()
            .map(|rule| Rule::parse(rule).expect("built-in rule is valid"))
            .collect();
        Self::from_rules(rules)
    }

    /// Normalizes `rules`: drops exact duplicates and rules already covered by
    /// a shorter prefix rule, then sorts for deterministic output.
    #[must_use]
    pub fn from_rules(rules: impl IntoIterator<Item = Rule>) -> Self {
        let mut normalized: Vec<Rule> = Vec::new();
        for rule in rules {
            if normalized
                .iter()
                .any(|existing| existing.matches_rule(&rule))
            {
                continue;
            }
            normalized.retain(|existing| !rule.matches_rule(existing));
            normalized.push(rule);
        }
        normalized.sort();
        Self { rules: normalized }
    }

    /// Parses raw rule strings and normalizes them.
    pub fn from_strs<I, S>(rules: I) -> Result<Self, RuleError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let parsed = rules
            .into_iter()
            .map(|rule| Rule::parse(rule.as_ref()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::from_rules(parsed))
    }

    /// Rules in normalized order.
    #[must_use]
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// `true` when no command will be wrapped.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Sorted, deduplicated first tokens; one wrapper function per root.
    #[must_use]
    pub fn roots(&self) -> Vec<&str> {
        let roots: BTreeSet<&str> = self.rules.iter().map(Rule::root).collect();
        roots.into_iter().collect()
    }

    /// Applies the full matching contract, including universal passthrough.
    ///
    /// Passthrough is checked on the first argument after the command, so
    /// `npm --help` never wraps while `npm install --help` still does.
    /// Generated scripts encode this themselves; the method stays as the
    /// tested in-process contract.
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn matches(&self, argv: &[String]) -> bool {
        if argv.is_empty() {
            return false;
        }
        if argv
            .get(1)
            .is_some_and(|arg| PASSTHROUGH_FLAGS.contains(&arg.as_str()))
        {
            return false;
        }
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        self.rules.iter().any(|rule| rule.matches(&argv))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefix_and_optional_trailing_wildcard() {
        assert_eq!(
            Rule::parse("npm install").unwrap().tokens(),
            ["npm", "install"]
        );
        assert_eq!(Rule::parse("make *").unwrap().tokens(), ["make"]);
        assert_eq!(
            Rule::parse("  docker   compose   up  ").unwrap().tokens(),
            ["docker", "compose", "up"]
        );
    }

    #[test]
    fn rejects_invalid_rules() {
        for raw in [
            "",
            "   ",
            "*",
            "npm * install",
            "npm install?",
            "npm install*",
        ] {
            assert!(Rule::parse(raw).is_err(), "expected '{raw}' to be rejected");
        }
        assert!(Rule::parse("npm -h").is_err());
        assert!(Rule::parse("../../evil").is_err());
    }

    #[test]
    fn matches_argv_prefixes_only() {
        let rule = Rule::parse("npm install").unwrap();
        assert!(rule.matches(&["npm", "install"]));
        assert!(rule.matches(&["npm", "install", "express"]));
        assert!(!rule.matches(&["npm"]));
        assert!(!rule.matches(&["npm", "installx"]));
        assert!(!rule.matches(&["npm", "run", "install"]));
    }

    #[test]
    fn normalization_drops_covered_rules_and_sorts() {
        let set =
            RuleSet::from_strs(["npm install", "npm install", "npm", "cargo build", "make *"])
                .unwrap();
        let rendered: Vec<String> = set.rules().iter().map(ToString::to_string).collect();
        assert_eq!(rendered, ["cargo build", "make", "npm"]);
        assert_eq!(set.roots(), ["cargo", "make", "npm"]);
    }

    #[test]
    fn rule_set_honors_universal_passthrough() {
        let set = RuleSet::defaults();
        let argv = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(set.matches(&argv(&["npm", "install", "express"])));
        assert!(!set.matches(&argv(&["npm"])));
        assert!(set.matches(&argv(&["npm", "run", "build"])));
        assert!(!set.matches(&argv(&["npm", "--help"])));
        assert!(!set.matches(&argv(&["npm", "-v"])));
        assert!(set.matches(&argv(&["npm", "install", "--help"])));
        assert!(set.matches(&argv(&["make"])));
        assert!(set.matches(&argv(&["make", "release"])));
        assert!(!set.matches(&argv(&["make", "--version"])));
    }
}
