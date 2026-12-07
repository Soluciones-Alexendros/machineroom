use machineroom_runtime::{doctor_fast, release, status, validate_release};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[test]
fn development_validation_forwards_flags_and_exit_status() {
    let temp = Scratch::new();
    fs::write(
        temp.0.join("run-validation.sh"),
        "test \"$1\" = --check-index && test \"$2\" = --skip-pytest || exit 2\nexit 1\n",
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["validate", "--development", "--root"])
        .arg(&temp.0)
        .args(["--check-index", "--skip-pytest"])
        .status()
        .unwrap();
    assert_eq!(result.code(), Some(1));
}

#[test]
fn native_audit_plan_runs_without_python_and_writes_outside_the_repo() {
    let temp = Scratch::new();
    let repo = temp.0.join("repo");
    let state = temp.0.join("state");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(repo.join(".github/workflows")).unwrap();
    for file in [
        "README.md",
        "AGENTS.md",
        "CHANGELOG.md",
        "LICENSE",
        "ARCHITECTURE.md",
        "package.json",
        "tests/demo.test.js",
        ".github/workflows/ci.yml",
        ".github/workflows/security.yml",
    ] {
        fs::create_dir_all(repo.join(file).parent().unwrap()).unwrap();
        fs::write(repo.join(file), "fixture\n").unwrap();
    }
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["add", "-A"])
            .status()
            .unwrap()
            .success()
    );
    let plan = temp.0.join("plan.json");
    let generate = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("HOME", &temp.0)
        .env("XDG_STATE_HOME", &state)
        .args(["plan", "audita el repositorio", "--repo"])
        .arg(&repo)
        .arg("--out")
        .arg(&plan)
        .output()
        .unwrap();
    assert_eq!(generate.status.code(), Some(0), "{generate:?}");
    let document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(document["routine"], "auditar");
    assert_eq!(document["execution"], "native");
    let run = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("HOME", &temp.0)
        .env("XDG_STATE_HOME", &state)
        .arg("run")
        .arg(&plan)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["outcome"], "pass");
    let scan = report["scan_json"].as_str().unwrap();
    assert!(Path::new(scan).is_file());
    assert!(!repo.join("scan.json").exists());
    assert!(!repo.join(".machineroom").exists());
}

#[test]
fn doctor_allows_codex_opencode_when_both_link_the_same_catalog() {
    let temp = Scratch::new();
    let source = temp.0.join("source");
    for path in ["skills/alpha", ".cursor-plugin"] {
        fs::create_dir_all(source.join(path)).unwrap();
    }
    fs::create_dir_all(source.join("scripts/lib")).unwrap();
    fs::write(source.join("package.json"), "{\"version\":\"10.1.1\"}\n").unwrap();
    fs::write(
        source.join(".cursor-plugin/plugin.json"),
        "{\"version\":\"10.1.1\"}\n",
    )
    .unwrap();
    fs::write(
        source.join("scripts/lib/link-skills.sh"),
        "VERSION=$(node -p \"require('./package.json').version\")\n",
    )
    .unwrap();
    fs::write(source.join("skills/alpha/SKILL.md"), "# alpha\n").unwrap();
    let target = temp.0.join("target");
    for layout in [".opencode/skills", ".agents/skills"] {
        fs::create_dir_all(target.join(layout)).unwrap();
        symlink(
            source.join("skills/alpha"),
            target.join(layout).join("alpha"),
        )
        .unwrap();
    }
    let home = temp.0.join("home");
    fs::create_dir_all(&home).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .args(["doctor", "--harness", "opencode", "--source"])
            .arg(&source)
            .arg("--target")
            .arg(&target)
            .arg("--home")
            .arg(&home)
            .arg("--json")
            .output()
            .unwrap()
    };
    let managed = run();
    assert_eq!(managed.status.code(), Some(0), "{managed:?}");
    fs::remove_file(target.join(".agents/skills/alpha")).unwrap();
    fs::create_dir(target.join(".agents/skills/alpha")).unwrap();
    fs::write(target.join(".agents/skills/alpha/SKILL.md"), "# foreign\n").unwrap();
    let foreign = run();
    assert_eq!(foreign.status.code(), Some(1), "{foreign:?}");
    let report: Value = serde_json::from_slice(&foreign.stdout).unwrap();
    assert!(
        report["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("duplicate skill ids"))
    );
}

