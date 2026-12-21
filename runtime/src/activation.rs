//! Atomic runtime activation: write-ahead journal, two retained releases, one swap.
//!
//! Every path that changes `${XDG_DATA_HOME:-$HOME/.local/share}/machineroom/current`
//! goes through this module, so an interrupted activation can always be undone:
//!
//! - `release::install_at` (`mr install`, `mr runtime-sync`, remote and `--source`)
//!   and `release::import_legacy` take the store lock, replay the journal and hand the
//!   staged tree to [`activate`].
//! - [`rollback`] does the same with the first retained release as the candidate.
//! - `release::publish_alias` only re-points the `~/.machineroom` symlink at the stable
//!   `current` path (its target never names a slot), so killing it leaves either the
//!   old or the new link, both valid.
//! - `release::cache_operator_bundle` writes a content-addressed bundle outside `current`
//!   through a temporary directory plus `rename`, and validates the inventory before use.
//!
//! Recovery never deletes a runtime tree: it only restores the journaled position of
//! `current` and drops the `pending` entry. A killed activation can therefore leave an
//! extra verified slot (a full payload that no longer participates in the journal), but
//! never a truncated `current`.
use crate::{Result, doctor_fast, read_json};
use serde_json::{Value, json};
use std::ffi::{CString, OsString};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

const RETAIN: usize = 2;
pub(crate) const PATHS: &[&str] = &[
    "skills",
    ".cursor/agents",
    ".cursor/hooks",
    ".cursor/rules",
    "rendered",
];
pub(crate) const FILES: &[&str] = &[
    "package.json",
    ".cursor/hooks.json",
    ".cursor/rules/machineroom.mdc",
    "extensions/machineroom/deny-list.json",
    "tools/execution/__init__.py",
    "tools/execution/deny_list.py",
    "tools/structured_failure.py",
];

