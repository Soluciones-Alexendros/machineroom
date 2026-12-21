//! Native harness hooks: one policy, three protocol codecs.
//!
//! `mr hook session-start|route-context|shell-gate --protocol claude|grok-tui|cursor`
//! reads the client payload on stdin and writes the client decision on stdout.
//! The shell gate is fail-closed. Session hooks stay non-blocking.

use crate::Result;
use crate::deny_list::{self, Decision};
use crate::router::{self, Options as RouteOptions};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const GATE_BUDGET: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Protocol {
    Claude,
    GrokTui,
    Cursor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hook {
    SessionStart,
    RouteContext,
    ShellGate,
}

pub struct Request {
    pub hook: Hook,
    pub protocol: Protocol,
}

impl Protocol {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "claude" => Ok(Self::Claude),
            "grok-tui" => Ok(Self::GrokTui),
            "cursor" => Ok(Self::Cursor),
            other => Err(format!("unknown hook protocol '{other}'").into()),
        }
    }
}

impl Hook {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "session-start" => Ok(Self::SessionStart),
            "route-context" => Ok(Self::RouteContext),
            "shell-gate" => Ok(Self::ShellGate),
            other => Err(format!("unknown hook '{other}'").into()),
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Request> {
    let mut hook = None;
    let mut protocol = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--protocol" => {
                let value = iter.next().ok_or("--protocol requires a value")?;
                protocol = Some(Protocol::parse(value)?);
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown hook flag '{other}'").into());
            }
            other if hook.is_none() => hook = Some(Hook::parse(other)?),
            other => return Err(format!("unexpected hook argument '{other}'").into()),
        }
    }
    Ok(Request {
        hook: hook.ok_or("missing hook name")?,
        protocol: protocol.ok_or("missing --protocol")?,
    })
}

fn payload_root() -> Result<PathBuf> {
    let cwd = env::current_dir()?;
    if deny_list::deny_list_path(&cwd).is_file() {
        return Ok(cwd);
    }
    if let Ok(exe) = env::current_exe()
        && let Some(runtime) = exe.parent().and_then(Path::parent)
        && deny_list::deny_list_path(runtime).is_file()
    {
        return Ok(runtime.to_path_buf());
    }
    let mut cursor = cwd.as_path();
    while let Some(parent) = cursor.parent() {
        if deny_list::deny_list_path(parent).is_file() {
            return Ok(parent.to_path_buf());
        }
        cursor = parent;
    }
    Err("deny list not found: expected a checkout or installed runtime".into())
}

fn rule_path(root: &Path) -> PathBuf {
    let checkout = root.join(".cursor/rules/machineroom.mdc");
    if checkout.is_file() {
        return checkout;
    }
    root.join("rules/machineroom.mdc")
}

fn read_stdin() -> Result<String> {
    let mut raw = String::new();
    io::stdin().read_to_string(&mut raw)?;
    Ok(raw)
}

fn parse_object(raw: &str) -> Option<Value> {
    if raw.trim().is_empty() {
        return Some(json!({}));
    }
    serde_json::from_str::<Value>(raw)
        .ok()
        .filter(Value::is_object)
}

