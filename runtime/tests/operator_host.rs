mod common;
use common::ClearEnv;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

const MR: &str = env!("CARGO_BIN_EXE_mr");
const APPROVAL_KEY: &[u8] = b"operator-test-key-0123456789abcdef";

/// Operator approval token: HMAC-SHA256(approval key, plan digest), as the runtime expects.
fn approval_token(digest: &str) -> String {
    let mut block = [0u8; 64];
    block[..APPROVAL_KEY.len()].copy_from_slice(APPROVAL_KEY);
    let inner_pad: Vec<u8> = block.iter().map(|byte| byte ^ 0x36).collect();
    let outer_pad: Vec<u8> = block.iter().map(|byte| byte ^ 0x5c).collect();
    let inner = Sha256::new()
        .chain_update(&inner_pad)
        .chain_update(digest.as_bytes())
        .finalize();
    format!(
        "{:x}",
        Sha256::new()
            .chain_update(&outer_pad)
            .chain_update(inner)
            .finalize()
    )
}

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

    fn host_root(&self) -> PathBuf {
        self.temp.path().join("host")
    }

    fn prepare(&self) -> &Self {
        fs::create_dir_all(self.repo()).unwrap();
        fs::create_dir_all(self.home()).unwrap();
        fs::create_dir_all(self.host_root()).unwrap();
        let config = self.home().join(".config/machineroom");
        fs::create_dir_all(&config).unwrap();
        let key = config.join("approval.key");
        fs::write(&key, APPROVAL_KEY).unwrap();
        fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
        self
    }

    fn command(&self) -> Command {
        let mut command = Command::new(MR);
        command
            .env_clear_keep_coverage()
            .env("HOME", self.home())
            .env("SNAPSHOT_DIR", self.snapshots())
            .env("MR_HOST_ROOT", self.host_root())
            .env(
                "PATH",
                std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            );
        command
    }

    fn digest(&self, operation: &str, params: &Value) -> String {
        let (_, blocked) = self.run(operation, params);
        assert_eq!(blocked["outcome"], "blocked", "{blocked}");
        blocked["plan_digest"].as_str().unwrap().to_owned()
    }

    fn run_command(&self, mut command: Command, operation: &str, params: &Value) -> (i32, Value) {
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
        let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON ({error}): stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code().unwrap_or(-1), value)
    }

    fn approved_env(
        &self,
        operation: &str,
        params: &Value,
        digest: &str,
        env: &[(&str, String)],
    ) -> (i32, Value) {
        let mut command = self.command();
        command
            .env("MR_OPERATOR_APPROVAL", approval_token(digest))
            .envs(env.iter().cloned());
        self.run_command(command, operation, params)
    }

    fn approved_unfenced(&self, operation: &str, params: &Value, digest: &str) -> (i32, Value) {
        let mut command = self.command();
        command
            .env("MR_OPERATOR_APPROVAL", approval_token(digest))
            .env_remove("MR_HOST_ROOT");
        self.run_command(command, operation, params)
    }

    fn snapshot(&self, id: &str, sources: &[PathBuf]) {
        let params = json!({"snapshot_id": id, "sources": sources});
        let (code, report) = self.run_approved("create_snapshot", &params);
        assert_eq!(code, 0, "{report}");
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
        let digest = self.digest(operation, params);
        self.approved_env(operation, params, &digest, &[])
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
            .env("MR_OPERATOR_APPROVAL", approval_token(&digest))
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
        .env("MR_OPERATOR_APPROVAL", approval_token(&digest))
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

fn touch_at(path: &Path, seconds_ago: u64) {
    let modified = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds_ago);
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
}

