//! `mr release lock` matches the historical Python generator byte for byte.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn mr() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mr"))
}

fn write(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

fn fixture(root: &Path) {
    write(
        &root.join("package.json"),
        "{\"version\":\"1.2.3\"}\n",
        0o644,
    );
    write(&root.join("bin/mr"), "#!/bin/sh\n", 0o755);
    write(&root.join("skills/example/SKILL.md"), "# example\n", 0o644);
    write(
        &root.join(".cursor/agents/mr-planner.md"),
        "planner\n",
        0o644,
    );
    write(&root.join(".cursor-plugin/plugin.json"), "{}\n", 0o644);
}

fn python_lock(root: &Path) {
    let status = Command::new("python3")
        .env("PYTHONPATH", repo().join("tools"))
        .args([
            "-c",
            "import sys; from pathlib import Path; from harness.bootstrap import write_release_lock; write_release_lock(Path(sys.argv[1]))",
        ])
        .arg(root)
        .status()
        .expect("python3 is required to prove lock equivalence");
    assert!(status.success(), "python write_release_lock failed");
}

fn pack_tar(source: &Path, archive: &Path, prefix: &str) {
    let status = Command::new("tar")
        .args(["-cf"])
        .arg(archive)
        .arg("-C")
        .arg(source)
        .arg(prefix)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn native_lock_matches_python_bytes() {
    let dir = tempdir().unwrap();
    fixture(dir.path());
    python_lock(dir.path());
    let python = fs::read(dir.path().join("machineroom.lock")).unwrap();
    fs::remove_file(dir.path().join("machineroom.lock")).unwrap();
    let output = mr()
        .args(["release", "lock", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let native = fs::read(dir.path().join("machineroom.lock")).unwrap();
    assert_eq!(python, native);
}

#[test]
fn check_fails_when_payload_changes() {
    let dir = tempdir().unwrap();
    fixture(dir.path());
    assert!(
        mr().args(["release", "lock", "--root"])
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    assert!(
        mr().args(["release", "lock", "--check", "--root"])
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    fs::write(dir.path().join("package.json"), "{\"version\":\"9.9.9\"}\n").unwrap();
    let failed = mr()
        .args(["release", "lock", "--check", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(2));
}

#[test]
fn append_inserts_the_same_lock_python_would_write() {
    let dir = tempdir().unwrap();
    let tree = dir.path().join("stage");
    let package = tree.join("machineroom-1.2.3");
    fixture(&package);
    let archive = dir.path().join("machineroom-1.2.3.tar");
    pack_tar(&tree, &archive, "machineroom-1.2.3");
    let output = mr()
        .args(["release", "lock", "--append", "--archive"])
        .arg(&archive)
        .args(["--version", "1.2.3"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let extracted = dir.path().join("out");
    fs::create_dir(&extracted).unwrap();
    assert!(
        Command::new("tar")
            .args(["--same-permissions", "-xf"])
            .arg(&archive)
            .arg("-C")
            .arg(&extracted)
            .status()
            .unwrap()
            .success()
    );
    let native = fs::read(extracted.join("machineroom-1.2.3/machineroom.lock")).unwrap();
    fs::remove_file(extracted.join("machineroom-1.2.3/machineroom.lock")).unwrap();
    python_lock(&extracted.join("machineroom-1.2.3"));
    let python = fs::read(extracted.join("machineroom-1.2.3/machineroom.lock")).unwrap();
    assert_eq!(python, native);
}

#[test]
fn symlink_payload_is_rejected() {
    let dir = tempdir().unwrap();
    fixture(dir.path());
    std::os::unix::fs::symlink("package.json", dir.path().join("alias.json")).unwrap();
    let output = mr()
        .args(["release", "lock", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
}
