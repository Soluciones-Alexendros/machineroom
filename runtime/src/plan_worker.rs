//! Native policy decisions and durable writes for the plan executor.
use crate::{Result, open_at};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path};
use std::process::Stdio;

pub(crate) mod evidence;
pub(crate) mod receipts;
mod schedule;
pub(crate) mod transitions;
pub(crate) mod worktrees;

const MAX_REQUEST: u64 = 8 * 1024 * 1024;

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("missing or invalid {key}").into())
}

fn tasks(request: &Value) -> Result<Vec<(&str, BTreeSet<&str>)>> {
    let list = request["tasks"].as_array().ok_or("missing tasks")?;
    let mut ids = BTreeSet::new();
    let graph: Vec<_> = list
        .iter()
        .map(|task| {
            let id = string(task, "id")?;
            if !ids.insert(id) {
                return Err(format!("duplicate task id: {id}").into());
            }
            let deps = task["depends_on"]
                .as_array()
                .ok_or("missing task dependencies")?;
            let deps = deps
                .iter()
                .map(|dep| dep.as_str().ok_or("invalid dependency".into()))
                .collect::<Result<BTreeSet<_>>>()?;
            Ok((id, deps))
        })
        .collect::<Result<_>>()?;
    for (id, dependencies) in &graph {
        if let Some(dep) = dependencies.difference(&ids).next() {
            return Err(format!("task {id}: unknown dependency: {dep}").into());
        }
    }
    Ok(graph)
}

fn waves(request: &Value) -> Result<Value> {
    let mut pending: BTreeMap<_, _> = tasks(request)?.into_iter().collect();
    let mut completed = BTreeSet::new();
    let mut result = Vec::new();
    while !pending.is_empty() {
        let ready: Vec<_> = pending
            .iter()
            .filter_map(|(id, deps)| deps.is_subset(&completed).then_some(*id))
            .collect();
        if ready.is_empty() {
            return Err("dependency cycle in active plan".into());
        }
        for id in &ready {
            pending.remove(id);
            completed.insert(*id);
        }
        result.push(ready);
    }
    Ok(json!(result))
}

fn admit(request: &Value) -> Result<Value> {
    let states = request["states"]
        .as_object()
        .ok_or("missing scheduler states")?;
    let running = request["running"]
        .as_array()
        .ok_or("missing in-flight tasks")?;
    let maximum = request["max_parallel"]
        .as_u64()
        .filter(|count| (1..=8).contains(count))
        .ok_or("max_parallel must be between 1 and 8")? as usize;
    let available = maximum.saturating_sub(running.len());
    let tasks = tasks(request)?;
    for (id, _) in &tasks {
        if !states.get(*id).is_some_and(Value::is_string) {
            return Err(format!("task not initialized in status: {id}").into());
        }
    }
    let ready: Vec<_> = tasks
        .into_iter()
        .filter_map(|(id, deps)| {
            (matches!(states[id].as_str(), Some("pending" | "ready"))
                && !running.iter().any(|label| label.as_str() == Some(id))
                && deps.iter().all(|dep| states[*dep] == "succeeded"))
            .then_some(id)
        })
        .take(available)
        .collect();
    Ok(json!(ready))
}

fn outcome(request: &Value) -> Result<Value> {
    let list = request["states"]
        .as_array()
        .ok_or("missing scheduler states")?;
    let value = if list.iter().any(|state| state == "failed") {
        "failed"
    } else if request["cancelled"] == true || list.iter().any(|state| state == "cancelled") {
        "cancelled"
    } else if !list.is_empty() && list.iter().all(|state| state == "succeeded") {
        "pass"
    } else {
        "blocked"
    };
    Ok(json!(value))
}

fn hash(mut file: File) -> Result<String> {
    let info = file.metadata()?;
    if !info.is_file() {
        return Err("expected a regular file".into());
    }
    let mut sha = Sha256::new();
    io::copy(&mut file, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}

fn open_patch(request: &Value) -> Result<File> {
    let path = Path::new(string(request, "patch")?);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("stale or missing patch: {}", path.display()).into());
    }
    Ok(file)
}

