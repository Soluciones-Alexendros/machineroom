use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tempfile::TempDir;

const MR: &str = env!("CARGO_BIN_EXE_mr");

struct Fixture {
    temp: TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            temp: tempfile::tempdir().unwrap(),
        }
    }

    fn repo(&self) -> PathBuf {
        self.temp.path().join("repo")
    }

    fn home(&self) -> PathBuf {
        self.temp.path().join("home")
    }

    fn snapshots(&self) -> PathBuf {
        self.temp.path().join("snapshots")
    }

    fn prepare(&self) -> &Self {
        fs::create_dir_all(self.repo()).unwrap();
        fs::create_dir_all(self.home()).unwrap();
        self
    }

    fn command(&self) -> Command {
        let mut command = Command::new(MR);
        command
            .env_clear()
            .env("HOME", self.home())
            .env("SNAPSHOT_DIR", self.snapshots())
            .env(
                "PATH",
                std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            );
        command
    }

    fn run(&self, operation: &str, params: &Value) -> (i32, Value) {
        let mut command = self.command();
        command
            .args(["run", operation, "--repo"])
            .arg(self.repo())
            .args(["--params", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(params.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value = serde_json::from_str(stdout.trim()).unwrap_or_else(|error| {
            panic!(
                "invalid JSON ({error}): stdout={stdout} stderr={}",
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code().unwrap_or(-1), value)
    }

    fn run_approved(&self, operation: &str, params: &Value) -> (i32, Value) {
        let (_, blocked) = self.run(operation, params);
        assert_eq!(blocked["outcome"], "blocked", "{blocked}");
        let digest = blocked["plan_digest"].as_str().unwrap().to_owned();
        let mut command = self.command();
        command
            .env("MR_OPERATOR_APPROVAL", digest)
            .args(["run", operation, "--repo"])
            .arg(self.repo())
            .args(["--params", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(params.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON ({error}): stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code().unwrap_or(-1), value)
    }

    fn review(&self, operation: &str, params: &Value) -> (i32, Value) {
        let mut command = self.command();
        command
            .args(["review", operation, "--repo"])
            .arg(self.repo())
            .args(["--params", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(params.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON ({error}): stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code().unwrap_or(-1), value)
    }
}

#[test]
fn host_operation_requires_approval_and_leaves_reviewable_evidence() {
    let fixture = Fixture::new();
    fixture.prepare();
    let source = fixture.temp.path().join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("note.txt"), "snapshot me").unwrap();
    let params = json!({"snapshot_id": "snap-1", "sources": [source]});

    let (code, blocked) = fixture.run("create_snapshot", &params);
    assert_eq!(code, 3, "{blocked}");
    assert_eq!(blocked["outcome"], "blocked");
    assert!(blocked["detail"].as_str().unwrap().contains("approval"));
    assert_eq!(blocked["executor_available"], true);
    assert!(!fixture.snapshots().exists());
    assert!(!fixture.repo().join(".machineroom").exists());

    let (code, approved) = fixture.run_approved("create_snapshot", &params);
    assert_eq!(code, 0, "{approved}");
    assert_eq!(approved["outcome"], "succeeded");
    assert_eq!(approved["snapshot_id"], "snap-1");
    assert!(fixture.snapshots().join("snap-1/data.tar.gz").is_file());
    assert!(fixture.snapshots().join("snap-1/metadata.json").is_file());
    let evidence = approved["evidence"].as_str().unwrap();
    assert!(fixture.repo().join(evidence).is_file());

    let (code, review) = fixture.review("create_snapshot", &json!({"run_id": approved["run_id"]}));
    assert_eq!(code, 0, "{review}");
    assert_eq!(review["outcome"], "verified");
    assert_eq!(review["authorized"], false);
    assert_eq!(review["run_id"], approved["run_id"]);
    assert_eq!(review["evidence"], evidence);
}

#[test]
fn snapshot_is_required_before_a_host_mutation() {
    let fixture = Fixture::new();
    fixture.prepare();
    let cache = fixture.home().join(".cache/mr-scope-test");
    fs::create_dir_all(&cache).unwrap();
    let stale = cache.join("stale.bin");
    fs::write(&stale, b"stale").unwrap();
    let clean = json!({"directory": cache, "max_age_days": 0});

    let (code, blocked) = fixture.run("clean_userspace_caches", &clean);
    assert_eq!(code, 3, "{blocked}");
    let digest = blocked["plan_digest"].as_str().unwrap().to_owned();
    let (code, blocked) = {
        let mut command = fixture.command();
        command
            .env("MR_OPERATOR_APPROVAL", &digest)
            .args(["run", "clean_userspace_caches", "--repo"])
            .arg(fixture.repo())
            .args(["--params", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(clean.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.code().unwrap_or(-1),
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        )
    };
    assert_eq!(code, 3, "{blocked}");
    assert!(blocked["detail"].as_str().unwrap().contains("snapshot_id"));
    assert!(stale.is_file());

    let (code, snapshot) = fixture.run_approved(
        "create_snapshot",
        &json!({"snapshot_id": "snap-before-clean", "sources": [cache]}),
    );
    assert_eq!(code, 0, "{snapshot}");
    let clean = json!({
        "directory": cache,
        "max_age_days": 0,
        "snapshot_id": "snap-before-clean",
    });
    let (code, cleaned) = fixture.run_approved("clean_userspace_caches", &clean);
    assert_eq!(code, 0, "{cleaned}");
    assert_eq!(cleaned["result"]["removed_files"], 1);
    assert!(!stale.exists());
    assert_eq!(cleaned["snapshot_id"], "snap-before-clean");
}

#[test]
fn scope_escape_is_rejected_before_any_effect() {
    let fixture = Fixture::new();
    fixture.prepare();
    let outside = fixture.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let (code, snapshot) = fixture.run_approved(
        "create_snapshot",
        &json!({"snapshot_id": "snap-scope", "sources": [fixture.home()]}),
    );
    assert_eq!(code, 0, "{snapshot}");
    let params = json!({
        "directory": outside,
        "max_age_days": 0,
        "snapshot_id": "snap-scope"
    });
    let (code, rejected) = fixture.run_approved("clean_userspace_caches", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("escapes the approved scope")
    );

    let params = json!({"snapshot_id": "escape", "snapshot_dir": outside});
    let (code, rejected) = fixture.run_approved("create_snapshot", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("inside the user home")
    );
}

#[test]
fn publication_binds_files_and_destination_to_the_approved_plan() {
    let fixture = Fixture::new();
    fixture.prepare();
    let bin = fixture.temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let gh = bin.join("gh");
    fs::write(
        &gh,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"$HOME/gh.log\"\nprintf 'https://example.invalid/release\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let log = fixture.home().join("gh.log");
    let dist = fixture.repo().join("dist");
    fs::create_dir(&dist).unwrap();
    fs::write(dist.join("artifact.tar.gz"), b"payload").unwrap();
    let params = json!({
        "repository": "Soluciones-Alexendros/machineroom",
        "tag": "v99.0.0",
        "files": ["dist/artifact.tar.gz"],
        "notes": "fixture"
    });

    let (_, blocked) = fixture.run("publish", &params);
    let digest = blocked["plan_digest"].as_str().unwrap().to_owned();
    let mut command = fixture.command();
    command
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("MR_OPERATOR_APPROVAL", digest)
        .args(["run", "publish", "--repo"])
        .arg(fixture.repo())
        .args(["--params", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(params.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["outcome"], "succeeded");
    assert_eq!(
        report["result"]["release_url"],
        "https://example.invalid/release"
    );
    let invocation = fs::read_to_string(log).unwrap();
    assert!(invocation.contains("release create v99.0.0"));
    assert!(invocation.contains("Soluciones-Alexendros/machineroom"));
}
