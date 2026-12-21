//! M6 (#165): `mr diagnose` → `mr repair` → `mr verify` contract.
//!
//! Fixtures mirror `runtime/tests/install.rs`: a self-contained release payload
//! with `machineroom.lock`, installed into an isolated runtime directory.

mod common;
use common::ClearEnv;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::tempdir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn write_inventory(root: &Path) {
    fn inventory(dir: &Path, root: &Path, lock: &mut BTreeMap<String, Value>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inventory(&path, root, lock);
            } else if path != root.join("machineroom.lock") {
                let mode = path.metadata().unwrap().mode();
                let digest = Sha256::digest(fs::read(&path).unwrap());
                lock.insert(
                    path.strip_prefix(root).unwrap().to_str().unwrap().into(),
                    json!([mode, format!("{digest:x}")]),
                );
            }
        }
    }
    let mut lock = BTreeMap::new();
    inventory(root, root, &mut lock);
    file(
        &root.join("machineroom.lock"),
        &json!({"schema_version": 1, "files": lock}).to_string(),
    );
}

fn fixture(root: &Path, version: &str) {
    file(
        &root.join("package.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "skills/example/SKILL.md",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
    ] {
        file(&root.join(name), version);
    }
    write_inventory(root);
}

fn mr(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mr"));
    cmd.env_clear_keep_coverage().env("HOME", home);
    cmd
}

fn install(home: &Path, source: &Path, runtime: &Path) -> Value {
    let output = mr(home)
        .args(["install", "--allow-unauthenticated", "--source"])
        .arg(source)
        .arg("--runtime")
        .arg(runtime)
        .output()
        .unwrap();
    json_success(output)
}

fn run(
    home: &Path,
    command: &str,
    runtime: &Path,
    source: Option<&Path>,
    repo: Option<&Path>,
    extra: &[&str],
) -> Output {
    let mut cmd = mr(home);
    cmd.arg(command).arg("--runtime").arg(runtime).arg("--json");
    if let Some(source) = source {
        cmd.arg("--source").arg(source);
    }
    if let Some(repo) = repo {
        cmd.arg("--repo").arg(repo);
    }
    cmd.args(extra);
    cmd.output().unwrap()
}

fn json_success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

fn status_of(report: &Value, path: &str) -> Option<String> {
    report["files"]
        .as_array()?
        .iter()
        .find(|item| item["path"] == path)
        .and_then(|item| item["status"].as_str().map(str::to_owned))
}

/// Recursive snapshot of bytes, modes and mtimes; used to prove `--dry-run`
/// writes nothing at all.
fn snapshot(root: &Path) -> BTreeMap<String, (Vec<u8>, u32, i64, i64)> {
    fn walk(root: &Path, relative: &Path, into: &mut BTreeMap<String, (Vec<u8>, u32, i64, i64)>) {
        for entry in fs::read_dir(root.join(relative)).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = relative.join(entry.file_name());
            let metadata = path.symlink_metadata().unwrap();
            let key = name.to_str().unwrap().to_owned();
            into.insert(
                key,
                (
                    if metadata.is_file() {
                        fs::read(&path).unwrap()
                    } else {
                        Vec::new()
                    },
                    metadata.mode(),
                    metadata.mtime(),
                    metadata.mtime_nsec(),
                ),
            );
            if metadata.is_dir() {
                walk(root, &name, into);
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, Path::new(""), &mut result);
    result
}

fn fixture_runtime(root: &Path) -> (PathBuf, PathBuf) {
    let source = root.join("source");
    fixture(&source, "1.0.0");
    let runtime = root.join("runtime");
    install(root, &source, &runtime);
    (source, runtime)
}

#[test]
fn corrupt_skill_is_diagnosed_repaired_and_verified() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (source, runtime) = fixture_runtime(root);
    let skill = runtime.join("skills/example/SKILL.md");
    fs::write(&skill, "tampered").unwrap();

    let diagnose = run(root, "diagnose", &runtime, Some(&source), None, &[]);
    assert_eq!(diagnose.status.code(), Some(1));
    let diagnosed = report(&diagnose);
    assert_eq!(diagnosed["outcome"], "fail");
    assert_eq!(diagnosed["schema_version"], 1);
    assert_eq!(
        status_of(&diagnosed, "skills/example/SKILL.md").as_deref(),
        Some("corrupt")
    );

    let repaired = run(root, "repair", &runtime, Some(&source), None, &[]);
    assert_eq!(
        repaired.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&repaired.stdout)
    );
    let repaired = report(&repaired);
    assert_eq!(repaired["status"], "ok");
    assert_eq!(repaired["repaired"][0]["path"], "skills/example/SKILL.md");
    assert_eq!(fs::read_to_string(&skill).unwrap(), "1.0.0");

    let verified = run(root, "verify", &runtime, Some(&source), None, &[]);
    assert_eq!(verified.status.code(), Some(0));
    assert_eq!(report(&verified)["outcome"], "pass");
}