fn rule_digest(path: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn session_summary(digest: &str) -> String {
    format!(
        "Machineroom contract (SSOT: docs/contracts/execution-contract.md): \
         Spanish with the operator, technical ids in English. Product mutation only via \
         tools/execution run_registered; allowed-tools is not authorization. Never call a \
         skip, missing dependency or not_run a PASS. Routing and phases: repo AGENTS.md. \
         Skill authoring: fleet docs/STANDARD.md. rule_sha256={}",
        &digest[..16.min(digest.len())]
    )
}

fn session_context(root: &Path) -> String {
    match rule_digest(&rule_path(root)) {
        Ok(digest) => session_summary(&digest),
        Err(_) => "machineroom contract unavailable; read .cursor/rules/machineroom.mdc".into(),
    }
}

fn prompt_text(payload: &Value) -> String {
    payload
        .get("prompt")
        .or_else(|| payload.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn route_context_text(root: &Path, text: &str) -> String {
    let repo = env::current_dir().unwrap_or_else(|_| root.to_path_buf());
    let catalog = if repo.join("skills").is_dir() {
        None
    } else {
        Some(root.to_path_buf())
    };
    match router::route(
        text,
        &RouteOptions {
            repo,
            catalog,
            context: true,
            top: 3,
        },
    ) {
        Ok(report) => {
            let names: Vec<&str> = report["results"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row["name"].as_str())
                .collect();
            if names.is_empty() {
                "Context routing: no catalog match; do not auto-select a skill.".into()
            } else {
                format!(
                    "Context routing (deterministic, not probabilistic): {}",
                    names.join(", ")
                )
            }
        }
        Err(_) => "Context routing: no catalog match; do not auto-select a skill.".into(),
    }
}

fn extract_command(protocol: Protocol, payload: &Value) -> Option<String> {
    match protocol {
        Protocol::Cursor => payload
            .get("command")
            .and_then(Value::as_str)
            .map(str::to_owned),
        Protocol::Claude => {
            let tool = payload
                .get("tool_name")
                .or_else(|| payload.get("toolName"))
                .and_then(Value::as_str)
                .unwrap_or("Bash");
            if !matches!(tool, "Bash" | "bash") {
                return Some(String::new());
            }
            payload
                .get("tool_input")
                .or_else(|| payload.get("toolInput"))
                .and_then(|input| input.get("command"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        }
        Protocol::GrokTui => {
            let tool = payload
                .get("toolName")
                .or_else(|| payload.get("tool_name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !tool.is_empty()
                && !matches!(
                    tool,
                    "Bash" | "bash" | "run_terminal_command" | "Shell" | "shell"
                )
            {
                return Some(String::new());
            }
            payload
                .get("toolInput")
                .or_else(|| payload.get("tool_input"))
                .and_then(|input| input.get("command"))
                .and_then(Value::as_str)
                .or_else(|| payload.get("command").and_then(Value::as_str))
                .map(str::to_owned)
        }
    }
}

fn classify(root: &Path, command: &str, started: Instant) -> Decision {
    if started.elapsed() > GATE_BUDGET {
        return deny_list::deny_decision(
            "Shell gate: internal timeout.",
            "shell-gate classification exceeded the internal budget; denied.",
        );
    }
    match deny_list::load_policy(root) {
        Ok(policy) => deny_list::decide_command(command, &policy),
        Err(error) => deny_list::deny_decision(
            "Shell gate: policy unavailable.",
            &format!("{error}. Denied; fix the deny list or use run_registered."),
        ),
    }
}

fn gate_decision(protocol: Protocol, raw: &str, root: &Path, started: Instant) -> Decision {
    let Some(payload) = parse_object(raw) else {
        return deny_list::deny_decision(
            "Shell gate: invalid JSON on stdin.",
            "shell-gate stdin was empty or invalid JSON; denied.",
        );
    };
    if protocol == Protocol::Cursor && raw.trim().is_empty() {
        return deny_list::deny_decision(
            "Shell gate: invalid JSON on stdin.",
            "beforeShellExecution stdin was empty or invalid JSON; denied.",
        );
    }
    if protocol == Protocol::Cursor {
        match payload.get("command") {
            None => {
                return deny_list::deny_decision(
                    "Shell gate: missing command field.",
                    "beforeShellExecution payload lacked command; denied. Do not invent a command.",
                );
            }
            Some(value) if !value.is_string() => {
                return deny_list::deny_decision(
                    "Shell gate: command must be a string.",
                    "beforeShellExecution command was not a string; denied.",
                );
            }
            Some(_) => {}
        }
    }
    let Some(command) = extract_command(protocol, &payload) else {
        return deny_list::deny_decision(
            "Shell gate: missing command field.",
            "shell-gate payload lacked a command string; denied.",
        );
    };
    if command.is_empty() && protocol != Protocol::Cursor {
        return Decision {
            permission: "allow",
            user_message: "Non-shell tool call is outside the shell gate.".into(),
            agent_message: "Non-shell tool call is outside the shell gate.".into(),
        };
    }
    classify(root, &command, started)
}

fn write_session(protocol: Protocol, context: &str) {
    write_context(protocol, "SessionStart", context);
}

fn write_route(protocol: Protocol, context: &str) {
    let event = match protocol {
        Protocol::Claude => "UserPromptSubmit",
        Protocol::Cursor | Protocol::GrokTui => "SessionStart",
    };
    write_context(protocol, event, context);
}

fn write_context(protocol: Protocol, event: &str, context: &str) {
    let payload = match protocol {
        Protocol::Cursor => json!({ "additional_context": context }),
        Protocol::Claude | Protocol::GrokTui => json!({
            "hookSpecificOutput": {
                "hookEventName": event,
                "additionalContext": context
            }
        }),
    };
    println!("{payload}");
}

fn write_gate(protocol: Protocol, decision: &Decision) -> i32 {
    match protocol {
        Protocol::Cursor => {
            println!(
                "{}",
                json!({
                    "permission": decision.permission,
                    "user_message": decision.user_message,
                    "agent_message": decision.agent_message
                })
            );
            0
        }
        Protocol::Claude => {
            println!(
                "{}",
                json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": decision.permission,
                        "permissionDecisionReason": decision.agent_message
                    }
                })
            );
            if decision.permission == "deny" { 2 } else { 0 }
        }
        Protocol::GrokTui => {
            println!(
                "{}",
                json!({
                    "decision": decision.permission,
                    "reason": decision.agent_message
                })
            );
            if decision.permission == "deny" { 2 } else { 0 }
        }
    }
}

pub fn run(request: Request) -> Result<i32> {
    let started = Instant::now();
    let raw = read_stdin().unwrap_or_default();
    let root = match payload_root() {
        Ok(root) => root,
        Err(error) if request.hook == Hook::ShellGate => {
            return Ok(write_gate(
                request.protocol,
                &deny_list::deny_decision(
                    "Shell gate: policy engine unavailable.",
                    &format!("{error}. Denied; fix the runtime payload."),
                ),
            ));
        }
        Err(_) => {
            write_session(
                request.protocol,
                "machineroom contract unavailable; read .cursor/rules/machineroom.mdc",
            );
            return Ok(0);
        }
    };
    match request.hook {
        Hook::SessionStart => {
            write_session(request.protocol, &session_context(&root));
            Ok(0)
        }
        Hook::RouteContext => {
            let payload = parse_object(&raw).unwrap_or_else(|| json!({}));
            write_route(
                request.protocol,
                &route_context_text(&root, &prompt_text(&payload)),
            );
            Ok(0)
        }
        Hook::ShellGate => Ok(write_gate(
            request.protocol,
            &gate_decision(request.protocol, &raw, &root, started),
        )),
    }
}
