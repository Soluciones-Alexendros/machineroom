use crate::Result;
use flate2::{Compression, write::GzEncoder};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

const MAX_FILES: u64 = 10_000;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_METADATA: u64 = 1024 * 1024;

pub(super) struct Output {
    pub(super) result: Value,
    pub(super) artifacts: Vec<Value>,
    pub(super) snapshot_id: Option<String>,
}

pub(super) fn available(operation: &str) -> bool {
    matches!(
        operation,
        "create_snapshot"
            | "validate_snapshot"
            | "clean_userspace_caches"
            | "clean_temp"
            | "clean_package_cache"
            | "clean_journal"
            | "clean_orphans"
            | "clean_needrestart"
            | "hygiene"
            | "publish"
    )
}

/// Operations that stay blocked because they cannot run inside a confined
/// fixture: they either rewrite host policy or delegate to a distro tool that
/// is only meaningful on the physical machine. The reason is part of the
/// public contract (`mr plan-operation` and `mr run` report it verbatim).
pub(super) fn unavailable_reason(operation: &str) -> Option<&'static str> {
    Some(match operation {
        "update_firmware" => {
            "requires_real_host: firmware updates are applied by fwupd to the physical host; no confined fixture can exercise them"
        }
        "apply_hardening" => {
            "requires_real_host: security hardening writes host policy and service configuration; no confined fixture can exercise it"
        }
        "restore_snapshot" => {
            "requires_real_host: restoring a system snapshot rewrites host filesystems; no confined fixture can exercise it"
        }
        "install" => {
            "requires_real_host: package installation needs a distro package-manager transaction on the host"
        }
        "clean_routine" => {
            "composite routine: run each native step with its own approval, snapshot and evidence"
        }
        _ => return None,
    })
}

fn sha_file(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    let mut file = File::open(path)?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is required for host operations".into())
}

fn snapshot_store() -> Result<PathBuf> {
    if let Some(directory) = std::env::var_os("SNAPSHOT_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(directory));
    }
    Ok(home()?.join(".local/share/mantenimiento-linux/snapshots"))
}

fn snapshot_directory(params: &Value) -> Result<PathBuf> {
    match params["snapshot_dir"]
        .as_str()
        .filter(|value| !value.is_empty())
    {
        Some(directory) => {
            let user_home = home()?.canonicalize()?;
            let directory = PathBuf::from(directory).canonicalize()?;
            if !within(&user_home, &directory) {
                return Err("snapshot_dir must stay inside the user home".into());
            }
            Ok(directory)
        }
        None => snapshot_store(),
    }
}

fn snapshot_id(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 96
        || matches!(value, "." | "..")
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err("invalid snapshot_id".into());
    }
    Ok(value)
}

fn generate_snapshot_id() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format!("snap-{seconds}")
}

fn within(root: &Path, path: &Path) -> bool {
    path == root || path.starts_with(root)
}

fn confined_directory(root: &Path, path: &Path, allow_equal: bool) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    let path = path.canonicalize()?;
    if !path.is_dir() || !within(&root, &path) || (!allow_equal && path == root) {
        return Err(format!("path escapes the approved scope: {}", path.display()).into());
    }
    Ok(path)
}

fn record(path: &Path, repo: &Path) -> Result<Value> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(format!("artifact is not a regular file: {}", path.display()).into());
    }
    let display = path
        .strip_prefix(repo)
        .map(|relative| relative.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned());
    Ok(json!({
        "path": display,
        "sha256": sha_file(path)?,
        "size": metadata.len(),
        "type": "file",
    }))
}

struct TreeState {
    files: u64,
    bytes: u64,
    started: Instant,
    timeout: Duration,
}

impl TreeState {
    fn check(&self) -> Result<()> {
        if self.started.elapsed() > self.timeout {
            return Err("snapshot exceeded the registered timeout".into());
        }
        Ok(())
    }

