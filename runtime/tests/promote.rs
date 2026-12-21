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
    // git localizes its errors; assertions match the untranslated text.
    command.env("LC_ALL", "C").output().unwrap()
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

/// Tasks are integrated cumulatively, so a later patch may edit what an earlier one wrote.
#[test]
fn promote_applies_patches_that_build_on_each_other() {
    let (scratch, repo, base, _staging, patch) = fixture();
    let run = repo.join(".machineroom/runs").join(RUN);
    // Second task: starts from the result of the first one.
    fs::write(repo.join("a.txt"), "changed\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    fs::write(repo.join("a.txt"), "changed twice\n").unwrap();
    let second = git(&repo, &["diff", "--binary", "--full-index", "--", "a.txt"]);
    git(&repo, &["reset", "-q", "--hard", "HEAD"]);
    assert_ne!(patch, second);
    fs::write(run.join("second.patch"), &second).unwrap();
    fs::write(
        run.join("second.manifest.json"),
        json!({
            "files": ["a.txt"], "sha256": {"a.txt": sha(b"changed twice\n")},
            "base_revision": base, "patch_sha256": sha(&second), "task_id": "second"
        })
        .to_string(),
    )
    .unwrap();
    let expected = scratch.0.join("expected");
    fs::write(expected.join("a.txt"), "changed twice\n").unwrap();
    let path = run.join("integrated.manifest.json");
    let mut integrated: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    integrated["order"] = json!(["task", "second"]);
    integrated["staging_digest"] = json!(digest_tree(&expected));
    fs::write(&path, integrated.to_string()).unwrap();

    let dry = promote(&repo, false);
    assert_eq!(dry.status.code(), Some(0), "{dry:?}");
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"base\n");
    let applied = promote(&repo, true);
    assert_eq!(applied.status.code(), Some(0), "{applied:?}");
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"changed twice\n");
}

/// Every field of the run evidence is checked before the worktree is touched.
#[test]
fn promote_refuses_inconsistent_evidence() {
    let bad_sha = "0".repeat(64);
    // (file, JSON pointer, value, expected error)
    let cases = [
        (
            "integrated",
            "/schema_version",
            json!(2),
            "unsupported integrated manifest schema",
        ),
        (
            "integrated",
            "/base_revision",
            json!("main"),
            "invalid base revision",
        ),
        (
            "integrated",
            "/staging_digest",
            json!("x"),
            "invalid staging digest",
        ),
        (
            "integrated",
            "/staging_digest",
            json!(bad_sha),
            "staging digest differs after replay",
        ),
        ("integrated", "/order", json!([]), "empty order"),
        ("integrated", "/order", json!([7]), "invalid task id"),
        (
            "integrated",
            "/order",
            json!(["../task"]),
            "invalid task id",
        ),
        (
            "task",
            "/task_id",
            json!("other"),
            "invalid task manifest for task",
        ),
        (
            "task",
            "/patch_sha256",
            json!(bad_sha),
            "patch digest mismatch for task",
        ),
        ("task", "/files", json!(null), "missing file list"),
        ("task", "/files", json!([]), "differs from sha256 mapping"),
        ("task", "/sha256", json!(null), "missing sha256 mapping"),
        (
            "task",
            "/sha256",
            json!({"../x": "0"}),
            "invalid task manifest path",
        ),
        (
            "task",
            "/sha256",
            json!({".git/config": "0"}),
            "invalid task manifest path",
        ),
        (
            "task",
            "/sha256",
            json!({"a.txt": "deleted"}),
            "expected deleted file is present",
        ),
        (
            "task",
            "/sha256",
            json!({"a.txt": "0"}),
            "promotion digest mismatch for a.txt",
        ),
        (
            "task",
            "/sha256",
            json!({".": "0"}),
            "expected a regular file",
        ),
    ];
    for (name, pointer, value, expected) in cases {
        let (_scratch, repo, ..) = fixture();
        let run = repo.join(".machineroom/runs").join(RUN);
        let path = run.join(format!("{name}.manifest.json"));
        let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        *manifest.pointer_mut(pointer).unwrap() = value;
        fs::write(&path, manifest.to_string()).unwrap();
        let output = promote(&repo, true);
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(1), "{pointer}: {text}");
        assert!(text.contains(expected), "{pointer}: {text}");
        assert_eq!(
            fs::read(repo.join("a.txt")).unwrap(),
            b"base\n",
            "{pointer}"
        );
        assert!(!run.join("promotion.json").exists(), "{pointer}");
        let worktrees = String::from_utf8(git(&repo, &["worktree", "list"])).unwrap();
        assert_eq!(worktrees.lines().count(), 1, "{pointer}: {worktrees}");
    }
}

#[test]
fn promote_selects_the_run_and_requires_a_clean_worktree() {
    let (_scratch, repo, ..) = fixture();
    let mr = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .arg("promote")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap()
    };
    for (run, expected) in [
        ("not-a-uuid", "--run must be a run UUID"),
        (
            "00000000-0000-4000-8000-000000000000",
            "no integrated manifest",
        ),
    ] {
        let output = mr(&["--run", run]);
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(expected), "{error}");
    }
    // Without --run the newest integrated run is used; other directories are ignored.
    fs::create_dir(repo.join(".machineroom/runs/partial")).unwrap();
    let output = String::from_utf8(mr(&[]).stdout).unwrap();
    assert_eq!(
        output.trim(),
        format!("promote: pass (run={RUN}, applied=false)")
    );

    fs::write(repo.join("README.md"), "work in progress\n").unwrap();
    let dirty = mr(&["--apply"]);
    assert_eq!(dirty.status.code(), Some(1));
    assert!(
        String::from_utf8(dirty.stderr)
            .unwrap()
            .contains("clean tracked worktree")
    );
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"base\n");
    git(&repo, &["checkout", "--", "README.md"]);

    fs::remove_dir_all(repo.join(".machineroom/runs").join(RUN)).unwrap();
    let none = mr(&[]);
    assert!(
        String::from_utf8(none.stderr)
            .unwrap()
            .contains("no integrated run found")
    );
}

/// An untracked file in the way of the second patch: the first one is undone.
#[test]
fn failed_promotion_rolls_back_the_patches_already_applied() {
    let (scratch, repo, base, _staging, _patch) = fixture();
    let run = repo.join(".machineroom/runs").join(RUN);
    fs::write(repo.join("new.txt"), "new\n").unwrap();
    git(&repo, &["add", "-N", "new.txt"]);
    let second = git(
        &repo,
        &["diff", "--binary", "--full-index", "--", "new.txt"],
    );
    git(&repo, &["reset", "-q"]);
    fs::write(repo.join("new.txt"), "user file\n").unwrap();
    fs::write(run.join("second.patch"), &second).unwrap();
    fs::write(
        run.join("second.manifest.json"),
        json!({
            "files": ["new.txt"], "sha256": {"new.txt": sha(b"new\n")},
            "base_revision": base, "patch_sha256": sha(&second), "task_id": "second"
        })
        .to_string(),
    )
    .unwrap();
    let expected = scratch.0.join("expected");
    fs::write(expected.join("new.txt"), "new\n").unwrap();
    let path = run.join("integrated.manifest.json");
    let mut integrated: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    integrated["order"] = json!(["task", "second"]);
    integrated["staging_digest"] = json!(digest_tree(&expected));
    fs::write(&path, integrated.to_string()).unwrap();

    let output = promote(&repo, true);
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("already exists"), "{text}");
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"base\n");
    assert_eq!(fs::read(repo.join("new.txt")).unwrap(), b"user file\n");
    assert!(!run.join("promotion.json").exists());
}