#[test]
fn deleted_file_is_missing_and_repaired() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (source, runtime) = fixture_runtime(root);
    let target = runtime.join(".cursor/rules/machineroom.mdc");
    fs::remove_file(&target).unwrap();

    let diagnose = run(root, "diagnose", &runtime, Some(&source), None, &[]);
    assert_eq!(diagnose.status.code(), Some(1));
    assert_eq!(
        status_of(&report(&diagnose), ".cursor/rules/machineroom.mdc").as_deref(),
        Some("missing")
    );

    let repaired = run(root, "repair", &runtime, Some(&source), None, &[]);
    assert_eq!(repaired.status.code(), Some(0));
    assert_eq!(fs::read_to_string(&target).unwrap(), "1.0.0");
    assert_eq!(
        run(root, "verify", &runtime, Some(&source), None, &[])
            .status
            .code(),
        Some(0)
    );
}

#[test]
fn dry_run_does_not_touch_bytes_or_mtimes() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (source, runtime) = fixture_runtime(root);
    fs::write(runtime.join("skills/example/SKILL.md"), "tampered").unwrap();
    fs::remove_file(runtime.join("tools/structured_failure.py")).unwrap();
    let before = snapshot(&runtime);

    let dry = run(
        root,
        "repair",
        &runtime,
        Some(&source),
        None,
        &["--dry-run"],
    );
    assert_eq!(dry.status.code(), Some(1));
    let report = report(&dry);
    assert_eq!(report["status"], "simulated");
    assert_eq!(report["planned"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot(&runtime), before);
    assert_eq!(
        fs::read_to_string(runtime.join("skills/example/SKILL.md")).unwrap(),
        "tampered"
    );
}

#[test]
fn repair_never_touches_project_or_user_configuration() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (source, runtime) = fixture_runtime(root);
    let repo = root.join("repo");
    let project = repo.join(".machineroom/project.yaml");
    let state = repo.join(".machineroom/status.yaml");
    file(&project, "name: demo\n");
    file(&state, "schema_version: 2\nphase: DEFINE\n");
    let project_before = snapshot(&repo);
    let home_before = snapshot(root);

    fs::write(runtime.join("skills/example/SKILL.md"), "tampered").unwrap();
    let repaired = run(root, "repair", &runtime, Some(&source), Some(&repo), &[]);
    assert_eq!(repaired.status.code(), Some(0));

    assert_eq!(snapshot(&repo), project_before);
    assert_eq!(fs::read_to_string(&project).unwrap(), "name: demo\n");
    assert_eq!(
        fs::read_to_string(&state).unwrap(),
        "schema_version: 2\nphase: DEFINE\n"
    );
    // The runtime is the only tree that changed; user-facing home paths did not.
    let home_after = snapshot(root);
    for (path, entry) in &home_before {
        if path.starts_with("runtime/") || path.starts_with("source/") || path == "runtime" {
            continue;
        }
        assert_eq!(home_after.get(path), Some(entry), "{path} changed");
    }
}

