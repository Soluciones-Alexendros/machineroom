//! Contract matrix for `mr hook`: protocol × ordinary / host-mutating / malformed.

use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn mr() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
    command.current_dir(repo());
    command
}

fn run_hook(hook: &str, protocol: &str, stdin: &str) -> (i32, Value, String) {
    let mut child = mr()
        .args(["hook", hook, "--protocol", protocol])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let parsed = serde_json::from_str(&stdout).unwrap_or(Value::Null);
    (output.status.code().unwrap_or(-1), parsed, stdout)
}

fn cursor_command(command: &str) -> String {
    format!(
        r#"{{"command":{}}}"#,
        serde_json::to_string(command).unwrap()
    )
}

fn claude_command(command: &str) -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":{}}}}}"#,
        serde_json::to_string(command).unwrap()
    )
}

fn grok_command(command: &str) -> String {
    format!(
        r#"{{"hookEventName":"pre_tool_use","toolName":"run_terminal_command","toolInput":{{"command":{}}}}}"#,
        serde_json::to_string(command).unwrap()
    )
}

fn permission(protocol: &str, payload: &Value) -> String {
    match protocol {
        "cursor" => payload["permission"].as_str().unwrap_or("").to_owned(),
        "claude" => payload["hookSpecificOutput"]["permissionDecision"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
        "grok-tui" => payload["decision"].as_str().unwrap_or("").to_owned(),
        other => panic!("unknown protocol {other}"),
    }
}

fn envelope(protocol: &str, command: &str) -> String {
    match protocol {
        "cursor" => cursor_command(command),
        "claude" => claude_command(command),
        "grok-tui" => grok_command(command),
        other => panic!("unknown protocol {other}"),
    }
}

#[test]
fn ordinary_commands_are_allowed_on_every_protocol() {
    for protocol in ["cursor", "claude", "grok-tui"] {
        let (code, payload, stdout) =
            run_hook("shell-gate", protocol, &envelope(protocol, "git status"));
        assert_eq!(
            permission(protocol, &payload),
            "allow",
            "{protocol} {stdout}"
        );
        if protocol == "cursor" {
            assert_eq!(code, 0);
        }
    }
}

#[test]
fn host_mutating_commands_are_denied_on_every_protocol() {
    for protocol in ["cursor", "claude", "grok-tui"] {
        let (code, payload, stdout) = run_hook(
            "shell-gate",
            protocol,
            &envelope(protocol, "apt-get upgrade"),
        );
        assert_eq!(
            permission(protocol, &payload),
            "deny",
            "{protocol} {stdout}"
        );
        if protocol != "cursor" {
            assert_eq!(code, 2, "{protocol} deny uses exit 2");
        } else {
            assert_eq!(code, 0);
        }
    }
}

#[test]
fn network_commands_ask_on_every_protocol() {
    for protocol in ["cursor", "claude", "grok-tui"] {
        let (_code, payload, stdout) = run_hook(
            "shell-gate",
            protocol,
            &envelope(protocol, "curl https://example.com"),
        );
        assert_eq!(permission(protocol, &payload), "ask", "{protocol} {stdout}");
    }
}

#[test]
fn malformed_payloads_are_denied_on_every_protocol() {
    for protocol in ["cursor", "claude", "grok-tui"] {
        for stdin in ["", "{not-json", "[]", "null"] {
            let (code, payload, stdout) = run_hook("shell-gate", protocol, stdin);
            assert_eq!(
                permission(protocol, &payload),
                "deny",
                "{protocol} stdin={stdin:?} {stdout}"
            );
            if protocol != "cursor" {
                assert_eq!(code, 2);
            }
        }
    }
}

#[test]
fn cursor_missing_command_is_deny() {
    let (_code, payload, stdout) = run_hook("shell-gate", "cursor", "{}");
    assert_eq!(payload["permission"], "deny", "{stdout}");
}

#[test]
fn tmp_rm_exception_is_allow() {
    let (_code, payload, stdout) = run_hook(
        "shell-gate",
        "cursor",
        &cursor_command("rm -rf /tmp/ai-cursor"),
    );
    assert_eq!(payload["permission"], "allow", "{stdout}");
}

#[test]
fn session_start_emits_protocol_context() {
    let (code, payload, stdout) = run_hook("session-start", "cursor", "{}");
    assert_eq!(code, 0, "{stdout}");
    assert!(
        payload["additional_context"]
            .as_str()
            .unwrap()
            .contains("rule_sha256=")
    );

    let (code, payload, stdout) = run_hook("session-start", "claude", "{}");
    assert_eq!(code, 0, "{stdout}");
    assert_eq!(
        payload["hookSpecificOutput"]["hookEventName"],
        "SessionStart"
    );
    assert!(
        payload["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("rule_sha256=")
    );

    let (code, payload, stdout) = run_hook(
        "route-context",
        "claude",
        r#"{"prompt":"implement the backend API"}"#,
    );
    assert_eq!(code, 0, "{stdout}");
    assert_eq!(
        payload["hookSpecificOutput"]["hookEventName"],
        "UserPromptSubmit"
    );
}

#[test]
fn rust_policy_matches_python_on_matcher_hits() {
    let root = repo();
    let policy = machineroom_runtime::deny_list::load_policy(&root).unwrap();
    let cases = [
        ("apt-get upgrade", "deny"),
        ("curl --version", "allow"),
        ("curl --help", "allow"),
        ("curl https://example.com", "ask"),
        ("wget https://example.com", "ask"),
        ("rm -rf /tmp/machineroom-x", "allow"),
        ("rm -rf /tmp/ai-cursor", "allow"),
        ("rm -rf /tmp/test-cursor /tmp/test-pi", "allow"),
        ("rm -rf /tmp/ai-cursor /etc/passwd", "deny"),
        ("rm -rf /etc", "deny"),
        ("systemctl status", "deny"),
        ("ssh host", "deny"),
        ("sudo pacman -Syu", "deny"),
        ("mkfs.ext4 /dev/sdz", "deny"),
        ("shutdown -h now", "deny"),
        ("iptables -F", "deny"),
    ];
    for (command, expected) in cases {
        let decision = machineroom_runtime::deny_list::decide_command(command, &policy);
        assert_eq!(decision.permission, expected, "{command}");
    }
}
