mod common;
use common::ClearEnv;
use flate2::{Compression, write::GzEncoder};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::io::{BufReader, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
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

#[test]
fn installed_run_records_the_bundle_and_rejects_mr_core_after_retirement() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    fixture(&source, "1.0.0");
    fs::create_dir(source.join("bin")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mr"), source.join("bin/mr")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mr-mcp"), source.join("bin/mr-mcp")).unwrap();
    file(
        &source.join("tools/operator_cli.py"),
        "# synthetic bundle sentinel",
    );
    file(
        &source.join("machineroom"),
        "#!/bin/sh\n[ \"$1\" = run ] && [ \"$2\" = - ] && /usr/bin/cmp - \"$EXPECTED_PLAN\"\n",
    );
    fs::set_permissions(source.join("machineroom"), Permissions::from_mode(0o755)).unwrap();
    write_inventory(&source);
    let installed = json_success(
        mr(home)
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(&source)
            .output()
            .unwrap(),
    );
    let bundle = home
        .join(".local/share/machineroom/.operator-releases")
        .join(installed["operator_bundle"].as_str().unwrap());
    let plan = home.join("reviewed.json");
    file(
        &plan,
        &json!({
            "version": 1, "repo": home, "routine": "preparar",
            "intention": "prepara un cambio con pruebas", "harness": "grok-build"
        })
        .to_string(),
    );
    let run = || {
        Command::new(home.join(".machineroom/bin/mr"))
            .env_clear_keep_coverage()
            .env("HOME", home)
            .arg("run")
            .arg(&plan)
            .env("MR_CORE", "py")
            .output()
            .unwrap()
    };
    // The operator bundle is still materialized and recorded by install, but `mr run`
    // no longer executes it: `MR_CORE` is retired and any value is a usage error.
    assert!(bundle.is_dir());
    fs::write(bundle.join("sentinel"), b"tampered").unwrap();
    let retired = run();
    assert_eq!(retired.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&retired.stderr).contains("MR_CORE was retired in 11.0.0"));
}

fn mr(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mr"));
    cmd.env_clear_keep_coverage().env("HOME", home);
    cmd
}

fn json_success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn install_dry_run_repeat_upgrade_rollback_and_reject_drift_without_python() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let old = home.join("old");
    let new = home.join("new");
    let data = home.join("xdg");
    let current = data.join("machineroom/current");
    fixture(&old, "1.0.0");
    fixture(&new, "2.0.0");
    let install = |source: &Path, dry| {
        let mut cmd = mr(home);
        cmd.env("XDG_DATA_HOME", &data)
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(source);
        if dry {
            cmd.arg("--dry-run");
        }
        cmd.output().unwrap()
    };
    assert_eq!(json_success(install(&old, true))["status"], "simulated");
    assert!(!data.exists());
    assert_eq!(json_success(install(&old, false))["version"], "1.0.0");
    let inode = current.metadata().unwrap().ino();
    assert_eq!(json_success(install(&old, false))["version"], "1.0.0");
    assert_eq!(current.metadata().unwrap().ino(), inode);
    assert_eq!(json_success(install(&new, false))["version"], "2.0.0");
    let alias = home.join(".machineroom");
    assert_eq!(alias.canonicalize().unwrap(), current);
    assert!(
        fs::read_to_string(current.join(".cursor/hooks.json"))
            .unwrap()
            .contains(&format!("{}/bin/mr hook session-start", current.display()))
    );
    let result = mr(home)
        .env("XDG_DATA_HOME", &data)
        .arg("rollback")
        .output()
        .unwrap();
    assert_eq!(json_success(result)["version"], "1.0.0");
    file(&new.join("skills/example/SKILL.md"), "modified");
    assert_eq!(install(&new, false).status.code(), Some(1));
    assert_eq!(
        fs::read_to_string(alias.join("skills/example/SKILL.md")).unwrap(),
        "1.0.0"
    );
}

