use super::{apply_patch, artifact, hash, string};
use crate::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub(crate) fn git(root: &Path) -> Command {
    let mut command = Command::new("/usr/bin/timeout");
    command
        .args([
            "--kill-after=2s",
            "120s",
            "git",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .current_dir(root);
    for key in [
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_WORK_TREE",
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
    ] {
        command.env_remove(key);
    }
    command
}

fn run_git(root: &Path, args: &[&str], expected: i32) -> Result<Vec<u8>> {
    let result = git(root).args(args).output()?;
    if result.status.code() != Some(expected) {
        let detail = String::from_utf8_lossy(&result.stderr);
        return Err(format!(
            "git {} failed ({}): {}",
            args[0],
            result.status,
            detail.chars().take(1000).collect::<String>()
        )
        .into());
    }
    Ok(result.stdout)
}

fn owned_path(request: &Value, key: &str) -> Result<PathBuf> {
    let directory = Path::new(string(request, "temp_root")?);
    let name = string(request, key)?;
    if name.is_empty()
        || name.contains("..")
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
        || name.contains('/')
    {
        return Err(format!("invalid worktree name: {name:?}").into());
    }
    if !directory.symlink_metadata()?.is_dir() || directory.canonicalize()? != directory {
        return Err("worktree root must be a canonical real directory".into());
    }
    Ok(directory.join(name))
}

pub(crate) fn worktree(request: &Value, create: bool) -> Result<Value> {
    let repo = Path::new(string(request, "repo")?);
    let path = owned_path(request, "name")?;
    let target = path.to_str().ok_or("worktree path must be UTF-8")?;
    if create {
        let revision = string(request, "base_revision")?;
        if revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("invalid worktree base revision".into());
        }
        run_git(
            repo,
            &["worktree", "add", "--detach", "--", target, revision],
            0,
        )?;
    } else {
        if path.is_symlink() {
            return Err("linked worktree path rejected".into());
        }
        run_git(repo, &["worktree", "remove", "--force", "--", target], 0)?;
    }
    Ok(Value::Null)
}

fn paths(bytes: &[u8]) -> Result<BTreeSet<String>> {
    let text = std::str::from_utf8(bytes)?;
    Ok(text.split_terminator('\0').map(str::to_owned).collect())
}

fn changes(root: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let tracked = run_git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--name-only",
            "-z",
            "HEAD",
            "--",
            ".",
        ],
        0,
    )?;
    let untracked = paths(&run_git(
        root,
        &["ls-files", "-z", "--others", "--exclude-standard"],
        0,
    )?)?;
    let mut files = paths(&tracked)?;
    files.extend(untracked.iter().cloned());
    Ok((files, untracked))
}

pub(super) fn changed_files(request: &Value) -> Result<Value> {
    let root = Path::new(string(request, "root")?);
    Ok(json!(changes(root)?.0))
}

pub(super) fn replay_accepted(request: &Value) -> Result<Value> {
    let root = owned_path(request, "name")?;
    let revision = string(request, "base_revision")?;
    if !root.symlink_metadata()?.is_dir() || !root.join(".git").symlink_metadata()?.is_file() {
        return Err("accepted patches require a temporary linked worktree".into());
    }
    let head = run_git(&root, &["rev-parse", "--verify", "HEAD"], 0)?;
    if std::str::from_utf8(&head)?.trim_end() != revision {
        return Err("temporary worktree HEAD differs from the reviewed base revision".into());
    }
    run_git(&root, &["symbolic-ref", "--quiet", "HEAD"], 1)?;

    let accepted = request["accepted"]
        .as_array()
        .ok_or("missing accepted patches")?;
    for item in accepted {
        let manifest = item["manifest"]
            .as_object()
            .ok_or("missing accepted patch manifest")?;
        apply_patch(&json!({
            "root": root,
            "patch": string(item, "patch")?,
            "manifest": manifest,
            "base_revision": revision,
        }))?;
    }
    if let Some(task) = request["seal_task"].as_str() {
        run_git(&root, &["add", "-A"], 0)?;
        let staged = run_git(&root, &["diff", "--cached", "--name-only", "-z"], 0)?;
        if !staged.is_empty() {
            run_git(
                &root,
                &[
                    "-c",
                    "user.email=machineroom@local",
                    "-c",
                    "user.name=machineroom",
                    "commit",
                    "--no-gpg-sign",
                    "-m",
                    &format!("integrated-base-for-{task}"),
                ],
                0,
            )?;
        }
    }
    Ok(Value::Null)
}

pub(super) fn capture(request: &Value) -> Result<Value> {
    let root = Path::new(string(request, "root")?);
    let pinned = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)?;
    let (files, untracked) = changes(root)?;
    let permitted = request["files"]
        .as_array()
        .ok_or("missing approved paths")?;
    if files.len() != permitted.len()
        || !files
            .iter()
            .zip(permitted)
            .all(|(path, value)| value == path)
    {
        return Err("worktree changes differ from the approved write_scope".into());
    }
    let task_id = string(request, "task_id")?;
    let directory = owned_path(request, "task_id")?;
    let destination = directory.with_file_name(format!("{task_id}.patch"));
    let mut stage =
        tempfile::NamedTempFile::new_in(destination.parent().ok_or("missing patch parent")?)?;
    let mut hashes = BTreeMap::new();
    for relative in &files {
        let digest = match artifact(&pinned, relative)? {
            Some(file) => hash(file)?,
            None if !untracked.contains(relative) => "deleted".to_owned(),
            None => return Err(format!("untracked file disappeared: {relative}").into()),
        };
        hashes.insert(relative, digest);
    }
    let tracked: Vec<_> = files.difference(&untracked).map(String::as_str).collect();
    if !tracked.is_empty() {
        let mut args = vec![
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--binary",
            "--full-index",
            "HEAD",
            "--",
        ];
        args.extend(tracked);
        stage.write_all(&run_git(root, &args, 0)?)?;
    }
    for relative in &untracked {
        stage.write_all(&run_git(
            root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--binary",
                "--no-index",
                "--",
                "/dev/null",
                relative,
            ],
            1,
        )?)?;
    }
    if stage.as_file().metadata()?.len() == 0 {
        return Err(format!("empty patch rejected for task {task_id}").into());
    }
    stage.as_file_mut().rewind()?;
    let digest = hash(File::open(stage.path())?)?;
    stage.persist(&destination)?;
    Ok(json!({
        "path": destination,
        "manifest": {
            "files": files, "sha256": hashes, "base_revision": string(request, "base_revision")?,
            "patch_sha256": digest, "task_id": task_id
        }
    }))
}
