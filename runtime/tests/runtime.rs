use machineroom_runtime::{doctor_fast, status, validate_release};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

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
