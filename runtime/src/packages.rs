//! Versioned skill artifacts: deterministic `.tar.gz` packages plus an inventory.
//!
//! Each skill under `skills/<name>/` (the entry `SKILL.md` and the `references/`,
//! `scripts/` and `evals/` trees) becomes a reproducible archive with a canonical
//! digest. `mr package` writes the archives and `skills-packages.json`; `--check`
//! derives them again and fails on any drift without touching the output tree.
//!
//! The format is the contract consumed by the native harness adapters (M11):
//! installing materializes these packages instead of linking the checkout.
use crate::doctor::skills as skill_names;
use crate::{Result, release};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SCHEMA_VERSION: u64 = 1;
pub const MANIFEST: &str = "skills-packages.json";
pub const ARCHIVE_DIR: &str = "skills";

/// Skill entry files, relative to `skills/<name>/`.
const ENTRY: &str = "SKILL.md";
/// Subtrees packaged with the entry file.
const TREES: [&str; 3] = ["references", "scripts", "evals"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageFile {
    pub path: String,
    pub sha256: String,
    pub mode: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub schema_version: u64,
    pub files: Vec<PackageFile>,
}

/// Names of the guaranteed skills, from the same discovery rule as the catalog.
pub fn names(root: &Path) -> Vec<String> {
    skill_names(&root.join("skills")).into_iter().collect()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\')
}

fn residue(relative: &Path) -> bool {
    // Mirrors tools/skill-index/generate.py::is_residue so the package scope and the
    // committed registry agree on what a run-time artifact is.
    let parts: Vec<&str> = relative
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .collect();
    let name = parts.last().copied().unwrap_or_default();
    parts.iter().any(|part| {
        matches!(*part, "__pycache__" | ".pytest_cache") || part.starts_with(".archivado")
    }) || name.ends_with(".pyc")
        || name.ends_with(".log")
        || name.ends_with(".tmp")
        || name.ends_with(".bak")
        || (name.starts_with("clean-routine-") && name.ends_with(".json"))
        || (name.starts_with("audit-quick-") && name.ends_with(".json"))
        || (name.starts_with("proteccion-") && (name.ends_with(".json") || name.ends_with(".zip")))
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn collect(
    skill: &Path,
    relative: &Path,
    files: &mut BTreeMap<String, PackageFile>,
    total: &mut u64,
) -> Result<()> {
    for entry in fs::read_dir(skill.join(relative))? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| format!("skills: non-UTF-8 entry under {}", skill.display()))?;
        let child = relative.join(&name);
        let metadata = fs::symlink_metadata(entry.path())?;
        let kind = metadata.file_type();
        if kind.is_symlink() {
            return Err(format!("skill package rejects symlink: {}", child.display()).into());
        }
        if metadata.is_dir() {
            if !residue(&child) {
                collect(skill, &child, files, total)?;
            }
            continue;
        }
        if !metadata.is_file() {
            return Err(format!("skill package rejects special file: {}", child.display()).into());
        }
        if residue(&child) {
            continue;
        }
        if files.len() >= release::MAX_ENTRIES {
            return Err("skill package entry limit exceeded".into());
        }
        let path = child
            .to_str()
            .ok_or("skill package path must be UTF-8")?
            .to_owned();
        let bytes = fs::read(entry.path())?;
        *total = total
            .checked_add(bytes.len() as u64)
            .ok_or("skill package size overflow")?;
        if *total > release::MAX_BYTES {
            return Err("skill package size limit exceeded".into());
        }
        files.insert(
            path.clone(),
            PackageFile {
                path,
                sha256: hash(&bytes),
                mode: metadata.mode() & 0o777,
            },
        );
    }
    Ok(())
}

