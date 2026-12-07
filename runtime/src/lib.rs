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
pub mod doctor;
pub mod mcp;
pub(crate) mod native_adapter;
pub(crate) mod native_audit;
pub(crate) mod native_plan;
pub mod plan_run;
pub mod plan_worker;
pub mod promote;
pub mod registered;
pub mod release;
pub mod router;
pub mod sandbox;

const STATE_LIMIT: u64 = 4 * 1024 * 1024;
const LOCK_LIMIT: u64 = 8 * 1024 * 1024;
pub(crate) const LOCK_NAME: &str = "machineroom.lock";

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

fn read_bounded(file: File, max: u64) -> Result<Vec<u8>> {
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

fn read_json(path: &Path) -> Result<Value> {
    let info = path.symlink_metadata()?;
    if !info.is_file() {
        return Err(format!("expected a regular file: {}", path.display()).into());
    }
    Ok(serde_json::from_slice(&read_bounded(
        File::open(path)?,
        LOCK_LIMIT,
    )?)?)
}

pub(crate) fn payload_inventory(root: &Path) -> Result<BTreeMap<PathBuf, u32>> {
    let mut inventory = BTreeMap::new();
    files(root, Path::new(""), &mut inventory)?;
    Ok(inventory)
}

pub fn validate_release(root: &Path) -> Result<Value> {
    let lock = read_json(&root.join(LOCK_NAME))?;
    if lock["schema_version"].as_u64() != Some(1) {
        return Err("unsupported machineroom.lock schema_version".into());
    }
    let expected = lock["files"]
        .as_object()
        .ok_or("missing lock file inventory")?;
    let mut inventory = BTreeMap::new();
    files(root, Path::new(""), &mut inventory)?;
    inventory.remove(Path::new(LOCK_NAME));
    for (name, mode) in &inventory {
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        let entry = expected
            .get(path)
            .ok_or_else(|| format!("unlisted payload file: {path}"))?;
        let mut digest = Sha256::new();
        io::copy(&mut File::open(root.join(name))?, &mut digest)?;
        let observed = format!("{:x}", digest.finalize());
        if entry[0].as_u64() != Some((*mode).into()) || entry[1].as_str() != Some(&observed) {
            return Err(format!("machineroom.lock differs for {path}").into());
        }
    }
    if inventory.len() != expected.len() {
        return Err("machineroom.lock lists missing files".into());
    }
    Ok(json!({"outcome": "pass", "files": inventory.len()}))
}

pub fn doctor_fast(root: &Path) -> Result<Value> {
    let manifest = read_json(&root.join(".runtime-manifest.json"))?;
    if manifest["schema_version"].as_u64() != Some(1) {
        return Err("unsupported runtime manifest".into());
    }
    let observed = runtime_digest(root)?;
    if manifest["digest"].as_str() != Some(&observed) {
        return Err("installed runtime digest mismatch".into());
    }
    Ok(json!({"outcome": "pass", "version": manifest["version"], "digest": observed}))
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
