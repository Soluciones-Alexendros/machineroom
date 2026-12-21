//! Shared shell-gate policy loaded from `extensions/machineroom/deny-list.json`.
//!
//! Decision order matches `tools/execution/deny_list.py`: deny (except `rm-rf`),
//! the `/tmp` exception, the `rm-rf` deny, outbound network ask, then ask for
//! anything the matcher forwarded. Commands that miss the matcher are allowed
//! so Claude and Grok TUI can gate every Bash call with the same engine.

use crate::Result;
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

const DENY_LIST: &str = "extensions/machineroom/deny-list.json";
const RM_RF_RULE: &str = "rm-rf";
const SHELL_COMPOSITION: &str = r"[;&|`\n\r<>$()*?\[\]{}~\\]";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decision {
    pub permission: &'static str,
    pub user_message: String,
    pub agent_message: String,
}

struct Rule {
    id: String,
    pattern: Regex,
    message: String,
}

pub struct Policy {
    deny: Vec<Rule>,
    network: Rule,
    help_or_version: Regex,
    tmp_prefixes: Vec<String>,
    rm_rf: Regex,
    matcher: Regex,
    composition: Regex,
}

pub fn deny_list_path(root: &Path) -> PathBuf {
    root.join(DENY_LIST)
}

fn compile(pattern: &str, case_insensitive: bool) -> Result<Regex> {
    regex::RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .build()
        .map_err(|error| format!("invalid regex {pattern:?}: {error}").into())
}

fn rule(raw: &Value) -> Result<Rule> {
    let id = raw["id"].as_str().unwrap_or("").trim().to_owned();
    let pattern = raw["pattern"].as_str().unwrap_or("");
    let message = raw["message"].as_str().unwrap_or("").trim().to_owned();
    if id.is_empty() || pattern.is_empty() || message.is_empty() {
        return Err(format!("rule needs id, pattern and message: {raw}").into());
    }
    Ok(Rule {
        pattern: compile(pattern, true)?,
        id,
        message,
    })
}

