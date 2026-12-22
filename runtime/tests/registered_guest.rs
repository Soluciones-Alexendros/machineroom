//! Guest side of the registered sandbox, run inside a real bubblewrap namespace.
//!
//! The systemd scope is the only layer left out, so these run wherever unprivileged user
//! namespaces and Landlock do. `/usr` is mounted so that a glibc build can start.
//! `scripts/tests/test_toolchain_scope.sh` covers the complete path with the static binary.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

const REASON_BWRAP: &str = "bubblewrap could not start";

fn guest(project: &Path, result: Option<&Path>, arguments: [&str; 2], input: &str) -> Output {
    let lib64 = if Path::new("/usr/lib64").is_dir() {
        "usr/lib64"
    } else {
        "usr/lib"
    };
    let mut command = Command::new("/usr/bin/bwrap");
    command
        .args([
            "--unshare-user",
            "--unshare-net",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--die-with-parent",
            "--new-session",
            "--disable-userns",
            "--cap-drop",
            "ALL",
            "--clearenv",
            "--bind",
        ])
        .arg(project)
        .args(["/work", "--ro-bind", env!("CARGO_BIN_EXE_mr"), "/mr"])
        .args(["--ro-bind", "/usr", "/usr"])
        .args(["--symlink", "usr/bin", "/bin"])
        .args(["--symlink", "usr/lib", "/lib"])
        .args(["--symlink", lib64, "/lib64"])
        .args(["--symlink", "/work/.mr-toolchain/tmp", "/tmp"])
        .args(["--dev", "/dev"]);
    if let Some(result) = result {
        command.arg("--ro-bind").arg(result).arg("/result");
    }
    let mut child = command
        .args(["--chdir", "/work", "--", "/mr"])
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect(REASON_BWRAP);
    // A rejected guest may exit before reading its request.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.starts_with("bwrap:"), "{REASON_BWRAP}: {stderr}");
    output
}

fn rejected(output: &Output, reason: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "must fail with: {reason}");
    assert!(stderr.contains(reason), "expected {reason:?} in {stderr:?}");
}

fn accepted(output: &Output) {
    assert!(output.status.success(), "{output:?}");
}

/// A toolchain snapshot with the given recipes.
fn snapshot(makefile: &str) -> TempDir {
    let project = tempfile::tempdir().unwrap();
    fs::write(project.path().join("Makefile"), makefile).unwrap();
    for folder in ["home", "tmp"] {
        fs::create_dir_all(project.path().join(".mr-toolchain").join(folder)).unwrap();
    }
    project
}

fn build(operation: &str, makefile: &str) -> Output {
    let project = snapshot(makefile);
    guest(project.path(), None, ["__registered-guest", operation], "")
}

fn tests(red: &str, red_exit: u8, green: &str, green_exit: u8) -> Output {
    build(
        "red_green",
        &format!(
            "test-red:\n\tmkdir -p dist\n\techo '{red}' > dist/test-red.json\n\texit {red_exit}\n\
             test-green:\n\techo '{green}' > dist/test-green.json\n\texit {green_exit}\n"
        ),
    )
}