#[test]
fn remote_install_requires_checksum_and_attestation_before_publication() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = root.join("source");
    fixture(&source, "1.0.0");
    let archive_name = "machineroom-1.0.0.tar.gz";
    let archive = root.join(archive_name);
    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&archive).unwrap(),
        Compression::fast(),
    ));
    tar.append_dir_all("machineroom-1.0.0", &source).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let bin = root.join("bin/gh");
    file(
        &bin,
        r#"#!/bin/sh
case "$1" in
  release)
    if [ "$2" = list ]; then printf 'v1.0.0\n'; exit 0; fi
    while [ "$1" != --dir ]; do shift; done
    /usr/bin/cp "$FIXTURE/machineroom-1.0.0.tar.gz" "$FIXTURE/SHA256SUMS" "$2"
    ;;
  attestation)
    [ "$2" = verify ] || exit 3
    /usr/bin/touch "$FIXTURE/attestation-checked"
    [ "$APPROVED" = true ]
    ;;
  *) exit 3 ;;
esac
"#,
    );
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();
    let install = |approved| {
        mr(root)
            .env("PATH", root.join("bin"))
            .env("FIXTURE", root)
            .env("APPROVED", approved)
            .args(["install", "--version", "1.0.0"])
            .output()
            .unwrap()
    };
    let sums = root.join("SHA256SUMS");
    file(&sums, &format!("{}  {archive_name}\n", "0".repeat(64)));
    assert_eq!(install("true").status.code(), Some(1));
    assert!(!root.join("attestation-checked").exists());
    let bytes = fs::read(&archive).unwrap();
    file(
        &sums,
        &format!("{:x}  {archive_name}\n", Sha256::digest(bytes)),
    );
    assert_eq!(install("false").status.code(), Some(1));
    assert!(root.join("attestation-checked").exists());
    assert!(!root.join(".machineroom").exists());
    assert_eq!(json_success(install("true"))["version"], "1.0.0");
    let newer = root.join("newer");
    fixture(&newer, "2.0.0");
    assert_eq!(
        json_success(
            mr(root)
                .args(["install", "--allow-unauthenticated", "--source"])
                .arg(newer)
                .output()
                .unwrap()
        )["version"],
        "2.0.0"
    );
    let sync = |allow_downgrade| {
        let mut cmd = mr(root);
        cmd.env("PATH", root.join("bin"))
            .env("FIXTURE", root)
            .env("APPROVED", "true")
            .args(["runtime-sync", "--latest"]);
        if allow_downgrade {
            cmd.arg("--allow-downgrade");
        }
        cmd.output().unwrap()
    };
    let denied = sync(false);
    assert_eq!(denied.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&denied.stdout).contains("newer than latest"));
    assert_eq!(json_success(sync(true))["version"], "1.0.0");
}

/// Registry matching one fixture skill (`skills/<name>/SKILL.md` only).
fn registry_fixture(skill_md: &str, name: &str, version: &str, description: &str) -> String {
    let digest = Sha256::digest(skill_md.as_bytes());
    format!(
        "schema_version: 1\nskills:\n  - name: {name}\n    version: {version}\n    description: {description}\n    domain: role\n    type: atomic\n    compatibility: cursor, pi\n    keywords: []\n    entry: skills/{name}/SKILL.md\n    files:\n      - path: SKILL.md\n        sha256: {digest:x}\n        mode: '100644'\n"
    )
}

fn catalog_markers() -> &'static str {
    "<!-- SKILL-INDEX:START -->\n| Skill | Domain | Description |\n| --- | --- | --- |\n| `example` | role | Fixture skill |\n<!-- SKILL-INDEX:END -->\n"
}

fn validate_catalog(root: &Path, check: bool) -> Output {
    let mut cmd = mr(root);
    cmd.args(["validate", "--json", "--root"]).arg(root);
    if check {
        cmd.arg("--check-index");
    }
    cmd.output().unwrap()
}

#[test]
fn validate_catalog_reports_drift_without_rewriting_in_check_mode() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let skill = "---\nname: example\ndescription: Fixture skill\nmetadata:\n  domain: role\n---\n# Example\n";
    file(&root.join("package.json"), "{\"version\": \"1.0.0\"}");
    file(&root.join("skills/example/SKILL.md"), skill);
    file(
        &root.join("skills/registry.yaml"),
        &registry_fixture(skill, "example", "''", "Fixture skill"),
    );
    file(&root.join("README.md"), catalog_markers());
    file(&root.join("docs/TAXONOMY.md"), catalog_markers());
    let index = root.join("skill-index.json");
    assert_eq!(validate_catalog(root, true).status.code(), Some(1));
    assert!(!index.exists());
    assert_eq!(json_success(validate_catalog(root, false))["skills"], 1);
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));
    file(&index, "stale");
    assert_eq!(validate_catalog(root, true).status.code(), Some(1));
    assert_eq!(fs::read_to_string(index).unwrap(), "stale");
}