#[test]
fn doctor_accepts_minimal_layouts_for_all_harnesses() {
    let temp = Scratch::new();
    let source = temp.0.join("source");
    for path in ["skills/alpha", ".cursor-plugin"] {
        fs::create_dir_all(source.join(path)).unwrap();
    }
    fs::create_dir_all(source.join("scripts/lib")).unwrap();
    fs::write(source.join("package.json"), "{\"version\":\"10.1.0\"}\n").unwrap();
    fs::write(
        source.join(".cursor-plugin/plugin.json"),
        "{\"version\":\"10.1.0\"}\n",
    )
    .unwrap();
    fs::write(
        source.join("scripts/lib/link-skills.sh"),
        "VERSION=$(node -p \"require('./package.json').version\")\n",
    )
    .unwrap();
    fs::write(source.join("skills/alpha/SKILL.md"), "# alpha\n").unwrap();
    let home = temp.0.join("home");
    fs::create_dir_all(&home).unwrap();
    for (harness, layout) in [
        ("grok-build", ".cursor/skills"),
        ("codex", ".agents/skills"),
        ("opencode", ".opencode/skills"),
    ] {
        let target = temp.0.join(harness);
        fs::create_dir_all(target.join(layout)).unwrap();
        symlink(
            source.join("skills/alpha"),
            target.join(layout).join("alpha"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_mr"))
            .args(["doctor", "--harness", harness, "--source"])
            .arg(&source)
            .arg("--target")
            .arg(&target)
            .arg("--home")
            .arg(&home)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{harness}: {:?}", output);
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["outcome"],
            "pass"
        );
    }
}

#[test]
fn doctor_repairs_broken_skill_links_and_verifies() {
    let temp = Scratch::new();
    let source = temp.0.join("source");
    let target = temp.0.join("target");
    let home = temp.0.join("home");
    for path in ["skills/alpha", "skills/beta", ".cursor-plugin"] {
        fs::create_dir_all(source.join(path)).unwrap();
    }
    fs::create_dir_all(source.join("scripts/lib")).unwrap();
    fs::write(source.join("package.json"), "{\"version\":\"10.1.0\"}\n").unwrap();
    fs::write(
        source.join(".cursor-plugin/plugin.json"),
        "{\"version\":\"10.1.0\"}\n",
    )
    .unwrap();
    fs::write(
        source.join("scripts/lib/link-skills.sh"),
        "VERSION=$(node -p \"require('./package.json').version\")\n",
    )
    .unwrap();
    for name in ["alpha", "beta"] {
        fs::write(
            source.join(format!("skills/{name}/SKILL.md")),
            format!("# {name}\n"),
        )
        .unwrap();
    }
    fs::create_dir_all(target.join(".cursor/skills")).unwrap();
    fs::create_dir_all(&home).unwrap();
    symlink(
        source.join("skills/alpha"),
        target.join(".cursor/skills/alpha"),
    )
    .unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .args(["doctor", "--harness", "grok-build", "--source"])
            .arg(&source)
            .arg("--target")
            .arg(&target)
            .arg("--home")
            .arg(&home)
            .args(["--fix", "--verify", "--json"])
            .output()
            .unwrap()
    };
    let first = run();
    assert_eq!(first.status.code(), Some(2), "{:?}", first);
    let report: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(report["status"], "repaired");
    assert_eq!(report["outcome"], "pass");
    assert_eq!(
        target.join(".cursor/skills/beta").read_link().unwrap(),
        source.join("skills/beta")
    );
    let second = run();
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(
        serde_json::from_slice::<Value>(&second.stdout).unwrap()["status"],
        "pass"
    );
}

