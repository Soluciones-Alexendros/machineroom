//! Atomic promotion of a verified integrated run into the main worktree.
//!
//! Promotion is dry-run by default. `--apply` requires a clean tracked tree,
//! rechecks every patch, replays the integrated result in a temporary worktree
//! and rolls back already applied patches when a later one fails.
use crate::{
    Result,
    plan_worker::receipts::{staging_digest, uuid},
    plan_worker::worktrees,
    read_bounded, read_json,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_PATCH: u64 = 8 * 1024 * 1024;

fn hex(value: Option<&str>, len: usize) -> bool {
    value.is_some_and(|text| text.len() == len && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn task_name(value: &Value) -> Result<&str> {
    let name = value
        .as_str()
        .ok_or("invalid task id in integrated manifest")?;
    if name.is_empty()
        || name.contains('/')
        || name.contains("..")
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(format!("invalid task id in integrated manifest: {name:?}").into());
    }
    Ok(name)
}

fn run_directory(repo: &Path, run: Option<&str>) -> Result<PathBuf> {
    let runs = repo.join(".machineroom/runs");
    if let Some(run) = run {
        if !uuid(run) {
            return Err("--run must be a run UUID".into());
        }
        let directory = runs.join(run);
        if directory.join("integrated.manifest.json").is_file() {
            return Ok(directory);
        }
        return Err(format!("run has no integrated manifest: {run}").into());
    }
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&runs)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let manifest = entry.path().join("integrated.manifest.json");
            let modified = manifest.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    candidates.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    candidates
        .into_iter()
        .next()
        .map(|(_, path)| path)
        .ok_or_else(|| "no integrated run found under .machineroom/runs".into())
}

fn git_output(root: &Path, args: &[&str]) -> Result<std::process::Output> {
    Ok(worktrees::git(root).args(args).output()?)
}

fn git_ok(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = git_output(root, args)?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git {} failed ({}): {}",
            args[0],
            output.status,
            detail.chars().take(1000).collect::<String>()
        )
        .into());
    }
    Ok(output.stdout)
}

fn apply(root: &Path, patch: &Path, check: bool, reverse: bool) -> Result<()> {
    let mut command = worktrees::git(root);
    command.arg("apply");
    if check {
        command.arg("--check");
    }
    if reverse {
        command.arg("--reverse");
    }
    let output = command.arg("--").arg(patch).output()?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git apply failed ({}): {}",
            output.status,
            detail.chars().take(1000).collect::<String>()
        )
        .into());
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn verify_manifest(root: &Path, manifest: &Value) -> Result<()> {
    let hashes = manifest["sha256"]
        .as_object()
        .ok_or("task manifest missing sha256 mapping")?;
    let files = manifest["files"]
        .as_array()
        .ok_or("task manifest missing file list")?;
    if files.len() != hashes.len() {
        return Err("task manifest file list differs from sha256 mapping".into());
    }
    for (relative, expected) in hashes {
        if relative.is_empty()
            || relative.contains("..")
            || relative
                .split('/')
                .any(|part| part.is_empty() || part == ".git")
        {
            return Err(format!("invalid task manifest path: {relative:?}").into());
        }
        let path = root.join(relative);
        if expected == "deleted" {
            if path.exists() {
                return Err(format!("expected deleted file is present: {relative}").into());
            }
            continue;
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() {
            return Err(format!("expected a regular file: {relative}").into());
        }
        let observed = digest(&read_bounded(File::open(&path)?, MAX_PATCH)?);
        if expected.as_str() != Some(observed.as_str()) {
            return Err(format!("promotion digest mismatch for {relative}").into());
        }
    }
    Ok(())
}

struct Patch {
    task: String,
    path: PathBuf,
    manifest: Value,
}

fn load_patches(run: &Path, integrated: &Value) -> Result<Vec<Patch>> {
    let base = integrated["base_revision"]
        .as_str()
        .filter(|value| hex(Some(value), 40))
        .ok_or("integrated manifest has an invalid base revision")?;
    let order = integrated["order"]
        .as_array()
        .filter(|order| !order.is_empty())
        .ok_or("integrated manifest has an empty order")?;
    let mut patches = Vec::new();
    for task in order {
        let task = task_name(task)?;
        let patch = run.join(format!("{task}.patch"));
        let manifest = read_json(&run.join(format!("{task}.manifest.json")))?;
        if manifest["task_id"] != task
            || manifest["base_revision"] != base
            || !hex(manifest["patch_sha256"].as_str(), 64)
        {
            return Err(format!("invalid task manifest for {task}").into());
        }
        let bytes = read_bounded(File::open(&patch)?, MAX_PATCH)?;
        if manifest["patch_sha256"].as_str() != Some(digest(&bytes).as_str()) {
            return Err(format!("patch digest mismatch for {task}").into());
        }
        patches.push(Patch {
            task: task.to_owned(),
            path: patch,
            manifest,
        });
    }
    Ok(patches)
}

fn replay(repo: &Path, base: &str, patches: &[Patch], expected_digest: &str) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let request = json!({
        "repo": repo, "temp_root": root, "name": "promotion", "base_revision": base
    });
    worktrees::worktree(&request, true)?;
    let staging = root.join("promotion");
    let result: Result<()> = (|| {
        for patch in patches {
            apply(&staging, &patch.path, true, false)?;
            apply(&staging, &patch.path, false, false)?;
            verify_manifest(&staging, &patch.manifest)?;
        }
        let observed = staging_digest(&staging)?;
        if observed != expected_digest {
            return Err("integrated staging digest differs after replay".into());
        }
        Ok(())
    })();
    let cleanup = worktrees::worktree(&request, false);
    result?;
    cleanup?;
    Ok(())
}