#[test]
fn validate_catalog_reports_registry_drift_without_rewriting_it() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let skill = "---\nname: example\ndescription: Fixture skill\nmetadata:\n  version: 0.1.0\n  domain: role\n---\n# Example\n";
    file(&root.join("package.json"), "{\"version\": \"1.0.0\"}");
    file(&root.join("skills/example/SKILL.md"), skill);
    let registry = registry_fixture(skill, "example", "0.1.0", "Fixture skill");
    file(&root.join("skills/registry.yaml"), &registry);
    file(&root.join("README.md"), catalog_markers());
    file(&root.join("docs/TAXONOMY.md"), catalog_markers());
    assert_eq!(json_success(validate_catalog(root, false))["skills"], 1);
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));

    // Frontmatter bumped without regenerating the registry.
    file(
        &root.join("skills/example/SKILL.md"),
        &skill.replace("0.1.0", "0.2.0"),
    );
    let output = validate_catalog(root, true);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("[catalog] registry desincronizado"),
        "{stdout}"
    );
    assert!(stdout.contains("example: version"), "{stdout}");
    assert_eq!(
        fs::read_to_string(root.join("skills/registry.yaml")).unwrap(),
        registry
    );

    // Restored registry passes again; a new file in the tree is drift.
    file(&root.join("skills/example/SKILL.md"), skill);
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));
    file(&root.join("skills/example/references/notes.md"), "extra\n");
    let output = validate_catalog(root, true);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("registry desincronizado"), "{stdout}");
    assert!(stdout.contains("references/notes.md"), "{stdout}");
}

// --- M4 / #163: real interruption inside the activation window -------------------------
//
// The child is a real `mr install --source` running the production activation path.
// `MR_TEST_ACTIVATION_BARRIER` makes it write the current phase and stop itself with
// SIGSTOP, so the harness can deliver SIGKILL exactly after the `pending` journal write
// and exactly after the atomic swap. No window is timed with sleeps.

fn install_source(home: &Path, data: &Path, source: &Path) -> Output {
    mr(home)
        .env("XDG_DATA_HOME", data)
        .args(["install", "--allow-unauthenticated", "--source"])
        .arg(source)
        .output()
        .unwrap()
}

fn store_path(current: &Path) -> PathBuf {
    current.with_file_name(".activation-current")
}

/// Runtime journal (`state.json`) of the activation store that owns `current`.
fn journal(current: &Path) -> Value {
    serde_json::from_slice(&fs::read(store_path(current).join("state.json")).unwrap()).unwrap()
}

/// Retained and leftover slots: 32 hex lowercase directories inside the store.
fn slots(current: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(store_path(current))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.len() == 32
                        && name
                            .bytes()
                            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                })
        })
        .filter(|path| path.symlink_metadata().is_ok_and(|info| info.is_dir()))
        .collect();
    found.sort();
    found
}

/// `runtime` must be a real directory whose manifest `doctor --fast` accepts.
fn assert_verifiable(home: &Path, runtime: &Path) -> String {
    let metadata = fs::symlink_metadata(runtime).unwrap();
    assert!(
        metadata.is_dir(),
        "{} is not a real directory",
        runtime.display()
    );
    let output = mr(home)
        .args(["doctor", "--fast", "--runtime"])
        .arg(runtime)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}: {}",
        runtime.display(),
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    report["version"].as_str().unwrap().to_owned()
}

fn assert_version(home: &Path, runtime: &Path, version: &str) {
    assert_eq!(assert_verifiable(home, runtime), version);
}

/// A real `mr install` paused by the activation barrier, so the test can kill it.
struct Interrupted {
    child: Child,
    barrier: PathBuf,
    stderr: Option<ChildStderr>,
}

impl Interrupted {
    fn install(home: &Path, data: &Path, source: &Path, barrier: &Path) -> Self {
        let mut child = mr(home)
            .env("XDG_DATA_HOME", data)
            .env("MR_TEST_ACTIVATION_BARRIER", barrier)
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(source)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take();
        Self {
            child,
            barrier: barrier.to_owned(),
            stderr,
        }
    }