/// Package as installed for one harness. Claude Code keeps catalog scripts and
/// substitutes the surface `SKILL.md` rendered for that client.
pub fn build_installed(root: &Path, name: &str, harness: &str) -> Result<Package> {
    let mut package = build(root, name)?;
    if harness != "claude-code" {
        return Ok(package);
    }
    let rendered = root
        .join("rendered/claude-code/skills")
        .join(name)
        .join(ENTRY);
    let metadata = fs::symlink_metadata(&rendered)
        .map_err(|_| format!("rendered Claude skill missing: {}", rendered.display()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!(
            "rendered Claude skill is not a regular file: {}",
            rendered.display()
        )
        .into());
    }
    let bytes = fs::read(&rendered)?;
    let version = crate::doctor::version_of(&rendered)
        .ok_or_else(|| format!("{}: metadata.version is required", rendered.display()))?;
    for file in &mut package.files {
        if file.path == ENTRY {
            file.sha256 = hash(&bytes);
            file.mode = metadata.mode() & 0o777;
        }
    }
    package.version = version;
    Ok(package)
}

/// Bytes installed for one package file.
pub fn installed_bytes(root: &Path, name: &str, relative: &str, harness: &str) -> Result<Vec<u8>> {
    if harness == "claude-code" && relative == ENTRY {
        let rendered = root
            .join("rendered/claude-code/skills")
            .join(name)
            .join(ENTRY);
        return Ok(fs::read(rendered)?);
    }
    Ok(fs::read(root.join("skills").join(name).join(relative))?)
}

/// Derive one skill package from the checkout.
pub fn build(root: &Path, name: &str) -> Result<Package> {
    if !valid_name(name) {
        return Err(format!("invalid skill name: {name}").into());
    }
    let skill = root.join("skills").join(name);
    let entry = skill.join(ENTRY);
    if !entry.is_file() {
        return Err(format!("skills/{name}/{ENTRY}: missing skill entry").into());
    }
    let version = crate::doctor::version_of(&entry)
        .ok_or_else(|| format!("skills/{name}/{ENTRY}: metadata.version is required"))?;
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    let mut roots = Vec::new();
    for tree in TREES {
        let path = skill.join(tree);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!("skill package rejects symlink: {tree}").into());
            }
            Ok(metadata) if metadata.is_dir() => roots.push(PathBuf::from(tree)),
            Ok(metadata) if metadata.is_file() => {
                return Err(format!("skills/{name}/{tree} must be a directory").into());
            }
            Ok(_) => return Err(format!("skills/{name}/{tree} is a special file").into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let metadata = fs::symlink_metadata(&entry)?;
    if metadata.file_type().is_symlink() {
        return Err(format!("skill package rejects symlink: skills/{name}/{ENTRY}").into());
    }
    let bytes = fs::read(&entry)?;
    total += bytes.len() as u64;
    if total > release::MAX_BYTES {
        return Err("skill package size limit exceeded".into());
    }
    files.insert(
        ENTRY.to_owned(),
        PackageFile {
            path: ENTRY.to_owned(),
            sha256: hash(&bytes),
            mode: metadata.mode() & 0o777,
        },
    );
    for relative in roots {
        collect(&skill, &relative, &mut files, &mut total)?;
    }
    Ok(Package {
        name: name.to_owned(),
        version,
        schema_version: SCHEMA_VERSION,
        files: files.into_values().collect(),
    })
}

/// Canonical package digest: name, version and the sorted file inventory.
///
/// The encoding is byte-stable across systems: no timestamps, no owners and no
/// locale-dependent ordering.
pub fn digest(package: &Package) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"machineroom-skill-package\x00");
    hasher.update(package.name.as_bytes());
    hasher.update([0]);
    hasher.update(package.version.as_bytes());
    hasher.update([0]);
    for file in &package.files {
        hasher.update(file.path.as_bytes());
        hasher.update([0]);
        hasher.update(file.mode.to_string().as_bytes());
        hasher.update([0]);
        hasher.update(file.sha256.as_bytes());
        hasher.update(*b"\n");
    }
    format!("{:x}", hasher.finalize())
}

/// Reproducible archive: fixed mtime/owner, sorted entries, no symlink or special entry.
pub fn archive(root: &Path, package: &Package) -> Result<Vec<u8>> {
    let skill = root.join("skills").join(&package.name);
    let gzip = GzEncoder::new(Vec::new(), Compression::default());
    let mut builder = tar::Builder::new(gzip);
    for file in &package.files {
        let bytes = fs::read(skill.join(&file.path))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(file.mode & 0o777);
        header.set_mtime(0);
        header.set_uid(0);
        header.set_gid(0);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_username("")?;
        header.set_groupname("")?;
        builder.append_data(
            &mut header,
            format!("{}/{}", package.name, file.path),
            bytes.as_slice(),
        )?;
    }
    let gzip = builder.into_inner()?;
    Ok(gzip.finish()?)
}

