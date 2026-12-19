use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub mod activation;
pub mod catalog;
pub mod deny_list;
pub mod doctor;
pub mod harness;
pub mod hook;
pub mod lifecycle;
pub mod mcp;
pub mod migrations;
pub(crate) mod native_adapter;
pub(crate) mod native_audit;
pub(crate) mod native_plan;
pub mod packages;
pub mod plan_run;
pub mod plan_worker;
pub mod promote;
pub mod registered;
pub mod release;
pub mod release_lock;
pub mod render;
pub mod repair;
pub mod router;
pub mod sandbox;
pub mod surface;
pub mod update;

const STATE_LIMIT: u64 = 4 * 1024 * 1024;
const LOCK_LIMIT: u64 = 8 * 1024 * 1024;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn open_at(parent: &File, name: &CStr, flags: i32) -> io::Result<File> {
    // Names are single components. The directory fd pins the parent during lookup.
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | flags,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // openat returned a new, owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(crate) fn read_bounded(file: File, max: u64) -> Result<Vec<u8>> {
    if !file.metadata()?.is_file() {
        return Err("expected a regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(format!("file exceeds {max} bytes").into());
    }
    Ok(bytes)
}

fn default_status() -> Value {
    json!({
        "schema_version": 2, "version": "0.1.0", "phase": "DEFINE", "advance": 0,
        "last_skill": "", "checksum_spec": "", "updated_at": "", "state_revision": 0,
        "history": [], "completed_run_ids": [], "active_plan": null, "plan_digest": "", "tasks": {}
    })
}

pub fn status(repo: &Path) -> Result<Value> {
    let repo = File::open(repo)?;
    if !repo.metadata()?.is_dir() {
        return Err("project must be a directory".into());
    }
    let state = match open_at(&repo, c".machineroom", libc::O_DIRECTORY) {
        Ok(state) => state,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if open_at(&repo, c".autoworkspace", libc::O_DIRECTORY).is_ok() {
                return Err("legacy .autoworkspace state; use migrate_state first".into());
            }
            return Ok(default_status());
        }
        Err(error) => return Err(error.into()),
    };
    status_from_directory(&state)
}

fn status_from_directory(state: &File) -> Result<Value> {
    let file = match open_at(state, c"status.yaml", libc::O_NONBLOCK) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(default_status()),
        Err(error) => return Err(error.into()),
    };
    let saved: Value = yaml_serde::from_slice(&read_bounded(file, STATE_LIMIT)?)?;
    if saved.is_null() {
        return Ok(default_status());
    }
    let saved = saved.as_object().ok_or("status.yaml must be a mapping")?;
    if let Some(version) = saved.get("schema_version")
        && !matches!(version.as_u64(), Some(1 | 2))
    {
        return Err(format!("unsupported status schema_version: {version}").into());
    }
    let mut status = default_status();
    status.as_object_mut().unwrap().extend(saved.clone());
    status["schema_version"] = json!(2);
    Ok(status)
}

fn files(root: &Path, relative: &Path, inventory: &mut BTreeMap<PathBuf, u32>) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = relative.join(entry.file_name());
        let info = entry.path().symlink_metadata()?;
        if info.is_dir() {
            files(root, &name, inventory)?;
        } else if info.is_file() {
            inventory.insert(name, info.mode());
        } else {
            return Err(format!("unexpected payload entry: {}", name.display()).into());
        }
    }
    Ok(())
}

pub(crate) fn read_json(path: &Path) -> Result<Value> {
    let info = path.symlink_metadata()?;
    if !info.is_file() {
        return Err(format!("expected a regular file: {}", path.display()).into());
    }
    Ok(serde_json::from_slice(&read_bounded(
        File::open(path)?,
        LOCK_LIMIT,
    )?)?)
}

/// Validate a release payload (and its sibling artifact when published) with the shared verifier.
pub fn validate_release(root: &Path) -> Result<Value> {
    release::verify(root)
}

pub fn doctor_fast(root: &Path) -> Result<Value> {
    let manifest = read_json(&root.join(".runtime-manifest.json"))?;
    if manifest["schema_version"].as_u64() != Some(1) {
        return Err("unsupported runtime manifest".into());
    }
    let observed = runtime_digest(root)?;
    if manifest["digest"].as_str() != Some(&observed) {
        return Err(digest_drift(root, &manifest)?.into());
    }
    if manifest
        .get("verified")
        .is_some_and(|value| !value.is_null())
    {
        release::check_verified(root, &manifest["verified"])?;
    }
    let mut report = json!({"outcome": "pass", "version": manifest["version"], "digest": observed});
    let source = manifest["verified"]["source"].as_str();
    if matches!(source, Some("local" | release::UNAUTHENTICATED)) {
        report["warnings"] = json!([
            "runtime was installed from an unauthenticated --source tree; reinstall from a release to restore provenance"
        ]);
    }
    Ok(report)
}

/// Explain a runtime digest mismatch: which files changed, appeared or vanished
/// against the manifest, so the operator can tell drift (for example a stray
/// `__pycache__`) from tampering without diffing the tree by hand.
fn digest_drift(root: &Path, manifest: &Value) -> Result<String> {
    const SHOWN: usize = 10;
    let mut inventory = BTreeMap::new();
    files(root, Path::new(""), &mut inventory)?;
    inventory.remove(Path::new(".runtime-manifest.json"));
    let expected = manifest["files"].as_object();
    let mut changed = Vec::new();
    let mut extra = Vec::new();
    for name in inventory.keys() {
        let key = name.to_string_lossy();
        match expected.and_then(|files| files.get(key.as_ref())) {
            None => extra.push(key.into_owned()),
            Some(entry) => {
                let digest = format!("{:x}", Sha256::digest(fs::read(root.join(name))?));
                if entry["sha256"].as_str() != Some(digest.as_str()) {
                    changed.push(key.into_owned());
                }
            }
        }
    }
    let missing: Vec<String> = expected
        .map(|files| {
            files
                .keys()
                .filter(|name| !inventory.contains_key(Path::new(name.as_str())))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let list = |names: &[String]| {
        let mut shown = names
            .iter()
            .take(SHOWN)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if names.len() > SHOWN {
            shown.push_str(&format!(", … (+{})", names.len() - SHOWN));
        }
        shown
    };
    let mut detail = String::from("installed runtime digest mismatch");
    for (label, names) in [
        ("changed", &changed),
        ("extra", &extra),
        ("missing", &missing),
    ] {
        if !names.is_empty() {
            detail.push_str(&format!("; {label} ({}): {}", names.len(), list(names)));
        }
    }
    if changed.is_empty()
        && missing.is_empty()
        && !extra.is_empty()
        && extra.iter().all(|name| {
            Path::new(name)
                .components()
                .any(|component| component.as_os_str() == "__pycache__")
        })
    {
        detail.push_str(
            "; only Python bytecode caches differ: remove those __pycache__ directories \
             or run `mr repair --source` with a verified payload",
        );
    }
    Ok(detail)
}

pub(crate) fn runtime_digest(root: &Path) -> Result<String> {
    let mut inventory = BTreeMap::new();
    files(root, Path::new(""), &mut inventory)?;
    inventory.remove(Path::new(".runtime-manifest.json"));
    let mut digest = Sha256::new();
    for name in inventory.keys() {
        digest.update(name.to_str().ok_or("payload path must use UTF-8")?);
        digest.update([0]);
        io::copy(&mut File::open(root.join(name))?, &mut digest)?;
        digest.update([0]);
    }
    Ok(format!("{:x}", digest.finalize()))
}