pub(crate) fn directory(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(Some(metadata)),
        Ok(_) => Err(format!("expected a real runtime directory: {}", path.display()).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn destination(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        directory(path)?.ok_or("runtime directory is missing")?;
        return Ok(path.canonicalize()?);
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
    let alias = home.join(".machineroom");
    if !alias.is_symlink() {
        return Ok(alias);
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|value| value.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let current = data.join("machineroom/current");
    if directory(&current)?.is_some() && alias.canonicalize()? == current.canonicalize()? {
        return Ok(current.canonicalize()?);
    }
    Err(format!("unmanaged runtime alias: {}", alias.display()).into())
}

pub(crate) fn exchange(left: &Path, right: &Path) -> Result<()> {
    let left = CString::new(left.as_os_str().as_bytes())?;
    let right = CString::new(right.as_os_str().as_bytes())?;
    // Both names refer to directories on the activation filesystem.
    let code = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            left.as_ptr(),
            libc::AT_FDCWD,
            right.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if code == -1 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub(crate) fn lock(store: &Path) -> Result<File> {
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(store.join("lock"))?;
    if !lock.metadata()?.is_file() {
        return Err("runtime activation lock must be a regular file".into());
    }
    loop {
        // The lock is held for as long as the returned descriptor remains open.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(lock);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error.into());
        }
    }
}

/// Test-only activation barrier (M4, `#163`).
///
/// With `MR_TEST_ACTIVATION_BARRIER=<path>` set, activation writes `point` into
/// `<path>` and stops itself with `SIGSTOP`. The harness observes the phase, then
/// sends `SIGKILL` (to kill exactly inside the window) or `SIGCONT` (to advance to the
/// next phase). `runtime/tests/install.rs` uses it to interrupt between the `pending`
/// journal write and the swap, and between the swap and its confirmation, without
/// racing the process with sleeps. Unset, the hook costs one environment lookup.
fn barrier(point: &str) {
    let Some(path) = std::env::var_os("MR_TEST_ACTIVATION_BARRIER") else {
        return;
    };
    if fs::write(&path, point).is_err() {
        return;
    }
    if let Ok(file) = File::open(&path) {
        let _ = file.sync_all();
    }
    // A stopped process keeps its journal and locks exactly as the kill point requires:
    // the harness reads the phase, then sends SIGKILL or SIGCONT to this pid.
    unsafe { libc::raise(libc::SIGSTOP) };
}

fn write_state(store: &Path, state: &Value) -> Result<()> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = store.join(format!("state.{}.{timestamp}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        serde_json::to_writer(&mut file, state)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&temporary, store.join("state.json"))?;
        File::open(store)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn slot(store: &Path, value: &Value) -> Result<PathBuf> {
    let name = value.as_str().ok_or("invalid slot in runtime journal")?;
    if name.len() != 32
        || !name
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("invalid slot in runtime journal".into());
    }
    Ok(store.join(name))
}

pub(crate) fn sync_dirs(current: &Path, store: &Path) -> Result<()> {
    File::open(current.parent().ok_or("runtime parent is missing")?)?.sync_all()?;
    File::open(store)?.sync_all()?;
    Ok(())
}

fn recover(current: &Path, store: &Path, state: &Value) -> Result<()> {
    let pending = &state["pending"];
    if pending.is_null() {
        return Ok(());
    }
    let slot = slot(store, &pending["slot"])?;
    let inode = pending["inode"]
        .as_u64()
        .ok_or("runtime pending inode is invalid")?;
    let had_runtime = pending["had_runtime"]
        .as_bool()
        .ok_or("runtime pending flag is invalid")?;
    let before = directory(&slot)?;
    if directory(current)?.is_some_and(|metadata| metadata.ino() == inode) {
        if had_runtime {
            before.ok_or("runtime recovery slot is missing")?;
            exchange(&slot, current)?;
        } else {
            if before.is_some() {
                return Err("runtime recovery slot is occupied".into());
            }
            fs::rename(current, &slot)?;
        }
        sync_dirs(current, store)?;
    }
    write_state(store, &json!({"retained": state["retained"]}))
}

pub(crate) fn verify(root: &Path) -> Result<Value> {
    for path in PATHS {
        if directory(&root.join(path))?.is_none() {
            return Err(format!("runtime payload directory is missing: {path}").into());
        }
    }
    for path in FILES {
        if !fs::symlink_metadata(root.join(path))?.is_file() {
            return Err(format!("expected a runtime payload file: {path}").into());
        }
    }
    let report = doctor_fast(root)?;
    if report["version"].as_str().is_none_or(str::is_empty) {
        return Err("runtime manifest is missing its version".into());
    }
    Ok(report)
}

pub(crate) fn store_path(current: &Path) -> Result<PathBuf> {
    let mut name = OsString::from(".activation-");
    name.push(current.file_name().ok_or("invalid runtime directory")?);
    Ok(current.with_file_name(name))
}

pub(crate) fn read_state(current: &Path, store: &Path) -> Result<Value> {
    let journal = store.join("state.json");
    let state = match fs::symlink_metadata(&journal) {
        Ok(_) => read_json(&journal)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => json!({"retained": []}),
        Err(error) => return Err(error.into()),
    };
    let retained = state["retained"]
        .as_array()
        .filter(|entries| entries.len() <= RETAIN)
        .ok_or("invalid retained releases in runtime journal")?;
    for entry in retained {
        slot(store, entry)?;
    }
    recover(current, store, &state)?;
    Ok(json!({"retained": retained}))
}

pub(crate) fn activate(
    current: &Path,
    store: &Path,
    previous: &Path,
    state: &Value,
) -> Result<Value> {
    let previous_name = previous
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("invalid slot name")?;
    let retained = state["retained"]
        .as_array()
        .ok_or("missing retained releases")?;
    let metadata = directory(previous)?.ok_or("previous runtime directory is missing")?;
    verify(previous)?;
    let had_runtime = directory(current)?.is_some();
    let pending = json!({
        "retained": retained,
        "pending": {"slot": previous_name, "inode": metadata.ino(), "had_runtime": had_runtime}
    });
    write_state(store, &pending)?;
    barrier("pending");
    let activate = || -> Result<Value> {
        if had_runtime {
            exchange(previous, current)?;
        } else {
            fs::rename(previous, current)?;
        }
        sync_dirs(current, store)?;
        barrier("exchanged");
        verify(current)
    };
    let report = match activate() {
        Ok(report) => report,
        Err(error) => {
            recover(current, store, &pending)?;
            return Err(error);
        }
    };
    let mut slots: Vec<_> = retained
        .iter()
        .filter(|name| *name != previous_name)
        .cloned()
        .collect();
    if had_runtime {
        slots.insert(0, json!(previous_name));
    }
    slots.truncate(RETAIN);
    write_state(store, &json!({"retained": slots}))?;
    Ok(report)
}

pub fn rollback(explicit: Option<&Path>) -> Result<Value> {
    let current = destination(explicit)?;
    let store = store_path(&current)?;
    directory(&store)?.ok_or("no previous runtime release to restore")?;
    let _lock = lock(&store)?;
    let state = read_state(&current, &store)?;
    let previous = slot(
        &store,
        state["retained"]
            .get(0)
            .ok_or("no previous runtime release to restore")?,
    )?;
    let report = activate(&current, &store, &previous, &state)?;
    let manifest = read_json(&current.join(".runtime-manifest.json"))?;
    Ok(json!({
        "status": "ok", "path": current, "version": report["version"], "origin": manifest["origin"],
        "missing": [], "digest_matches": true
    }))
}