fn commit(root: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

struct Artifact {
    package: Package,
    archive: Vec<u8>,
    archive_sha256: String,
    file: String,
}

fn archive_name(package: &Package) -> String {
    format!("{}-{}.tar.gz", package.name, package.version)
}

fn derive(root: &Path) -> Result<Vec<Artifact>> {
    let names = names(root);
    if names.is_empty() {
        return Err("skill catalog is missing or empty".into());
    }
    names
        .into_iter()
        .map(|name| {
            let package = build(root, &name)?;
            let archive = archive(root, &package)?;
            let archive_sha256 = hash(&archive);
            let file = archive_name(&package);
            Ok(Artifact {
                package,
                archive,
                archive_sha256,
                file,
            })
        })
        .collect()
}

fn manifest_value(artifacts: &[Artifact], generated_from: &str) -> Value {
    let skills: Vec<Value> = artifacts
        .iter()
        .map(|artifact| {
            let package = &artifact.package;
            let files: Vec<Value> = package
                .files
                .iter()
                .map(|file| json!({"path": file.path, "sha256": file.sha256, "mode": file.mode}))
                .collect();
            json!({
                "name": package.name,
                "version": package.version,
                "archive": format!("{ARCHIVE_DIR}/{}", artifact.file),
                "archive_sha256": artifact.archive_sha256,
                "digest": digest(package),
                "files": files,
            })
        })
        .collect();
    json!({
        "schema_version": SCHEMA_VERSION,
        "generated_from": generated_from,
        "skills": skills,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("missing package output parent")?;
    fs::create_dir_all(parent)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent)?;
    staging.write_all(bytes)?;
    staging.as_file().sync_all()?;
    staging.persist(path)?;
    Ok(())
}

/// Write every archive plus the inventory manifest, and return the manifest.
///
/// `generated_from` records the checkout commit when available and stays empty
/// otherwise; it is informational and never part of the package digest.
pub fn write(root: &Path, out: &Path) -> Result<Value> {
    let artifacts = derive(root)?;
    for artifact in &artifacts {
        write_atomic(
            &out.join(ARCHIVE_DIR).join(&artifact.file),
            &artifact.archive,
        )?;
    }
    let manifest = manifest_value(&artifacts, &commit(root));
    let text = format!("{}\n", serde_json::to_string_pretty(&manifest)?);
    write_atomic(&out.join(MANIFEST), text.as_bytes())?;
    Ok(manifest)
}

fn normalize(value: &Value) -> Value {
    let mut value = value.clone();
    if let Some(object) = value.as_object_mut() {
        object.remove("generated_from");
    }
    value
}

/// Derive the artifacts and compare them with what `out` already holds.
///
/// Nothing is written: a missing archive, a different archive byte or a manifest
/// that differs from the derived inventory fails the check.
pub fn check(root: &Path, out: &Path) -> Result<Value> {
    let artifacts = derive(root)?;
    let mut errors = Vec::new();
    for artifact in &artifacts {
        let relative = format!("{ARCHIVE_DIR}/{}", artifact.file);
        match fs::read(out.join(&relative)) {
            Ok(bytes) if bytes == artifact.archive => {}
            Ok(_) => errors.push(format!("[package] archive differs: {relative}")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                errors.push(format!("[package] missing archive: {relative}"))
            }
            Err(error) => return Err(error.into()),
        }
    }
    let expected = normalize(&manifest_value(&artifacts, ""));
    match fs::read(out.join(MANIFEST)) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(actual) if normalize(&actual) == expected => {}
            Ok(_) => errors.push(format!("[package] {MANIFEST} differs from the catalog")),
            Err(error) => errors.push(format!("[package] invalid {MANIFEST}: {error}")),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            errors.push(format!("[package] missing {MANIFEST}"))
        }
        Err(error) => return Err(error.into()),
    }
    Ok(json!({
        "schema_version": SCHEMA_VERSION,
        "outcome": if errors.is_empty() { "pass" } else { "fail" },
        "skills": artifacts.len(),
        "errors": errors,
    }))
}