#[test]
fn package_cache_cleanup_requires_approval_snapshot_and_stays_in_scope() {
    let fixture = Fixture::new();
    fixture.prepare();
    let cache = fixture.host_root().join("var/cache/pacman/pkg");
    fs::create_dir_all(&cache).unwrap();
    let stale = cache.join("old.pkg.tar.zst");
    fs::write(&stale, b"old").unwrap();
    let params = json!({"directory": cache, "max_age_days": 0});

    let (code, blocked) = fixture.run("clean_package_cache", &params);
    assert_eq!(code, 3, "{blocked}");
    assert!(blocked["detail"].as_str().unwrap().contains("approval"));
    assert_eq!(blocked["executor_available"], true);
    assert!(stale.is_file());

    let digest = fixture.digest("clean_package_cache", &params);
    let (code, no_snapshot) = fixture.approved_env("clean_package_cache", &params, &digest, &[]);
    assert_eq!(code, 3, "{no_snapshot}");
    assert!(
        no_snapshot["detail"]
            .as_str()
            .unwrap()
            .contains("snapshot_id")
    );
    assert!(stale.is_file());

    fixture.snapshot("snap-cache", std::slice::from_ref(&cache));
    let dry = json!({
        "directory": cache,
        "max_age_days": 0,
        "snapshot_id": "snap-cache",
        "dry_run": true
    });
    let (code, report) = fixture.run_approved("clean_package_cache", &dry);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["removed_files"], 1);
    assert_eq!(report["result"]["dry_run"], true);
    assert!(stale.is_file());

    let params = json!({"directory": cache, "max_age_days": 0, "snapshot_id": "snap-cache"});
    let (code, cleaned) = fixture.run_approved("clean_package_cache", &params);
    assert_eq!(code, 0, "{cleaned}");
    assert_eq!(cleaned["result"]["removed_files"], 1);
    assert!(!stale.exists());
    assert_eq!(cleaned["snapshot_id"], "snap-cache");

    let (code, review) =
        fixture.review("clean_package_cache", &json!({"run_id": cleaned["run_id"]}));
    assert_eq!(code, 0, "{review}");
    assert_eq!(review["outcome"], "verified");
    assert_eq!(review["authorized"], false);

    let outside = fixture.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let params = json!({
        "directory": outside,
        "max_age_days": 0,
        "snapshot_id": "snap-cache"
    });
    let (code, rejected) = fixture.run_approved("clean_package_cache", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("escapes the approved host scope")
    );
}

#[test]
fn journal_cleanup_keeps_the_newest_file_and_ignores_unrelated_entries() {
    let fixture = Fixture::new();
    fixture.prepare();
    let journal = fixture.host_root().join("var/log/journal");
    fs::create_dir_all(&journal).unwrap();
    let older = journal.join("system@older.journal");
    let newest = journal.join("system@newest.journal");
    let unrelated = journal.join("notes.txt");
    fs::write(&older, b"older").unwrap();
    fs::write(&newest, b"newest").unwrap();
    fs::write(&unrelated, b"keep").unwrap();
    touch_at(&older, 200);
    touch_at(&newest, 100);
    touch_at(&unrelated, 200);

    fixture.snapshot("snap-journal", std::slice::from_ref(&journal));
    let params = json!({"directory": journal, "max_age_days": 0, "snapshot_id": "snap-journal"});
    let (code, cleaned) = fixture.run_approved("clean_journal", &params);
    assert_eq!(code, 0, "{cleaned}");
    assert_eq!(cleaned["result"]["removed_files"], 1);
    assert_eq!(cleaned["result"]["kept_files"], 1);
    assert!(!older.exists());
    assert!(newest.is_file());
    assert!(unrelated.is_file());

    let (code, review) = fixture.review("clean_journal", &json!({"run_id": cleaned["run_id"]}));
    assert_eq!(code, 0, "{review}");
    assert_eq!(review["outcome"], "verified");

    let params = json!({
        "directory": fixture.host_root(),
        "max_age_days": 0,
        "snapshot_id": "snap-journal"
    });
    let (code, rejected) = fixture.run_approved("clean_journal", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("escapes the approved host scope")
    );
}

#[test]
fn orphan_cleanup_only_removes_declared_packages_inside_the_fixture_database() {
    let fixture = Fixture::new();
    fixture.prepare();
    let database = fixture.host_root().join("var/lib/package-fixture");
    fs::create_dir_all(database.join("alpha")).unwrap();
    fs::create_dir_all(database.join("zeta-1.2.3")).unwrap();
    fs::write(database.join("README"), b"keep").unwrap();

    fixture.snapshot("snap-orphans", std::slice::from_ref(&database));
    let params = json!({
        "database": database,
        "orphans": ["alpha", "zeta-1.2.3", "gone"],
        "snapshot_id": "snap-orphans"
    });
    let (code, cleaned) = fixture.run_approved("clean_orphans", &params);
    assert_eq!(code, 0, "{cleaned}");
    assert_eq!(cleaned["result"]["removed"], json!(["alpha", "zeta-1.2.3"]));
    assert_eq!(cleaned["result"]["missing"], json!(["gone"]));
    assert!(!database.join("alpha").exists());
    assert!(!database.join("zeta-1.2.3").exists());
    assert!(database.join("README").is_file());

    let (code, review) = fixture.review("clean_orphans", &json!({"run_id": cleaned["run_id"]}));
    assert_eq!(code, 0, "{review}");
    assert_eq!(review["outcome"], "verified");

    let params = json!({
        "database": database,
        "orphans": ["../escape"],
        "snapshot_id": "snap-orphans"
    });
    let (code, rejected) = fixture.run_approved("clean_orphans", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("invalid package name")
    );

    let params = json!({
        "database": "/var/lib/pacman/local",
        "orphans": ["fixture-package"],
        "snapshot_id": "snap-orphans"
    });
    let digest = fixture.digest("clean_orphans", &params);
    let (code, blocked) = fixture.approved_unfenced("clean_orphans", &params, &digest);
    assert_eq!(code, 3, "{blocked}");
    assert!(
        blocked["detail"]
            .as_str()
            .unwrap()
            .contains("requires_real_host")
    );
}