    fn add_file(&mut self, metadata: &fs::Metadata) -> Result<()> {
        self.files = self
            .files
            .checked_add(1)
            .filter(|count| *count <= MAX_FILES)
            .ok_or("snapshot exceeds the file quota")?;
        self.bytes = self
            .bytes
            .checked_add(metadata.len())
            .filter(|bytes| *bytes <= MAX_BYTES)
            .ok_or("snapshot exceeds the byte quota")?;
        Ok(())
    }
}

fn archive_tree(
    builder: &mut tar::Builder<GzEncoder<File>>,
    path: &Path,
    name: &str,
    state: &mut TreeState,
) -> Result<()> {
    state.check()?;
    let metadata = fs::symlink_metadata(path)?;
    let kind = metadata.file_type();
    if kind.is_symlink() {
        return Err(format!("symbolic links are not snapshotted: {}", path.display()).into());
    }
    if kind.is_dir() {
        builder.append_dir(name, path)?;
        let mut entries = fs::read_dir(path)?.collect::<std::result::Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            archive_tree(
                builder,
                &entry.path(),
                &format!("{name}/{file_name}"),
                state,
            )?;
        }
        return Ok(());
    }
    if !kind.is_file() {
        return Err(format!("unsupported snapshot entry: {}", path.display()).into());
    }
    state.add_file(&metadata)?;
    builder.append_path_with_name(path, name)?;
    Ok(())
}

fn write_snapshot(sources: &[String], archive: &Path, timeout: u64) -> Result<(String, u64)> {
    let mut builder = tar::Builder::new(GzEncoder::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(archive)?,
        Compression::default(),
    ));
    let mut state = TreeState {
        files: 0,
        bytes: 0,
        started: Instant::now(),
        timeout: Duration::from_secs(timeout),
    };
    for source in sources {
        let path = Path::new(source);
        if !path.is_absolute() {
            return Err(format!("snapshot source must be absolute: {source}").into());
        }
        let path = path.canonicalize()?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or("snapshot source has no usable name")?;
        archive_tree(&mut builder, &path, name, &mut state)?;
    }
    let encoder = builder.into_inner()?;
    let file = encoder.finish()?;
    file.sync_all()?;
    Ok((sha_file(archive)?, file.metadata()?.len()))
}

fn write_json(path: &Path, value: &Value) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    use std::io::Write as _;
    file.write_all(format!("{}\n", serde_json::to_string_pretty(value)?).as_bytes())?;
    file.sync_all()?;
    Ok(())
}

fn create_snapshot(repo: &Path, params: &Value, timeout: u64) -> Result<Output> {
    let requested = params["snapshot_id"]
        .as_str()
        .filter(|value| !value.is_empty());
    let id = requested
        .map(str::to_owned)
        .unwrap_or_else(generate_snapshot_id);
    let id = snapshot_id(&id)?.to_owned();
    // Validated first: a rejected request must not leave a directory that blocks its id.
    let sources: Vec<String> = params["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "snapshot sources must be paths".into())
        })
        .collect::<Result<_>>()?;
    let store = snapshot_directory(params)?;
    fs::create_dir_all(&store)?;
    let directory = store.join(&id);
    fs::create_dir(&directory)?;
    let archive = directory.join("data.tar.gz");
    let (archive_sha256, archive_bytes) = match write_snapshot(&sources, &archive, timeout) {
        Ok(result) => result,
        Err(error) => {
            let _ = fs::remove_dir_all(&directory);
            return Err(error);
        }
    };
    let metadata = json!({
        "schema_version": 1,
        "id": id,
        "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).map(|e| e.as_secs()).unwrap_or(0),
        "host": std::env::var("HOSTNAME").unwrap_or_default(),
        "user": std::env::var("USER").unwrap_or_default(),
        "sources": sources,
        "archive": "data.tar.gz",
        "archive_sha256": archive_sha256,
        "archive_bytes": archive_bytes,
    });
    let metadata_path = directory.join("metadata.json");
    write_json(&metadata_path, &metadata)?;
    File::open(&directory)?.sync_all()?;
    File::open(&store)?.sync_all()?;
    Ok(Output {
        result: json!({
            "snapshot_id": id,
            "store": store,
            "sources": sources,
            "archive_sha256": archive_sha256,
            "archive_bytes": archive_bytes,
        }),
        artifacts: vec![record(&metadata_path, repo)?, record(&archive, repo)?],
        snapshot_id: Some(id),
    })
}

