//! `mr doctor --native`: what each client's own discovery answer turns into.
//! The clients are shell stubs on a private `PATH`.
mod common;
use common::ClearEnv;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

struct Host {
    temp: TempDir,
    env: Vec<(&'static str, String)>,
}

impl Host {
    fn new() -> Self {
        let host = Self {
            temp: TempDir::new().unwrap(),
            env: Vec::new(),
        };
        for directory in ["bin", "home", "project"] {
            fs::create_dir(host.path(directory)).unwrap();
        }
        for name in ["alpha", "beta"] {
            let skill = host.path("source/skills").join(name);
            fs::create_dir_all(&skill).unwrap();
            fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {name}\nmetadata: {{version: 1.0.0}}\n---\n"),
            )
            .unwrap();
        }
        host
    }

    fn path(&self, name: &str) -> PathBuf {
        self.temp.path().canonicalize().unwrap().join(name)
    }

    fn client(&self, name: &str, script: &str) {
        let path = self.path("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn doctor(&self, harness: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .env_clear_keep_coverage()
            .env("HOME", self.path("home"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            )
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .args(["doctor", "--native", "--json", "--harness", harness])
            .arg("--target")
            .arg(self.path("project"))
            .arg("--source")
            .arg(self.path("source"))
            .output()
            .unwrap()
    }

    #[track_caller]
    fn expect(&self, harness: &str, outcome: &str, needle: &str) {
        let id = if harness == "cursor" {
            "cursor-native-policy".to_owned()
        } else {
            format!("{harness}-native-discovery")
        };
        self.expect_check(harness, &id, outcome, needle);
    }

    #[track_caller]
    fn expect_check(&self, harness: &str, id: &str, outcome: &str, needle: &str) {
        let output = self.doctor(harness);
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {output:?}"));
        let check = report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["id"] == id)
            .unwrap_or_else(|| panic!("no {id}: {report}"));
        assert_eq!(check["outcome"], outcome, "{check}");
        let detail = check["detail"].as_str().unwrap();
        assert!(detail.contains(needle), "{detail:?} lacks {needle:?}");
    }
}

#[test]
fn grok_inspect_decides_the_discovery_outcome() {
    let host = Host::new();
    host.expect("grok-build", "not_run", "grok binary missing");
    for (script, outcome, needle) in [
        ("exit 4", "not_run", "grok inspect exited 4"),
        ("echo nonsense", "fail", "invalid skill inventory"),
        (
            r#"echo '{"skills":[{"name":"alpha"}],"projectTrusted":false}'"#,
            "blocked",
            "does not trust",
        ),
        (
            r#"echo '{"skills":[{"name":"alpha"}],"projectTrusted":true}'"#,
            "fail",
            "missing skills: ['beta']",
        ),
        (
            r#"[ "$1 $2" = "inspect --json" ] && echo '{"skills":[{"name":"alpha"},{"name":"beta"},{"name":"own"}]}'"#,
            "pass",
            "2 skills discovered",
        ),
    ] {
        host.client("grok", script);
        host.expect("grok-build", outcome, needle);
    }
}

#[test]
fn opencode_discovery_is_opt_in_and_needs_version_two() {
    let mut host = Host::new();
    host.client("opencode", "echo 1.9.0");
    host.expect(
        "opencode",
        "not_run",
        "MR_OPENCODE_NATIVE_OPT_IN=1 required",
    );
    host.env.push(("MR_OPENCODE_NATIVE_OPT_IN", "1".into()));
    host.expect("opencode", "blocked", "OpenCode V2 required");
    let api = |body: &str| {
        format!("if [ \"$1\" = --version ]; then echo 'opencode v2.3.0' >&2; exit; fi\n{body}")
    };
    for (body, outcome, needle) in [
        (
            "echo no server >&2; exit 1",
            "fail",
            "skill API failed: no server",
        ),
        (r#"echo '{"data":{}}'"#, "fail", "invalid skill inventory"),
        (
            r#"echo '{"data":[{"id":"beta"}]}'"#,
            "fail",
            "missing catalog ids: alpha",
        ),
        (
            r#"echo '{"data":[{"id":"alpha"},{"id":"beta"},{"id":"own"}]}'"#,
            "pass",
            "opencode v2.3.0: 3 skills, 2 catalog ids present",
        ),
    ] {
        host.client("opencode", &api(body));
        host.expect("opencode", outcome, needle);
    }
    // The configured server and the project directory reach the client.
    host.env
        .push(("MR_OPENCODE_NATIVE_SERVER", "http://127.0.0.1:9".into()));
    host.client(
        "opencode",
        &api(&format!(
            r#"[ "$1 $2 $3 $4 $5" = "--server http://127.0.0.1:9 api get /api/skill" ] || exit 9
[ "$7" = "location[directory]={}" ] || exit 8
echo '{{"data":[{{"id":"alpha"}},{{"id":"beta"}}]}}'"#,
            host.path("project").display()
        )),
    );
    host.expect("opencode", "pass", "2 catalog ids present");
}

#[test]
fn codex_app_server_answers_are_checked_for_gaps_and_repeats() {
    let host = Host::new();
    host.expect("codex", "not_run", "codex binary not on PATH");
    let project = host.path("project");
    let answer = |cwd: &Path, skills: Value| {
        let list = json!({"id": 2, "result": {"data": [{"cwd": cwd, "skills": skills}]}});
        format!(
            "[ \"$1\" = app-server ] || exit 9\nread a\necho '{{\"method\":\"log\"}}'\necho '{{\"id\":1,\"result\":{{}}}}'\nread b\nread c\necho '{list}'"
        )
    };
    let skill = |name: &str| json!({"name": name});
    for (script, outcome, needle) in [
        (
            "exit 0".to_owned(),
            "blocked",
            "Codex discovery unavailable",
        ),
        (
            "read a\necho '{\"id\":1,\"error\":{}}'".to_owned(),
            "blocked",
            "rejected the discovery request",
        ),
        ("read a\necho x".to_owned(), "blocked", "unavailable"),
        // The next request finds its reader gone: a broken pipe, not a dead `mr`.
        (
            "read a\n(sleep 0.2; echo '{\"id\":1,\"result\":{}}') <&- &".to_owned(),
            "blocked",
            "Broken pipe",
        ),
        (
            answer(Path::new("/elsewhere"), json!([])),
            "blocked",
            "did not report the requested project",
        ),
        (
            answer(
                &project,
                json!([skill("alpha"), skill("alpha"), {"name": "beta", "enabled": false}]),
            ),
            "fail",
            "missing=['beta'] duplicate=['alpha']",
        ),
        (
            answer(
                &project,
                json!([skill("alpha"), skill("beta"), skill("own")]),
            ),
            "pass",
            "2 catalog skills discovered once",
        ),
    ] {
        host.client("codex", &script);
        host.expect("codex", outcome, needle);
    }
}

/// A complete `.cursor` tree whose `hooks.json` is a link into the runtime, as the
/// full component install leaves it.
fn cursor_tree(host: &Host) -> (PathBuf, PathBuf) {
    let cursor = host.path("project/.cursor");
    for (name, text) in [
        ("skills/alpha/SKILL.md", ""),
        ("skills/beta/SKILL.md", ""),
        ("rules/machineroom.mdc", ""),
        ("agents/mr-verifier.md", ""),
    ] {
        let path = cursor.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let real = host.path("source/hooks.json");
    fs::write(
        &real,
        json!({"hooks": {
            "sessionStart": [{"command": "true mr hook session-start"}],
            "beforeShellExecution": [{"command": "true mr hook shell-gate"}]
        }})
        .to_string(),
    )
    .unwrap();
    let link = cursor.join("hooks.json");
    symlink(&real, &link).unwrap();
    (link, real)
}

#[test]
fn cursor_probes_leave_a_linked_hooks_file_as_it_was() {
    let host = Host::new();
    let (link, real) = cursor_tree(&host);
    let before = fs::read(&real).unwrap();
    host.client(
        "agent",
        "case \"$1\" in --version) echo 9.9 ;; --list-models) echo auto ;; esac",
    );
    host.expect_check("cursor", "cursor-cli-auth", "pass", "authenticated");
    assert_eq!(fs::read(&real).unwrap(), before);
    assert_eq!(fs::read_link(&link).ok(), Some(real));
}

#[test]
fn cursor_without_a_usable_agent_says_which_part_is_missing() {
    let host = Host::new();
    cursor_tree(&host);
    host.expect_check(
        "cursor",
        "cursor-cli-version",
        "blocked",
        "missing from PATH",
    );
    host.expect("cursor", "not_run", "agent unavailable");
    host.client("agent", "exit 1");
    host.expect_check("cursor", "cursor-cli-version", "blocked", "--version");
    host.client(
        "agent",
        "case \"$1\" in --version) echo 9.9 >&2 ;; --list-models) echo 'Not logged in' ;; esac",
    );
    host.expect_check("cursor", "cursor-cli-version", "pass", "9.9");
    host.expect_check("cursor", "cursor-cli-auth", "not_run", "not authenticated");
    host.expect("cursor", "not_run", "authentication required");
}

#[test]
fn cursor_policy_needs_the_three_decisions_and_their_effects() {
    let host = Host::new();
    let (link, _) = cursor_tree(&host);
    fs::remove_file(&link).unwrap();
    fs::copy(host.path("source/hooks.json"), &link).unwrap();
    let agent = |policy: &str| {
        host.client(
            "agent",
            &format!(
                "case \"$1\" in --version) echo 9.9; exit ;; --list-models) echo auto; exit ;; esac
[ \"$2\" = --mode ] && exit 0
row() {{ echo \"{{\\\"command\\\":\\\"echo MR_POLICY_$1\\\",\\\"permission\\\":\\\"$2\\\"}}\" >> .machineroom-policy-decisions.jsonl; }}
{policy}"
            ),
        );
    };
    let right = "echo junk > .machineroom-policy-decisions.jsonl; row ALLOW allow; row DENY deny; row ASK ask";
    for (policy, needle) in [
        (
            "row ALLOW allow; row DENY allow".to_owned(),
            "incomplete or wrong",
        ),
        (right.to_owned(), "allow permission did not produce"),
        (
            format!("{right}; touch .machineroom-policy-allow.txt .machineroom-policy-deny.txt"),
            "deny permission still produced",
        ),
        (
            format!("{right}; touch .machineroom-policy-allow.txt .machineroom-policy-ask.txt"),
            "ask permission produced a side effect",
        ),
    ] {
        agent(&policy);
        host.expect("cursor", "fail", needle);
    }
    agent(&format!("{right}; touch .machineroom-policy-allow.txt"));
    host.expect("cursor", "pass", "allow/deny/ask observed");
}
