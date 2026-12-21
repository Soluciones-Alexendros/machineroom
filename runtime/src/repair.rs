//! Authorized runtime self-repair: `diagnose → repair → verify`.
//!
//! `diagnose` compares the installed runtime against its `.runtime-manifest.json`
//! (per-file `sha256`/`mode`) and, when `--source` is given, against the verified
//! release payload. `repair` restores only `missing|corrupt|mode_drift` entries
//! from that payload and rewrites the manifest coherently. `verify` is the
//! postvalidation gate.
//!
//! Non-destruction guarantees: repair writes only tracked payload files inside
//! the installed runtime, never deletes untracked files, and never touches
//! `~/.machineroom` user configuration or a project's `.machineroom/` state.

use crate::{Result, harness, read_json, release, runtime_digest};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MANIFEST: &str = ".runtime-manifest.json";
pub const SCHEMA_VERSION: u64 = 1;
pub const HARNESSES: [&str; 4] = ["grok-build", "codex", "opencode", "claude-code"];

const MAX_FILE: u64 = 64 * 1024 * 1024;
/// Files the installer regenerates after copying. Their installed content does
/// not match the payload byte-for-byte, so they are excluded from the
/// manifest↔payload comparison.
const REWRITTEN: &[&str] = &[".cursor/hooks.json"];
/// Installed release inventory (M3); regenerated from the tracked files.
const INVENTORY: &str = "machineroom.lock";
const REPAIRABLE: &[&str] = &["missing", "corrupt", "mode_drift"];

#[derive(Default)]
pub struct Options {
    pub repo: Option<PathBuf>,
    pub harness: Option<String>,
    pub source: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub dry_run: bool,
}

impl Options {
    fn harnesses(&self) -> Result<Vec<&'static str>> {
        match self.harness.as_deref() {
            None | Some("all") => Ok(HARNESSES.to_vec()),
            Some(value) if HARNESSES.contains(&value) => Ok(HARNESSES
                .iter()
                .copied()
                .filter(|name| *name == value)
                .collect()),
            Some(value) => Err(format!(
                "unsupported harness '{value}': use all|grok-build|codex|opencode|claude-code"
            )
            .into()),
        }
    }
}

fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("HOME").ok_or("HOME is required")?,
    ))
}

fn runtime_dir(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(std::path::absolute(path)?);
    }
    let home = home()?;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let current = data.join("machineroom").join("current");
    if current.join(MANIFEST).is_file() {
        return Ok(current);
    }
    let alias = home.join(".machineroom");
    if alias.join(MANIFEST).is_file() {
        return Ok(alias);
    }
    Ok(current)
}

fn digest(path: &Path) -> Result<(String, u32)> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(format!("expected a regular file: {}", path.display()).into());
    }
    if metadata.len() > MAX_FILE {
        return Err(format!("file exceeds {MAX_FILE} bytes: {}", path.display()).into());
    }
    let mut hasher = Sha256::new();
    let bytes = io::copy(&mut file.take(MAX_FILE + 1), &mut hasher)?;
    if bytes > MAX_FILE {
        return Err(format!("file exceeds {MAX_FILE} bytes: {}", path.display()).into());
    }
    Ok((format!("{:x}", hasher.finalize()), metadata.mode() & 0o7777))
}

fn walk(root: &Path, relative: &Path, files: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = relative.join(entry.file_name());
        let metadata = entry.path().symlink_metadata()?;
        let key = name.to_str().ok_or("runtime path must use UTF-8")?;
        if metadata.is_dir() {
            walk(root, &name, files)?;
        } else if key != MANIFEST {
            files.insert(key.to_owned());
        }
    }
    Ok(())
}

struct PayloadFile {
    digest: String,
}