#[test]
fn version_parity_requires_readme_changelog_and_cargo() {
    let temp = Scratch::new();
    let root = &temp.0;
    fs::write(root.join("package.json"), "{\"version\":\"10.1.0\"}\n").unwrap();
    fs::write(root.join("README.md"), "Versión **10.1.0**. demo\n").unwrap();
    fs::write(
        root.join("CHANGELOG.md"),
        "## [10.1.0] - 2026-12-07\n\n- demo\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("runtime")).unwrap();
    fs::write(
        root.join("runtime/Cargo.toml"),
        "[package]\nname = \"machineroom-runtime\"\nversion = \"10.1.0\"\n",
    )
    .unwrap();
    fs::write(
        root.join("runtime/Cargo.lock"),
        "[[package]]\nname = \"machineroom-runtime\"\nversion = \"10.1.0\"\n",
    )
    .unwrap();
    let report = release::versions(root).unwrap();
    assert_eq!(report["outcome"], "pass", "{report}");
    fs::write(
        root.join("runtime/Cargo.toml"),
        "[package]\nname = \"machineroom-runtime\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let report = release::versions(root).unwrap();
    assert_eq!(report["outcome"], "fail");
    assert!(
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|check| { check["id"] == "cargo-version" && check["outcome"] == "fail" })
    );
}

#[test]
fn release_lock_is_deterministic_and_detects_tampering() {
    let temp = Scratch::new();
    let root = &temp.0;
    for directory in [
        ".cursor/agents",
        ".cursor/hooks",
        ".cursor/rules",
        "skills/demo",
    ] {
        fs::create_dir_all(root.join(directory)).unwrap();
    }
    for file in [
        ".cursor/hooks.json",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
    ] {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), "demo\n").unwrap();
    }
    fs::write(root.join("package.json"), "{\"version\":\"1.2.3\"}\n").unwrap();
    fs::write(root.join("skills/demo/SKILL.md"), "# Demo\n").unwrap();
    let report = release::write_lock(root, None, false).unwrap();
    assert_eq!(report["outcome"], "pass");
    let first = fs::read(root.join("machineroom.lock")).unwrap();
    assert!(release::verify(root).is_ok());
    fs::write(root.join("skills/demo/SKILL.md"), "# Tampered\n").unwrap();
    assert!(release::verify(root).is_err());
    fs::write(root.join("skills/demo/SKILL.md"), "# Demo\n").unwrap();
    assert!(release::write_lock(root, None, false).is_err());
    release::write_lock(root, None, true).unwrap();
    assert_eq!(fs::read(root.join("machineroom.lock")).unwrap(), first);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let parent = std::env::temp_dir();
        loop {
            let path = parent.join(format!(
                "mr-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("{error}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn status_preserves_existing_state_and_defaults() {
    let temp = Scratch::new();
    assert_eq!(status(&temp.0).unwrap()["phase"], "DEFINE");
    let state = temp.0.join(".machineroom");
    fs::create_dir(&state).unwrap();
    let file = state.join("status.yaml");
    let input = "schema_version: 1\nphase: VALIDATE\nstate_revision: 4\ntasks:\n  install:\n    state: done\n";
    fs::write(&file, input).unwrap();
    let observed = status(&temp.0).unwrap();
    assert_eq!(observed["schema_version"], 2);
    assert_eq!(observed["phase"], "VALIDATE");
    assert_eq!(observed["state_revision"], 4);
    assert_eq!(observed["tasks"]["install"]["state"], "done");
    assert_eq!(observed["history"], json!([]));
    assert_eq!(fs::read_to_string(file).unwrap(), input);
}

#[test]
fn status_refuses_old_layout_and_linked_state() {
    let temp = Scratch::new();
    let legacy = temp.0.join(".autoworkspace");
    fs::create_dir(&legacy).unwrap();
    assert!(
        status(&temp.0)
            .unwrap_err()
            .to_string()
            .contains("migrate_state")
    );
    let state = temp.0.join(".machineroom");
    fs::create_dir(&state).unwrap();
    fs::write(legacy.join("status.yaml"), "phase: IMPLEMENT").unwrap();
    symlink(legacy.join("status.yaml"), state.join("status.yaml")).unwrap();
    assert!(status(&temp.0).is_err());
}

#[test]
fn verify_detects_modified_release_and_installed_files() {
    let temp = Scratch::new();
    let skill = temp.0.join("SKILL.md");
    fs::write(&skill, "payload").unwrap();
    let lock = temp.0.join("machineroom.lock");
    let bytes = Sha256::digest(b"payload");
    fs::write(
        &lock,
        json!({"schema_version": 1, "files": {"SKILL.md": [fs::metadata(&skill).unwrap().mode(), format!("{bytes:x}")]}}).to_string(),
    )
    .unwrap();
    assert_eq!(validate_release(&temp.0).unwrap()["files"], 1);
    fs::write(&skill, "altered").unwrap();
    assert!(
        validate_release(&temp.0)
            .unwrap_err()
            .to_string()
            .contains("SKILL.md")
    );
    fs::remove_file(lock).unwrap();
    fs::write(
        temp.0.join(".runtime-manifest.json"),
        json!({"schema_version": 1, "version": "1.0.0",
               "digest": format!("{:x}", Sha256::digest(b"SKILL.md\0altered\0"))})
        .to_string(),
    )
    .unwrap();
    assert_eq!(doctor_fast(&temp.0).unwrap()["outcome"], "pass");
    fs::write(skill, "changed").unwrap();
    assert!(doctor_fast(&temp.0).is_err());
}

const PREVIOUS_SLOT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn write_installed_runtime(root: &Path, version: &str) {
    let files = [
        ".cursor/hooks.json",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "package.json",
        "skills/fixture/SKILL.md",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
    ];
    fs::create_dir_all(root.join(".cursor/agents")).unwrap();
    fs::create_dir_all(root.join(".cursor/hooks")).unwrap();
    let mut digest = Sha256::new();
    for file in files {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, version).unwrap();
        digest.update(file);
        digest.update([0]);
        digest.update(version);
        digest.update([0]);
    }
    let manifest = json!({
        "schema_version": 1, "version": version, "origin": format!("release:{version}"),
        "digest": format!("{:x}", digest.finalize())
    });
    fs::write(root.join(".runtime-manifest.json"), manifest.to_string()).unwrap();
}

fn rollback_cli(root: &Path) -> (i32, Value) {
    let result = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["rollback", "--runtime"])
        .arg(root)
        .arg("--json")
        .env_clear()
        .output()
        .unwrap();
    (
        result.status.code().unwrap(),
        serde_json::from_slice(&result.stdout).unwrap(),
    )
}

#[test]
fn rollback_switches_the_active_tree_and_keeps_absolute_harness_links() {
    let temp = Scratch::new();
    let current = temp.0.join("current");
    let store = temp.0.join(".activation-current");
    let previous = store.join(PREVIOUS_SLOT);
    write_installed_runtime(&current, "2.0.0");
    write_installed_runtime(&previous, "1.0.0");
    fs::write(
        store.join("state.json"),
        json!({"retained": [PREVIOUS_SLOT]}).to_string(),
    )
    .unwrap();
    let link = temp.0.join("SKILL.md");
    symlink(current.join("skills/fixture/SKILL.md"), &link).unwrap();
    let (code, report) = rollback_cli(&current);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["version"], "1.0.0");
    assert_eq!(report["digest_matches"], true);
    assert_eq!(fs::read_to_string(&link).unwrap(), "1.0.0");
    assert_eq!(doctor_fast(&previous).unwrap()["version"], "2.0.0");
    assert_eq!(rollback_cli(&current).0, 0);
    assert_eq!(fs::read_to_string(link).unwrap(), "2.0.0");
}

