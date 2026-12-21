use super::*;
use serde_json::json;

fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

fn real() -> Value {
    serde_json::from_slice(&fs::read(deny_list_path(repo())).unwrap()).unwrap()
}

fn load(raw: &Value) -> std::result::Result<Policy, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = deny_list_path(dir.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, raw.to_string()).unwrap();
    load_policy(dir.path()).map_err(|error| error.to_string())
}

fn rejects(change: impl FnOnce(&mut Value), message: &str) {
    let mut raw = real();
    change(&mut raw);
    let error = load(&raw).err().expect("policy must be rejected");
    assert!(error.contains(message), "{error:?} lacks {message:?}");
}

fn rm(rest: &str) -> String {
    format!("rm {rest}")
}

#[test]
fn missing_and_malformed_files_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let missing = load_policy(dir.path()).err().unwrap().to_string();
    assert!(missing.starts_with("unreadable deny list"));

    let path = deny_list_path(dir.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{").unwrap();
    let invalid = load_policy(dir.path()).err().unwrap().to_string();
    assert!(invalid.starts_with("invalid JSON"));
}

#[test]
fn every_structural_rule_of_the_policy_is_enforced() {
    rejects(
        |raw| raw["deny"] = json!([]),
        "deny must be a non-empty list",
    );
    rejects(|raw| raw["allow"] = json!([]), "allow must be an object");
    rejects(
        |raw| raw["allow"]["tmpPrefixes"] = json!([]),
        "allow.tmpPrefixes must be a non-empty string list",
    );
    rejects(
        |raw| raw["allow"]["tmpPrefixes"] = json!(["/tmp/", 3]),
        "allow.tmpPrefixes must be a non-empty string list",
    );
    rejects(
        |raw| {
            raw["allow"].as_object_mut().unwrap().remove("tmpPrefixes");
        },
        "allow.tmpPrefixes must be a non-empty string list",
    );
    rejects(
        |raw| raw["allow"]["helpOrVersion"] = json!(" "),
        "allow.helpOrVersion is required",
    );
    rejects(|raw| raw["matcher"] = json!(""), "deny list needs matcher");
    rejects(
        |raw| {
            raw["deny"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id": "x", "pattern": "y"}))
        },
        "rule needs id, pattern and message",
    );
    rejects(
        |raw| {
            raw["deny"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id": "x", "pattern": "(", "message": "m"}))
        },
        "invalid regex",
    );
    rejects(
        |raw| {
            raw["deny"]
                .as_array_mut()
                .unwrap()
                .retain(|rule| rule["id"] != RM_RF_RULE)
        },
        "must keep the 'rm-rf' rule",
    );
    rejects(
        |raw| raw["network"] = json!(null),
        "rule needs id, pattern and message",
    );
    rejects(|raw| raw["matcher"] = json!("("), "invalid regex");
}

#[test]
fn posix_split_follows_shell_quoting() {
    assert_eq!(
        posix_split(r#"rm -rf '/tmp/a b' "/tmp/c\"d" /tmp/e\ f"#).unwrap(),
        ["rm", "-rf", "/tmp/a b", "/tmp/c\"d", "/tmp/e f"]
    );
    assert_eq!(posix_split("  a   b  ").unwrap(), ["a", "b"]);
    assert!(posix_split("'unterminated").is_none());
    assert!(posix_split("\"unterminated").is_none());
    assert!(posix_split("trailing\\").is_none());
    assert!(posix_split("\"trailing\\").is_none());
}

#[test]
fn normalize_posix_resolves_dots() {
    assert_eq!(normalize_posix("/tmp/./a//b/"), "/tmp/a/b");
    assert_eq!(normalize_posix("/tmp/a/../b"), "/tmp/b");
    assert_eq!(normalize_posix("/../etc"), "/etc");
    assert_eq!(normalize_posix("../a/.."), "..");
    assert_eq!(normalize_posix("a/.."), ".");
    assert_eq!(normalize_posix("../../a"), "../../a");
}

#[test]
fn rm_rf_exception_is_confined_to_plain_tmp_paths() {
    let policy = load_policy(repo()).unwrap();
    for allowed in [
        rm("-rf /tmp/machineroom-a"),
        rm("-fr /tmp/machineroom-a /tmp/machineroom-b"),
    ] {
        assert!(rm_rf_only_allowed_tmp(&allowed, &policy), "{allowed}");
        assert_eq!(decide_command(&allowed, &policy).permission, "allow");
    }
    for denied in [
        rm("-rf /tmp/machineroom-a; ls"),
        rm("-rf '/tmp/machineroom-a"),
        rm("-rf"),
        rm("-r /tmp/machineroom-a"),
        rm("-rf machineroom-a"),
        rm("-rf /tmp/machineroom-a/../../etc"),
        rm("-rf /home/user"),
    ] {
        assert!(!rm_rf_only_allowed_tmp(&denied, &policy), "{denied}");
    }
    assert_eq!(
        decide_command(&rm("-rf /home/user"), &policy).permission,
        "deny"
    );
}

#[test]
fn decisions_cover_every_branch() {
    let policy = load_policy(repo()).unwrap();
    let outside = decide_command("ls -la", &policy);
    assert_eq!(outside.permission, "allow");
    assert!(
        outside
            .user_message
            .contains("outside the host/network matcher")
    );
    assert_eq!(decide_command("curl --help", &policy).permission, "allow");
    let network = decide_command("curl https://example.test", &policy);
    assert_eq!(network.permission, "ask");
    assert!(
        network
            .user_message
            .starts_with("Network shell requires confirmation")
    );
    let long = format!("curl https://example.test/{}", "x".repeat(300));
    assert_eq!(
        decide_command(&long, &policy).user_message.chars().count(),
        "Network shell requires confirmation: ".chars().count() + 120
    );
}

#[test]
fn deny_decision_and_ask_keep_messages() {
    let decision = deny_decision("user", "agent");
    assert_eq!(
        (
            decision.permission,
            decision.user_message.as_str(),
            decision.agent_message.as_str()
        ),
        ("deny", "user", "agent")
    );
    assert_eq!(
        ask("cmd", "why").user_message,
        "Shell gate matched; confirm: cmd"
    );
}
