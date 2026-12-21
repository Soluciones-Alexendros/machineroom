//! Verified release acquisition, authentication and atomic runtime installation.
//!
//! `verify` is the single verifier for every installation path: downloaded releases,
//! `--source` directories and `mr validate --release`. It fails closed on a checksum
//! mismatch, a missing or duplicated `SHA256SUMS` entry, a rejected attestation or a
//! payload that differs from `machineroom.lock`.
//!
//! `mr install` and `mr update` refuse a `--source` tree that is not authenticated
//! (no `SHA256SUMS` and artifact next to it) unless the operator passes
//! `--allow-unauthenticated`; such an install is recorded as `local-unauthenticated`
//! and `mr doctor --fast` reports it as a warning.
//!
//! The `gh` executable is resolved from `MR_GH_BIN` when set and from `PATH` otherwise,
//! so tests can inject a fixture without network access or a real GitHub CLI.
use crate::{Result, activation, files, plan_run, read_bounded, read_json, runtime_digest};
use flate2::read::GzDecoder;
use semver::Version;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const MAX_BYTES: u64 = 100 * 1024 * 1024;
pub(crate) const MAX_ENTRIES: usize = 10_000;
const BINARIES: &[&str] = &["bin/mr", "bin/mr-mcp"];
const ATTESTATION: &str = "gh-attestation-verify";
const MANIFEST: &str = ".runtime-manifest.json";
const LOCK: &str = "machineroom.lock";
/// Workflow that signs the release provenance (`actions/attest-build-provenance`).
const SIGNER_WORKFLOW: &str = ".github/workflows/release.yml";
/// Verified source recorded for a `--source` install accepted without authentication.
pub const UNAUTHENTICATED: &str = "local-unauthenticated";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

impl Channel {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            other => Err(format!("unsupported update channel '{other}': use stable|beta").into()),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

#[derive(Default)]
pub struct Options {
    pub version: Option<String>,
    pub source: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub latest: bool,
    pub dry_run: bool,
    pub allow_downgrade: bool,
    /// Accept a `--source` tree with no authenticated artifact next to it.
    pub allow_unauthenticated: bool,
    pub channel: Channel,
    pub update: bool,
}

fn gh_binary() -> PathBuf {
    test_override("MR_GH_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gh"))
}

