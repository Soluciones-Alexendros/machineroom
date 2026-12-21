//! Claude doctor levels A/B/C and `mr run` / `mr-mcp` parity after a native install.
use machineroom_runtime::doctor::{self, Options};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    project: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "mr-claude-doctor-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("source");
        let project = root.join("project");
        let home = root.join("home");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&home).unwrap();
        let repo = repo_root();
        for name in [
            "package.json",
            ".cursor-plugin/plugin.json",
            "skills",
            "rendered",
            "extensions",
            ".cursor",
        ] {
            let from = repo.join(name);
            if from.is_dir() {
                copy_tree(&from, &source.join(name));
            } else {
                fs::create_dir_all(source.join(name).parent().unwrap()).unwrap();
                fs::copy(&from, source.join(name)).unwrap();
            }
        }
        fs::create_dir_all(source.join("bin")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_mr"), source.join("bin/mr")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_mr-mcp"), source.join("bin/mr-mcp")).unwrap();
        let fixture = Self {
            root,
            source,
            project,
            home,
        };
        fixture.install();
        fixture
    }

    fn install(&self) {
        let report = machineroom_runtime::harness::install::install(
            &machineroom_runtime::harness::install::Request {
                harness: "claude-code".into(),
                source: self.source.clone(),
                repo: self.project.clone(),
                user: false,
                home: Some(self.home.clone()),
                components: machineroom_runtime::harness::install::Components::Full,
                dry_run: false,
            },
        )
        .unwrap();
        assert_eq!(report["status"], "ok", "{report}");
    }

    fn options(&self) -> Options {
        Options {
            harness: "claude-code".into(),
            target: self.project.clone(),
            source: Some(self.source.clone()),
            home: Some(self.home.clone()),
            config_home: Some(self.home.join(".config")),
            ..Options::default()
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn by_id<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["id"] == id)
        .unwrap_or_else(|| panic!("missing {id} in {report}"))
}

#[test]
fn claude_doctor_passes_a_healthy_install_and_fails_a_broken_digest() {
    let fixture = Fixture::new();
    let (report, code) = doctor::report(&fixture.options()).unwrap();
    assert_eq!(code, 0, "{report}");
    assert_eq!(by_id(&report, "claude-code-skill-links")["outcome"], "pass");
    assert_eq!(by_id(&report, "claude-code-settings")["outcome"], "pass");
    assert_eq!(by_id(&report, "claude-code-shell-gate")["level"], "C");
    assert_eq!(by_id(&report, "claude-code-shell-gate")["outcome"], "pass");

    fs::write(
        fixture.project.join(".claude/skills/role-linux/SKILL.md"),
        "tampered\n",
    )
    .unwrap();
    let (report, code) = doctor::report(&fixture.options()).unwrap();
    assert_eq!(code, 1, "{report}");
    assert_eq!(by_id(&report, "claude-code-skill-links")["outcome"], "fail");
}

#[test]
fn claude_doctor_fails_when_foreign_settings_are_overwritten() {
    let fixture = Fixture::new();
    let settings = fixture.project.join(".claude/settings.json");
    let mut document: Value =
        serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    document["permissions"] = serde_json::json!({"allow": ["Bash"]});
    fs::write(&settings, serde_json::to_string_pretty(&document).unwrap()).unwrap();
    let (report, code) = doctor::report(&fixture.options()).unwrap();
    assert_eq!(code, 1, "{report}");
    let settings = by_id(&report, "claude-code-settings");
    assert_eq!(settings["outcome"], "fail");
    assert!(
        settings["detail"]
            .as_str()
            .unwrap()
            .contains("foreign settings"),
        "{settings}"
    );
}

#[test]
fn claude_native_discovery_is_not_run_without_the_binary() {
    let fixture = Fixture::new();
    let mut options = fixture.options();
    options.native = true;
    let path = fixture.root.join("empty-path");
    fs::create_dir_all(&path).unwrap();
    // The report reads PATH from the process. A child keeps the assertion honest.
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("PATH", &path)
        .env("HOME", &fixture.home)
        .env("XDG_CONFIG_HOME", fixture.home.join(".config"))
        .args([
            "doctor",
            "--harness",
            "claude-code",
            "--native",
            "--json",
            "--target",
        ])
        .arg(&fixture.project)
        .arg("--source")
        .arg(&fixture.source)
        .arg("--home")
        .arg(&fixture.home)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let native = by_id(&report, "claude-code-native-discovery");
    assert_eq!(native["outcome"], "not_run");
    assert!(
        native["detail"]
            .as_str()
            .unwrap()
            .contains("claude binary not on PATH"),
        "{native}"
    );
}