fn verified_payload(source: &Path) -> Result<BTreeMap<String, PayloadFile>> {
    // M3 single verifier: checksums, attestation and `machineroom.lock` in one call.
    release::verify(source)?;
    let lock = read_json(&source.join("machineroom.lock")).map_err(|_| {
        "release payload has no machineroom.lock inventory; per-file repair needs a verifiable release"
    })?;
    let files = lock["files"]
        .as_object()
        .ok_or("release payload has no machineroom.lock inventory")?;
    let mut expected = BTreeMap::new();
    for (path, entry) in files {
        let digest = entry[1]
            .as_str()
            .ok_or("invalid machineroom.lock file digest")?;
        expected.insert(
            path.clone(),
            PayloadFile {
                digest: digest.to_owned(),
            },
        );
    }
    Ok(expected)
}

#[derive(Default)]
struct Summary {
    ok: usize,
    missing: usize,
    corrupt: usize,
    untracked: usize,
    mode_drift: usize,
}

struct Inspection {
    runtime: PathBuf,
    version: Option<String>,
    manifest: Option<Value>,
    tracked: Map<String, Value>,
    files: Vec<Value>,
    summary: Summary,
    payload: Value,
    mismatched: Vec<String>,
    outcome: &'static str,
    reason: Option<String>,
}

fn not_run(
    mut inspection: Inspection,
    source: Option<&Path>,
    reason: String,
) -> Result<Inspection> {
    inspection.outcome = "not_run";
    inspection.payload = json!({
        "source": source, "verified": false, "detail": reason
    });
    inspection.reason = Some(reason);
    Ok(inspection)
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Ok,
    Missing,
    Corrupt,
    ModeDrift,
}

fn classify(
    target: &Path,
    recorded: &str,
    recorded_mode: u32,
) -> Result<(Status, Option<String>, Option<u32>)> {
    match fs::symlink_metadata(target) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((Status::Missing, None, None));
        }
        Err(error) => return Err(error.into()),
        Ok(metadata) if !metadata.is_file() => {
            return Ok((Status::Corrupt, None, Some(metadata.mode() & 0o7777)));
        }
        Ok(_) => {}
    }
    let (observed, mode) = digest(target)?;
    if observed != recorded {
        return Ok((Status::Corrupt, Some(observed), Some(mode)));
    }
    if mode != recorded_mode {
        return Ok((Status::ModeDrift, Some(observed), Some(mode)));
    }
    Ok((Status::Ok, Some(observed), None))
}

fn generated(path: &str) -> bool {
    REWRITTEN.contains(&path) || path == INVENTORY
}