fn verify_patch_hash(request: &Value, observed: &str) -> Result<()> {
    let manifest = &request["manifest"];
    let expected = manifest["patch_sha256"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("manifest missing patch_sha256 digest")?;
    if expected != observed {
        return Err(format!("stale patch digest: manifest={expected} actual={observed}").into());
    }
    if string(manifest, "base_revision")? != string(request, "base_revision")? {
        return Err("stale manifest base_revision".into());
    }
    Ok(())
}

fn git_apply(root: &Path, snapshot: &mut File, check: bool) -> Result<()> {
    let mut command = worktrees::git(root);
    command.arg("apply");
    if check {
        command.arg("--check");
    }
    snapshot.rewind()?;
    let result = command
        .arg("-")
        .stdin(Stdio::from(snapshot.try_clone()?))
        .output()?;
    if !result.status.success() {
        let detail = String::from_utf8_lossy(&result.stderr);
        return Err(format!(
            "git apply failed ({}): {}",
            result.status,
            detail.chars().take(1000).collect::<String>()
        )
        .into());
    }
    Ok(())
}

fn apply_patch(request: &Value) -> Result<Value> {
    let mut source = open_patch(request)?;
    let mut snapshot = tempfile::tempfile()?;
    if io::copy(&mut source, &mut snapshot)? == 0 {
        return Err("stale or empty patch".into());
    }
    if !request["manifest"].is_null() {
        snapshot.rewind()?;
        verify_patch_hash(request, &hash(snapshot.try_clone()?)?)?;
    }
    let root = Path::new(string(request, "root")?);
    git_apply(root, &mut snapshot, true)?;
    git_apply(root, &mut snapshot, false)?;
    Ok(Value::Null)
}

fn artifact(root: &File, relative: &str) -> Result<Option<File>> {
    let mut components = Path::new(relative).components().peekable();
    if relative.is_empty()
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | ".." | ".git"))
    {
        return Err(format!("invalid manifest path: {relative}").into());
    }
    let mut directory = root.try_clone()?;
    while let Some(part) = components.next() {
        let Component::Normal(name) = part else {
            return Err(format!("invalid manifest path: {relative}").into());
        };
        let name = CString::new(name.as_bytes())?;
        let final_part = components.peek().is_none();
        let flags = if final_part {
            libc::O_NONBLOCK
        } else {
            libc::O_DIRECTORY
        };
        match open_at(&directory, &name, flags) {
            Ok(file) if final_part && file.metadata()?.is_file() => return Ok(Some(file)),
            Ok(_) if final_part => {
                return Err(format!("artifact is not a regular file: {relative}").into());
            }
            Ok(file) => directory = file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
                return Err(format!("artifact symlink rejected: {relative}").into());
            }
            Err(error) if !final_part && error.raw_os_error() == Some(libc::ENOTDIR) => {
                return Err(format!(
                    "artifact ancestor is a symlink or is not a directory: {relative}"
                )
                .into());
            }
            Err(error) => {
                return Err(format!("cannot verify manifest path {relative}: {error}").into());
            }
        }
    }
    Err(format!("invalid manifest path: {relative}").into())
}