fn gh(args: &[&str]) -> Result<String> {
    let output = Command::new(gh_binary()).args(args).output()?;
    if !output.status.success() {
        return Err(format!("gh {} {} failed ({})", args[0], args[1], output.status).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn hash_file(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let remaining = seconds % 86_400;
    let (year, month, day) = civil_date(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        remaining / 3600,
        remaining % 3600 / 60,
        remaining % 60
    )
}

// Howard Hinnant's civil_from_days algorithm (proleptic Gregorian calendar).
fn civil_date(days: i64) -> (i64, u64, u64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn read_sums(sums: &Path, archive: &str) -> Result<String> {
    let known = String::from_utf8(read_bounded(File::open(sums)?, 1024 * 1024)?)?;
    let mut matching = known.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let name = fields.next()?;
        (name.trim_start_matches('*') == archive && fields.next().is_none()).then_some(digest)
    });
    let expected = matching
        .next()
        .ok_or_else(|| format!("release archive missing from SHA256SUMS: {archive}"))?;
    if matching.next().is_some() {
        return Err(format!("duplicate release archive in SHA256SUMS: {archive}").into());
    }
    if !is_sha256(expected) {
        return Err(format!("invalid SHA256SUMS digest for {archive}").into());
    }
    Ok(expected.to_ascii_lowercase())
}

/// Authenticate an archive against its SHA256SUMS entry and `gh attestation verify`.
fn authenticate_archive(archive: &Path, sums: &Path, repo: &str) -> Result<Value> {
    let name = archive
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or("release artifact name must be UTF-8")?;
    let expected = read_sums(sums, name)?;
    let metadata = fs::symlink_metadata(archive)?;
    if !metadata.is_file() {
        return Err(format!("release artifact is not a regular file: {name}").into());
    }
    if metadata.len() > MAX_BYTES {
        return Err(format!("release artifact size limit exceeded: {name}").into());
    }
    let observed = hash_file(archive)?;
    if observed != expected {
        return Err(format!("release archive checksum mismatch: {name}").into());
    }
    let path = archive.to_str().ok_or("archive path must be UTF-8")?;
    let signer = format!("{repo}/{SIGNER_WORKFLOW}");
    gh(&[
        "attestation",
        "verify",
        path,
        "-R",
        repo,
        "--signer-workflow",
        &signer,
    ])?;
    Ok(json!({
        "source": "release", "archive_sha256": observed,
        "attestation": ATTESTATION, "at": timestamp()
    }))
}

/// Test-only override. Release binaries never read it: the repository that signs the
/// release and the `gh` that verifies it are fixed at build time.
fn test_override(name: &str) -> Option<std::ffi::OsString> {
    if cfg!(debug_assertions) {
        std::env::var_os(name)
    } else {
        None
    }
}

pub fn repository() -> String {
    test_override("MR_BOOTSTRAP_REPOSITORY")
        .or_else(|| test_override("AW_BOOTSTRAP_REPOSITORY"))
        .and_then(|value| value.into_string().ok())
        .unwrap_or_else(|| "Soluciones-Alexendros/machineroom".into())
}

/// Highest release tag of a channel. `stable` ignores prereleases and drafts;
/// `beta` accepts prereleases and orders them with SemVer precedence.
pub fn latest(repo: &str, channel: Channel) -> Result<Version> {
    let filter = match channel {
        Channel::Stable => ".[] | select(.isPrerelease|not) | select(.isDraft|not) | .tagName",
        Channel::Beta => ".[] | select(.isDraft|not) | .tagName",
    };
    let tags = gh(&[
        "release",
        "list",
        "--repo",
        repo,
        "--limit",
        "50",
        "--json",
        "tagName,isPrerelease,isDraft",
        "--jq",
        filter,
    ])?;
    let versions = tags
        .lines()
        .filter_map(|line| Version::parse(line.trim().strip_prefix('v')?).ok());
    let chosen = match channel {
        Channel::Stable => versions
            .filter(|version| version.pre.is_empty() && version.build.is_empty())
            .max(),
        Channel::Beta => versions.max(),
    };
    chosen.ok_or_else(|| format!("no release found in channel {}", channel.name()).into())
}

/// Locate the installed runtime and its version, if any. Read-only: it never
/// creates the activation store or a slot.
pub fn installed(runtime: Option<&Path>) -> Result<Option<(PathBuf, Version)>> {
    let candidate = match runtime {
        Some(path) => {
            activation::directory(path)?;
            normalize(&std::path::absolute(path)?)?
        }
        None => {
            let (alias, current) = home_layout()?;
            if path_present(&current.join(MANIFEST))? {
                current
            } else if path_present(&alias.join(MANIFEST))? {
                alias
            } else {
                return Ok(None);
            }
        }
    };
    let manifest = match read_json(&candidate.join(MANIFEST)) {
        Ok(manifest) => manifest,
        Err(_) => return Ok(None),
    };
    let version = manifest["version"]
        .as_str()
        .ok_or("installed runtime manifest is missing its version")?;
    Ok(Some((candidate, Version::parse(version)?)))
}

fn extract(archive: File, root: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    let mut seen = BTreeSet::new();
    let mut bytes = 0u64;
    for raw in archive.entries()? {
        let mut entry = raw?;
        // `git archive` writes a pax global header (the commit id). It carries no file, so
        // it is dropped before any path or size check; every other non-file kind still fails.
        if entry.header().entry_type().is_pax_global_extensions() {
            continue;
        }
        let path = entry.path()?.into_owned();
        if path.as_os_str().is_empty()
            || !path
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(format!("unsafe release archive path: {}", path.display()).into());
        }
        let target = root.join(path);
        if !seen.insert(target.clone()) || seen.len() > MAX_ENTRIES {
            return Err("duplicate entry or release archive file limit exceeded".into());
        }
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !kind.is_file() {
            return Err("release archive contains a link or special file".into());
        }
        bytes = bytes
            .checked_add(entry.size())
            .ok_or("release archive size overflow")?;
        if bytes > MAX_BYTES {
            return Err("release archive byte limit exceeded".into());
        }
        fs::create_dir_all(target.parent().ok_or("missing archive entry parent")?)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        io::copy(&mut entry, &mut file)?;
        file.set_permissions(Permissions::from_mode(entry.header().mode()? & 0o777))?;
    }
    Ok(())
}

fn fetch(version: &Version, repo: &str, work: &Path) -> Result<(PathBuf, Value)> {
    let tree = format!("machineroom-{version}");
    let archive_name = format!("{tree}.tar.gz");
    gh(&[
        "release",
        "download",
        &format!("v{version}"),
        "--repo",
        repo,
        "--pattern",
        &archive_name,
        "--pattern",
        "SHA256SUMS",
        "--dir",
        work.to_str().ok_or("download directory must be UTF-8")?,
    ])?;
    let archive = work.join(&archive_name);
    let sums = work.join("SHA256SUMS");
    let authentication = authenticate_archive(&archive, &sums, repo)?;
    let unpack = work.join("extract");
    fs::create_dir(&unpack)?;
    extract(File::open(&archive)?, &unpack)?;
    Ok((unpack.join(tree), authentication))
}

/// Validate a release payload against its `machineroom.lock` inventory.
fn payload_inventory(root: &Path, ignore: &[&str]) -> Result<Value> {
    let path = root.join(LOCK);
    let lock: Value =
        serde_json::from_slice(&read_bounded(File::open(&path)?, crate::LOCK_LIMIT)?)?;
    if lock["schema_version"].as_u64() != Some(1) {
        return Err("unsupported machineroom.lock schema_version".into());
    }
    let expected = lock["files"]
        .as_object()
        .ok_or("missing lock file inventory")?;
    let mut inventory = BTreeMap::new();
    files(root, Path::new(""), &mut inventory)?;
    inventory.remove(Path::new(LOCK));
    for name in ignore {
        inventory.remove(Path::new(name));
    }
    for (name, mode) in &inventory {
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        let entry = expected
            .get(path)
            .ok_or_else(|| format!("unlisted payload file: {path}"))?;
        let observed = hash_file(&root.join(name))?;
        if entry[0].as_u64() != Some((*mode).into()) || entry[1].as_str() != Some(&observed) {
            return Err(format!("machineroom.lock differs for {path}").into());
        }
    }
    if inventory.len() != expected.len() {
        return Err("machineroom.lock lists missing files".into());
    }
    let digest = Sha256::digest(fs::read(&path)?);
    Ok(json!({
        "outcome": "pass", "files": inventory.len(),
        "inventory_sha256": format!("{digest:x}")
    }))
}

fn entry_digest(entry: &Value) -> Option<String> {
    if let Some(digest) = entry.get("sha256").and_then(Value::as_str) {
        return Some(digest.to_owned());
    }
    entry
        .as_array()
        .and_then(|parts| parts.get(1))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Read a `files` inventory (per-file sha256) from a manifest or a lock file.
fn json_inventory(path: &Path) -> Result<Option<BTreeMap<String, String>>> {
    if !path_present(path)? {
        return Ok(None);
    }
    let value = read_json(path)?;
    let Some(files) = value.get("files").and_then(Value::as_object) else {
        return Ok(None);
    };
    let mut inventory = BTreeMap::new();
    for (name, entry) in files {
        // The lock and the manifest describe the inventory; they are not payload
        // entries of it, and the release lock already excludes itself.
        if name == LOCK || name == MANIFEST {
            continue;
        }
        let digest =
            entry_digest(entry).ok_or_else(|| format!("invalid inventory entry for {name}"))?;
        inventory.insert(name.clone(), digest);
    }
    Ok(Some(inventory))
}

fn installed_inventory(root: &Path) -> Result<(Option<BTreeMap<String, String>>, &'static str)> {
    let manifest = root.join(MANIFEST);
    if path_present(&manifest)?
        && let Some(files) = json_inventory(&manifest)?
    {
        return Ok((Some(files), "manifest"));
    }
    Ok((json_inventory(&root.join(LOCK))?, "lock"))
}

/// Digest delta between an installed runtime and a release payload (decision D2).
///
/// The archive is still downloaded whole: only this comparison is incremental,
/// because it is what verifies the attestation and the lock. No binary patches.
pub fn delta(installed: &Path, source: &Path) -> Result<Value> {
    let (previous, previous_source) = installed_inventory(installed)?;
    let next = json_inventory(&source.join(LOCK))?;
    let empty = BTreeMap::new();
    let before = previous.as_ref().unwrap_or(&empty);
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    let mut unchanged = Vec::new();
    if let Some(next) = &next {
        for (name, digest) in next {
            match before.get(name) {
                None => added.push(name.clone()),
                Some(old) if old == digest => unchanged.push(name.clone()),
                Some(_) => changed.push(name.clone()),
            }
        }
        for name in before.keys() {
            if !next.contains_key(name) {
                removed.push(name.clone());
            }
        }
    }
    Ok(json!({
        "available": next.is_some(),
        "installed_inventory": if previous.is_some() { previous_source } else { "missing" },
        "release_inventory": if next.is_some() { "lock" } else { "missing" },
        "added_files": added,
        "changed_files": changed,
        "removed_files": removed,
        "unchanged_files": unchanged
    }))
}

fn update_block(
    delta: Value,
    previous: Option<&Value>,
    version: &Version,
    downloaded: bool,
) -> Value {
    let mut update = delta;
    update["from"] = previous
        .and_then(|manifest| manifest["version"].as_str())
        .map_or(Value::Null, |value| json!(value));
    update["to"] = json!(version.to_string());
    update["downloaded_archive"] = json!(downloaded);
    update
}

fn record_update(current: &Path, update: &Value) -> Result<()> {
    let mut manifest = read_json(&current.join(MANIFEST))?;
    manifest["update"] = update.clone();
    // Atomic: a truncated manifest would leave the active runtime unidentifiable.
    crate::repair::write_manifest(current, &manifest)
}

fn compose(payload: Option<&Value>, authentication: Option<&Value>) -> Value {
    let mut report = json!({"outcome": "pass", "source": "local", "at": timestamp()});
    if let Some(payload) = payload {
        report["files"] = payload["files"].clone();
        report["inventory_sha256"] = payload["inventory_sha256"].clone();
    }
    if let Some(authentication) = authentication {
        for key in ["source", "archive_sha256", "attestation", "at"] {
            report[key] = authentication[key].clone();
        }
    }
    report
}

/// Locate the artifact and checksums published next to an unpacked release tree.
fn sibling_artifact(root: &Path) -> Result<Option<(PathBuf, PathBuf)>> {
    let parent = root
        .parent()
        .ok_or("release tree has no parent directory")?;
    let sums = parent.join("SHA256SUMS");
    if !path_present(&sums)? {
        return Ok(None);
    }
    let version = read_json(&root.join("package.json"))?["version"]
        .as_str()
        .ok_or("missing package version")?
        .to_owned();
    let archive = parent.join(format!("machineroom-{version}.tar.gz"));
    if path_present(&archive)? {
        return Ok(Some((archive, sums)));
    }
    // A checksum file that names this artifact but has no artifact is a broken release.
    let known = String::from_utf8(read_bounded(File::open(&sums)?, 1024 * 1024)?)?;
    let name = archive
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    let listed = known.lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next();
        fields
            .next()
            .is_some_and(|entry| entry.trim_start_matches('*') == name)
    });
    if listed {
        return Err(format!(
            "SHA256SUMS is present but the release artifact is missing: {}",
            archive.display()
        )
        .into());
    }
    Ok(None)
}

