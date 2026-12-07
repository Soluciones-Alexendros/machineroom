use super::{
    apply_patch, artifact, artifact_records, evidence, hash, string, verify_staging, worktrees,
};
use crate::{Result, native_adapter::AdapterResult, open_at, read_bounded};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const MAX_PROPOSAL: u64 = 4 * 1024 * 1024;

pub(crate) struct RunBinding<'a> {
    pub(crate) repo: &'a Path,
    pub(crate) task: &'a Value,
    pub(crate) base_revision: &'a str,
    pub(crate) plan_id: &'a str,
    pub(crate) plan_digest: &'a str,
}

fn directory(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)?)
}

fn fd_path(directory: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()))
}

fn ensure_directory(parent: &File, name: &CStr) -> Result<File> {
    // All names are either literals or a validated UUID.
    if unsafe { libc::mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
    } else {
        parent.sync_all()?;
    }
    Ok(open_at(parent, name, libc::O_DIRECTORY)?)
}

fn write_new(parent: &File, name: &str, bytes: &[u8]) -> Result<()> {
    let dir = fd_path(parent);
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(dir.join(name))?;
    parent.sync_all()?;
    Ok(())
}

fn write_json(parent: &File, name: &str, value: &Value) -> Result<()> {
    write_new(
        parent,
        name,
        format!("{}\n", serde_json::to_string_pretty(value)?).as_bytes(),
    )
}

pub(crate) fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, ch)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                ch == b'-'
            } else {
                ch.is_ascii_hexdigit()
            }
        })
}

fn digest(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn proposal_path(task: &Value) -> Result<&str> {
    if task["operation"] != "specify"
        || task["id"] != "preparar-cambio"
        || task["verification"] != json!(["proposal-review"])
        || task["write_scope"] != json!(["propuesta-de-cambio.md"])
    {
        return Err("unsupported native proposal contract".into());
    }
    Ok("propuesta-de-cambio.md")
}

fn verify_proposal(candidate: &Path, relative: &str) -> Result<()> {
    let root = directory(candidate)?;
    let document = artifact(&root, relative)?.ok_or("missing proposal")?;
    let text = String::from_utf8(read_bounded(document, MAX_PROPOSAL)?)?;
    let mut section = String::new();
    let mut scope = false;
    let mut tests = false;
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = caseless::default_case_fold_str(heading.trim());
        } else if !line.trim().is_empty() {
            scope |= section == "alcance";
            tests |= section == "casos de prueba";
        }
    }
    if !text.trim_start().starts_with("# ") || !scope || !tests {
        return Err("verification failed: proposal-review requires a title, Alcance and Casos de prueba with content".into());
    }
    Ok(())
}

