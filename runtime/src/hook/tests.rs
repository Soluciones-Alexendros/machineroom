use super::*;

fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn parse_err(values: &[&str]) -> String {
    match parse_args(&args(values)) {
        Ok(_) => panic!("{values:?} must be rejected"),
        Err(error) => error.to_string(),
    }
}

fn gate(protocol: Protocol, raw: &str) -> Decision {
    gate_decision(protocol, raw, repo(), Instant::now())
}

#[test]
fn parse_args_accepts_every_hook_and_protocol() {
    let cases = [
        (
            "session-start",
            "claude",
            Hook::SessionStart,
            Protocol::Claude,
        ),
        (
            "route-context",
            "grok-tui",
            Hook::RouteContext,
            Protocol::GrokTui,
        ),
        ("shell-gate", "cursor", Hook::ShellGate, Protocol::Cursor),
    ];
    for (hook, protocol, want_hook, want_protocol) in cases {
        let request = parse_args(&args(&["--protocol", protocol, hook])).unwrap();
        assert_eq!(request.hook, want_hook);
        assert_eq!(request.protocol, want_protocol);
    }
}

#[test]
fn parse_args_rejects_malformed_invocations() {
    let cases: [(&[&str], &str); 7] = [
        (&["shell-gate"], "missing --protocol"),
        (&["--protocol", "claude"], "missing hook name"),
        (&["shell-gate", "--protocol"], "--protocol requires a value"),
        (
            &["shell-gate", "--protocol", "vim"],
            "unknown hook protocol 'vim'",
        ),
        (&["deploy", "--protocol", "claude"], "unknown hook 'deploy'"),
        (
            &["shell-gate", "--verbose"],
            "unknown hook flag '--verbose'",
        ),
        (
            &["shell-gate", "route-context", "--protocol", "claude"],
            "unexpected hook argument 'route-context'",
        ),
    ];
    for (values, message) in cases {
        let error = parse_err(values);
        assert!(
            error.contains(message),
            "{values:?}: {error:?} lacks {message:?}"
        );
    }
}