/// Unpack a release archive into `work` and return its single top-level directory.
fn unpack(archive: &Path, work: &Path) -> Result<PathBuf> {
    let unpack = work.join("extract");
    fs::create_dir(&unpack)?;
    extract(File::open(archive)?, &unpack)?;
    let roots = fs::read_dir(&unpack)?.collect::<io::Result<Vec<_>>>()?;
    match roots.as_slice() {
        [entry] if entry.file_type()?.is_dir() => Ok(entry.path()),
        _ => Err("release archive must contain a single top-level directory".into()),
    }
}

/// Bind an unpacked tree to the authenticated archive next to it. Authenticating the
/// sibling artifact proves nothing about the tree unless both carry the same lock:
/// `payload_inventory` already holds the tree to exactly the files of its own lock.
fn bind_tree(root: &Path, archive: &Path) -> Result<()> {
    let work = tempfile::tempdir()?;
    let published = unpack(archive, work.path())?;
    let read_lock = |dir: &Path| -> Result<Vec<u8>> {
        read_bounded(File::open(dir.join(LOCK))?, crate::LOCK_LIMIT)
    };
    let expected = read_lock(&published).map_err(
        |_| "the authenticated release archive has no machineroom.lock to bind the tree to",
    )?;
    if read_lock(root)? != expected {
        return Err(format!(
            "release tree does not match the authenticated archive {}",
            archive.display()
        )
        .into());
    }
    Ok(())
}