#[test]
fn claude_native_discovery_reads_the_client_project_skill_count() {
    let fixture = Fixture::new();
    let bin = fixture.root.join("stub-bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("claude");
    let skills = fixture.project.join(".claude/skills");
    let count = fs::read_dir(&skills).unwrap().count();
    fs::write(
        &stub,
        format!(
            "#!/bin/sh\nlog=\"\"\nwhile [ \"$#\" -gt 0 ]; do\n  if [ \"$1\" = --debug-file ]; then log=\"$2\"; shift 2; continue; fi\n  shift\ndone\nprintf '%s\\n' 'Loading skills from: project=[{}]' 'Loaded {count} unique skills (project: {count}, user: 0)' > \"$log\"\n",
            skills.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &fixture.home)
        .env("XDG_CONFIG_HOME", fixture.home.join(".config"))
        .args([
            "doctor",
            "--harness",
            "claude-code",
            "--native",
            "--json",
            "--target",
        ])
        .arg(&fixture.project)
        .arg("--source")
        .arg(&fixture.source)
        .arg("--home")
        .arg(&fixture.home)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        by_id(&report, "claude-code-native-discovery")["outcome"],
        "pass",
        "{report}"
    );
}

#[test]
fn claude_native_discovery_accepts_user_skills_when_started_from_home() {
    let fixture = Fixture::new();
    let bin = fixture.root.join("stub-bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("claude");
    let skills = fixture.project.join(".claude/skills");
    let count = fs::read_dir(&skills).unwrap().count();
    fs::write(
        &stub,
        format!(
            "#!/bin/sh\nlog=\"\"\nwhile [ \"$#\" -gt 0 ]; do\n  if [ \"$1\" = --debug-file ]; then log=\"$2\"; shift 2; continue; fi\n  shift\ndone\nprintf '%s\\n' 'Loading skills from: managed=/etc/claude-code/.claude/skills, user={}, project=[]' 'Loaded {count} unique skills ({count} unconditional, managed: 0, user: {count}, project: 0)' > \"$log\"\n",
            skills.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &fixture.home)
        .env("XDG_CONFIG_HOME", fixture.home.join(".config"))
        .args([
            "doctor",
            "--harness",
            "claude-code",
            "--native",
            "--json",
            "--target",
        ])
        .arg(&fixture.project)
        .arg("--source")
        .arg(&fixture.source)
        .arg("--home")
        .arg(&fixture.home)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        by_id(&report, "claude-code-native-discovery")["outcome"],
        "pass",
        "{report}"
    );
}

fn detail_of(fixture: &Fixture, id: &str) -> (String, String) {
    let (report, _) = doctor::report(&fixture.options()).unwrap();
    let check = by_id(&report, id);
    let text = |key: &str| check[key].as_str().unwrap().to_owned();
    (text("outcome"), text("detail"))
}

fn manifest_path(fixture: &Fixture) -> PathBuf {
    fixture
        .project
        .join(".claude")
        .join(machineroom_runtime::harness::install::MANIFEST)
}

#[test]
fn claude_settings_check_names_what_is_wrong_with_each_merge() {
    let fixture = Fixture::new();
    let path = manifest_path(&fixture);
    let healthy = fs::read_to_string(&path).unwrap();
    let original: Value = serde_json::from_str(&healthy).unwrap();
    let broken = fixture.root.join("broken.json");
    fs::write(&broken, "{}").unwrap();
    let record = original["settings"][0].clone();
    let with = |key: &str, value: Value| {
        let mut record = record.clone();
        record[key] = value;
        serde_json::json!([record])
    };
    for (settings, expected) in [
        (serde_json::json!([]), "missing from manifest"),
        (serde_json::json!([{}]), "settings path missing"),
        (
            with("path", fixture.root.join("gone.json").to_str().into()),
            "missing settings file",
        ),
        (
            with("path", broken.to_str().into()),
            "owned settings key missing",
        ),
    ] {
        let mut manifest = original.clone();
        manifest["settings"] = settings;
        fs::write(&path, manifest.to_string()).unwrap();
        let (outcome, detail) = detail_of(&fixture, "claude-code-settings");
        assert_eq!(outcome, "fail", "{detail}");
        assert!(detail.contains(expected), "{detail} / {expected}");
    }
    fs::write(&path, healthy).unwrap();
    assert_eq!(detail_of(&fixture, "claude-code-settings").0, "pass");
}

#[test]
fn claude_shell_gate_check_runs_the_installed_handler() {
    let fixture = Fixture::new();
    let path = fixture.project.join(".claude/settings.json");
    let healthy = fs::read_to_string(&path).unwrap();
    let id = "claude-code-shell-gate";
    let with_command = |command: &str| {
        let mut document: Value = serde_json::from_str(&healthy).unwrap();
        for group in document["hooks"]["PreToolUse"].as_array_mut().unwrap() {
            for handler in group["hooks"].as_array_mut().unwrap() {
                handler["command"] = command.into();
            }
        }
        document.to_string()
    };
    // A gate that allows everything must not pass the diagnosis.
    let lax = fixture.root.join("lax-gate");
    fs::write(
        &lax,
        "#!/bin/sh\ncat >/dev/null\necho '{\"hookSpecificOutput\":{\"permissionDecision\":\"allow\"}}'\n",
    )
    .unwrap();
    fs::set_permissions(&lax, fs::Permissions::from_mode(0o755)).unwrap();
    for (settings, expected) in [
        ("not json".to_owned(), "not JSON"),
        ("{}".to_owned(), "handler missing"),
        (with_command(""), "incomplete"),
        (with_command("/nonexistent/mr"), "allow: No such file"),
        (
            with_command(lax.to_str().unwrap()),
            "deny: decision=allow exit=0, expected deny/2",
        ),
    ] {
        fs::write(&path, settings).unwrap();
        let (outcome, detail) = detail_of(&fixture, id);
        assert_eq!(outcome, "fail", "{detail}");
        assert!(detail.contains(expected), "{detail} / {expected}");
    }
    fs::remove_file(&path).unwrap();
    let (outcome, detail) = detail_of(&fixture, id);
    assert_eq!(outcome, "fail");
    assert!(detail.contains("missing .claude/settings.json"), "{detail}");

    let mut manifest: Value =
        serde_json::from_str(&fs::read_to_string(manifest_path(&fixture)).unwrap()).unwrap();
    manifest["components"] = "skills".into();
    fs::write(manifest_path(&fixture), manifest.to_string()).unwrap();
    assert_eq!(detail_of(&fixture, id).0, "not_applicable");
}

#[test]
fn claude_native_discovery_explains_an_unusable_answer() {
    let fixture = Fixture::new();
    let bin = fixture.root.join("stub-bin");
    fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("claude");
    let skills = fixture.project.join(".claude/skills");
    let own = format!("project=[{}]", skills.display());
    for (lines, exit, outcome, expected) in [
        ("", 7, "blocked", "exited 7: no session".to_owned()),
        ("", 0, "blocked", "project skills directory".to_owned()),
        (
            "project=[/elsewhere/skills]",
            0,
            "fail",
            "from /elsewhere/skills, expected".to_owned(),
        ),
        (own.as_str(), 0, "blocked", "project skill count".to_owned()),
        (
            &format!("{own}\nLoaded 1 unique skills (user: 400, project: 1)"),
            0,
            "fail",
            "discovered 1 project skills".to_owned(),
        ),
    ] {
        fs::write(
            &stub,
            format!(
                "#!/bin/sh\n[ \"$2\" = --debug-file ] || exit 9\ncat > \"$3\" <<'LOG'\n{lines}\nLOG\necho 'no session' >&2\nexit {exit}\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_mr"))
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("HOME", &fixture.home)
            .env("XDG_CONFIG_HOME", fixture.home.join(".config"))
            .args(["doctor", "--harness", "claude-code", "--native", "--json"])
            .arg("--target")
            .arg(&fixture.project)
            .arg("--source")
            .arg(&fixture.source)
            .arg("--home")
            .arg(&fixture.home)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let native = by_id(&report, "claude-code-native-discovery");
        assert_eq!(native["outcome"], outcome, "{native}");
        let detail = native["detail"].as_str().unwrap();
        assert!(detail.contains(&expected), "{detail} / {expected}");
    }
    let left = fs::read_dir(&fixture.home)
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
        .filter(|name| name.starts_with("mr-claude-discovery-"))
        .count();
    assert_eq!(left, 0, "the probe must not leave its log in HOME");
}

#[test]
fn claude_install_keeps_mr_run_and_mcp_blocked_contract() {
    let fixture = Fixture::new();
    let cli = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["run", "not-a-registered-operation", "--repo"])
        .arg(&fixture.project)
        .output()
        .unwrap();
    assert_eq!(cli.status.code(), Some(3), "{cli:?}");
    let body: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(body["outcome"], "blocked", "{body}");

    let mut child = Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
        .arg("--repo")
        .arg(&fixture.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |stdin: &mut std::process::ChildStdin, message: Value| {
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    rpc(
        &mut stdin,
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
    );
    writeln!(
        stdin,
        "{}",
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let denied = rpc(
        &mut stdin,
        serde_json::json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"run_registered","arguments":{"operation":"not-a-registered-operation"}}
        }),
    );
    let outcome = denied["result"]["structuredContent"]["outcome"]
        .as_str()
        .or_else(|| denied["result"]["content"][0]["text"].as_str())
        .unwrap_or("");
    assert!(
        outcome.contains("blocked") || denied["error"].is_object(),
        "{denied}"
    );
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
}