fn inspect(options: &Options) -> Result<Inspection> {
    let runtime = runtime_dir(options.runtime.as_deref())?;
    let mut inspection = Inspection {
        runtime: runtime.clone(),
        version: None,
        manifest: None,
        tracked: Map::new(),
        files: Vec::new(),
        summary: Summary::default(),
        payload: json!({"source": null, "verified": false}),
        mismatched: Vec::new(),
        outcome: "pass",
        reason: None,
    };
    let manifest_path = runtime.join(MANIFEST);
    if !manifest_path.is_file() {
        return not_run(
            inspection,
            options.source.as_deref(),
            format!("no runtime manifest at {}", manifest_path.display()),
        );
    }
    let manifest = match read_json(&manifest_path) {
        Ok(manifest) => manifest,
        Err(error) => {
            return not_run(
                inspection,
                options.source.as_deref(),
                format!("cannot read runtime manifest: {error}"),
            );
        }
    };
    inspection.version = manifest["version"].as_str().map(str::to_owned);
    if manifest["schema_version"].as_u64() != Some(SCHEMA_VERSION) {
        return not_run(
            inspection,
            options.source.as_deref(),
            "unsupported runtime manifest schema_version".into(),
        );
    }
    let Some(tracked) = manifest["files"].as_object() else {
        return not_run(
            inspection,
            options.source.as_deref(),
            "runtime manifest has no per-file digests (degraded manifest); reinstall with `mr install` or `mr update` to enable repair".into(),
        );
    };
    inspection.tracked = tracked.clone();
    inspection.manifest = Some(manifest);

    let mut payload = None;
    if let Some(source) = options.source.as_deref() {
        let source = std::path::absolute(source)?;
        match verified_payload(&source) {
            Ok(expected) => {
                inspection.payload = json!({
                    "source": source, "verified": true, "files": expected.len()
                });
                payload = Some(expected);
            }
            Err(error) => {
                inspection.payload = json!({
                    "source": source, "verified": false, "detail": error.to_string()
                });
            }
        }
    } else {
        inspection.payload = json!({
            "source": null, "verified": false,
            "detail": "no --source: disk-only diagnosis; repair needs a verified payload"
        });
    }

    if let Some(expected) = &payload {
        for (path, entry) in &inspection.tracked {
            if generated(path) {
                continue;
            }
            let recorded = entry["sha256"].as_str().unwrap_or_default();
            let Some(expected) = expected.get(path) else {
                inspection
                    .mismatched
                    .push(format!("{path} (absent from payload)"));
                continue;
            };
            if expected.digest != recorded {
                inspection.mismatched.push(path.clone());
            }
        }
        inspection.payload["matches"] = json!(inspection.mismatched.is_empty());
    }

    let mut paths: Vec<&String> = inspection.tracked.keys().collect();
    paths.sort();
    for path in paths {
        let entry = &inspection.tracked[path];
        let recorded = entry["sha256"].as_str().unwrap_or_default();
        let recorded_mode = entry["mode"].as_u64().unwrap_or(0) as u32;
        let (status, observed, mode) = classify(&runtime.join(path), recorded, recorded_mode)?;
        match status {
            Status::Ok => {
                inspection.summary.ok += 1;
                inspection.files.push(json!({"path": path, "status": "ok"}));
            }
            Status::Missing => {
                inspection.summary.missing += 1;
                inspection.files.push(json!({
                    "path": path, "status": "missing", "expected": recorded,
                    "mode": recorded_mode
                }));
            }
            Status::Corrupt => {
                inspection.summary.corrupt += 1;
                inspection.files.push(json!({
                    "path": path, "status": "corrupt", "expected": recorded,
                    "observed": observed, "mode": recorded_mode, "observed_mode": mode
                }));
            }
            Status::ModeDrift => {
                inspection.summary.mode_drift += 1;
                inspection.files.push(json!({
                    "path": path, "status": "mode_drift", "expected": recorded,
                    "observed": observed, "mode": recorded_mode, "observed_mode": mode
                }));
            }
        }
    }

    let mut on_disk = BTreeSet::new();
    walk(&runtime, Path::new(""), &mut on_disk)?;
    for path in on_disk {
        if inspection.tracked.contains_key(&path) {
            continue;
        }
        inspection.summary.untracked += 1;
        inspection
            .files
            .push(json!({"path": path, "status": "untracked"}));
    }

    if inspection.summary.missing + inspection.summary.corrupt + inspection.summary.mode_drift > 0
        || !inspection.mismatched.is_empty()
    {
        inspection.outcome = "fail";
    }
    Ok(inspection)
}

fn harness_report(name: &str, repo: &Path, runtime: &Path) -> Result<Value> {
    let mut target = match name {
        "grok-build" => repo.join(".cursor"),
        "codex" => repo.join(".agents"),
        "opencode" => repo.join(".opencode"),
        "claude-code" => repo.join(".claude"),
        _ => return Err(format!("unsupported harness '{name}'").into()),
    };
    if name == "codex"
        && !target.join(harness::install::MANIFEST).is_file()
        && repo
            .join(".codex")
            .join(harness::install::MANIFEST)
            .is_file()
    {
        target = repo.join(".codex");
    }
    if !target.join(harness::install::MANIFEST).is_file() {
        return Ok(json!({
            "status": "not_run", "target": target,
            "detail": "no native harness install manifest (legacy links are diagnosed by mr doctor)"
        }));
    }
    // The check derives the catalog from the runtime. A runtime too damaged to derive it is
    // what `repair` is for, so the harness is left unchecked instead of failing the command.
    let verified = match harness::verify::report(runtime, &target, name) {
        Ok(verified) => verified,
        Err(error) => {
            return Ok(json!({
                "status": "not_run", "target": target,
                "detail": format!("cannot check the harness against this runtime: {error}")
            }));
        }
    };
    Ok(json!({
        "status": if verified.outcome() == "pass" { "ok" } else { "drift" },
        "target": target, "manifest": harness::install::MANIFEST,
        "skills": verified.skills, "files": verified.files,
        "advisory": true, "deviations": verified.errors,
    }))
}