fn read_metadata(directory: &Path) -> Result<Value> {
    let file = File::open(directory.join("metadata.json"))?;
    let bytes = crate::read_bounded(file, MAX_METADATA)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn verify_snapshot_at(directory: &Path, id: &str) -> Result<Value> {
    let metadata = read_metadata(directory)?;
    if metadata["schema_version"] != 1 || metadata["id"] != id {
        return Err("snapshot metadata does not match its identifier".into());
    }
    if metadata["archive"] != "data.tar.gz" {
        return Err("snapshot archive name is not canonical".into());
    }
    let archive = directory.join("data.tar.gz");
    let info = fs::metadata(&archive)?;
    if !info.is_file()
        || metadata["archive_bytes"] != info.len()
        || metadata["archive_sha256"] != sha_file(&archive)?
    {
        return Err("snapshot archive digest differs from its metadata".into());
    }
    Ok(metadata)
}

pub(super) fn verify_snapshot(id: &str, params: &Value) -> Result<()> {
    let id = snapshot_id(id)?;
    let directory = snapshot_directory(params)?.join(id);
    verify_snapshot_at(&directory, id)?;
    Ok(())
}

fn validate_snapshot(params: &Value) -> Result<Output> {
    let id = snapshot_id(params["snapshot_id"].as_str().unwrap_or_default())?;
    let store = snapshot_directory(params)?;
    let directory = store.join(id);
    let metadata = verify_snapshot_at(&directory, id)?;
    Ok(Output {
        result: json!({"snapshot_id": id, "store": store, "metadata": metadata}),
        artifacts: Vec::new(),
        snapshot_id: Some(id.to_owned()),
    })
}

fn age_seconds(metadata: &fs::Metadata) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    now.saturating_sub(metadata.atime().try_into().unwrap_or(0))
}

fn walk_files(
    path: &Path,
    visit: &mut impl FnMut(&Path, &fs::Metadata) -> Result<()>,
) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let kind = metadata.file_type();
    if kind.is_symlink() {
        return Ok(());
    }
    if kind.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<std::result::Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            walk_files(&entry.path(), visit)?;
        }
        return Ok(());
    }
    if kind.is_file() {
        visit(path, &metadata)?;
    }
    Ok(())
}