#[test]
fn needrestart_restarts_only_the_services_in_the_fixture_report() {
    let fixture = Fixture::new();
    fixture.prepare();
    let report = fixture.host_root().join("needrestart.txt");
    fs::write(
        &report,
        b"NEEDRESTART-KCUR: 6.0.0-fixture\nNEEDRESTART-SVC: nginx.service\nNEEDRESTART-SVC: dbus.service\nNEEDRESTART-SVC: nginx.service\n",
    )
    .unwrap();
    let bin = fixture.temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let systemctl = bin.join("systemctl");
    fs::write(
        &systemctl,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$HOME/systemctl.log\"\n",
    )
    .unwrap();
    fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let log = fixture.home().join("systemctl.log");

    fixture.snapshot("snap-services", std::slice::from_ref(&report));
    let dry = json!({"report": report, "snapshot_id": "snap-services", "dry_run": true});
    let (code, report_only) = fixture.approved_env(
        "clean_needrestart",
        &dry,
        &fixture.digest("clean_needrestart", &dry),
        &[("PATH", path.clone())],
    );
    assert_eq!(code, 0, "{report_only}");
    assert_eq!(
        report_only["result"]["pending"],
        json!(["nginx.service", "dbus.service"])
    );
    assert_eq!(report_only["result"]["restarted"], json!([]));
    assert!(!log.exists());

    let params = json!({"report": report, "snapshot_id": "snap-services"});
    let (code, restarted) = fixture.approved_env(
        "clean_needrestart",
        &params,
        &fixture.digest("clean_needrestart", &params),
        &[("PATH", path)],
    );
    assert_eq!(code, 0, "{restarted}");
    assert_eq!(
        restarted["result"]["restarted"],
        json!(["nginx.service", "dbus.service"])
    );
    let invocation = fs::read_to_string(log).unwrap();
    assert_eq!(
        invocation.lines().collect::<Vec<_>>(),
        ["restart nginx.service", "restart dbus.service"]
    );

    let (code, review) =
        fixture.review("clean_needrestart", &json!({"run_id": restarted["run_id"]}));
    assert_eq!(code, 0, "{review}");
    assert_eq!(review["outcome"], "verified");

    let outside = fixture.temp.path().join("outside-report.txt");
    fs::write(&outside, b"NEEDRESTART-SVC: nginx.service\n").unwrap();
    let params = json!({"report": outside, "snapshot_id": "snap-services"});
    let (code, rejected) = fixture.run_approved("clean_needrestart", &params);
    assert_eq!(code, 3, "{rejected}");
    assert!(
        rejected["detail"]
            .as_str()
            .unwrap()
            .contains("escapes the approved host scope")
    );
}

#[test]
fn real_host_operations_stay_blocked_with_a_verifiable_reason() {
    let fixture = Fixture::new();
    fixture.prepare();
    for (operation, reason) in [
        ("update_firmware", "requires_real_host"),
        ("apply_hardening", "requires_real_host"),
        ("restore_snapshot", "requires_real_host"),
        ("install", "requires_real_host"),
        ("clean_routine", "composite routine"),
    ] {
        let params = json!({});
        let (code, blocked) = fixture.run(operation, &params);
        assert_eq!(code, 3, "{operation}: {blocked}");
        assert_eq!(blocked["executor_available"], false, "{operation}");
        assert!(blocked["detail"].as_str().unwrap().contains("approval"));

        let digest = fixture.digest(operation, &params);
        let (code, blocked) = fixture.approved_env(operation, &params, &digest, &[]);
        assert_eq!(code, 3, "{operation}: {blocked}");
        assert_eq!(blocked["outcome"], "blocked", "{operation}");
        assert_eq!(blocked["executor_available"], false, "{operation}");
        assert!(
            blocked["detail"].as_str().unwrap().contains(reason),
            "{operation}: {blocked}"
        );
    }
}