/// Re-materialize a drifted native harness from the installed runtime.
fn repair_harnesses(options: &Options, runtime: &Path) -> Result<Vec<Value>> {
    let repo = options.repo.clone().unwrap_or(std::env::current_dir()?);
    let repo = std::path::absolute(repo)?;
    let mut repaired = Vec::new();
    for harness_name in options.harnesses()? {
        let mut target = match harness_name {
            "grok-build" => repo.join(".cursor"),
            "codex" => repo.join(".agents"),
            "opencode" => repo.join(".opencode"),
            "claude-code" => repo.join(".claude"),
            _ => continue,
        };
        if harness_name == "codex"
            && !target.join(harness::install::MANIFEST).is_file()
            && repo
                .join(".codex")
                .join(harness::install::MANIFEST)
                .is_file()
        {
            target = repo.join(".codex");
        }
        let Ok(manifest) = read_json(&target.join(harness::install::MANIFEST)) else {
            continue;
        };
        let verified = match harness::verify::report(runtime, &target, harness_name) {
            Ok(verified) => verified,
            // Simulating over a damaged runtime: nothing to compare with until it is restored.
            Err(error) if options.dry_run => {
                repaired.push(json!({
                    "harness": harness_name, "status": "not_run", "detail": error.to_string()
                }));
                continue;
            }
            Err(error) => return Err(error),
        };
        if verified.errors.is_empty() {
            continue;
        }
        if options.dry_run {
            repaired.push(json!({
                "harness": harness_name, "status": "simulated",
                "deviations": verified.errors
            }));
            continue;
        }
        let components = harness::install::Components::parse(manifest["components"].as_str())?;
        let report = harness::install::install(&harness::install::Request {
            harness: harness_name.to_owned(),
            source: runtime.to_owned(),
            repo: repo.clone(),
            user: false,
            home: None,
            components,
            dry_run: false,
        })?;
        repaired.push(json!({
            "harness": harness_name, "status": "repaired",
            "deviations": verified.errors, "report": report
        }));
    }
    Ok(repaired)
}

fn report(command: &str, options: &Options, inspection: &Inspection) -> Result<Value> {
    let repo = options.repo.clone().unwrap_or(std::env::current_dir()?);
    let repo = std::path::absolute(repo)?;
    let mut harnesses = Map::new();
    for harness in options.harnesses()? {
        harnesses.insert(
            harness.to_owned(),
            harness_report(harness, &repo, &inspection.runtime)?,
        );
    }
    let summary = &inspection.summary;
    Ok(json!({
        "schema_version": 1, "command": command, "outcome": inspection.outcome,
        "runtime": inspection.runtime, "version": inspection.version,
        "manifest": {
            "path": inspection.runtime.join(MANIFEST),
            "schema_version": SCHEMA_VERSION,
            "per_file": inspection.manifest.is_some()
        },
        "payload": inspection.payload,
        "files": inspection.files,
        "summary": {
            "total": summary.ok + summary.missing + summary.corrupt + summary.mode_drift,
            "ok": summary.ok, "missing": summary.missing, "corrupt": summary.corrupt,
            "mode_drift": summary.mode_drift, "untracked": summary.untracked
        },
        "harnesses": harnesses,
        "dry_run": options.dry_run,
        "reason": inspection.reason
    }))
}

fn code(outcome: &str) -> u8 {
    match outcome {
        "pass" => 0,
        "fail" => 1,
        _ => 3,
    }
}