fn artifact_records(request: &Value) -> Result<Value> {
    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(string(request, "root")?)?;
    let items = request["artifacts"]
        .as_array()
        .ok_or("missing evidence artifacts")?;
    let records = items
        .iter()
        .map(|item| {
            let relative = string(item, "path")?;
            let file = artifact(&root, relative)?
                .ok_or_else(|| format!("evidence artifact missing: {relative}"))?;
            let size = file.metadata()?.len();
            let observed = hash(file)?;
            if !item["sha256"].is_null() && item["sha256"] != "" && item["sha256"] != observed {
                return Err(format!("artifact content mismatch: {relative}").into());
            }
            Ok(json!({"path": relative, "sha256": observed, "size": size, "type": "file"}))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(json!(records))
}

fn verify_staging(request: &Value) -> Result<Value> {
    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(string(request, "root")?)?;
    let manifest = &request["manifest"];
    let hashes = manifest["sha256"]
        .as_object()
        .ok_or("manifest missing sha256 mapping")?;
    let files = manifest["files"]
        .as_array()
        .ok_or("manifest missing file list")?;
    let count = files.len();
    let files: BTreeSet<_> = files
        .iter()
        .map(|file| file.as_str().ok_or("invalid manifest file".into()))
        .collect::<Result<_>>()?;
    if files.len() != count || files != hashes.keys().map(String::as_str).collect() {
        return Err("manifest file list differs from sha256 mapping".into());
    }
    for (relative, expected) in hashes {
        let file = artifact(&root, relative)?;
        if expected == "deleted" {
            if file.is_some() {
                return Err(
                    format!("manifest digest mismatch (expected deleted): {relative}").into(),
                );
            }
        } else {
            let file =
                file.ok_or_else(|| format!("manifest digest mismatch (missing): {relative}"))?;
            if expected.as_str() != Some(hash(file)?.as_str()) {
                return Err(format!("manifest digest mismatch for {relative}").into());
            }
        }
    }
    Ok(Value::Null)
}

pub(crate) fn persist_status(request: &Value) -> Result<Value> {
    let directory = request["directory_fd"]
        .as_u64()
        .filter(|fd| *fd >= 3)
        .ok_or("missing state directory fd")?;
    let lock = request["lock_fd"]
        .as_u64()
        .filter(|fd| *fd >= 3)
        .ok_or("missing status lock fd")?;
    let pinned = format!("/proc/self/fd/{directory}");
    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(&pinned)?;
    let inherited = std::fs::metadata(format!("/proc/self/fd/{lock}"))?;
    let expected = open_at(&root, c"status.yaml.lock", libc::O_NONBLOCK)?.metadata()?;
    if !expected.is_file() || (expected.dev(), expected.ino()) != (inherited.dev(), inherited.ino())
    {
        return Err("status lock does not belong to state directory".into());
    }
    let descriptor = i32::try_from(lock)?;
    // Acquire through the inherited open file description, which shares the caller's lock.
    if unsafe { libc::flock(descriptor, libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    let data = &request["status"];
    if data["schema_version"] != 2 || !data["tasks"].is_object() {
        return Err("invalid persisted status schema".into());
    }
    // JSON is a YAML subset and keeps timestamps quoted for PyYAML's implicit resolver.
    let encoded = format!("{}\n", serde_json::to_string_pretty(data)?);
    if encoded.len() as u64 > crate::STATE_LIMIT {
        return Err("persisted status exceeds the status size limit".into());
    }
    let root_path = Path::new(&pinned);
    let mut temp = tempfile::Builder::new()
        .prefix(".status.yaml.")
        .tempfile_in(root_path)?;
    temp.write_all(encoded.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(root_path.join("status.yaml"))?;
    root.sync_all()?;
    Ok(Value::Null)
}

pub fn schedule() -> Result<()> {
    schedule::run()
}

pub fn run() -> Result<()> {
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(MAX_REQUEST + 1)
        .read_to_end(&mut input)?;
    if input.len() as u64 > MAX_REQUEST {
        return Err("plan worker request exceeds input limit".into());
    }
    let request: Value = serde_json::from_slice(&input)?;
    let result = match string(&request, "operation")? {
        "waves" => waves(&request),
        "admit" => admit(&request),
        "outcome" => outcome(&request),
        "verify_patch" => {
            verify_patch_hash(&request, &hash(open_patch(&request)?)?).map(|()| Value::Null)
        }
        "apply_patch" => apply_patch(&request),
        "create_worktree" => worktrees::worktree(&request, true),
        "remove_worktree" => worktrees::worktree(&request, false),
        "changed_files" => worktrees::changed_files(&request),
        "replay_accepted" => worktrees::replay_accepted(&request),
        "capture_patch" => worktrees::capture(&request),
        "artifact_records" => artifact_records(&request),
        "validate_completion_evidence" => evidence::validate_completion(&request),
        "artifact_digest" => evidence::artifact_digest(&request),
        "verify_staging" => verify_staging(&request),
        "persist_status" => persist_status(&request),
        "activate" => transitions::activate(&request),
        "transition" => transitions::transition(&request),
        "complete" => transitions::complete(&request),
        _ => Err("unknown plan worker operation".into()),
    }?;
    println!("{result}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::symlink;

    #[test]
    fn scheduler_admission_respects_readiness_order_and_capacity() {
        let mut request = json!({
            "tasks": [
                {"id": "second", "depends_on": ["first"]},
                {"id": "first", "depends_on": []},
                {"id": "other", "depends_on": []}
            ],
            "states": {"first": "pending", "second": "pending", "other": "pending"},
            "running": [],
            "max_parallel": 1
        });
        assert_eq!(
            waves(&request).unwrap(),
            json!([["first", "other"], ["second"]])
        );
        assert_eq!(admit(&request).unwrap(), json!(["first"]));
        request["states"]["first"] = json!("succeeded");
        assert_eq!(admit(&request).unwrap(), json!(["second"]));
        request["running"] = json!(["other"]);
        assert_eq!(admit(&request).unwrap(), json!([]));
    }

    #[test]
    fn staging_checks_content_and_refuses_symlinked_artifacts() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("real");
        let alias = temp.path().join("alias");
        fs::write(&file, b"verified").unwrap();
        symlink(&file, &alias).unwrap();
        let expected = hash(File::open(&file).unwrap()).unwrap();
        let mut request = json!({
            "root": temp.path(), "manifest": {"files": ["real"], "sha256": {"real": expected}}
        });
        verify_staging(&request).unwrap();
        fs::write(&file, b"changed").unwrap();
        assert!(
            verify_staging(&request)
                .unwrap_err()
                .to_string()
                .contains("digest mismatch")
        );
        request["manifest"] = json!({"files": ["alias"], "sha256": {"alias": expected}});
        assert!(
            verify_staging(&request)
                .unwrap_err()
                .to_string()
                .contains("artifact symlink rejected")
        );
    }

    #[test]
    fn invalid_status_keeps_previous_bytes_and_valid_status_preserves_timestamp_type() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("status.yaml");
        let root = File::open(temp.path()).unwrap();
        let lock = File::create(temp.path().join("status.yaml.lock")).unwrap();
        fs::write(&path, "state_revision: 7\n").unwrap();
        let mut request = json!({
            "directory_fd": root.as_raw_fd(), "lock_fd": lock.as_raw_fd(),
            "status": {"schema_version": 1, "state_revision": 8, "tasks": {}}
        });
        assert!(persist_status(&request).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "state_revision: 7\n");
        request["status"]["schema_version"] = json!(2);
        request["status"]["updated_at"] = json!("2026-01-02T03:04:05Z");
        persist_status(&request).unwrap();
        let observed: Value = yaml_serde::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(observed, request["status"]);
    }
}
