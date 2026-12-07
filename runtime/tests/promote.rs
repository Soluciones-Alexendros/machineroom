use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUN: &str = "12345678-1234-4234-8234-123456789abc";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "mr-promote-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(repo: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn digest_tree(root: &Path) -> String {
    fn walk(root: &Path, directory: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_name() == ".git" {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, paths);
            } else {
                paths.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    let mut paths = Vec::new();
    walk(root, root, &mut paths);
    paths.sort();
    let mut digest = Sha256::new();
    for relative in paths {
        digest.update(relative.as_os_str().as_bytes());
        digest.update([0]);
        digest.update(fs::read(root.join(&relative)).unwrap());
        digest.update([0]);
    }
    format!("{:x}", digest.finalize())
}

fn fixture() -> (Scratch, PathBuf, String, String, Vec<u8>) {
    let scratch = Scratch::new();
    let repo = scratch.0.join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("README.md"), "readme\n").unwrap();
    fs::write(repo.join("a.txt"), "base\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    let base = String::from_utf8(git(&repo, &["rev-parse", "HEAD"])).unwrap();
    let base = base.trim().to_owned();

    fs::write(repo.join("a.txt"), "changed\n").unwrap();
    let patch = git(
        &repo,
        &["diff", "--binary", "--full-index", "HEAD", "--", "a.txt"],
    );
    git(&repo, &["checkout", "--", "a.txt"]);
    let changed = fs::read(repo.join("a.txt")).unwrap();
    assert_eq!(changed, b"base\n");

    let expected = scratch.0.join("expected");
    fs::create_dir(&expected).unwrap();
    fs::write(expected.join("README.md"), "readme\n").unwrap();
    fs::write(expected.join("a.txt"), "changed\n").unwrap();
    let staging = digest_tree(&expected);

    let run = repo.join(".machineroom/runs").join(RUN);
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("task.patch"), &patch).unwrap();
    fs::write(
        run.join("task.manifest.json"),
        serde_json::to_vec_pretty(&json!({
            "files": ["a.txt"],
            "sha256": {"a.txt": sha(b"changed\n")},
            "base_revision": base,
            "patch_sha256": sha(&patch),
            "task_id": "task"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        run.join("integrated.manifest.json"),
        serde_json::to_vec_pretty(&json!({
            "schema_version": 1,
            "run_id": RUN,
            "base_revision": base,
            "order": ["task"],
            "files": ["a.txt"],
            "sha256": {"a.txt": sha(b"changed\n")},
            "staging_digest": staging
        }))
        .unwrap(),
    )
    .unwrap();
    (scratch, repo, base, staging, patch)
}

fn promote(repo: &Path, apply: bool) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
    command
        .args(["promote", "--repo"])
        .arg(repo)
        .args(["--run", RUN, "--json"]);
    if apply {
        command.arg("--apply");
    }
    command.output().unwrap()
}

#[test]
fn promote_dry_run_and_apply_are_atomic() {
    let (_scratch, repo, _base, _staging, _patch) = fixture();
    let dry = promote(&repo, false);
    assert_eq!(dry.status.code(), Some(0), "{dry:?}");
    let report: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(report["outcome"], "pass");
    assert_eq!(report["dry_run"], true);
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"base\n");

    let applied = promote(&repo, true);
    assert_eq!(applied.status.code(), Some(0), "{applied:?}");
    let report: Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(report["applied"], true);
    assert_eq!(report["evidence_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"changed\n");
    assert!(
        repo.join(".machineroom/runs")
            .join(RUN)
            .join("promotion.json")
            .is_file()
    );
}

#[test]
fn promote_rejects_a_tampered_patch_without_touching_the_tree() {
    let (_scratch, repo, _base, _staging, patch) = fixture();
    let run = repo.join(".machineroom/runs").join(RUN);
    let mut tampered = patch;
    tampered.push(b'\n');
    fs::write(run.join("task.patch"), &tampered).unwrap();
    let rejected = promote(&repo, true);
    assert_eq!(rejected.status.code(), Some(1), "{rejected:?}");
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"base\n");
    assert!(!run.join("promotion.json").exists());
}

#[test]
fn promote_requires_the_reviewed_base_revision() {
    let (_scratch, repo, _base, _staging, _patch) = fixture();
    fs::write(repo.join("README.md"), "newer\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "newer"]);
    let rejected = promote(&repo, false);
    assert_eq!(rejected.status.code(), Some(1), "{rejected:?}");
    let report: Value = serde_json::from_slice(&rejected.stdout).unwrap();
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("differs from the reviewed base")
    );
}
