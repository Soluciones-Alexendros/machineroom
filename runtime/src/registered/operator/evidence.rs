use super::handlers;
use crate::{Result, read_bounded};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const MAX_EVIDENCE: u64 = 4 * 1024 * 1024;

fn canonical(value: &Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.iter().map(canonical).collect()),
        Value::Object(mapping) => {
            let sorted: BTreeMap<_, _> = mapping.iter().collect();
            Value::Object(
                sorted
                    .into_iter()
                    .map(|(key, value)| (key.clone(), canonical(value)))
                    .collect(),
            )
        }
        value => value.clone(),
    }
}

fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn write_new(directory: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let path = directory.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    File::open(directory)?.sync_all()?;
    Ok(())
}

pub(super) struct WriteRequest<'a> {
    pub(super) repo: &'a Path,
    pub(super) operation: &'a str,
    pub(super) profile: &'a str,
    pub(super) effect: &'a str,
    pub(super) scope: super::Scope,
    pub(super) run_id: &'a str,
    pub(super) plan_digest: &'a str,
    pub(super) params: &'a Value,
    pub(super) output: &'a handlers::Output,
    pub(super) completed_at: u64,
}

pub(super) fn write(request: WriteRequest<'_>) -> Result<String> {
    let WriteRequest {
        repo,
        operation,
        profile,
        effect,
        scope,
        run_id,
        plan_digest,
        params,
        output,
        completed_at,
    } = request;
    let state = repo.join(".machineroom");
    let evidence_directory = state.join("evidence");
    fs::create_dir_all(&evidence_directory)?;
    let input_digest = sha(serde_json::to_vec(&canonical(params))?);
    let output_digest =
        crate::plan_worker::evidence::artifact_records_digest(&json!(output.artifacts))?;
    let record = json!({
        "schema_version": 1,
        "kind": "operator",
        "outcome": "succeeded",
        "operation_id": operation,
        "profile": profile,
        "effect": effect,
        "scope": scope.id(),
        "target": repo,
        "run_id": run_id,
        "plan_digest": plan_digest,
        "input_digest": input_digest,
        "output_digest": output_digest,
        "snapshot_id": output.snapshot_id,
        "artifacts": output.artifacts,
        "result": output.result,
        "verifications": [
            {"kind": "approval", "ok": true},
            {"kind": "scope", "ok": true},
            {"kind": "network", "ok": true}
        ],
        "completed_at": completed_at,
    });
    let name = format!("{run_id}.json");
    write_new(
        &evidence_directory,
        &name,
        serde_json::to_string_pretty(&record)?.as_bytes(),
    )?;
    Ok(format!(".machineroom/evidence/{name}"))
}

pub(super) fn read(repo: &Path, run_id: &str) -> Result<Value> {
    let path = repo.join(format!(".machineroom/evidence/{run_id}.json"));
    let file = File::open(&path)?;
    Ok(serde_json::from_slice(&read_bounded(file, MAX_EVIDENCE)?)?)
}

fn digest_hex(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn artifact_path(repo: &Path, value: &Value) -> Result<PathBuf> {
    let path = value
        .as_str()
        .filter(|path| !path.is_empty())
        .ok_or("evidence artifact is missing its path")?;
    let path = PathBuf::from(path);
    if path.is_absolute() {
        return Ok(path);
    }
    if path
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("evidence artifact path escapes the project".into());
    }
    Ok(repo.join(path))
}

fn verify_artifact(repo: &Path, artifact: &Value) -> Result<()> {
    let path = artifact_path(repo, &artifact["path"])?;
    let metadata = fs::metadata(&path)?;
    if !metadata.is_file()
        || artifact["type"] != "file"
        || artifact["size"] != metadata.len()
        || !digest_hex(&artifact["sha256"])
    {
        return Err(format!("evidence artifact metadata differs: {}", path.display()).into());
    }
    let mut digest = Sha256::new();
    let mut file = File::open(&path)?;
    std::io::copy(&mut file, &mut digest)?;
    if artifact["sha256"] != format!("{:x}", digest.finalize()) {
        return Err(format!("evidence artifact digest differs: {}", path.display()).into());
    }
    Ok(())
}

pub(super) fn verify(repo: &Path, operation: &str, evidence: &Value) -> Result<()> {
    let artifacts = evidence["artifacts"]
        .as_array()
        .ok_or("operator evidence has no artifacts list")?;
    if evidence["schema_version"] != 1
        || evidence["kind"] != "operator"
        || evidence["outcome"] != "succeeded"
        || evidence["operation_id"] != operation
        || evidence["target"] != json!(repo)
        || !evidence["run_id"]
            .as_str()
            .is_some_and(crate::plan_worker::receipts::uuid)
        || !digest_hex(&evidence["plan_digest"])
        || !digest_hex(&evidence["input_digest"])
        || !digest_hex(&evidence["output_digest"])
        || evidence["output_digest"]
            != crate::plan_worker::evidence::artifact_records_digest(&json!(artifacts))?
    {
        return Err("operator evidence is inconsistent or incomplete".into());
    }
    for artifact in artifacts {
        verify_artifact(repo, artifact)?;
    }
    Ok(())
}