fn clean_userspace_caches(params: &Value) -> Result<Output> {
    let user_home = home()?.canonicalize()?;
    let directory = match params["directory"].as_str() {
        Some(directory) => confined_directory(&user_home, Path::new(directory), false)?,
        None => {
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| user_home.join(".cache"));
            if !cache.exists() {
                return Ok(Output {
                    result: json!({
                        "directory": cache,
                        "removed_files": 0,
                        "removed_bytes": 0,
                        "dry_run": params["dry_run"] == true,
                    }),
                    artifacts: Vec::new(),
                    snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
                });
            }
            confined_directory(&user_home, &cache, true)?
        }
    };
    let dry_run = params["dry_run"] == true;
    let days = params["max_age_days"].as_u64().unwrap_or(30).min(3650);
    let mut removed = 0u64;
    let mut bytes = 0u64;
    let mut error = None;
    walk_files(&directory, &mut |path, metadata| {
        if error.is_some() {
            return Ok(());
        }
        let protected = path.components().any(|part| {
            let name = part.as_os_str().to_string_lossy();
            matches!(
                name.as_ref(),
                "mozilla" | "chromium" | "Chromium" | "Proton"
            )
        });
        let thumbnails = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "thumbnails");
        if protected || age_seconds(metadata) < days.saturating_mul(86_400) && !thumbnails {
            return Ok(());
        }
        if !dry_run && let Err(failure) = fs::remove_file(path) {
            error = Some(failure);
            return Ok(());
        }
        removed += 1;
        bytes = bytes.saturating_add(metadata.len());
        Ok(())
    })?;
    if let Some(error) = error {
        return Err(error.into());
    }
    Ok(Output {
        result: json!({
            "directory": directory,
            "removed_files": removed,
            "removed_bytes": bytes,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn temp_directories(params: &Value) -> Result<Vec<PathBuf>> {
    let requested: Vec<PathBuf> = match params.get("directory") {
        Some(Value::String(value)) => vec![PathBuf::from(value)],
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(PathBuf::from)
                    .ok_or_else(|| "temp directories must be paths".into())
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err("directory must be a path or a list of paths".into()),
        None => vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp")],
    };
    requested
        .into_iter()
        .map(|directory| {
            let canonical = directory.canonicalize()?;
            if !canonical.starts_with("/tmp") && !canonical.starts_with("/var/tmp") {
                return Err(format!(
                    "temp directory escapes the approved scope: {}",
                    canonical.display()
                )
                .into());
            }
            Ok(canonical)
        })
        .collect()
}

fn clean_temp(params: &Value) -> Result<Output> {
    let directories = temp_directories(params)?;
    let dry_run = params["dry_run"] == true;
    let days = params["max_age_days"].as_u64().unwrap_or(7).min(3650);
    let mut removed = 0u64;
    let mut bytes = 0u64;
    let mut error = None;
    for directory in &directories {
        walk_files(directory, &mut |path, metadata| {
            if error.is_some() {
                return Ok(());
            }
            if age_seconds(metadata) < days.saturating_mul(86_400) {
                return Ok(());
            }
            if !dry_run && let Err(failure) = fs::remove_file(path) {
                error = Some(failure);
                return Ok(());
            }
            removed += 1;
            bytes = bytes.saturating_add(metadata.len());
            Ok(())
        })?;
    }
    if let Some(error) = error {
        return Err(error.into());
    }
    Ok(Output {
        result: json!({
            "directories": directories,
            "removed_files": removed,
            "removed_bytes": bytes,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn git(repo: &Path, args: &[&str], timeout: u64) -> Result<std::process::Output> {
    let mut command = Command::new("/usr/bin/timeout");
    command
        .arg("--kill-after=1s")
        .arg(format!("{timeout}s"))
        .arg("/usr/bin/git")
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(repo)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command.output()?)
}

fn git_text(repo: &Path, args: &[&str], timeout: u64) -> Result<String> {
    let output = git(repo, args, timeout)?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn hygiene(repo: &Path, params: &Value, timeout: u64) -> Result<Output> {
    let dry_run = params["dry_run"] == true;
    let delete = params["delete_merged_branches"] == true;
    let dirty = !git_text(repo, &["status", "--porcelain"], timeout)?.is_empty();
    let current = git_text(repo, &["rev-parse", "--abbrev-ref", "HEAD"], timeout)?;
    if !dry_run {
        let output = git(repo, &["worktree", "prune"], timeout)?;
        if !output.status.success() {
            return Err(format!(
                "git worktree prune failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
    }
    let merged: Vec<String> = git_text(
        repo,
        &["branch", "--merged", "HEAD", "--format=%(refname:short)"],
        timeout,
    )?
    .lines()
    .map(str::trim)
    .filter(|name| !name.is_empty())
    .map(str::to_owned)
    .collect();
    let candidates: Vec<String> = merged
        .into_iter()
        .filter(|name| name != &current && !matches!(name.as_str(), "main" | "master" | "develop"))
        .collect();
    if delete && dirty {
        return Err("refusing to delete merged branches with uncommitted work".into());
    }
    let mut deleted = Vec::new();
    for branch in &candidates {
        if !delete || dry_run {
            continue;
        }
        let output = git(repo, &["branch", "-d", branch], timeout)?;
        if !output.status.success() {
            return Err(format!(
                "git branch -d {branch} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
        deleted.push(branch.clone());
    }
    Ok(Output {
        result: json!({
            "current_branch": current,
            "dirty": dirty,
            "merged_branches": candidates,
            "deleted": deleted,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn valid_repository(value: &str) -> bool {
    let Some((owner, repo)) = value.split_once('/') else {
        return false;
    };
    !owner.is_empty()
        && !repo.is_empty()
        && !repo.contains('/')
        && owner
            .bytes()
            .chain(repo.bytes())
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn publish(repo: &Path, params: &Value, timeout: u64) -> Result<Output> {
    let repository = params["repository"]
        .as_str()
        .filter(|value| valid_repository(value))
        .ok_or("publish requires repository=owner/name")?;
    let tag = params["tag"]
        .as_str()
        .filter(|value| {
            !value.is_empty()
                && !value.starts_with('-')
                && !value
                    .chars()
                    .any(|ch| ch.is_whitespace() || ch.is_control())
        })
        .ok_or("publish requires a safe tag")?;
    let notes = params["notes"].as_str().unwrap_or("");
    let files = params["files"]
        .as_array()
        .filter(|files| !files.is_empty())
        .ok_or("publish requires a nonempty files list")?;
    let mut artifacts = Vec::new();
    let mut paths = Vec::new();
    for file in files {
        let path = PathBuf::from(file.as_str().ok_or("published files must be paths")?);
        let path = if path.is_absolute() {
            path.canonicalize()?
        } else {
            repo.join(path).canonicalize()?
        };
        if !within(repo, &path) {
            return Err(
                format!("published file escapes the repository: {}", path.display()).into(),
            );
        }
        artifacts.push(record(&path, repo)?);
        paths.push(path);
    }
    let dry_run = params["dry_run"] == true;
    let mut release_url = String::new();
    if !dry_run {
        let mut command = Command::new("/usr/bin/timeout");
        command
            .arg("--kill-after=1s")
            .arg(format!("{timeout}s"))
            .arg("gh")
            .args(["release", "create", tag])
            .args(&paths)
            .args(["--repo", repository, "--title", tag, "--notes", notes])
            .env_clear()
            .env(
                "PATH",
                std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            )
            .env("HOME", home()?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = command.output()?;
        if !output.status.success() {
            return Err(format!(
                "gh release create failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
        release_url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    Ok(Output {
        result: json!({
            "repository": repository,
            "tag": tag,
            "files": artifacts,
            "release_url": release_url,
            "dry_run": dry_run,
        }),
        artifacts,
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

/// Root that fences every host path. Production leaves it unset (`/`); tests
/// and operators inject `MR_HOST_ROOT` to confine the operation to a fixture.
fn host_root() -> Result<PathBuf> {
    match std::env::var_os("MR_HOST_ROOT").filter(|value| !value.is_empty()) {
        Some(root) => {
            let root = PathBuf::from(root).canonicalize()?;
            if !root.is_dir() {
                return Err("MR_HOST_ROOT must be a directory".into());
            }
            Ok(root)
        }
        None => Ok(PathBuf::from("/")),
    }
}

fn requested_host_path(params: &Value, key: &str) -> Result<PathBuf> {
    let value = params[key]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{key} is required for this host operation"))?;
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!("{key} must be an absolute path").into());
    }
    Ok(path)
}

fn confined_host_directory(params: &Value, key: &str) -> Result<PathBuf> {
    let root = host_root()?;
    let path = requested_host_path(params, key)?;
    let path = path
        .canonicalize()
        .map_err(|error| format!("{key} cannot be resolved: {error}"))?;
    if !path.is_dir() || !within(&root, &path) || path == root {
        return Err(format!("{key} escapes the approved host scope: {}", path.display()).into());
    }
    Ok(path)
}

fn confined_host_file(params: &Value, key: &str) -> Result<PathBuf> {
    let root = host_root()?;
    let path = requested_host_path(params, key)?;
    let path = path
        .canonicalize()
        .map_err(|error| format!("{key} cannot be resolved: {error}"))?;
    if !path.is_file() || !within(&root, &path) {
        return Err(format!("{key} escapes the approved host scope: {}", path.display()).into());
    }
    Ok(path)
}

fn clean_package_cache(params: &Value) -> Result<Output> {
    let directory = confined_host_directory(params, "directory")?;
    let dry_run = params["dry_run"] == true;
    let days = params["max_age_days"].as_u64().unwrap_or(7).min(3650);
    let mut removed = 0u64;
    let mut bytes = 0u64;
    let mut error = None;
    walk_files(&directory, &mut |path, metadata| {
        if error.is_some() {
            return Ok(());
        }
        if age_seconds(metadata) < days.saturating_mul(86_400) {
            return Ok(());
        }
        if !dry_run && let Err(failure) = fs::remove_file(path) {
            error = Some(failure);
            return Ok(());
        }
        removed += 1;
        bytes = bytes.saturating_add(metadata.len());
        Ok(())
    })?;
    if let Some(error) = error {
        return Err(error.into());
    }
    Ok(Output {
        result: json!({
            "directory": directory,
            "removed_files": removed,
            "removed_bytes": bytes,
            "max_age_days": days,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn clean_journal(params: &Value) -> Result<Output> {
    let directory = confined_host_directory(params, "directory")?;
    let dry_run = params["dry_run"] == true;
    let days = params["max_age_days"].as_u64().unwrap_or(30).min(3650);
    let mut candidates: Vec<(PathBuf, u64, u64)> = Vec::new();
    walk_files(&directory, &mut |path, metadata| {
        if path
            .extension()
            .is_some_and(|extension| extension == "journal")
        {
            candidates.push((
                path.to_path_buf(),
                u64::try_from(metadata.mtime()).unwrap_or(0),
                metadata.len(),
            ));
        }
        Ok(())
    })?;
    // The active journal file is always the newest one: vacuum semantics keep
    // it even when every file is older than the threshold.
    candidates.sort_by_key(|(_, mtime, _)| std::cmp::Reverse(*mtime));
    let now = super::timestamp();
    let mut removed = 0u64;
    let mut bytes = 0u64;
    for (index, (path, mtime, size)) in candidates.iter().enumerate() {
        if index == 0 || now.saturating_sub(*mtime) < days.saturating_mul(86_400) {
            continue;
        }
        if !dry_run {
            fs::remove_file(path)?;
        }
        removed += 1;
        bytes = bytes.saturating_add(*size);
    }
    Ok(Output {
        result: json!({
            "directory": directory,
            "removed_files": removed,
            "removed_bytes": bytes,
            "kept_files": candidates.len().saturating_sub(removed as usize),
            "max_age_days": days,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'@' | b'.' | b'_' | b'+' | b'-')
        })
}

fn real_package_database(path: &Path) -> bool {
    ["/var/lib/pacman/local", "/var/lib/dpkg", "/var/lib/rpm"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        && host_root()
            .map(|root| root == Path::new("/"))
            .unwrap_or(false)
}

fn clean_orphans(params: &Value) -> Result<Output> {
    let requested = requested_host_path(params, "database")?;
    if real_package_database(&requested) {
        return Err(
            "requires_real_host: the native handler does not run a distro package-manager transaction"
                .into(),
        );
    }
    let database = confined_host_directory(params, "database")?;
    let orphans = params["orphans"]
        .as_array()
        .filter(|orphans| !orphans.is_empty() && orphans.len() <= 256)
        .ok_or("orphans must be a nonempty list of package names")?;
    let mut names = Vec::new();
    for orphan in orphans {
        let name = orphan
            .as_str()
            .filter(|name| valid_package_name(name))
            .ok_or("orphans contains an invalid package name")?;
        if !names.iter().any(|existing| existing == name) {
            names.push(name.to_owned());
        }
    }
    let dry_run = params["dry_run"] == true;
    let mut removed = Vec::new();
    let mut missing = Vec::new();
    for name in &names {
        let entry = database.join(name);
        let metadata = match fs::symlink_metadata(&entry) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(name.clone());
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() {
            return Err(format!("refusing to remove a symbolic link: {}", entry.display()).into());
        }
        if !dry_run {
            if metadata.is_dir() {
                fs::remove_dir_all(&entry)?;
            } else {
                fs::remove_file(&entry)?;
            }
        }
        removed.push(name.clone());
    }
    Ok(Output {
        result: json!({
            "database": database,
            "requested": names,
            "removed": removed,
            "missing": missing,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

fn restart_units(text: &str) -> Vec<String> {
    let mut units: Vec<String> = Vec::new();
    for token in text.split(|character: char| {
        character.is_whitespace() || matches!(character, ',' | ';' | '"' | '\'')
    }) {
        let unit = token.trim();
        if unit.len() > 128
            || !unit.ends_with(".service")
            || !unit.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'@' | b'-')
            })
        {
            continue;
        }
        if !units.iter().any(|existing| existing == unit) {
            units.push(unit.to_owned());
        }
    }
    units
}

fn clean_needrestart(params: &Value, timeout: u64) -> Result<Output> {
    let report = confined_host_file(params, "report")?;
    let bytes = crate::read_bounded(File::open(&report)?, MAX_METADATA)?;
    let units = restart_units(&String::from_utf8(bytes)?);
    if units.len() > 128 {
        return Err("needrestart report lists more than 128 services".into());
    }
    let dry_run = params["dry_run"] == true;
    let restart = params["restart"] != false && !dry_run;
    let mut restarted = Vec::new();
    if restart {
        for unit in &units {
            let output = Command::new("/usr/bin/timeout")
                .arg("--kill-after=1s")
                .arg(format!("{timeout}s"))
                .arg("systemctl")
                .args(["restart", unit])
                .env_clear()
                .env(
                    "PATH",
                    std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
                )
                .env("HOME", home()?)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()?;
            if !output.status.success() {
                return Err(format!(
                    "systemctl restart {unit} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )
                .into());
            }
            restarted.push(unit.clone());
        }
    }
    Ok(Output {
        result: json!({
            "report": report,
            "pending": units,
            "restarted": restarted,
            "dry_run": dry_run,
        }),
        artifacts: Vec::new(),
        snapshot_id: params["snapshot_id"].as_str().map(str::to_owned),
    })
}

pub(super) fn execute(
    operation: &str,
    repo: &Path,
    params: &Value,
    scope: super::Scope,
    timeout: u64,
) -> Result<Output> {
    match operation {
        "create_snapshot" if scope == super::Scope::SnapshotStore => {
            create_snapshot(repo, params, timeout)
        }
        "validate_snapshot" if scope == super::Scope::SnapshotStore => validate_snapshot(params),
        "clean_userspace_caches" if scope == super::Scope::UserCache => {
            clean_userspace_caches(params)
        }
        "clean_temp" if scope == super::Scope::System => clean_temp(params),
        "clean_package_cache" if scope == super::Scope::System => clean_package_cache(params),
        "clean_journal" if scope == super::Scope::System => clean_journal(params),
        "clean_orphans" if scope == super::Scope::System => clean_orphans(params),
        "clean_needrestart" if scope == super::Scope::System => clean_needrestart(params, timeout),
        "hygiene" if scope == super::Scope::GitRepository => hygiene(repo, params, timeout),
        "publish" if scope == super::Scope::PublicationDestination => {
            publish(repo, params, timeout)
        }
        _ => Err(format!("no native host handler for {operation}").into()),
    }
}