    /// Waits until the child stops at `point`; it stays stopped when this returns.
    fn wait_for(&mut self, point: &str) {
        let pid = i32::try_from(self.child.id()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let mut status = 0;
            let waited =
                unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG | libc::WUNTRACED) };
            if waited == pid {
                if !libc::WIFSTOPPED(status) {
                    let mut text = String::new();
                    if let Some(stderr) = self.stderr.take() {
                        let _ = BufReader::new(stderr).read_to_string(&mut text);
                    }
                    panic!("child left the activation window before {point}: {status}\n{text}");
                }
                assert_eq!(
                    fs::read_to_string(&self.barrier).unwrap(),
                    point,
                    "child reported an unexpected activation phase"
                );
                return;
            }
            if waited == -1 {
                panic!(
                    "activation barrier {point} is unreachable: {}",
                    std::io::Error::last_os_error()
                );
            }
            assert!(
                Instant::now() < deadline,
                "activation barrier {point} not reached in time"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Resumes the stopped child so it reaches the next activation phase.
    fn release(&mut self) {
        let pid = i32::try_from(self.child.id()).unwrap();
        assert_eq!(unsafe { libc::kill(pid, libc::SIGCONT) }, 0);
    }

    /// Delivers SIGKILL while the child is stopped inside the activation window.
    fn kill(mut self) {
        self.child.kill().unwrap();
        let status = self.child.wait().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGKILL), "{status:?}");
    }
}

impl Drop for Interrupted {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn interrupted_activation_before_the_swap_keeps_the_previous_runtime() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let data = home.join("xdg");
    let old = home.join("old");
    let new = home.join("new");
    fixture(&old, "1.0.0");
    fixture(&new, "2.0.0");
    let current = data.join("machineroom/current");
    assert_eq!(
        json_success(install_source(home, &data, &old))["version"],
        "1.0.0"
    );
    let inode = fs::metadata(&current).unwrap().ino();

    let mut paused = Interrupted::install(home, &data, &new, &home.join("barrier"));
    paused.wait_for("pending");
    let pending = journal(&current);
    assert_eq!(pending["pending"]["had_runtime"], true);
    assert_eq!(pending["pending"]["slot"].as_str().unwrap().len(), 32);
    paused.kill();

    // The kill landed inside the window: journal pending, no swap yet.
    let state = journal(&current);
    assert!(state["pending"].is_object(), "{state}");
    assert_eq!(fs::metadata(&current).unwrap().ino(), inode);
    assert_version(home, &current, "1.0.0");
    assert_eq!(home.join(".machineroom").canonicalize().unwrap(), current);