#[test]
fn published_plan_digest_is_not_operator_approval() {
    let fixture = Fixture::new();
    fixture.prepare();
    let cache = fixture.home().join(".cache/mr-scope-test");
    fs::create_dir_all(&cache).unwrap();
    let stale = cache.join("stale.bin");
    fs::write(&stale, b"stale").unwrap();
    let clean = json!({"directory": cache, "max_age_days": 0});
    let digest = fixture.digest("clean_userspace_caches", &clean);

    let mut command = fixture.command();
    command.env("MR_OPERATOR_APPROVAL", &digest);
    let (code, blocked) = fixture.run_command(command, "clean_userspace_caches", &clean);

    assert_eq!(code, 3, "{blocked}");
    assert!(
        blocked["detail"]
            .as_str()
            .unwrap()
            .contains("does not match"),
        "{blocked}"
    );
    assert!(stale.exists(), "the host must not change without consent");
}

fn detail(report: &Value) -> &str {
    report["detail"].as_str().unwrap()
}

/// Stderr of a review that must fail without reporting a verdict.
fn rejected_review(fixture: &Fixture, params: &Value) -> String {
    let mut child = fixture
        .command()
        .args(["review", "create_snapshot", "--repo"])
        .arg(fixture.repo())
        .args(["--params", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(params.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn snapshots_reject_unsafe_sources_and_leave_nothing_behind() {
    let fixture = Fixture::new();
    fixture.prepare();
    let source = fixture.temp.path().join("source");
    fs::create_dir(&source).unwrap();
    std::os::unix::fs::symlink("/etc", source.join("link")).unwrap();
    for (params, message) in [
        (
            json!({"snapshot_id": "s", "sources": [source]}),
            "symbolic links are not snapshotted",
        ),
        (
            json!({"snapshot_id": "s", "sources": ["relative"]}),
            "must be absolute",
        ),
        (json!({"snapshot_id": "s", "sources": [1]}), "must be paths"),
        (
            json!({"snapshot_id": "s", "sources": ["/"]}),
            "no usable name",
        ),
        (
            json!({"snapshot_id": "../s", "sources": []}),
            "invalid snapshot_id",
        ),
    ] {
        let (code, report) = fixture.run_approved("create_snapshot", &params);
        assert_eq!(code, 3, "{report}");
        assert!(detail(&report).contains(message), "{report}");
    }
    assert!(!fixture.snapshots().join("s").exists());
}

#[test]
fn a_tampered_snapshot_no_longer_authorises_a_mutation() {
    let fixture = Fixture::new();
    fixture.prepare();
    let cache = fixture.home().join(".cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("old"), b"old").unwrap();
    fixture.snapshot("snap", std::slice::from_ref(&cache));
    let (code, report) = fixture.run("validate_snapshot", &json!({"snapshot_id": "snap"}));
    assert_eq!(code, 0, "{report}");

    fs::write(fixture.snapshots().join("snap/data.tar.gz"), b"tampered").unwrap();
    let params = json!({"snapshot_id": "snap", "max_age_days": 0});
    let (code, report) = fixture.run_approved("clean_userspace_caches", &params);
    assert_eq!(code, 3, "{report}");
    assert!(
        detail(&report).contains("does not identify a verified snapshot"),
        "{report}"
    );
    assert!(cache.join("old").is_file());

    let metadata = fixture.snapshots().join("snap/metadata.json");
    fs::write(&metadata, r#"{"schema_version":1,"id":"other"}"#).unwrap();
    let (code, report) = fixture.run("validate_snapshot", &json!({"snapshot_id": "snap"}));
    assert_eq!(code, 3, "{report}");
    assert!(
        detail(&report).contains("does not match its identifier"),
        "{report}"
    );
}

#[test]
fn user_cache_cleanup_defaults_to_the_cache_and_protects_browser_profiles() {
    let fixture = Fixture::new();
    fixture.prepare();
    fixture.snapshot("snap", &[fixture.home()]);
    let params = json!({"snapshot_id": "snap", "max_age_days": 0});
    let (code, report) = fixture.run_approved("clean_userspace_caches", &params);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["removed_files"], 0);

    let cache = fixture.home().join(".cache");
    fs::create_dir_all(cache.join("mozilla")).unwrap();
    fs::write(cache.join("mozilla/keep"), b"k").unwrap();
    fs::write(cache.join("drop"), b"d").unwrap();
    let (code, report) = fixture.run_approved("clean_userspace_caches", &params);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["removed_files"], 1);
    assert!(cache.join("mozilla/keep").is_file());
    assert!(!cache.join("drop").exists());
}

#[test]
fn publication_rejects_unsafe_input_and_reports_gh_failures() {
    let fixture = Fixture::new();
    fixture.prepare();
    fs::write(fixture.repo().join("a.txt"), b"a").unwrap();
    fs::write(fixture.temp.path().join("outside.txt"), b"o").unwrap();
    let base = json!({"repository": "o/r", "tag": "v1", "files": ["a.txt"]});
    for (key, value, message) in [
        ("repository", json!("o/r/x"), "repository=owner/name"),
        ("tag", json!("-v1"), "safe tag"),
        ("files", json!([]), "nonempty files list"),
        ("files", json!([1]), "must be paths"),
        ("files", json!(["../outside.txt"]), "escapes the repository"),
        ("files", json!(["."]), "not a regular file"),
    ] {
        let mut params = base.clone();
        params[key] = value;
        let (code, report) = fixture.run_approved("publish", &params);
        assert_eq!(code, 3, "{report}");
        assert!(detail(&report).contains(message), "{report}");
    }

    let bin = fixture.temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let gh = bin.join("gh");
    fs::write(&gh, "#!/bin/sh\necho 'no such release' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let digest = fixture.digest("publish", &base);
    let (code, report) = fixture.approved_env("publish", &base, &digest, &[("PATH", path)]);
    assert_eq!(code, 3, "{report}");
    assert!(
        detail(&report).contains("gh release create failed: no such release"),
        "{report}"
    );
}

#[test]
fn host_paths_must_be_present_absolute_and_resolvable() {
    let fixture = Fixture::new();
    fixture.prepare();
    fixture.snapshot("snap", &[fixture.home()]);
    let missing = fixture.host_root().join("missing");
    for (params, message) in [
        (json!({"snapshot_id": "snap"}), "directory is required"),
        (
            json!({"snapshot_id": "snap", "directory": "var"}),
            "absolute path",
        ),
        (
            json!({"snapshot_id": "snap", "directory": missing}),
            "cannot be resolved",
        ),
        (
            json!({"snapshot_id": "snap", "directory": fixture.host_root()}),
            "escapes the approved host scope",
        ),
    ] {
        for operation in ["clean_package_cache", "clean_journal"] {
            let (code, report) = fixture.run_approved(operation, &params);
            assert_eq!(code, 3, "{report}");
            assert!(detail(&report).contains(message), "{report}");
        }
    }
}

#[test]
fn operator_key_problems_block_with_their_cause() {
    let fixture = Fixture::new();
    fixture.prepare();
    let params = json!({"dry_run": true});
    let digest = fixture.digest("hygiene", &params);
    let attempt = |token: &str| {
        let mut command = fixture.command();
        command.env("MR_OPERATOR_APPROVAL", token);
        fixture.run_command(command, "hygiene", &params)
    };
    let (code, report) = attempt("yes");
    assert_eq!(code, 3, "{report}");
    assert!(
        detail(&report).contains("must be the operator approval token"),
        "{report}"
    );

    let key = fixture.home().join(".config/machineroom/approval.key");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
    let (_, report) = attempt(&approval_token(&digest));
    assert!(detail(&report).contains("key unusable"), "{report}");
    fs::remove_file(&key).unwrap();
    let (_, report) = attempt(&approval_token(&digest));
    assert!(
        detail(&report).contains("key is not configured"),
        "{report}"
    );
}

#[test]
fn tampered_operator_evidence_fails_review() {
    let fixture = Fixture::new();
    fixture.prepare();
    let source = fixture.temp.path().join("source");
    fs::create_dir(&source).unwrap();
    let params = json!({"snapshot_id": "snap", "sources": [source]});
    let (code, done) = fixture.run_approved("create_snapshot", &params);
    assert_eq!(code, 0, "{done}");
    let run = json!({"run_id": done["run_id"]});
    let path = fixture.repo().join(done["evidence"].as_str().unwrap());
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();

    for (key, value) in [
        ("kind", json!("other")),
        ("outcome", json!("failed")),
        ("operation_id", json!("hygiene")),
        ("target", json!("/")),
        ("plan_digest", json!("short")),
        ("output_digest", json!("0".repeat(64))),
        ("artifacts", json!([])),
        ("artifacts", json!(null)),
    ] {
        let mut changed = original.clone();
        changed[key] = value;
        fs::write(&path, changed.to_string()).unwrap();
        let error = rejected_review(&fixture, &run);
        assert!(error.contains("operator evidence"), "{key}: {error}");
    }
    fs::write(&path, original.to_string()).unwrap();
    let (code, report) = fixture.review("create_snapshot", &run);
    assert_eq!(code, 0, "{report}");

    fs::write(fixture.snapshots().join("snap/data.tar.gz"), b"changed").unwrap();
    let error = rejected_review(&fixture, &run);
    assert!(error.contains("evidence artifact"), "{error}");
}