pub fn load_policy(root: &Path) -> Result<Policy> {
    let path = deny_list_path(root);
    let raw: Value = serde_json::from_slice(
        &fs::read(&path)
            .map_err(|error| format!("unreadable deny list: {}: {error}", path.display()))?,
    )
    .map_err(|error| format!("invalid JSON in {}: {error}", path.display()))?;
    let deny_raw = raw["deny"]
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or("deny must be a non-empty list")?;
    let allow = raw["allow"].as_object().ok_or("allow must be an object")?;
    let prefixes = allow
        .get("tmpPrefixes")
        .and_then(Value::as_array)
        .ok_or("allow.tmpPrefixes must be a non-empty string list")?;
    if prefixes.is_empty() || prefixes.iter().any(|item| !item.is_string()) {
        return Err("allow.tmpPrefixes must be a non-empty string list".into());
    }
    let help = allow
        .get("helpOrVersion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("allow.helpOrVersion is required")?;
    let matcher = raw["matcher"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("deny list needs matcher")?;
    let deny = deny_raw.iter().map(rule).collect::<Result<Vec<_>>>()?;
    let rm_rf = deny
        .iter()
        .find(|item| item.id == RM_RF_RULE)
        .ok_or("deny list must keep the 'rm-rf' rule for the /tmp exception")?
        .pattern
        .clone();
    Ok(Policy {
        deny,
        network: rule(&raw["network"])?,
        help_or_version: compile(help, false)?,
        tmp_prefixes: prefixes
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        rm_rf,
        matcher: compile(matcher, true)?,
        composition: compile(SHELL_COMPOSITION, false)?,
    })
}

fn deny(command: &str, message: &str) -> Decision {
    Decision {
        permission: "deny",
        user_message: format!(
            "Blocked host-mutating or privileged shell: {}",
            truncate(command, 120)
        ),
        agent_message: message.to_owned(),
    }
}

fn allow() -> Decision {
    let message = "Allowed by the shell gate: command matches an explicit exception.";
    Decision {
        permission: "allow",
        user_message: message.to_owned(),
        agent_message: message.to_owned(),
    }
}

fn ask(command: &str, agent_message: &str) -> Decision {
    Decision {
        permission: "ask",
        user_message: format!("Shell gate matched; confirm: {}", truncate(command, 120)),
        agent_message: agent_message.to_owned(),
    }
}

fn truncate(command: &str, max: usize) -> String {
    command.chars().take(max).collect()
}

/// Split like Python's `shlex.split`: only ASCII blanks separate words, and an
/// empty quoted word is still a word.
fn posix_split(command: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut chars = command.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\' {
                    current.push(chars.next()?);
                } else {
                    current.push(ch);
                }
            }
            Some(_) => return None,
            None => {
                if matches!(ch, ' ' | '\t' | '\r' | '\n') {
                    if in_word {
                        tokens.push(std::mem::take(&mut current));
                    }
                    in_word = false;
                    continue;
                }
                in_word = true;
                match ch {
                    '\'' | '"' => quote = Some(ch),
                    '\\' => current.push(chars.next()?),
                    _ => current.push(ch),
                }
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if in_word {
        tokens.push(current);
    }
    Some(tokens)
}

fn normalize_posix(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.last().is_some_and(|last| *last != "..") {
                parts.pop();
            } else if !absolute {
                parts.push(part);
            }
            continue;
        }
        parts.push(part);
    }
    let joined = parts.join("/");
    if absolute {
        // POSIX and Python's `normpath` keep exactly two leading slashes.
        let root = if path.starts_with("//") && !path.starts_with("///") {
            "//"
        } else {
            "/"
        };
        format!("{root}{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

fn rm_rf_only_allowed_tmp(command: &str, policy: &Policy) -> bool {
    if policy.composition.is_match(command) {
        return false;
    }
    let Some(tokens) = posix_split(command) else {
        return false;
    };
    if tokens.len() < 3 || tokens[0] != "rm" || !matches!(tokens[1].as_str(), "-rf" | "-fr") {
        return false;
    }
    tokens[2..].iter().all(|raw| {
        raw.starts_with('/')
            && !raw.split('/').any(|part| part == "..")
            && policy
                .tmp_prefixes
                .iter()
                .any(|prefix| normalize_posix(raw).starts_with(prefix))
    })
}

pub fn decide_command(command: &str, policy: &Policy) -> Decision {
    if !policy.matcher.is_match(command) {
        let message = "Allowed by the shell gate: command is outside the host/network matcher.";
        return Decision {
            permission: "allow",
            user_message: message.to_owned(),
            agent_message: message.to_owned(),
        };
    }
    for rule in &policy.deny {
        if rule.id != RM_RF_RULE && rule.pattern.is_match(command) {
            return deny(command, &rule.message);
        }
    }
    if rm_rf_only_allowed_tmp(command, policy) {
        return allow();
    }
    if policy.rm_rf.is_match(command) {
        let message = policy
            .deny
            .iter()
            .find(|rule| rule.id == RM_RF_RULE)
            .map(|rule| rule.message.as_str())
            .unwrap_or("rm -rf is denied outside the approved /tmp prefixes.");
        return deny(command, message);
    }
    if policy.network.pattern.is_match(command) {
        if policy.help_or_version.is_match(command) && !policy.composition.is_match(command) {
            return allow();
        }
        return Decision {
            permission: "ask",
            user_message: format!(
                "Network shell requires confirmation: {}",
                truncate(command, 120)
            ),
            agent_message: policy.network.message.clone(),
        };
    }
    ask(
        command,
        "Command matched the host/network matcher. Prefer run_registered; ask the operator.",
    )
}

pub fn deny_decision(user_message: &str, agent_message: &str) -> Decision {
    Decision {
        permission: "deny",
        user_message: user_message.to_owned(),
        agent_message: agent_message.to_owned(),
    }
}