#[test]
fn rollback_recovers_an_interrupted_activation_and_refuses_corrupt_candidates() {
    let temp = Scratch::new();
    let current = temp.0.join("current");
    let store = temp.0.join(".activation-current");
    let previous = store.join(PREVIOUS_SLOT);
    let interrupted = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    write_installed_runtime(&current, "3.0.0");
    write_installed_runtime(&store.join(interrupted), "2.0.0");
    write_installed_runtime(&previous, "1.0.0");
    fs::write(previous.join("skills/fixture/SKILL.md"), "changed").unwrap();
    fs::write(
        store.join("state.json"),
        json!({
            "retained": [PREVIOUS_SLOT],
            "pending": {
                "slot": interrupted,
                "inode": fs::metadata(&current).unwrap().ino(),
                "had_runtime": true
            }
        })
        .to_string(),
    )
    .unwrap();
    let (code, report) = rollback_cli(&current);
    assert_eq!(code, 1, "{report}");
    assert_eq!(doctor_fast(&current).unwrap()["version"], "2.0.0");
    assert_eq!(
        doctor_fast(&store.join(interrupted)).unwrap()["version"],
        "3.0.0"
    );
    let journal: Value =
        serde_json::from_slice(&fs::read(store.join("state.json")).unwrap()).unwrap();
    assert_eq!(journal, json!({"retained": [PREVIOUS_SLOT]}));
}

