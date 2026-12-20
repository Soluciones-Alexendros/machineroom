//! Verification of a native harness installation.
//!
//! A package install is valid when the install manifest, every per-skill
//! manifest and every materialized file agree with the catalog package digest.
//! Legacy symlink installs have no manifest and are diagnosed by the doctor's
//! historical link check instead.
use super::install::{MANIFEST, SCHEMA_VERSION, SKILL_MANIFEST};
use crate::{Result, packages, read_json};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path};

pub struct Report {
    pub manifest: bool,
    pub skills: usize,
    pub files: usize,
    pub errors: Vec<String>,
}

impl Report {
    pub fn outcome(&self) -> &'static str {
        if self.errors.is_empty() {
            "pass"
        } else {
            "fail"
        }
    }

    pub fn detail(&self, harness: &str) -> String {
        if !self.manifest {
            return format!("no native {harness} install manifest (legacy links)");
        }
        if self.errors.is_empty() {
            format!(
                "{} skill packages and {} files match the manifest",
                self.skills, self.files
            )
        } else {
            self.errors.join("; ")
        }
    }
}

fn hash(path: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn walk(root: &Path, relative: &Path, files: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let metadata = entry.path().symlink_metadata()?;
        let child = relative.join(entry.file_name());
        let child = child.to_str().ok_or("installed skill path must be UTF-8")?;
        if metadata.file_type().is_symlink() {
            files.insert(format!("{child}\u{0}symlink"));
        } else if metadata.is_dir() {
            walk(root, Path::new(child), files)?;
        } else if metadata.is_file() {
            files.insert(child.to_owned());
        } else {
            files.insert(format!("{child}\u{0}special"));
        }
    }
    Ok(())
}

fn verify_skill(directory: &Path, expected: &packages::Package) -> Vec<String> {
    let mut errors = Vec::new();
    let manifest = match read_json(&directory.join(SKILL_MANIFEST)) {
        Ok(manifest) => manifest,
        Err(error) => {
            return vec![format!(
                "{}: missing skill manifest: {error}",
                expected.name
            )];
        }
    };
    if manifest["schema_version"].as_u64() != Some(1) {
        errors.push(format!("{}: unsupported skill manifest", expected.name));
    }
    if manifest["name"].as_str() != Some(expected.name.as_str()) {
        errors.push(format!("{}: skill manifest name mismatch", expected.name));
    }
    if manifest["version"].as_str() != Some(expected.version.as_str()) {
        errors.push(format!(
            "{}: version {} != expected {}",
            expected.name,
            manifest["version"].as_str().unwrap_or("missing"),
            expected.version
        ));
    }
    let Some(entries) = manifest["files"].as_array() else {
        errors.push(format!("{}: skill manifest has no files", expected.name));
        return errors;
    };
    let mut recorded = BTreeMap::new();
    let mut files = Vec::new();
    for entry in entries {
        let Some(path) = entry["path"].as_str() else {
            errors.push(format!("{}: invalid skill file entry", expected.name));
            continue;
        };
        let Some(sha256) = entry["sha256"].as_str() else {
            errors.push(format!("{}: {path} has no digest", expected.name));
            continue;
        };
        let mode = entry["mode"].as_u64().unwrap_or(0) as u32;
        recorded.insert(path.to_owned(), (sha256.to_owned(), mode));
        files.push(packages::PackageFile {
            path: path.to_owned(),
            sha256: sha256.to_owned(),
            mode,
        });
    }
    let calculated = packages::digest(&packages::Package {
        name: expected.name.clone(),
        version: expected.version.clone(),
        schema_version: packages::SCHEMA_VERSION,
        files,
    });
    if manifest["digest"].as_str() != Some(calculated.as_str()) {
        errors.push(format!(
            "{}: digest {} != {}",
            expected.name,
            manifest["digest"].as_str().unwrap_or("missing"),
            calculated
        ));
    }
    if calculated != packages::digest(expected) {
        errors.push(format!(
            "{}: package differs from the catalog",
            expected.name
        ));
    }

    let mut found = BTreeSet::new();
    if let Err(error) = walk(directory, Path::new(""), &mut found) {
        errors.push(format!(
            "{}: cannot read installed files: {error}",
            expected.name
        ));
        return errors;
    }
    found.remove(SKILL_MANIFEST);
    for path in &found {
        if path.contains('\u{0}') {
            errors.push(format!(
                "{}: unexpected non-regular entry {path}",
                expected.name
            ));
            continue;
        }
        if !recorded.contains_key(path) {
            errors.push(format!("{}: unexpected file {path}", expected.name));
        }
    }
    for (path, (sha256, mode)) in &recorded {
        let file = directory.join(path);
        match fs::symlink_metadata(&file) {
            Ok(metadata) if metadata.is_file() => {
                match hash(&file) {
                    Ok(observed) if observed == *sha256 => {}
                    Ok(observed) => errors.push(format!(
                        "{}: {path} digest {observed} != {sha256}",
                        expected.name
                    )),
                    Err(error) => {
                        errors.push(format!("{}: cannot hash {path}: {error}", expected.name))
                    }
                }
                let observed_mode = metadata.permissions().mode() & 0o777;
                if observed_mode != *mode {
                    errors.push(format!(
                        "{}: {path} mode {observed_mode:o} != {mode:o}",
                        expected.name
                    ));
                }
            }
            Ok(_) => errors.push(format!("{}: {path} is not a regular file", expected.name)),
            Err(error) => errors.push(format!("{}: missing {path}: {error}", expected.name)),
        }
    }
    errors
}