#[test]
fn degraded_manifest_without_files_is_not_run_instead_of_failing() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (source, runtime) = fixture_runtime(root);
    let manifest_path = runtime.join(".runtime-manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest.as_object_mut().unwrap().remove("files");
    fs::write(&manifest_path, manifest.to_string()).unwrap();

    let diagnose = run(root, "diagnose", &runtime, Some(&source), None, &[]);
    assert_eq!(diagnose.status.code(), Some(3));
    let diagnosed = report(&diagnose);
    assert_eq!(diagnosed["outcome"], "not_run");
    assert!(
        diagnosed["reason"]
            .as_str()
            .unwrap()
            .contains("per-file digests")
    );
    assert_eq!(
        run(root, "verify", &runtime, Some(&source), None, &[])
            .status
            .code(),
        Some(3)
    );
}

/// Release payload with a valid skill package: native harness adapters need
/// `metadata.version` in the skill entry to build the package.
fn harness_fixture(root: &Path) -> PathBuf {
    let source = root.join("source");
    file(
        &source.join("package.json"),
        &json!({"version": "1.0.0"}).to_string(),
    );
    file(
        &source.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
    ] {
        file(&source.join(name), "# fixture\n");
    }
    file(
        &source.join(".cursor/agents/example.md"),
        "---\ndescription: d\n---\n# fixture\n",
    );
    file(
        &source.join("skills/example/SKILL.md"),
        "---\nname: example\nmetadata:\n  version: \"1.0.0\"\n---\n# Example\n",
    );
    write_inventory(&source);
    source
}

#[test]
fn repair_restores_the_runtime_before_rematerializing_harnesses() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = harness_fixture(root);
    let runtime = root.join("runtime");
    install(root, &source, &runtime);
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let installed = mr(root)
        .args(["install", "--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--runtime")
        .arg(&runtime)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        installed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&installed.stdout)
    );
    let harness_skill = repo.join(".agents/skills/example/SKILL.md");
    let pristine = fs::read(&harness_skill).unwrap();

    let runtime_skill = runtime.join("skills/example/SKILL.md");
    // Append instead of overwriting: the frontmatter must stay parseable so the
    // diagnosis reports a digest deviation instead of a catalog error.
    let mut tampered = fs::read(&runtime_skill).unwrap();
    tampered.extend_from_slice(b"tampered\n");
    fs::write(&runtime_skill, tampered).unwrap();
    let diagnose = run(
        root,
        "diagnose",
        &runtime,
        Some(&source),
        Some(&repo),
        &["--harness", "codex"],
    );
    assert_eq!(
        diagnose.status.code(),
        Some(1),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&diagnose.stdout),
        String::from_utf8_lossy(&diagnose.stderr)
    );
    assert_eq!(
        status_of(&report(&diagnose), "skills/example/SKILL.md").as_deref(),
        Some("corrupt")
    );

    let repaired = run(
        root,
        "repair",
        &runtime,
        Some(&source),
        Some(&repo),
        &["--harness", "codex"],
    );
    assert_eq!(
        repaired.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&repaired.stdout)
    );
    assert_eq!(
        fs::read(&runtime_skill).unwrap(),
        fs::read(source.join("skills/example/SKILL.md")).unwrap()
    );
    assert_eq!(
        fs::read(&harness_skill).unwrap(),
        pristine,
        "repair must not re-materialize the harness from the corrupt runtime"
    );
}

/// A running executable cannot be opened for writing (`ETXTBSY`): `mr repair` runs from
/// the runtime it repairs and `mr-mcp` stays alive as long as the client does.
#[test]
fn a_running_binary_is_repaired() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = root.join("source");
    fixture(&source, "1.0.0");
    fs::create_dir_all(source.join("bin")).unwrap();
    for name in ["mr", "mr-mcp"] {
        fs::copy("/bin/sleep", source.join("bin").join(name)).unwrap();
    }
    write_inventory(&source);
    let runtime = root.join("runtime");
    install(root, &source, &runtime);
    let binary = runtime.join("bin/mr-mcp");
    let expected = binary.metadata().unwrap().mode();
    fs::set_permissions(&binary, std::os::unix::fs::PermissionsExt::from_mode(0o777)).unwrap();
    let mut running = Command::new(&binary).arg("60").spawn().unwrap();

    let output = run(root, "repair", &runtime, Some(&source), None, &[]);
    running.kill().unwrap();
    running.wait().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(report(&output)["status"], "ok");
    assert_eq!(binary.metadata().unwrap().mode(), expected);
}