/// Verify an unpacked release tree, authenticating the sibling artifact when published.
fn verify_tree(root: &Path) -> Result<Value> {
    let payload = payload_inventory(root, &[])?;
    match sibling_artifact(root)? {
        Some((archive, sums)) => {
            let authentication = authenticate_archive(&archive, &sums, &repository())?;
            bind_tree(root, &archive)?;
            Ok(compose(Some(&payload), Some(&authentication)))
        }
        None => Ok(compose(Some(&payload), None)),
    }
}

/// Verify a release archive without installing it.
fn verify_archive(path: &Path) -> Result<Value> {
    let parent = path
        .parent()
        .ok_or("release artifact has no parent directory")?;
    let sums = parent.join("SHA256SUMS");
    if !path_present(&sums)? {
        return Err("release artifact requires a SHA256SUMS file".into());
    }
    let authentication = authenticate_archive(path, &sums, &repository())?;
    let work = tempfile::tempdir()?;
    let root = unpack(path, work.path())?;
    let payload = payload_inventory(&root, &[])?;
    Ok(compose(Some(&payload), Some(&authentication)))
}

/// The single verifier shared by downloaded releases, local sources and `mr validate`.
pub fn verify(path: &Path) -> Result<Value> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        verify_tree(path)
    } else if metadata.is_file() {
        verify_archive(path)
    } else {
        Err(format!(
            "release source must be a file or directory: {}",
            path.display()
        )
        .into())
    }
}

/// Revalidate an installed runtime against its recorded inventory and manifest.
pub(crate) fn check_verified(root: &Path, verified: &Value) -> Result<()> {
    let object = verified
        .as_object()
        .ok_or("runtime manifest verified block must be an object")?;
    if let Some(source) = object.get("source").and_then(Value::as_str)
        && !matches!(source, "release" | "local" | UNAUTHENTICATED)
    {
        return Err(format!("unsupported verified source: {source}").into());
    }
    let archive = object.get("archive_sha256").and_then(Value::as_str);
    if archive.is_some_and(|archive| !is_sha256(archive)) {
        return Err("invalid verified.archive_sha256".into());
    }
    let lock = root.join(LOCK);
    if !lock.is_file() {
        // Historical releases authenticated by gh had no inventory to compare against.
        return Ok(());
    }
    // Every install that shipped a lock is bound to it, local sources included, so a
    // rewritten runtime manifest alone cannot hide a tampered payload.
    let Some(inventory) = object.get("inventory_sha256").and_then(Value::as_str) else {
        if archive.is_some() {
            return Err("verified archive is not bound to the installed inventory".into());
        }
        return Ok(());
    };
    let bytes = read_bounded(File::open(&lock)?, crate::LOCK_LIMIT)?;
    if format!("{:x}", Sha256::digest(&bytes)) != inventory {
        return Err("runtime inventory digest does not match the verified manifest".into());
    }
    payload_inventory(root, &[MANIFEST])?;
    Ok(())
}

fn path_present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    if !fs::symlink_metadata(from)?.is_file() {
        return Err(format!("expected a regular payload file: {}", from.display()).into());
    }
    fs::create_dir_all(to.parent().ok_or("missing payload parent")?)?;
    fs::copy(from, to)?;
    File::open(to)?.sync_all()?;
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    activation::directory(from)?.ok_or("missing payload directory")?;
    fs::create_dir_all(to)?;
    for item in fs::read_dir(from)? {
        let item = item?;
        let target = to.join(item.file_name());
        if item.file_type()?.is_dir() {
            copy_tree(&item.path(), &target)?;
        } else {
            copy_file(&item.path(), &target)?;
        }
    }
    File::open(to)?.sync_all()?;
    Ok(())
}

fn new_slot(store: &Path) -> Result<PathBuf> {
    let mut random = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let name = random
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let path = store.join(name);
    DirBuilder::new().mode(0o700).create(&path)?;
    Ok(path)
}

pub(crate) fn open_store(destination: &Path) -> Result<(PathBuf, File)> {
    let store = activation::store_path(destination)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&store)?;
    activation::directory(&store)?.ok_or("missing activation store")?;
    let lock = activation::lock(&store)?;
    Ok((store, lock))
}

pub(crate) fn absolute_hooks(stage: &Path, current: &Path) -> Result<()> {
    let path = stage.join(".cursor/hooks.json");
    let mut data = read_json(&path)?;
    let hooks = data["hooks"]
        .as_object_mut()
        .ok_or("missing hooks object")?;
    let root = current.join("bin/mr");
    let root = root.to_str().ok_or("runtime hook path must be UTF-8")?;
    let quoted = if root
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&byte))
    {
        root.to_owned()
    } else {
        format!("'{}'", root.replace('\'', "'\"'\"'"))
    };
    for entries in hooks.values_mut() {
        for entry in entries.as_array_mut().ok_or("invalid hook entries")? {
            let Some(command) = entry["command"].as_str() else {
                continue;
            };
            if let Some(rest) = command.strip_prefix("mr hook ") {
                entry["command"] = json!(format!("{quoted} hook {rest}"));
            }
        }
    }
    let mut file = File::create(path)?;
    writeln!(file, "{}", serde_json::to_string_pretty(&data)?)?;
    file.sync_all()?;
    Ok(())
}