const RED: &str = r#"{"cases":2,"failures":1,"errors":0}"#;
const GREEN: &str = r#"{"cases":2,"failures":0,"errors":0}"#;

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn red_green_needs_a_proven_failure_and_the_same_cases() {
    accepted(&tests(RED, 1, GREEN, 0));
    rejected(&tests(RED, 0, GREEN, 0), "must report failing test cases");
    rejected(
        &tests(GREEN, 1, GREEN, 0),
        "did not prove the expected result",
    );
    rejected(&tests(RED, 1, GREEN, 1), "make test-green failed");
    rejected(&tests(RED, 1, RED, 0), "did not prove the expected result");
    let fewer = r#"{"cases":1,"failures":0,"errors":0}"#;
    rejected(&tests(RED, 1, fewer, 0), "same number of cases");
    // The red recipe must not leave the green report ready.
    let forged = format!(
        "test-red:\n\tmkdir -p dist\n\techo '{RED}' > dist/test-red.json\n\
         \techo '{GREEN}' > dist/test-green.json\n\texit 1\ntest-green:\n\ttrue\n"
    );
    rejected(
        &build("red_green", &forged),
        "must be created by the green recipe",
    );
}

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn local_gates_run_offline_with_a_clean_environment() {
    accepted(&build(
        "local_gates",
        "validate:\n\ttest \"$$HOME\" = /work/.mr-toolchain/home\n\
         \t! python3 -c 'import socket; socket.socket()' 2>/dev/null\n\
         \t! touch /usr/escape 2>/dev/null\n\ttouch inside\n",
    ));
    rejected(
        &build("local_gates", "validate:\n\texit 1\n"),
        "make validate failed",
    );
}

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn builds_reject_missing_linked_and_malformed_outputs() {
    let sbom = |recipe: &str| build("sbom_generate", &format!("sbom:\n{recipe}"));
    let valid = r#"{"bomFormat":"CycloneDX","specVersion":"1.6","components":[]}"#;
    accepted(&sbom(&format!(
        "\tmkdir dist\n\techo '{valid}' > dist/sbom.cdx.json\n"
    )));
    rejected(&sbom("\texit 1\n"), "make sbom failed");
    rejected(&sbom("\ttrue\n"), "No such file");
    rejected(
        &sbom("\tmkdir dist\n\techo '{}' > dist/sbom.cdx.json\n"),
        "missing the CycloneDX envelope",
    );
    rejected(
        &sbom(&format!(
            "\tmkdir dist\n\techo '{valid}' > real\n\tln -s ../real dist/sbom.cdx.json\n"
        )),
        "Too many levels of symbolic links",
    );
}

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn publication_is_content_addressed_and_never_overwrites() {
    let project = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let source = files.path().join("sbom.json");
    let body = r#"{"bomFormat":"CycloneDX","specVersion":"1.6","components":[]}"#;
    let arguments = ["__registered-toolchain-publish", "sbom_generate"];
    let publish = || guest(project.path(), Some(&source), arguments, "");

    fs::write(&source, "{}").unwrap();
    rejected(&publish(), "missing the CycloneDX envelope");
    assert_eq!(project.path().read_dir().unwrap().count(), 0);

    fs::write(&source, body).unwrap();
    let digest = format!("{:x}", Sha256::digest(body));
    let relative = format!(".machineroom/build/sbom_generate/{digest}.json");
    for _ in 0..2 {
        let output = publish();
        accepted(&output);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            report,
            json!({"artifact": relative, "sha256": digest, "bytes": body.len()})
        );
        assert_eq!(
            fs::read_to_string(project.path().join(&relative)).unwrap(),
            body
        );
    }
    let published = project.path().join(&relative);
    fs::remove_file(&published).unwrap();
    fs::write(&published, "tampered").unwrap();
    rejected(&publish(), "differs from its content digest");
    assert_eq!(fs::read_to_string(&published).unwrap(), "tampered");
}

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn init_keeps_existing_state_and_refuses_links() {
    let project = tempfile::tempdir().unwrap();
    let state = project.path().join(".machineroom");
    let init = |input| guest(project.path(), None, ["__registered-guest", "init"], input);
    rejected(&init(r#"{"extra": 1}"#), "parameters are not supported");
    symlink("elsewhere", &state).unwrap();
    rejected(&init("{}"), "expected a real directory");
    fs::remove_file(&state).unwrap();
    accepted(&init("{}"));
    assert!(state.join("schemas").is_dir());
    assert!(state.join("project.yaml").is_file());
    fs::write(state.join("status.yaml"), "phase: VALIDATE\n").unwrap();
    accepted(&init("{}"));
    assert_eq!(
        fs::read_to_string(state.join("status.yaml")).unwrap(),
        "phase: VALIDATE\n"
    );
}

#[test]
#[ignore = "requires bubblewrap with unprivileged user namespaces and Landlock"]
fn artifacts_are_written_once_inside_the_project() {
    let project = tempfile::tempdir().unwrap();
    let write = |request: Value| {
        guest(
            project.path(),
            None,
            ["__registered-guest", "plan"],
            &request.to_string(),
        )
    };
    accepted(&write(json!({"name": "a.md", "content": "first"})));
    let path = project.path().join(".machineroom/plans/a.md");
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    rejected(
        &write(json!({"name": "a.md", "content": "second"})),
        "File exists",
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    rejected(
        &write(json!({"name": "../a.md", "content": "x"})),
        "single lowercase ASCII filename",
    );
}