fn request(output: &mut impl Write, input: &mut impl BufRead, value: Value) -> Value {
    writeln!(output, "{value}").unwrap();
    output.flush().unwrap();
    let mut line = String::new();
    assert_ne!(input.read_line(&mut line).unwrap(), 0);
    serde_json::from_str(&line).unwrap()
}

fn check_protocol(mut output: impl Write, mut input: impl BufRead) {
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"protocolVersion":"2025-03-26"}}),
    );
    assert_eq!(result["result"]["protocolVersion"], "2025-03-26");
    writeln!(
        output,
        "{}",
        json!({"jsonrpc":"2.0", "method":"notifications/initialized"})
    )
    .unwrap();
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0", "id":2, "method":"tools/list"}),
    );
    assert_eq!(result["result"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(result["result"]["tools"][0]["name"], "status");
    assert_eq!(result["result"]["tools"][1]["name"], "route_context");
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0", "id":3, "method":"tools/call", "params":{"name":"status","arguments":{}}}),
    );
    assert_eq!(result["result"]["structuredContent"]["phase"], "DEFINE");
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0", "id":4, "method":"tools/call", "params":{"name":"run_registered"}}),
    );
    assert_eq!(result["error"]["code"], -32602);
}

#[test]
fn mcp_stdio_exchanges_status_and_rejects_mutation() {
    let temp = Scratch::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
        .arg("--repo")
        .arg(&temp.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    check_protocol(
        child.stdin.take().unwrap(),
        BufReader::new(child.stdout.take().unwrap()),
    );
    assert!(child.wait().unwrap().success());
}

#[test]
fn mcp_route_context_uses_catalog_and_context() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
        .arg("--repo")
        .arg(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = child.stdin.take().unwrap();
    let mut input = BufReader::new(child.stdout.take().unwrap());
    let ini = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
    );
    assert_eq!(ini["result"]["protocolVersion"], "2025-03-26");
    writeln!(
        output,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"route_context","arguments":{"text":"audita el repositorio","top":3}}}),
    );
    let content = &result["result"]["structuredContent"];
    assert_eq!(content["outcome"], "pass", "{result}");
    assert_eq!(content["results"][0]["name"], "project-status", "{content}");
    drop(output);
    assert!(child.wait().unwrap().success());
}

#[test]
fn host_and_external_profiles_do_not_create_project_state() {
    let temp = Scratch::new();
    for (operation, expected) in [
        ("install", "host-side executor"),
        ("publish", "external publisher"),
        ("integrate", "reviewed change executor"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_mr"))
            .args(["run", operation, "--repo"])
            .arg(&temp.0)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(3), "{output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(report["detail"].as_str().unwrap().contains(expected));
        assert!(!temp.0.join(".machineroom").exists());
    }
}

#[test]
fn registered_init_fails_closed_without_a_user_scope() {
    let temp = Scratch::new();
    let bus = format!("unix:path={}/missing-bus.sock", temp.0.display());
    let mr = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
        command
            .env("XDG_RUNTIME_DIR", &temp.0)
            .env("DBUS_SESSION_BUS_ADDRESS", &bus);
        command
    };
    let doctor = mr()
        .args(["doctor", "--sandbox", "--json"])
        .output()
        .unwrap();
    assert_eq!(doctor.status.code(), Some(3), "{doctor:?}");
    let report: Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert_eq!(report["checks"]["cgroup"]["outcome"], "blocked");

    let run = mr()
        .args(["run", "init", "--repo"])
        .arg(&temp.0)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["outcome"], "blocked");
    assert!(
        report["detail"]
            .as_str()
            .is_some_and(|detail| !detail.is_empty())
    );
    assert!(!temp.0.join(".machineroom").exists());
}