#[test]
fn parse_object_treats_blank_as_empty_and_rejects_non_objects() {
    assert_eq!(parse_object("  \n"), Some(json!({})));
    assert_eq!(parse_object(r#"{"a":1}"#), Some(json!({"a": 1})));
    assert_eq!(parse_object("[1,2]"), None);
    assert_eq!(parse_object("not json"), None);
}

#[test]
fn rule_path_prefers_checkout_rule_over_installed_rule() {
    let dir = tempfile::tempdir().unwrap();
    let installed = dir.path().join("rules/machineroom.mdc");
    assert_eq!(rule_path(dir.path()), installed);
    let checkout = dir.path().join(".cursor/rules/machineroom.mdc");
    fs::create_dir_all(checkout.parent().unwrap()).unwrap();
    fs::write(&checkout, "rule").unwrap();
    assert_eq!(rule_path(dir.path()), checkout);
}

#[test]
fn session_context_reports_digest_or_fallback() {
    let dir = tempfile::tempdir().unwrap();
    assert!(session_context(dir.path()).starts_with("machineroom contract unavailable"));
    let rule = dir.path().join("rules/machineroom.mdc");
    fs::create_dir_all(rule.parent().unwrap()).unwrap();
    fs::write(&rule, "rule").unwrap();
    let digest = format!("{:x}", Sha256::digest(b"rule"));
    let context = session_context(dir.path());
    assert!(
        context.ends_with(&format!("rule_sha256={}", &digest[..16])),
        "{context}"
    );
}

#[test]
fn session_summary_tolerates_short_digest() {
    assert!(session_summary("abc").ends_with("rule_sha256=abc"));
}

#[test]
fn prompt_text_reads_prompt_then_message() {
    assert_eq!(prompt_text(&json!({"prompt": "p", "message": "m"})), "p");
    assert_eq!(prompt_text(&json!({"message": "m"})), "m");
    assert_eq!(prompt_text(&json!({"prompt": 3})), "");
    assert_eq!(prompt_text(&json!({})), "");
}

#[test]
fn extract_command_cursor_reads_top_level_command() {
    let cursor = Protocol::Cursor;
    assert_eq!(
        extract_command(cursor, &json!({"command": "ls"})).as_deref(),
        Some("ls")
    );
    assert_eq!(extract_command(cursor, &json!({"command": 1})), None);
}

#[test]
fn extract_command_claude_filters_non_shell_tools() {
    let claude = Protocol::Claude;
    let bash = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
    assert_eq!(extract_command(claude, &bash).as_deref(), Some("ls"));
    let camel = json!({"toolName": "bash", "toolInput": {"command": "pwd"}});
    assert_eq!(extract_command(claude, &camel).as_deref(), Some("pwd"));
    let implicit = json!({"tool_input": {"command": "id"}});
    assert_eq!(extract_command(claude, &implicit).as_deref(), Some("id"));
    let edit = json!({"tool_name": "Edit", "tool_input": {"file_path": "x"}});
    assert_eq!(extract_command(claude, &edit).as_deref(), Some(""));
    assert_eq!(extract_command(claude, &json!({"tool_name": "Bash"})), None);
}

#[test]
fn extract_command_grok_accepts_shell_aliases_and_fallbacks() {
    let grok = Protocol::GrokTui;
    for tool in ["Bash", "bash", "run_terminal_command", "Shell", "shell"] {
        let payload = json!({"toolName": tool, "toolInput": {"command": "ls"}});
        assert_eq!(
            extract_command(grok, &payload).as_deref(),
            Some("ls"),
            "{tool}"
        );
    }
    let snake = json!({"tool_name": "shell", "tool_input": {"command": "pwd"}});
    assert_eq!(extract_command(grok, &snake).as_deref(), Some("pwd"));
    let bare = json!({"command": "id"});
    assert_eq!(extract_command(grok, &bare).as_deref(), Some("id"));
    let other = json!({"toolName": "read_file", "command": "ls"});
    assert_eq!(extract_command(grok, &other).as_deref(), Some(""));
    assert_eq!(extract_command(grok, &json!({"toolName": "bash"})), None);
}

#[test]
fn gate_denies_invalid_or_incomplete_payloads() {
    let cases = [
        (Protocol::Claude, "not json", "invalid JSON"),
        (Protocol::Cursor, "", "invalid JSON"),
        (Protocol::Cursor, "{}", "missing command field"),
        (
            Protocol::Cursor,
            r#"{"command": 7}"#,
            "command must be a string",
        ),
        (
            Protocol::Claude,
            r#"{"tool_name": "Bash"}"#,
            "missing command field",
        ),
        (Protocol::GrokTui, "[]", "invalid JSON"),
    ];
    for (protocol, raw, message) in cases {
        let decision = gate(protocol, raw);
        assert_eq!(decision.permission, "deny", "{protocol:?} {raw:?}");
        assert!(
            decision.user_message.contains(message),
            "{protocol:?} {raw:?}: {:?}",
            decision.user_message
        );
    }
}

#[test]
fn gate_allows_non_shell_tools_outside_cursor() {
    for protocol in [Protocol::Claude, Protocol::GrokTui] {
        let raw = r#"{"tool_name": "Edit", "toolName": "Edit"}"#;
        let decision = gate(protocol, raw);
        assert_eq!(decision.permission, "allow", "{protocol:?}");
        assert!(decision.agent_message.contains("outside the shell gate"));
    }
}

#[test]
fn gate_classifies_shell_commands_with_the_real_policy() {
    let safe = gate(Protocol::Cursor, r#"{"command": "git status"}"#);
    assert_eq!(safe.permission, "allow", "{:?}", safe.agent_message);
    let raw = json!({"tool_name": "Bash", "tool_input": {"command": "sudo reboot"}});
    let denied = gate(Protocol::Claude, &raw.to_string());
    assert_eq!(denied.permission, "deny", "{:?}", denied.agent_message);
}

#[test]
fn classify_denies_when_budget_is_exhausted() {
    let started = Instant::now().checked_sub(GATE_BUDGET * 2).unwrap();
    let decision = classify(repo(), "git status", started);
    assert_eq!(decision.permission, "deny");
    assert!(decision.user_message.contains("internal timeout"));
}

#[test]
fn classify_denies_when_policy_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let decision = classify(dir.path(), "git status", Instant::now());
    assert_eq!(decision.permission, "deny");
    assert!(decision.user_message.contains("policy unavailable"));
}