/// The harness check reads the runtime catalog, so it cannot be a condition to repair it.
#[test]
fn unreadable_runtime_skill_is_repaired_with_a_harness_installed() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = harness_fixture(root);
    let runtime = root.join("runtime");
    install(root, &source, &runtime);
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let installed = mr(root)
        .args(["install", "--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--runtime")
        .arg(&runtime)
        .output()
        .unwrap();
    assert!(installed.status.success(), "{installed:?}");
    fs::write(runtime.join("skills/example/SKILL.md"), "garbage").unwrap();

    let diagnosed = run(root, "diagnose", &runtime, None, Some(&repo), &[]);
    assert_eq!(diagnosed.status.code(), Some(1), "{diagnosed:?}");
    let diagnosed = report(&diagnosed);
    assert_eq!(
        status_of(&diagnosed, "skills/example/SKILL.md").as_deref(),
        Some("corrupt")
    );
    assert_eq!(diagnosed["harnesses"]["codex"]["status"], "not_run");
    assert_eq!(diagnosed["harnesses"]["opencode"]["status"], "not_run");

    let dry = run(
        root,
        "repair",
        &runtime,
        Some(&source),
        Some(&repo),
        &["--dry-run"],
    );
    let dry = report(&dry);
    assert_eq!(dry["planned"], json!(["skills/example/SKILL.md"]), "{dry}");
    assert_eq!(dry["harnesses_repaired"][0]["status"], "not_run", "{dry}");

    let repaired = run(root, "repair", &runtime, Some(&source), Some(&repo), &[]);
    assert_eq!(repaired.status.code(), Some(0), "{repaired:?}");
    let repaired = report(&repaired);
    assert_eq!(repaired["status"], "ok", "{repaired}");
    assert_eq!(repaired["harnesses_repaired"], json!([]), "{repaired}");
}

/// Only the harness drifted: a dry run names it, the real run rebuilds it.
#[test]
fn drifted_harness_is_rebuilt_from_a_healthy_runtime() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = harness_fixture(root);
    let runtime = root.join("runtime");
    install(root, &source, &runtime);
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    for harness in ["codex", "grok-build", "opencode"] {
        let installed = mr(root)
            .args(["install", "--harness", harness, "--components", "skills"])
            .arg("--repo")
            .arg(&repo)
            .arg("--runtime")
            .arg(&runtime)
            .output()
            .unwrap();
        assert!(installed.status.success(), "{installed:?}");
        let root = match harness {
            "codex" => ".agents",
            "opencode" => ".opencode",
            _ => ".cursor",
        };
        let skill = repo.join(root).join("skills/example/SKILL.md");
        let pristine = fs::read(&skill).unwrap();
        fs::write(&skill, "tampered").unwrap();

        let dry = report(&run(
            temp.path(),
            "repair",
            &runtime,
            None,
            Some(&repo),
            &["--dry-run", "--harness", harness],
        ));
        assert_eq!(dry["harnesses"][harness]["status"], "drift", "{dry}");
        assert_eq!(dry["harnesses_repaired"][0]["status"], "simulated");
        assert_eq!(fs::read(&skill).unwrap(), b"tampered");
        let fixed = report(&run(
            temp.path(),
            "repair",
            &runtime,
            None,
            Some(&repo),
            &["--harness", harness],
        ));
        assert_eq!(fixed["harnesses_repaired"][0]["status"], "repaired");
        assert_eq!(fs::read(&skill).unwrap(), pristine);
    }
}