fn verify_files(
    target: &Path,
    manifest: &Value,
    require_full: bool,
    harness: &str,
) -> (usize, Vec<String>) {
    let mut errors = Vec::new();
    let mut checked = 0usize;
    let mut present = BTreeSet::new();
    for entry in manifest["files"].as_array().into_iter().flatten() {
        let Some(relative) = entry["path"].as_str() else {
            errors.push("invalid component entry".into());
            continue;
        };
        let path = Path::new(relative);
        if path.is_absolute()
            || !path
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            errors.push(format!("unsafe component path {relative}"));
            continue;
        }
        present.insert(relative.to_owned());
        checked += 1;
        let destination = target.join(path);
        match fs::symlink_metadata(&destination) {
            Ok(metadata) if metadata.is_file() => {
                match hash(&destination) {
                    Ok(observed) if observed == entry["sha256"].as_str().unwrap_or_default() => {}
                    Ok(observed) => errors.push(format!(
                        "{relative}: digest {observed} != {}",
                        entry["sha256"].as_str().unwrap_or_default()
                    )),
                    Err(error) => errors.push(format!("{relative}: cannot hash: {error}")),
                }
                let mode = metadata.permissions().mode() & 0o777;
                let expected_mode = entry["mode"].as_u64().unwrap_or(0) as u32;
                if mode != expected_mode {
                    errors.push(format!("{relative}: mode {mode:o} != {expected_mode:o}"));
                }
            }
            Ok(_) => errors.push(format!("{relative}: not a regular file")),
            Err(error) => errors.push(format!("{relative}: missing: {error}")),
        }
    }
    if require_full {
        let required: &[&str] = if harness == "claude-code" {
            &["agents/mr-verifier.md"]
        } else {
            &["hooks.json", "agents/mr-verifier.md"]
        };
        for required in required {
            if !present.contains(*required) {
                errors.push(format!("full component manifest is incomplete: {required}"));
            }
        }
    }
    (checked, errors)
}

pub fn report(source: &Path, target: &Path, harness: &str) -> Result<Report> {
    let manifest_path = target.join(MANIFEST);
    if !manifest_path.is_file() {
        return Ok(Report {
            manifest: false,
            skills: 0,
            files: 0,
            errors: Vec::new(),
        });
    }
    let manifest = read_json(&manifest_path)?;
    let mut errors = Vec::new();
    if manifest["schema_version"].as_u64() != Some(SCHEMA_VERSION) {
        errors.push("unsupported install manifest schema_version".into());
    }
    if manifest["harness"].as_str() != Some(harness) {
        errors.push(format!(
            "manifest harness {} != {harness}",
            manifest["harness"].as_str().unwrap_or("missing")
        ));
    }
    // A `config` install ships no skill packages: the client reads the single
    // catalog of the claude-code install (checked by the doctor).
    let config_only = manifest["components"].as_str() == Some("config");
    let expected: Vec<packages::Package> = if config_only {
        Vec::new()
    } else {
        packages::names(source)
            .into_iter()
            .map(|name| packages::build_installed(source, &name, harness))
            .collect::<Result<Vec<_>>>()?
    };
    let expected_names: BTreeSet<&str> = expected
        .iter()
        .map(|package| package.name.as_str())
        .collect();
    let recorded: BTreeSet<&str> = manifest["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|skill| skill["name"].as_str())
        .collect();
    let mut skills = 0usize;
    for package in &expected {
        let Some(digest) = manifest["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|skill| skill["name"].as_str() == Some(package.name.as_str()))
            .and_then(|skill| skill["digest"].as_str())
        else {
            errors.push(format!("{}: missing from install manifest", package.name));
            continue;
        };
        if digest != packages::digest(package) {
            errors.push(format!(
                "{}: manifest digest differs from catalog",
                package.name
            ));
        }
        skills += 1;
        errors.extend(verify_skill(
            &target.join("skills").join(&package.name),
            package,
        ));
    }
    for name in recorded {
        if !expected_names.contains(name) {
            errors.push(format!("{name}: orphan skill registered in manifest"));
        }
    }
    let full = manifest["components"].as_str() == Some("full");
    let recorded_files = manifest["files"]
        .as_array()
        .is_some_and(|files| !files.is_empty());
    let (files, file_errors) = if full || recorded_files {
        verify_files(target, &manifest, full, harness)
    } else {
        (0, Vec::new())
    };
    errors.extend(file_errors);
    Ok(Report {
        manifest: true,
        skills,
        files,
        errors,
    })
}
