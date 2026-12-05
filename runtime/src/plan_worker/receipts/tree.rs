use super::{artifact, directory, evidence, fd_path, hash, open_at};
use crate::Result;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs::{self, File, FileType};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

fn walk(
    parent: &File,
    relative: &Path,
    excluded: &impl Fn(&str, FileType) -> bool,
    visit: &mut impl FnMut(&Path, &Path, fs::Metadata) -> Result<()>,
) -> Result<()> {
    for entry in fs::read_dir(fd_path(parent))? {
        let entry = entry?;
        let name = entry.file_name();
        let path = relative.join(&name);
        let text = path.to_str().ok_or("workspace filename must be UTF-8")?;
        let meta = entry.path().symlink_metadata()?;
        if excluded(text, meta.file_type()) {
            continue;
        }
        if meta.is_dir() {
            let child = open_at(parent, &CString::new(name.as_bytes())?, libc::O_DIRECTORY)?;
            walk(&child, &path, excluded, visit)?;
        } else {
            visit(&path, &entry.path(), meta)?;
        }
    }
    Ok(())
}

fn input_excluded(relative: &str, kind: FileType) -> bool {
    const IGNORED: &[&str] = &[
        ".git",
        "node_modules",
        ".venv",
        ".venv-aw",
        "__pycache__",
        ".pytest_cache",
        ".mypy_cache",
        ".tox",
        "dist",
        "build",
        ".eggs",
    ];
    const ADMIN: &[&str] = &[
        "evidence/",
        "status.yaml",
        ".status.yaml.",
        "journal/",
        "diary/",
        "runs/",
    ];
    let name = relative.rsplit('/').next().unwrap_or(relative);
    IGNORED.contains(&name)
        || (kind.is_dir() && name.starts_with(".venv"))
        || [".machineroom/", ".autoworkspace/"].iter().any(|state| {
            relative.strip_prefix(state).is_some_and(|tail| {
                ADMIN
                    .iter()
                    .any(|p| tail == p.trim_end_matches('/') || tail.starts_with(p))
            })
        })
}

pub(crate) fn input_digest(root: &Path) -> Result<String> {
    let pinned = directory(root)?;
    let mut entries = BTreeMap::new();
    walk(
        &pinned,
        Path::new(""),
        &input_excluded,
        &mut |path, link, meta| {
            let relative = path.to_str().ok_or("workspace filename must be UTF-8")?;
            let value = if meta.is_symlink() {
                let target = fs::read_link(link)?;
                let lexical = root
                    .join(path.parent().unwrap_or(Path::new("")))
                    .join(&target);
                let resolved = if target.is_absolute() {
                    target.clone()
                } else {
                    lexical.canonicalize().unwrap_or(lexical)
                };
                let kind = if resolved.starts_with(root) {
                    "symlink"
                } else {
                    "symlink-escape"
                };
                format!("{kind}:{:x}", Sha256::digest(target.as_os_str().as_bytes()))
            } else if meta.is_file() {
                let file = artifact(&pinned, relative)?
                    .ok_or("workspace file disappeared during verification")?;
                format!("file:{}", hash(file)?)
            } else {
                format!("special:{}", meta.mode())
            };
            entries.insert(relative.to_owned(), value);
            Ok(())
        },
    )?;
    evidence::canonical_digest(&serde_json::to_string(&entries)?)
}

pub(super) fn staging_digest(root: &Path) -> Result<String> {
    let pinned = directory(root)?;
    let mut paths = Vec::new();
    walk(
        &pinned,
        Path::new(""),
        &|path, _| path.rsplit('/').next() == Some(".git"),
        &mut |path, _, meta| {
            if meta.is_file() || meta.is_symlink() {
                paths.push(path.to_owned());
            }
            Ok(())
        },
    )?;
    paths.sort_unstable();
    let mut digest = Sha256::new();
    for relative in paths {
        let path = root.join(&relative);
        let target = if path.is_symlink() {
            let resolved = match path.canonicalize() {
                Ok(resolved) => resolved,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            if !resolved.starts_with(root) {
                return Err(
                    format!("staging link leaves its worktree: {}", relative.display()).into(),
                );
            }
            if resolved.is_dir() {
                continue;
            }
            resolved.strip_prefix(root)?.to_owned()
        } else {
            relative.clone()
        };
        if target
            .components()
            .any(|part| matches!(part, Component::Normal(name) if name == ".git"))
        {
            return Err("staging link targets Git metadata".into());
        }
        let name = target.to_str().ok_or("staging filename must be UTF-8")?;
        let mut file = artifact(&pinned, name)?.ok_or("staging file disappeared")?;
        digest.update(relative.as_os_str().as_bytes());
        digest.update(b"\0");
        io::copy(&mut file, &mut digest)?;
        digest.update(b"\0");
    }
    Ok(format!("{:x}", digest.finalize()))
}