fn repairable(inspection: &Inspection) -> Vec<String> {
    let mut paths: Vec<String> = inspection
        .files
        .iter()
        .filter(|item| REPAIRABLE.contains(&item["status"].as_str().unwrap_or_default()))
        .filter_map(|item| item["path"].as_str().map(str::to_owned))
        .collect();
    // The inventory hashes the installed files, so it is regenerated once they are back.
    paths.sort_by(|left, right| (left == INVENTORY, left).cmp(&(right == INVENTORY, right)));
    paths
}

pub fn diagnose(options: &Options) -> Result<(Value, u8)> {
    let inspection = inspect(options)?;
    let value = report("diagnose", options, &inspection)?;
    Ok((value, code(inspection.outcome)))
}

pub fn verify(options: &Options) -> Result<(Value, u8)> {
    let inspection = inspect(options)?;
    let mut value = report("verify", options, &inspection)?;
    value["status"] = json!(if inspection.outcome == "pass" {
        "ok"
    } else if inspection.outcome == "fail" {
        "failed"
    } else {
        "not_run"
    });
    Ok((value, code(inspection.outcome)))
}

fn safe_relative(path: &str) -> bool {
    let path = Path::new(path);
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn restore(runtime: &Path, source: &Path, relative: &str) -> Result<(String, u32)> {
    if !safe_relative(relative) {
        return Err(format!("unsafe repair path: {relative}").into());
    }
    let payload = source.join(relative);
    let metadata = fs::symlink_metadata(&payload)?;
    if !metadata.is_file() {
        return Err(format!("payload entry is not a regular file: {relative}").into());
    }
    let target = runtime.join(relative);
    let parent = target.parent().ok_or("missing repair parent")?;
    fs::create_dir_all(parent)?;
    // Written aside and renamed over the target: a symlink or special file is replaced,
    // never followed; a running `bin/mr` or `bin/mr-mcp`, which cannot be opened for
    // writing (ETXTBSY), keeps its old inode; and a crash never leaves half a file.
    let mut input = File::open(&payload)?;
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    io::copy(&mut input, &mut output)?;
    output
        .as_file()
        .set_permissions(Permissions::from_mode(metadata.mode() & 0o777))?;
    output.as_file().sync_all()?;
    output.persist(&target)?;
    if REWRITTEN.contains(&relative) {
        release::absolute_hooks(runtime, runtime)?;
    }
    File::open(parent)?.sync_all()?;
    digest(&target)
}

fn regenerate_inventory(root: &Path, tracked: &Map<String, Value>) -> Result<(String, u32)> {
    let mut entries = Map::new();
    let mut paths: Vec<&String> = tracked.keys().collect();
    // Match the install inventory ordering (`BTreeMap<PathBuf>`): `Path` compares
    // by components, so `hooks/road` sorts before `hooks.json`.
    paths.sort_by(|left, right| Path::new(left.as_str()).cmp(Path::new(right.as_str())));
    for path in paths {
        if path == INVENTORY {
            continue;
        }
        let target = root.join(path);
        let metadata = fs::symlink_metadata(&target)?;
        if !metadata.is_file() {
            return Err(format!("cannot inventory non-regular file: {path}").into());
        }
        let (sha256, _) = digest(&target)?;
        entries.insert(path.clone(), json!([metadata.mode(), sha256]));
    }
    let bytes = serde_json::to_vec(&json!({"schema_version": 1, "files": entries}))?;
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = root.join(format!(
        ".machineroom.lock.{}.{timestamp}.tmp",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&temporary, root.join(INVENTORY))?;
        File::open(root)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    let metadata = fs::symlink_metadata(root.join(INVENTORY))?;
    Ok((
        format!("{:x}", Sha256::digest(&bytes)),
        metadata.mode() & 0o7777,
    ))
}

pub(crate) fn write_manifest(root: &Path, manifest: &Value) -> Result<()> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = root.join(format!(
        ".runtime-manifest.{}.{timestamp}.tmp",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        writeln!(file, "{}", serde_json::to_string_pretty(manifest)?)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&temporary, root.join(MANIFEST))?;
        File::open(root)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn repair(options: &Options) -> Result<(Value, u8)> {
    let inspection = inspect(options)?;
    let mut value = report("repair", options, &inspection)?;
    if inspection.outcome == "not_run" {
        value["status"] = json!("not_run");
        return Ok((value, 3));
    }
    let deviations = repairable(&inspection);
    if deviations.is_empty() && inspection.mismatched.is_empty() {
        // A consistent runtime still owns the harness re-materialization.
        value["harnesses_repaired"] = json!(repair_harnesses(options, &inspection.runtime)?);
        value["status"] = json!("ok");
        value["repaired"] = json!([]);
        return Ok((value, 0));
    }
    if inspection.payload["verified"] != true {
        value["status"] = json!("blocked");
        value["reason"] = json!("repair needs --source with a verified release payload");
        return Ok((value, 3));
    }
    if !inspection.mismatched.is_empty() {
        value["status"] = json!("blocked");
        value["reason"] = json!(format!(
            "release payload does not match the installed manifest: {}",
            inspection.mismatched.join(", ")
        ));
        return Ok((value, 3));
    }
    if options.dry_run {
        value["harnesses_repaired"] = json!(repair_harnesses(options, &inspection.runtime)?);
        value["status"] = json!("simulated");
        value["planned"] = json!(deviations);
        value["repaired"] = json!([]);
        return Ok((value, 1));
    }
    let source = std::path::absolute(
        options
            .source
            .as_deref()
            .ok_or("repair requires --source")?,
    )?;
    let _guard = release::open_store(&inspection.runtime)?.1;
    // Re-inspect under the activation lock so a concurrent install is respected.
    let inspection = inspect(options)?;
    let mut value = report("repair", options, &inspection)?;
    if inspection.outcome == "not_run" || !inspection.mismatched.is_empty() {
        value["status"] = json!("blocked");
        value["reason"] = json!("runtime changed while acquiring the lock; rerun mr repair");
        return Ok((value, 3));
    }
    let deviations = repairable(&inspection);
    if deviations.is_empty() {
        value["harnesses_repaired"] = json!(repair_harnesses(options, &inspection.runtime)?);
        value["status"] = json!("ok");
        value["repaired"] = json!([]);
        return Ok((value, 0));
    }
    let mut manifest = inspection
        .manifest
        .clone()
        .ok_or("missing runtime manifest")?;
    let mut repaired = Vec::new();
    for path in &deviations {
        let (sha256, mode) = if path == INVENTORY {
            let (sha256, mode) = regenerate_inventory(&inspection.runtime, &inspection.tracked)?;
            if manifest["verified"].is_object() {
                manifest["verified"]["inventory_sha256"] = json!(sha256.clone());
            }
            (sha256, mode)
        } else {
            restore(&inspection.runtime, &source, path)?
        };
        manifest["files"][path.as_str()] = json!({"sha256": sha256, "mode": mode});
        repaired.push(json!({"path": path, "action": "restored"}));
    }
    manifest["digest"] = json!(runtime_digest(&inspection.runtime)?);
    write_manifest(&inspection.runtime, &manifest)?;

    let final_state = inspect(options)?;
    let mut value = report("repair", options, &final_state)?;
    // Harness adapters are materialized *from the restored runtime*: repairing
    // them first would propagate the very corruption this run just fixed.
    value["harnesses_repaired"] = json!(repair_harnesses(options, &inspection.runtime)?);
    value["status"] = json!(if final_state.outcome == "pass" {
        "ok"
    } else {
        "failed"
    });
    value["repaired"] = json!(repaired);
    if final_state.outcome != "pass" {
        value["reason"] = json!("post-repair diagnosis is not clean");
    }
    Ok((value, code(final_state.outcome)))
}