#[test]
#[ignore = "requires bubblewrap, Landlock and an effective systemd user scope"]
fn registered_init_stays_in_workspace_across_cli_and_mcp() {
    let temp = Scratch::new();
    let project = temp.0.join("project");
    fs::create_dir(&project).unwrap();
    let outside = temp.0.join("outside");
    fs::create_dir(&outside).unwrap();
    let state = project.join(".machineroom");
    symlink(&outside, &state).unwrap();
    let cli = || {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .args(["run", "init", "--repo"])
            .arg(&project)
            .output()
            .unwrap()
    };
    let denied = cli();
    assert_eq!(denied.status.code(), Some(3), "{denied:?}");
    assert!(outside.read_dir().unwrap().next().is_none());
    fs::remove_file(&state).unwrap();
    let allowed = cli();
    assert!(allowed.status.success(), "{allowed:?}");
    assert!(state.join("schemas").is_dir());
    assert!(state.join("project.yaml").is_file());
    fs::write(
        state.join("status.yaml"),
        "phase: VALIDATE\nstate_revision: 71\n",
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
        .arg("--repo")
        .arg(&project)
        .arg("--allow-init")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = child.stdin.take().unwrap();
    let mut input = BufReader::new(child.stdout.take().unwrap());
    let _ = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"protocolVersion":"2025-03-26"}}),
    );
    writeln!(
        output,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let result = request(
        &mut output,
        &mut input,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_registered","arguments":{"operation":"init"}}}),
    );
    assert_eq!(
        result["result"]["structuredContent"]["outcome"], "succeeded",
        "{result}"
    );
    assert_eq!(status(&project).unwrap()["state_revision"], 71);
    drop(output);
    assert!(child.wait().unwrap().success());
}

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn mcp_socket_permissions_protocol_and_restart() {
    let temp = Scratch::new();
    fs::set_permissions(&temp.0, fs::Permissions::from_mode(0o700)).unwrap();
    let socket = temp.0.join("machineroom/mcp.sock");
    for _ in 0..2 {
        let _server = Process(
            Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
                .arg("--repo")
                .arg(&temp.0)
                .arg("--unix")
                .env("XDG_RUNTIME_DIR", &temp.0)
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let stream = loop {
            if let Ok(stream) = UnixStream::connect(&socket) {
                break stream;
            }
            assert!(Instant::now() < deadline, "MCP socket did not start");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(fs::metadata(&socket).unwrap().mode() & 0o777, 0o600);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        check_protocol(&stream, BufReader::new(&stream));
    }
}

#[test]
#[ignore = "requires passwordless sudo to switch the test client to another UID"]
fn mcp_rejects_connected_peer_with_different_uid() {
    let temp = Scratch::new();
    fs::set_permissions(&temp.0, fs::Permissions::from_mode(0o700)).unwrap();
    let _server = Process(
        Command::new(env!("CARGO_BIN_EXE_mr-mcp"))
            .arg("--repo")
            .arg(&temp.0)
            .arg("--unix")
            .env("XDG_RUNTIME_DIR", &temp.0)
            .spawn()
            .unwrap(),
    );
    let socket_dir = temp.0.join("machineroom");
    let socket = socket_dir.join("mcp.sock");
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        if let Ok(stream) = UnixStream::connect(&socket) {
            break stream;
        }
        assert!(Instant::now() < deadline, "MCP socket did not start");
        std::thread::sleep(Duration::from_millis(10));
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    check_protocol(&stream, BufReader::new(&stream));
    // Let the foreign process connect to this disposable socket, so SO_PEERCRED
    // is the access check exercised by the test.
    for path in [&temp.0, &socket_dir] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o711)).unwrap();
    }
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o666)).unwrap();
    let probe = r#"
import os
import socket
import sys

assert os.geteuid() != int(sys.argv[2])
with socket.socket(socket.AF_UNIX) as peer:
    peer.settimeout(4)
    peer.connect(sys.argv[1])
    try:
        peer.sendall(b'{"jsonrpc":"2.0","id":1,"method":"ping"}\n')
        assert peer.recv(4096) == b''
    except (BrokenPipeError, ConnectionResetError):
        pass
"#;
    let result = Command::new("sudo")
        .args(["-n", "-u", "nobody", "--", "python3", "-c", probe])
        .arg(socket)
        // geteuid takes no arguments and returns the UID of this test.
        .arg(unsafe { libc::geteuid() }.to_string())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
