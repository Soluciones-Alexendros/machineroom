mod common;
use common::ClearEnv;
use machineroom_runtime::{doctor_fast, status, validate_release};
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
        "rendered/.machineroom-payload",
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
        .env_clear_keep_coverage()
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
    assert_eq!(result["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(result["result"]["tools"][0]["name"], "status");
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
fn host_and_external_profiles_do_not_create_project_state() {
    let temp = Scratch::new();
    for (operation, expected) in [
        ("install", "approval required"),
        ("publish", "approval required"),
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
#[ignore = "requires bubblewrap, Landlock, a systemd user scope and the static musl build (the guest has no /usr, so a glibc binary cannot exec)"]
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

#[test]
fn doctor_fast_names_the_files_behind_a_digest_mismatch() {
    let temp = Scratch::new();
    fs::write(temp.0.join("SKILL.md"), "payload").unwrap();
    let sha = format!("{:x}", Sha256::digest(b"payload"));
    let manifest = json!({
        "schema_version": 1, "version": "1.0.0",
        "digest": format!("{:x}", Sha256::digest(b"SKILL.md\0payload\0")),
        "files": {"SKILL.md": {"sha256": sha, "mode": 420}}
    });
    fs::write(temp.0.join(".runtime-manifest.json"), manifest.to_string()).unwrap();
    assert_eq!(doctor_fast(&temp.0).unwrap()["outcome"], "pass");

    let cache = temp.0.join("scripts/__pycache__");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("common.cpython-315.pyc"), "bytecode").unwrap();
    let detail = doctor_fast(&temp.0).unwrap_err().to_string();
    assert!(
        detail.starts_with("installed runtime digest mismatch"),
        "{detail}"
    );
    assert!(
        detail.contains("extra (1): scripts/__pycache__/common.cpython-315.pyc"),
        "{detail}"
    );
    assert!(
        detail.contains("only Python bytecode caches differ"),
        "{detail}"
    );

    fs::write(temp.0.join("SKILL.md"), "tampered").unwrap();
    let detail = doctor_fast(&temp.0).unwrap_err().to_string();
    assert!(detail.contains("changed (1): SKILL.md"), "{detail}");
    assert!(!detail.contains("only Python bytecode"), "{detail}");

    fs::write(temp.0.join("SKILL.md"), "payload").unwrap();
    fs::remove_dir_all(temp.0.join("scripts")).unwrap();
    fs::write(temp.0.join("notes__pycache__backup"), "not-a-cache").unwrap();
    let detail = doctor_fast(&temp.0).unwrap_err().to_string();
    assert!(
        detail.contains("extra (1): notes__pycache__backup"),
        "{detail}"
    );
    assert!(!detail.contains("only Python bytecode"), "{detail}");
}