fn candidate_report(
    binding: &RunBinding<'_>,
    temp_root: &Path,
    patch: &Path,
    manifest: &Value,
    relative: &str,
) -> Result<String> {
    let candidate = json!({
        "repo": binding.repo, "temp_root": temp_root,
        "name": "integration", "base_revision": binding.base_revision
    });
    let root = temp_root.join("integration");
    worktrees::worktree(&candidate, true)?;
    let result = (|| {
        apply_patch(&json!({
            "root": root, "patch": patch, "manifest": manifest, "base_revision": binding.base_revision
        }))?;
        verify_staging(&json!({"root": root, "manifest": manifest}))?;
        verify_proposal(&root, relative)?;
        tree::staging_digest(&root)
    })();
    let cleanup = worktrees::worktree(&candidate, false);
    let result = result?;
    cleanup?;
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn integrate(
    binding: &RunBinding<'_>,
    writer: &Path,
    temp_root: &Path,
    operation_run: &str,
    workspace_run: &str,
    now: &str,
    operation: &AdapterResult,
    input_digest: &str,
) -> Result<Value> {
    let task_id = string(binding.task, "id")?;
    let relative = proposal_path(binding.task)?;
    if !uuid(operation_run)
        || !uuid(workspace_run)
        || operation.outcome != "succeeded"
        || operation.returncode != 0
    {
        return Err("invalid successful adapter result".into());
    }
    let snapshot = worktrees::capture(&json!({
        "root": writer, "files": [relative], "task_id": task_id, "temp_root": temp_root,
        "base_revision": binding.base_revision
    }))?;
    let patch = Path::new(string(&snapshot, "path")?);
    let manifest = &snapshot["manifest"];
    let staging_digest = candidate_report(binding, temp_root, patch, manifest, relative)?;
    let patch = read_bounded(
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(patch)?,
        MAX_PROPOSAL * 2,
    )?;
    if manifest["patch_sha256"] != format!("{:x}", Sha256::digest(&patch)) {
        return Err("stale patch digest after proposal verification".into());
    }

    let repo = directory(binding.repo)?;
    let state = open_at(&repo, c".machineroom", libc::O_DIRECTORY)?;
    let runs = ensure_directory(&state, c"runs")?;
    let run = ensure_directory(&runs, &CString::new(workspace_run)?)?;
    let patch_name = format!("{task_id}.patch");
    let manifest_name = format!("{task_id}.manifest.json");
    let policy_name = format!("{task_id}.policy.json");
    write_new(&run, &patch_name, &patch)?;
    write_json(&run, &manifest_name, manifest)?;
    write_json(
        &run,
        &policy_name,
        &json!({"harness": "GrokSubagentAdapter", "task_id": task_id}),
    )?;
    let staging_name = "integrated.manifest.json";
    write_json(
        &run,
        staging_name,
        &json!({
            "run_id": workspace_run, "base_revision": binding.base_revision, "order": [task_id],
            "files": manifest["files"], "sha256": manifest["sha256"], "staging_digest": staging_digest
        }),
    )?;
    let artifacts: Vec<_> = [
        patch_name.as_str(),
        manifest_name.as_str(),
        policy_name.as_str(),
        staging_name,
    ]
    .into_iter()
    .map(|name| json!({"path": format!(".machineroom/runs/{workspace_run}/{name}")}))
    .collect();
    let artifact_request = json!({"root": binding.repo, "artifacts": artifacts});
    let records = artifact_records(&artifact_request)?;
    let output = evidence::artifact_digest(&json!({"root": binding.repo, "artifacts": records}))?;
    let receipt = json!({
        "schema_version": 1, "run_id": operation_run,
        "operation_id": binding.task["operation"], "outcome": "succeeded",
        "returncode": operation.returncode, "duration_ms": operation.duration_ms, "effect": operation.effect,
        "plan_digest": operation.plan_digest, "detail": "proposal independently verified",
        "artifacts": records, "input_digest": input_digest, "output_digest": output, "work_digest": output,
        "phase": binding.task["phase"], "skill": "plan-specification", "target": binding.repo,
        "plan_id": binding.plan_id, "task_id": task_id, "stored_at": now,
        "verifications": [
            {"kind": "proposal-review", "ok": true, "detail": "checked declared deliverable paths and document structure"},
            {"kind": "spec_deliverable", "ok": true, "detail": "proposal-review"}
        ],
    });
    evidence::validate_completion(&receipt)?;
    let evidence_dir = ensure_directory(&state, c"evidence")?;
    write_json(&evidence_dir, &format!("{operation_run}.json"), &receipt)?;
    Ok(receipt)
}

pub(crate) fn resume(binding: &RunBinding<'_>, status: &Value) -> Result<()> {
    let relative = proposal_path(binding.task)?;
    let task_id = string(binding.task, "id")?;
    let task = &status["tasks"][task_id];
    let run_id = string(task, "run_id")?;
    if !uuid(run_id) {
        return Err("invalid stored evidence run ID".into());
    }
    let root = directory(binding.repo)?;
    let file = artifact(&root, &format!(".machineroom/evidence/{run_id}.json"))?
        .ok_or("missing receipt-bound evidence")?;
    let evidence: Value = serde_json::from_slice(&read_bounded(file, crate::STATE_LIMIT)?)?;
    let receipt = &status["task_receipts"][format!("{task_id}:{run_id}")];
    if evidence["schema_version"] != 1
        || evidence["outcome"] != "succeeded"
        || evidence["target"] != json!(binding.repo)
        || evidence["phase"] != binding.task["phase"]
        || evidence["operation_id"] != binding.task["operation"]
        || evidence["run_id"] != run_id
        || evidence["task_id"] != task_id
        || evidence["plan_id"] != binding.plan_id
        || receipt["plan_id"] != binding.plan_id
        || receipt["plan_digest"] != binding.plan_digest
        || receipt["output_digest"] != evidence["output_digest"]
        || task["output_digest"] != evidence["output_digest"]
        || ["input_digest", "output_digest", "plan_digest"]
            .iter()
            .any(|field| !digest(&evidence[field]))
    {
        return Err(format!("succeeded task {task_id} has an inconsistent receipt").into());
    }
    evidence::validate_completion(&evidence)?;
    let artifacts = evidence["artifacts"]
        .as_array()
        .ok_or("missing evidence artifacts")?;
    if !matches!(artifacts.len(), 3 | 4) {
        return Err("expected a receipt-bound patch, manifest and policy".into());
    }
    let mut paths = BTreeMap::new();
    for item in artifacts {
        let path = Path::new(string(item, "path")?);
        let run = path.parent().ok_or("missing evidence run directory")?;
        if run.parent() != Some(Path::new(".machineroom/runs"))
            || !run
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(uuid)
            || !digest(&item["sha256"])
        {
            return Err("invalid receipt-bound evidence artifact".into());
        }
        let name = path.file_name().ok_or("missing evidence artifact name")?;
        if paths.insert(name, (run, item)).is_some() {
            return Err("duplicate receipt-bound evidence artifact".into());
        }
    }
    let by_name = |suffix: &str| paths.get(std::ffi::OsStr::new(&format!("{task_id}.{suffix}")));
    let (parent, patch) = by_name("patch").ok_or("missing receipt-bound patch")?;
    let (manifest_dir, manifest) =
        by_name("manifest.json").ok_or("missing receipt-bound manifest")?;
    let (policy_dir, _) = by_name("policy.json").ok_or("missing receipt-bound policy")?;
    let staging = paths.get(std::ffi::OsStr::new("integrated.manifest.json"));
    if parent != manifest_dir
        || parent != policy_dir
        || (artifacts.len() == 4 && staging.is_none_or(|(dir, _)| parent != dir))
    {
        return Err("receipt-bound evidence spans different runs".into());
    }
    if evidence::artifact_digest(&json!({"root": binding.repo, "artifacts": artifacts}))?
        != evidence["output_digest"]
    {
        return Err("receipt-bound artifact digest mismatch".into());
    }
    let file =
        artifact(&root, string(manifest, "path")?)?.ok_or("missing receipt-bound manifest")?;
    let bytes = read_bounded(file, crate::STATE_LIMIT)?;
    if format!("{:x}", Sha256::digest(&bytes)) != manifest["sha256"].as_str().unwrap_or_default() {
        return Err("artifact content mismatch: receipt-bound manifest".into());
    }
    let parsed: Value = serde_json::from_slice(&bytes)?;
    if parsed["base_revision"] != binding.base_revision
        || parsed["task_id"] != task_id
        || parsed["files"] != json!([relative])
        || parsed["patch_sha256"] != patch["sha256"]
        || !digest(&parsed["sha256"][relative])
    {
        return Err("receipt-bound patch manifest mismatch".into());
    }
    Ok(())
}

pub(crate) use tree::{input_digest, staging_digest};

mod tree;