fn write_evidence(run: &Path, record: &Value) -> Result<(PathBuf, String)> {
    let mut sealed = record.clone();
    {
        let object = sealed
            .as_object_mut()
            .ok_or("promotion record must be an object")?;
        object.remove("evidence_sha256");
    }
    let digest = digest(&serde_json::to_vec(&sealed)?);
    sealed
        .as_object_mut()
        .ok_or("promotion record must be an object")?
        .insert("evidence_sha256".into(), json!(digest));
    let path = run.join("promotion.json");
    let mut file = File::create(&path)?;
    writeln!(file, "{}", serde_json::to_string_pretty(&sealed)?)?;
    file.sync_all()?;
    Ok((path, digest))
}

pub fn promote(repo: &Path, run: Option<&str>, apply_changes: bool) -> Result<Value> {
    let repo = repo.canonicalize()?;
    let run = run_directory(&repo, run)?;
    let integrated = read_json(&run.join("integrated.manifest.json"))?;
    // Runs saved before 12.10.0 carry the same fields without a version.
    if !integrated["schema_version"].is_null() && integrated["schema_version"] != 1 {
        return Err("unsupported integrated manifest schema".into());
    }
    let base = integrated["base_revision"]
        .as_str()
        .filter(|value| hex(Some(value), 40))
        .ok_or("integrated manifest has an invalid base revision")?;
    let expected_digest = integrated["staging_digest"]
        .as_str()
        .filter(|value| hex(Some(value), 64))
        .ok_or("integrated manifest has an invalid staging digest")?;
    let head = String::from_utf8(git_ok(&repo, &["rev-parse", "--verify", "HEAD"])?)?;
    if head.trim_end() != base {
        return Err(format!(
            "repository HEAD {} differs from the reviewed base {base}",
            head.trim_end()
        )
        .into());
    }
    let patches = load_patches(&run, &integrated)?;
    replay(&repo, base, &patches, expected_digest)?;
    let mut result = json!({
        "outcome": "pass",
        "dry_run": !apply_changes,
        "applied": false,
        "run_id": run.file_name().and_then(|name| name.to_str()).unwrap_or_default(),
        "base_revision": base,
        "staging_digest": expected_digest,
        "order": patches.iter().map(|patch| patch.task.clone()).collect::<Vec<_>>(),
        "files": integrated["files"],
    });
    if !apply_changes {
        let (evidence, digest) = write_evidence(&run, &result)?;
        result["evidence"] = json!(evidence);
        result["evidence_sha256"] = json!(digest);
        return Ok(result);
    }
    let status = String::from_utf8(git_ok(
        &repo,
        &["status", "--porcelain", "--untracked-files=no"],
    )?)?;
    if !status.trim().is_empty() {
        return Err("promotion requires a clean tracked worktree".into());
    }
    // Patches are cumulative: each one is checked against the result of the previous
    // ones, exactly as `replay` did, never against the untouched tree.
    let mut applied = 0;
    let outcome = patches.iter().try_for_each(|patch| -> Result<()> {
        apply(&repo, &patch.path, false, false)?;
        applied += 1;
        verify_manifest(&repo, &patch.manifest)
    });
    if let Err(error) = outcome {
        for patch in patches[..applied].iter().rev() {
            if let Err(undo) = apply(&repo, &patch.path, false, true) {
                return Err(format!(
                    "{error}; rollback of {} also failed, inspect the worktree: {undo}",
                    patch.task
                )
                .into());
            }
        }
        return Err(error);
    }
    result["applied"] = json!(true);
    result["dry_run"] = json!(false);
    let (evidence, digest) = write_evidence(&run, &result)?;
    result["evidence"] = json!(evidence);
    result["evidence_sha256"] = json!(digest);
    Ok(result)
}
