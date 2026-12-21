use super::*;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;

fn err(result: Result<impl Sized>) -> String {
    match result {
        Ok(_) => panic!("must fail"),
        Err(error) => error.to_string(),
    }
}

/// A scratch directory under `/tmp`, the scope `clean_temp` accepts.
fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("mr-handlers-")
        .tempdir_in("/tmp")
        .unwrap()
}

/// Ages a file's access time by `days` so the retention filter sees it as old.
fn age(path: &Path, days: u64) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let then = libc::timespec {
        tv_sec: (now - days * 86_400).try_into().unwrap(),
        tv_nsec: 0,
    };
    let times = [then, then];
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is NUL-terminated and `times` holds two valid timespecs.
    let code = unsafe { libc::utimensat(libc::AT_FDCWD, name.as_ptr(), times.as_ptr(), 0) };
    assert_eq!(code, 0);
}

fn git_ok(repo: &Path, args: &[&str]) {
    let output = git(repo, args, 30).unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git_ok(repo, &["init", "-q", "-b", "main"]);
    git_ok(repo, &["config", "user.email", "test@example.invalid"]);
    git_ok(repo, &["config", "user.name", "Test"]);
    fs::write(repo.join("a"), "a").unwrap();
    git_ok(repo, &["add", "a"]);
    git_ok(repo, &["commit", "-q", "-m", "init"]);
    git_ok(repo, &["branch", "merged-topic"]);
    dir
}

#[test]
fn temp_directories_default_to_tmp_and_var_tmp() {
    let dirs = temp_directories(&json!({})).unwrap();
    assert_eq!(dirs.len(), 2);
    assert!(
        dirs.iter()
            .all(|dir| dir.starts_with("/tmp") || dir.starts_with("/var/tmp"))
    );
}

#[test]
fn temp_directories_accept_paths_and_lists_inside_scope() {
    let dir = scratch();
    let path = dir.path().to_str().unwrap();
    assert_eq!(
        temp_directories(&json!({"directory": path})).unwrap(),
        [dir.path().canonicalize().unwrap()]
    );
    assert_eq!(
        temp_directories(&json!({"directory": [path, path]}))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn temp_directories_reject_bad_shapes_and_escapes() {
    let cases = [
        (json!({"directory": 3}), "must be a path or a list"),
        (json!({"directory": [3]}), "must be paths"),
        (json!({"directory": "/etc"}), "escapes the approved scope"),
    ];
    for (params, message) in cases {
        let error = err(temp_directories(&params));
        assert!(error.contains(message), "{params}: {error}");
    }
    let dir = scratch();
    let link = dir.path().join("escape");
    std::os::unix::fs::symlink("/etc", &link).unwrap();
    let error = err(temp_directories(&json!({"directory": link})));
    assert!(error.contains("escapes the approved scope"), "{error}");
}

#[test]
fn clean_temp_dry_run_counts_only_old_files() {
    let dir = scratch();
    fs::write(dir.path().join("old"), "12345").unwrap();
    fs::write(dir.path().join("new"), "1").unwrap();
    age(&dir.path().join("old"), 30);
    let output = clean_temp(&json!({
        "directory": dir.path(), "dry_run": true, "max_age_days": 7, "snapshot_id": "s1"
    }))
    .unwrap();
    assert_eq!(output.result["removed_files"], 1);
    assert_eq!(output.result["removed_bytes"], 5);
    assert_eq!(output.result["dry_run"], true);
    assert_eq!(output.snapshot_id.as_deref(), Some("s1"));
    assert!(dir.path().join("old").exists());
}

#[test]
fn clean_temp_removes_old_files_and_keeps_recent_ones() {
    let dir = scratch();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("sub/old"), "xx").unwrap();
    fs::write(dir.path().join("new"), "1").unwrap();
    age(&dir.path().join("sub/old"), 30);
    let output = clean_temp(&json!({"directory": dir.path()})).unwrap();
    assert_eq!(output.result["removed_files"], 1);
    assert!(!dir.path().join("sub/old").exists());
    assert!(dir.path().join("new").exists());
    assert!(output.snapshot_id.is_none());
}

#[test]
fn hygiene_lists_merged_branches_without_deleting_in_dry_run() {
    let dir = repository();
    let output = hygiene(
        dir.path(),
        &json!({"dry_run": true, "delete_merged_branches": true}),
        30,
    )
    .unwrap();
    assert_eq!(output.result["current_branch"], "main");
    assert_eq!(output.result["dirty"], false);
    assert_eq!(output.result["merged_branches"], json!(["merged-topic"]));
    assert_eq!(output.result["deleted"], json!([]));
}

#[test]
fn hygiene_refuses_to_delete_with_uncommitted_work() {
    let dir = repository();
    fs::write(dir.path().join("a"), "changed").unwrap();
    let error = err(hygiene(
        dir.path(),
        &json!({"delete_merged_branches": true}),
        30,
    ));
    assert!(error.contains("uncommitted work"), "{error}");
}

#[test]
fn hygiene_deletes_merged_branches_except_protected_ones() {
    let dir = repository();
    git_ok(dir.path(), &["branch", "develop"]);
    let output = hygiene(dir.path(), &json!({"delete_merged_branches": true}), 30).unwrap();
    assert_eq!(output.result["deleted"], json!(["merged-topic"]));
    let branches = git_text(dir.path(), &["branch", "--format=%(refname:short)"], 30).unwrap();
    assert_eq!(branches.lines().collect::<Vec<_>>(), ["develop", "main"]);
}

#[test]
fn git_text_reports_the_failing_subcommand() {
    let dir = tempfile::tempdir().unwrap();
    let error = err(git_text(dir.path(), &["status"], 30));
    assert!(error.starts_with("git status failed"), "{error}");
}

#[test]
fn valid_repository_accepts_only_owner_slash_name() {
    for good in ["owner/repo", "o-1/r_2.x"] {
        assert!(valid_repository(good), "{good}");
    }
    for bad in ["repo", "/repo", "owner/", "a/b/c", "own er/repo", "o/r;x"] {
        assert!(!valid_repository(bad), "{bad}");
    }
}