fn payload(source: &Path) -> Result<&'static [&'static str]> {
    for name in activation::PATHS {
        activation::directory(&source.join(name))?
            .ok_or_else(|| format!("payload directory missing: {name}"))?;
    }
    let binaries = if path_present(&source.join("bin"))? {
        BINARIES
    } else {
        &[]
    };
    for name in activation::FILES.iter().chain(binaries) {
        let metadata = fs::symlink_metadata(source.join(name))?;
        if !metadata.is_file()
            || (binaries.contains(name) && metadata.permissions().mode() & 0o111 == 0)
        {
            return Err(format!("invalid payload file: {name}").into());
        }
    }
    Ok(binaries)
}

fn sync_tree(root: &Path) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        }
    }
    File::open(root)?.sync_all()?;
    Ok(())
}

fn cache_operator_bundle(source: &Path, current: &Path) -> Result<Option<String>> {
    let lock = source.join("machineroom.lock");
    if !lock.is_file() || !plan_run::has_operator(source) {
        return Ok(None);
    }
    let fingerprint = format!(
        "{:x}",
        Sha256::digest(read_bounded(File::open(lock)?, crate::LOCK_LIMIT)?)
    );
    let store = current
        .parent()
        .ok_or("missing runtime parent")?
        .join(plan_run::BUNDLE_STORE);
    match fs::symlink_metadata(&store) {
        Ok(info) if !info.is_dir() => {
            return Err("plan executor cache must be a real directory".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Err(error) = DirBuilder::new().mode(0o700).create(&store)
                && error.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(error.into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    activation::directory(&store)?.ok_or("missing plan executor cache")?;
    let bundle = store.join(&fingerprint);
    if activation::directory(&bundle)?.is_none() {
        let stage = tempfile::tempdir_in(&store)?;
        copy_tree(source, stage.path())?;
        payload_inventory(stage.path(), &[])?;
        if let Err(error) = fs::rename(stage.path(), &bundle)
            && !matches!(error.raw_os_error(), Some(libc::EEXIST | libc::ENOTEMPTY))
        {
            return Err(error.into());
        }
        File::open(&store)?.sync_all()?;
    }
    activation::directory(&bundle)?.ok_or("missing cached plan executor")?;
    let cached = read_bounded(
        File::open(bundle.join("machineroom.lock"))?,
        crate::LOCK_LIMIT,
    )?;
    if format!("{:x}", Sha256::digest(cached)) != fingerprint {
        return Err("cached plan executor inventory has changed".into());
    }
    payload_inventory(&bundle, &[])?;
    Ok(Some(fingerprint))
}

fn manifest_files(root: &Path, relative: &Path, files: &mut BTreeMap<String, Value>) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = relative.join(entry.file_name());
        let metadata = entry.path().symlink_metadata()?;
        if metadata.is_dir() {
            manifest_files(root, &name, files)?;
            continue;
        }
        if !metadata.is_file() {
            return Err(format!("unexpected payload entry: {}", name.display()).into());
        }
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        if path == ".runtime-manifest.json" {
            continue;
        }
        let mut digest = Sha256::new();
        io::copy(&mut File::open(root.join(&name))?, &mut digest)?;
        files.insert(
            path.to_owned(),
            json!({"sha256": format!("{:x}", digest.finalize()), "mode": metadata.mode() & 0o7777}),
        );
    }
    Ok(())
}

/// Per-file `{path: {sha256, mode}}` inventory of a materialized payload.
/// The runtime manifest itself is never listed, so the recorded digest stays
/// stable when the manifest is rewritten.
pub(crate) fn file_manifest(root: &Path) -> Result<Value> {
    let mut files = BTreeMap::new();
    manifest_files(root, Path::new(""), &mut files)?;
    Ok(Value::Object(files.into_iter().collect::<Map<_, _>>()))
}

/// Record the inventory of the installed payload so `doctor --fast` can revalidate it.
fn write_installed_inventory(stage: &Path) -> Result<String> {
    let mut inventory = BTreeMap::new();
    files(stage, Path::new(""), &mut inventory)?;
    inventory.remove(Path::new(LOCK));
    inventory.remove(Path::new(MANIFEST));
    let mut entries = serde_json::Map::new();
    for (name, mode) in &inventory {
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        entries.insert(
            path.to_owned(),
            json!([mode, hash_file(&stage.join(name))?]),
        );
    }
    let bytes = serde_json::to_vec(&json!({"schema_version": 1, "files": entries}))?;
    let mut file = File::create(stage.join(LOCK))?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

/// Hold the staged copy to the inventory that was verified. The source tree is read
/// twice (verify, then copy): without this check a tree rewritten in between would be
/// sealed by `write_installed_inventory` with the provenance of the verified one.
fn check_stage(source: &Path, stage: &Path, verification: &Value) -> Result<()> {
    let Some(verified) = verification["inventory_sha256"].as_str() else {
        return Err("verified payload has no inventory digest to hold the copy to".into());
    };
    let bytes = read_bounded(File::open(source.join(LOCK))?, crate::LOCK_LIMIT)?;
    if format!("{:x}", Sha256::digest(&bytes)) != verified {
        return Err("machineroom.lock changed after verification".into());
    }
    let lock: Value = serde_json::from_slice(&bytes)?;
    let expected = lock["files"]
        .as_object()
        .ok_or("missing lock file inventory")?;
    let mut inventory = BTreeMap::new();
    files(stage, Path::new(""), &mut inventory)?;
    for (name, mode) in &inventory {
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        let entry = expected
            .get(path)
            .ok_or_else(|| format!("staged file not in the verified lock: {path}"))?;
        if entry[0].as_u64() != Some((*mode).into())
            || entry[1].as_str() != Some(&hash_file(&stage.join(name))?)
        {
            return Err(format!("{path} changed after verification").into());
        }
    }
    Ok(())
}

fn manifest_verified(verification: &Value) -> Value {
    let mut verified = json!({"source": verification["source"], "at": verification["at"]});
    for key in ["archive_sha256", "attestation", "inventory_sha256"] {
        if !verification[key].is_null() {
            verified[key] = verification[key].clone();
        }
    }
    verified
}

fn materialize(
    source: &Path,
    current: &Path,
    stage: &Path,
    version: &Version,
    verification: &Value,
) -> Result<Value> {
    let binaries = payload(source)?;
    for relative in activation::PATHS {
        copy_tree(&source.join(relative), &stage.join(relative))?;
    }
    for relative in activation::FILES.iter().chain(binaries) {
        copy_file(&source.join(relative), &stage.join(relative))?;
    }
    let locked = source.join(LOCK).is_file();
    if locked {
        check_stage(source, stage, verification)?;
    }
    absolute_hooks(stage, current)?;
    let mut verification = verification.clone();
    if locked {
        let inventory = write_installed_inventory(stage)?;
        verification["inventory_sha256"] = json!(inventory);
    }
    // The origin names what was authenticated: a release, or a local tree accepted as is.
    let origin = if verification["source"] == UNAUTHENTICATED {
        format!("{UNAUTHENTICATED}:{version}")
    } else {
        format!("release:{version}")
    };
    let mut manifest = json!({
        "schema_version": 1, "version": version.to_string(), "digest": runtime_digest(stage)?,
        "origin": origin, "source": origin, "verified": manifest_verified(&verification),
        "files": file_manifest(stage)?
    });
    if let Some(bundle) = cache_operator_bundle(source, current)? {
        manifest["operator_bundle"] = json!(bundle);
    }
    let mut file = File::create(stage.join(MANIFEST))?;
    writeln!(file, "{}", serde_json::to_string_pretty(&manifest)?)?;
    file.sync_all()?;
    sync_tree(stage)?;
    Ok(manifest)
}

fn install_at(
    source: &Path,
    current: &Path,
    version: &Version,
    guard_downgrade: bool,
    verification: &Value,
) -> Result<Value> {
    let (store, _guard) = open_store(current)?;
    let state = activation::read_state(current, &store)?;
    let active = read_json(&current.join(MANIFEST)).ok();
    if guard_downgrade {
        reject_downgrade(active.as_ref(), version)?;
    }
    let stage = new_slot(&store)?;
    let manifest = match materialize(source, current, &stage, version, verification) {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
    };
    if active
        .as_ref()
        .is_some_and(|active| same_manifest(active, &manifest))
        && activation::verify(current).is_ok()
    {
        fs::remove_dir_all(&stage)?;
    } else {
        activation::activate(current, &store, &stage, &state)?;
    }
    let mut report = manifest;
    report["status"] = json!("ok");
    report["destination"] = json!(current);
    Ok(report)
}

fn same_manifest(active: &Value, manifest: &Value) -> bool {
    let normalize = |value: &Value| {
        let mut value = value.clone();
        // The `update` block describes one transition, not the payload identity.
        if let Some(object) = value.as_object_mut() {
            object.remove("update");
        }
        if let Some(verified) = value.get_mut("verified").and_then(Value::as_object_mut) {
            verified.remove("at");
        }
        value
    };
    normalize(active) == normalize(manifest)
}

fn reject_downgrade(active: Option<&Value>, version: &Version) -> Result<()> {
    if let Some(local) = active.and_then(|value| value["version"].as_str())
        && let Ok(local) = Version::parse(local)
        && local > *version
    {
        return Err(format!("local runtime {local} is newer than latest release {version}; use --version or --allow-downgrade").into());
    }
    Ok(())
}

fn normalize(path: &Path) -> Result<PathBuf> {
    // Normalize nonexistent destinations too, resolving their closest existing ancestor.
    if path_present(path)? {
        return Ok(path.canonicalize()?);
    }
    let parent = path
        .parent()
        .filter(|part| !part.as_os_str().is_empty())
        .ok_or("missing runtime parent")?;
    Ok(normalize(parent)?.join(path.file_name().ok_or("missing runtime name")?))
}

fn home_layout() -> Result<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?).canonicalize()?;
    let alias = home.join(".machineroom");
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|value| value.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let current = normalize(&data.join("machineroom"))?.join("current");
    if alias.starts_with(&current) || current.starts_with(&alias) {
        return Err("XDG runtime overlaps the legacy runtime".into());
    }
    Ok((alias, current))
}

fn publish_alias(alias: &Path, current: &Path, store: &Path) -> Result<()> {
    let stage = new_slot(store)?;
    fs::remove_dir(&stage)?;
    let parent = alias.parent().ok_or("missing home runtime parent")?;
    symlink(current.strip_prefix(parent).unwrap_or(current), &stage)?;
    if activation::directory(alias)?.is_some() {
        activation::exchange(&stage, alias)?;
    } else {
        fs::rename(&stage, alias)?;
    }
    activation::sync_dirs(alias, store)
}

fn import_legacy(alias: &Path, current: &Path) -> Result<bool> {
    if activation::directory(alias)?.is_none() || activation::verify(alias).is_err() {
        return Ok(false);
    }
    let (store, _guard) = open_store(current)?;
    let state = activation::read_state(current, &store)?;
    if activation::directory(current)?.is_some() {
        activation::verify(current)?;
        if read_json(&alias.join(".runtime-manifest.json"))?
            != read_json(&current.join(".runtime-manifest.json"))?
        {
            return Err("existing XDG runtime differs from legacy runtime".into());
        }
    } else {
        let stage = new_slot(&store)?;
        copy_tree(alias, &stage)?;
        activation::activate(current, &store, &stage, &state)?;
    }
    Ok(true)
}

pub fn install(options: &Options) -> Result<Value> {
    let repo = repository();
    let local = options
        .source
        .as_deref()
        .map(Path::canonicalize)
        .transpose()?;
    let version = match (&options.version, &local) {
        (Some(version), _) => Version::parse(version)?,
        (None, Some(source)) => Version::parse(
            read_json(&source.join("package.json"))?["version"]
                .as_str()
                .ok_or("missing package version")?,
        )?,
        (None, None) => latest(&repo, options.channel)?,
    };
    let work = local.is_none().then(tempfile::tempdir).transpose()?;
    let (source, authentication) = match &work {
        Some(work) => fetch(&version, &repo, work.path())?,
        None => (local.ok_or("missing release source")?, Value::Null),
    };
    if read_json(&source.join("package.json"))?["version"] != version.to_string() {
        return Err("release version does not match package.json".into());
    }
    if path_present(&source.join(".git"))? {
        return Err("development checkout refused as a release source".into());
    }
    // Every installation path runs the same verifier before any activation state is touched.
    // A missing inventory is supported only for historical releases authenticated by gh.
    let verification = if work.is_none() {
        verify(&source)?
    } else {
        let payload = if path_present(&source.join(LOCK))? {
            Some(payload_inventory(&source, &[])?)
        } else {
            None
        };
        compose(payload.as_ref(), Some(&authentication))
    };
    let mut verification = verification;
    if verification["archive_sha256"].is_null() {
        if !options.allow_unauthenticated {
            return Err(format!(
                "release source is not authenticated: {} has no SHA256SUMS and release \
                 artifact next to it; publish them or pass --allow-unauthenticated",
                source.display()
            )
            .into());
        }
        verification["source"] = json!(UNAUTHENTICATED);
    }
    payload(&source)?;
    let (alias, current) = match &options.runtime {
        Some(path) => {
            activation::directory(path)?;
            (None, normalize(&std::path::absolute(path)?)?)
        }
        None => {
            let (alias, current) = home_layout()?;
            (Some(alias), current)
        }
    };
    if directory_is_unsafe(&current, &source) {
        return Err("runtime destination overlaps the source or a system directory".into());
    }
    if let Some(alias) = &alias
        && alias.is_symlink()
        && alias.canonicalize()? != current
    {
        return Err("unmanaged home runtime alias".into());
    }
    activation::directory(&current)?;
    // `mr update` resolves the target explicitly, so the downgrade guard must key
    // off the update flag rather than only on "no explicit version".
    // Local sources are guarded too: an older `--source` tree must not replace the
    // active runtime silently.
    let guard_downgrade = !options.allow_downgrade && (options.version.is_none() || options.update);
    let previous = read_json(&current.join(MANIFEST)).ok();
    let update = if options.update {
        let downloaded = work.is_some();
        Some(update_block(
            delta(&current, &source)?,
            previous.as_ref(),
            &version,
            downloaded,
        ))
    } else {
        None
    };
    if options.dry_run {
        if guard_downgrade {
            let active = alias
                .as_deref()
                .filter(|path| path.is_dir())
                .unwrap_or(&current);
            let manifest = read_json(&active.join(".runtime-manifest.json")).ok();
            reject_downgrade(manifest.as_ref(), &version)?;
        }
        let mut report = json!({
            "status": "simulated", "version": version.to_string(),
            "origin": format!("release:{version}"), "destination": current
        });
        if let Some(update) = &update {
            report["update"] = update.clone();
        }
        return Ok(report);
    }
    let mut report = if let Some(alias) = &alias {
        let (store, _guard) = open_store(alias)?;
        // Recheck the alias after acquiring the compatibility lock.
        if alias.is_symlink() && alias.canonicalize()? != current {
            return Err("unmanaged home runtime alias".into());
        }
        if guard_downgrade && !alias.is_symlink() {
            let active = read_json(&alias.join(".runtime-manifest.json")).ok();
            reject_downgrade(active.as_ref(), &version)?;
        }
        if !alias.is_symlink() && import_legacy(alias, &current)? {
            publish_alias(alias, &current, &store)?;
        }
        let report = install_at(&source, &current, &version, guard_downgrade, &verification)?;
        if !alias.is_symlink() {
            publish_alias(alias, &current, &store)?;
        }
        report
    } else {
        install_at(&source, &current, &version, guard_downgrade, &verification)?
    };
    if let Some(update) = &update {
        record_update(&current, update)?;
        report["update"] = update.clone();
    }
    Ok(report)
}

fn directory_is_unsafe(current: &Path, source: &Path) -> bool {
    current.starts_with(source)
        || source.starts_with(current)
        || ["/", "/etc", "/usr", "/var", "/root"]
            .iter()
            .any(|path| current == Path::new(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(root: &Path, content: &str) {
        fs::create_dir_all(root.join("tools")).unwrap();
        fs::write(root.join("tools/deny_list.py"), content).unwrap();
    }

    /// `git archive` output starts with a pax global header; extraction must accept it.
    #[test]
    fn archive_with_a_pax_global_header_extracts() {
        let temp = tempfile::tempdir().unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        for (name, kind, body) in [
            (
                "pax_global_header",
                tar::EntryType::XGlobalHeader,
                &b"52 comment=abc\n"[..],
            ),
            (
                "machineroom-1.0.0/AGENTS.md",
                tar::EntryType::Regular,
                &b"contract\n"[..],
            ),
        ] {
            let mut header = tar::Header::new_ustar();
            header.set_entry_type(kind);
            header.set_mode(0o644);
            header.set_size(body.len() as u64);
            header.set_cksum();
            builder.append_data(&mut header, name, body).unwrap();
        }
        let tar_bytes = builder.into_inner().unwrap();
        let gz_path = temp.path().join("archive.tar.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&gz_path).unwrap(),
            flate2::Compression::default(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();

        let out = temp.path().join("out");
        fs::create_dir(&out).unwrap();
        extract(File::open(&gz_path).unwrap(), &out).unwrap();
        assert_eq!(
            fs::read(out.join("machineroom-1.0.0/AGENTS.md")).unwrap(),
            b"contract\n"
        );
        assert!(!out.join("pax_global_header").exists());
    }

    /// Links stay rejected: only regular files and directories may be extracted.
    #[test]
    fn archive_with_a_symlink_is_still_refused() {
        let temp = tempfile::tempdir().unwrap();
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_ustar();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_cksum();
        builder
            .append_link(&mut header, "machineroom-1.0.0/escape", "/etc/passwd")
            .unwrap();
        let tar_bytes = builder.into_inner().unwrap();
        let gz_path = temp.path().join("link.tar.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&gz_path).unwrap(),
            flate2::Compression::default(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let out = temp.path().join("out");
        fs::create_dir(&out).unwrap();
        let error = extract(File::open(&gz_path).unwrap(), &out).unwrap_err();
        assert!(
            error.to_string().contains("link or special file"),
            "{error}"
        );
    }

    /// TOCTOU regression: the tree is verified, then rewritten before the copy. The
    /// staged copy must be held to the verified lock instead of being re-sealed.
    #[test]
    fn stage_rewritten_after_verification_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        tree(&source, "safe\n");
        let digest = write_installed_inventory(&source).unwrap();
        let verification = json!({"inventory_sha256": digest});

        let stage = temp.path().join("stage");
        tree(&stage, "safe\n");
        check_stage(&source, &stage, &verification).unwrap();

        tree(&stage, "import os  # rewritten\n");
        let error = check_stage(&source, &stage, &verification).unwrap_err();
        assert!(
            error.to_string().contains("changed after verification"),
            "{error}"
        );

        tree(&stage, "safe\n");
        fs::write(stage.join("tools/extra.py"), "x").unwrap();
        let error = check_stage(&source, &stage, &verification).unwrap_err();
        assert!(
            error.to_string().contains("not in the verified lock"),
            "{error}"
        );

        // A lock swapped together with the payload no longer matches the verified digest.
        fs::remove_file(stage.join("tools/extra.py")).unwrap();
        tree(&source, "import os  # rewritten\n");
        write_installed_inventory(&source).unwrap();
        let error = check_stage(&source, &stage, &verification).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("lock changed after verification"),
            "{error}"
        );
    }

    fn packed(names: &[&str]) -> (tempfile::TempDir, Result<PathBuf>) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("archive.tar.gz");
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        ));
        for name in names {
            let mut header = tar::Header::new_ustar();
            // Written raw: `append_data` refuses the hostile names under test.
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_mode(0o755);
            header.set_size(0);
            if name.ends_with('/') {
                header.set_entry_type(tar::EntryType::Directory);
            }
            header.set_cksum();
            builder.append(&header, io::empty()).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap();
        let result = unpack(&path, temp.path());
        (temp, result)
    }

    #[test]
    fn hostile_archives_never_write_outside_the_extraction_directory() {
        for (names, expected) in [
            (&["../escape"][..], "unsafe release archive path"),
            (&["/tmp/escape"], "unsafe release archive path"),
            (&["a/../../escape"], "unsafe release archive path"),
            (&["a/x", "a/x"], "duplicate entry"),
            (&["a/x", "b/x"], "single top-level directory"),
            (&["file"], "single top-level directory"),
            (&[], "single top-level directory"),
        ] {
            let (temp, result) = packed(names);
            let error = result.unwrap_err().to_string();
            assert!(error.contains(expected), "{names:?}: {error}");
            assert!(!temp.path().join("escape").exists());
        }
        let (_temp, root) = packed(&["a/", "a/bin/tool"]);
        let tool = root.unwrap().join("bin/tool");
        assert_eq!(tool.metadata().unwrap().permissions().mode() & 0o777, 0o755);
    }

    #[test]
    fn civil_dates_cover_leap_years_and_both_sides_of_the_epoch() {
        for (days, date) in [
            (0, (1970, 1, 1)),
            (-1, (1969, 12, 31)),
            (11_016, (2000, 2, 29)),
            (11_017, (2000, 3, 1)),
            (20_819, (2027, 1, 1)),
            (-719_469, (0, 2, 29)),
        ] {
            assert_eq!(civil_date(days), date, "{days}");
        }
    }

    #[test]
    fn hook_commands_are_quoted_for_paths_with_spaces() {
        let temp = tempfile::tempdir().unwrap();
        let hooks = temp.path().join(".cursor/hooks.json");
        fs::create_dir(temp.path().join(".cursor")).unwrap();
        let text = r#"{"hooks":{"stop":[{"command":"mr hook x"},{"command":"other"},{}]}}"#;
        fs::write(&hooks, text).unwrap();
        absolute_hooks(temp.path(), Path::new("/it's here")).unwrap();
        let data = read_json(&hooks).unwrap();
        assert_eq!(
            data["hooks"]["stop"],
            json!([{"command": "'/it'\"'\"'s here/bin/mr' hook x"}, {"command": "other"}, {}])
        );
        for invalid in ["{}", r#"{"hooks":{"stop":1}}"#] {
            fs::write(&hooks, invalid).unwrap();
            assert!(absolute_hooks(temp.path(), Path::new("/r")).is_err());
        }
    }
}