    // The next invocation replays the journal even when it then refuses to roll back
    // (the first install has no retained release).
    let refused = mr(home)
        .env("XDG_DATA_HOME", &data)
        .arg("rollback")
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&refused.stdout).contains("no previous runtime release"),
        "{}",
        String::from_utf8_lossy(&refused.stdout)
    );
    assert_eq!(journal(&current), json!({"retained": []}));
    assert_version(home, &current, "1.0.0");

    // A later install completes, retains the previous release and rolls back to it.
    assert_eq!(
        json_success(install_source(home, &data, &new))["version"],
        "2.0.0"
    );
    assert_version(home, &current, "2.0.0");
    let report = json_success(
        mr(home)
            .env("XDG_DATA_HOME", &data)
            .arg("rollback")
            .output()
            .unwrap(),
    );
    assert_eq!(report["version"], "1.0.0");
    assert_eq!(report["origin"], "local-unauthenticated:1.0.0");
    assert_eq!(report["digest_matches"], true);
    assert_version(home, &current, "1.0.0");
    let manifest: Value =
        serde_json::from_slice(&fs::read(current.join(".runtime-manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], "1.0.0");
    assert_eq!(manifest["origin"], "local-unauthenticated:1.0.0");
    let state = journal(&current);
    assert!(state["pending"].is_null(), "{state}");
    assert_eq!(state["retained"].as_array().unwrap().len(), 1);
    for slot in slots(&current) {
        assert!(matches!(
            assert_verifiable(home, &slot).as_str(),
            "1.0.0" | "2.0.0"
        ));
    }
}

#[test]
fn interrupted_activation_after_the_swap_is_replayed_before_any_new_use() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let data = home.join("xdg");
    let old = home.join("old");
    let new = home.join("new");
    fixture(&old, "1.0.0");
    fixture(&new, "2.0.0");
    let current = data.join("machineroom/current");
    assert_eq!(
        json_success(install_source(home, &data, &old))["version"],
        "1.0.0"
    );

    let mut paused = Interrupted::install(home, &data, &new, &home.join("barrier"));
    paused.wait_for("pending");
    paused.release();
    paused.wait_for("exchanged");
    paused.kill();

    // The swap already happened: `current` is a complete verified tree (never partial),
    // but the journal still holds the `pending` entry.
    let state = journal(&current);
    let pending = &state["pending"];
    assert!(pending.is_object(), "{state}");
    assert_eq!(
        fs::metadata(&current).unwrap().ino(),
        pending["inode"].as_u64().unwrap()
    );
    assert_version(home, &current, "2.0.0");

    // The next install replays the journal (undo), then activates the same payload.
    assert_eq!(
        json_success(install_source(home, &data, &new))["version"],
        "2.0.0"
    );
    let state = journal(&current);
    assert!(state["pending"].is_null(), "{state}");
    let retained = state["retained"].as_array().unwrap();
    assert_eq!(retained.len(), 1);
    assert_version(home, &current, "2.0.0");
    assert_eq!(
        assert_verifiable(
            home,
            &store_path(&current).join(retained[0].as_str().unwrap())
        ),
        "1.0.0"
    );

    // Rollback restores the retained release together with its manifest.
    let report = json_success(
        mr(home)
            .env("XDG_DATA_HOME", &data)
            .arg("rollback")
            .output()
            .unwrap(),
    );
    assert_eq!(report["version"], "1.0.0");
    assert_version(home, &current, "1.0.0");
    let manifest: Value =
        serde_json::from_slice(&fs::read(current.join(".runtime-manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], "1.0.0");
}

#[test]
fn repeated_interruptions_never_leave_a_partial_current() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let data = home.join("xdg");
    let old = home.join("old");
    let new = home.join("new");
    fixture(&old, "1.0.0");
    fixture(&new, "2.0.0");
    let current = data.join("machineroom/current");
    assert_eq!(
        json_success(install_source(home, &data, &old))["version"],
        "1.0.0"
    );

    // Two consecutive activations interrupted: before the swap, then after the swap.
    let mut first = Interrupted::install(home, &data, &new, &home.join("barrier"));
    first.wait_for("pending");
    first.kill();
    assert!(journal(&current)["pending"].is_object());
    assert_version(home, &current, "1.0.0");

    let mut second = Interrupted::install(home, &data, &new, &home.join("barrier"));
    second.wait_for("pending");
    // This run replayed the first journal before announcing its own pending entry.
    second.release();
    second.wait_for("exchanged");
    second.kill();
    assert!(journal(&current)["pending"].is_object());
    assert_version(home, &current, "2.0.0");

    // Recovery via rollback restores the confirmed release and then refuses, because
    // nothing has been retained yet.
    let refused = mr(home)
        .env("XDG_DATA_HOME", &data)
        .arg("rollback")
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    let state = journal(&current);
    assert!(state["pending"].is_null(), "{state}");
    assert_eq!(state["retained"], json!([]));
    assert_version(home, &current, "1.0.0");

    // Interrupted activations only leave verified trees behind, never a half slot.
    let leftovers = slots(&current);
    assert!(leftovers.len() >= 2, "{leftovers:?}");
    for slot in &leftovers {
        assert!(matches!(
            assert_verifiable(home, slot).as_str(),
            "1.0.0" | "2.0.0"
        ));
    }

    // The install path still works after the interruptions.
    assert_eq!(
        json_success(install_source(home, &data, &new))["version"],
        "2.0.0"
    );
    assert_version(home, &current, "2.0.0");
    assert_eq!(
        json_success(
            mr(home)
                .env("XDG_DATA_HOME", &data)
                .arg("rollback")
                .output()
                .unwrap()
        )["version"],
        "1.0.0"
    );
    assert_version(home, &current, "1.0.0");
}
