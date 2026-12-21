//! Deterministic `machineroom.lock` generation and verification.
//!
//! The lock is the release inventory: schema 1, sorted paths, `[mode, sha256]`
//! entries, two-space JSON and a trailing newline. `mr release lock` writes or
//! checks that inventory; `--append` inserts it into an uncompressed release tar
//! before checksumming.

use crate::Result;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
mod tests;

const LOCK: &str = "machineroom.lock";
const MAX_ENTRIES: usize = 10_000;
const MAX_BYTES: u64 = 100 * 1024 * 1024;

pub struct Options {
    pub root: PathBuf,
    pub check: bool,
    pub json: bool,
    pub append: bool,
    pub archive: Option<PathBuf>,
    pub version: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            check: false,
            json: false,
            append: false,
            archive: None,
            version: None,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Options> {
    let mut options = Options::default();
    let mut index = 0;
    if args.first().map(String::as_str) != Some("lock") {
        return Err("usage: mr release lock [--root DIR] [--check] [--json] | mr release lock --append --archive TAR --version VERSION".into());
    }
    index += 1;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => options.check = true,
            "--json" => options.json = true,
            "--append" => options.append = true,
            "--root" => {
                index += 1;
                options.root = PathBuf::from(args.get(index).ok_or("missing --root directory")?);
            }
            "--archive" => {
                index += 1;
                options.archive = Some(PathBuf::from(
                    args.get(index).ok_or("missing --archive path")?,
                ));
            }
            "--version" => {
                index += 1;
                options.version = Some(args.get(index).ok_or("missing --version")?.clone());
            }
            other => return Err(format!("unknown release lock flag '{other}'").into()),
        }
        index += 1;
    }
    if options.append {
        if options.check {
            return Err("--append and --check are mutually exclusive".into());
        }
        if options.archive.is_none() || options.version.is_none() {
            return Err("--append requires --archive and --version".into());
        }
    } else if options.archive.is_some() || options.version.is_some() {
        return Err("--archive and --version require --append".into());
    }
    Ok(options)
}

pub fn run(options: Options) -> Result<u8> {
    if options.append {
        let archive = options.archive.as_ref().ok_or("missing --archive path")?;
        let version = options.version.as_deref().ok_or("missing --version")?;
        append_release_lock(archive, version)?;
        if options.json {
            println!(
                "{}",
                json!({"outcome": "pass", "archive": archive, "version": version})
            );
        } else {
            println!("release lock appended to {}", archive.display());
        }
        return Ok(0);
    }
    let root = options
        .root
        .canonicalize()
        .unwrap_or_else(|_| options.root.clone());
    if options.check {
        verify_release_lock(&root)?;
        if options.json {
            println!(
                "{}",
                json!({"outcome": "pass", "root": root, "check": true})
            );
        } else {
            println!("release lock OK ({})", root.display());
        }
        return Ok(0);
    }
    let path = write_release_lock(&root)?;
    if options.json {
        println!("{}", json!({"outcome": "pass", "lock": path}));
    } else {
        println!("release lock written ({})", path.display());
    }
    Ok(0)
}

pub fn lock_bytes(root: &Path) -> Result<Vec<u8>> {
    let mut files = BTreeMap::new();
    collect(root, Path::new(""), &mut files)?;
    files.remove(LOCK);
    let mut entries = Map::new();
    for (name, (mode, digest)) in files {
        entries.insert(name, json!([mode, digest]));
    }
    let mut document = Map::new();
    document.insert("files".into(), Value::Object(entries));
    document.insert("schema_version".into(), json!(1));
    let mut bytes = serde_json::to_vec_pretty(&Value::Object(document))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn write_release_lock(root: &Path) -> Result<PathBuf> {
    let target = root.join(LOCK);
    if target
        .symlink_metadata()
        .is_ok_and(|info| info.file_type().is_symlink())
    {
        return Err(format!("{LOCK} must not be a symlink: {}", target.display()).into());
    }
    fs::write(&target, lock_bytes(root)?)?;
    Ok(target)
}

pub fn verify_release_lock(root: &Path) -> Result<()> {
    let target = root.join(LOCK);
    let info = target
        .symlink_metadata()
        .map_err(|_| format!("{LOCK} does not match release payload: {}", root.display()))?;
    if info.file_type().is_symlink() || !info.is_file() || fs::read(&target)? != lock_bytes(root)? {
        return Err(format!("{LOCK} does not match release payload: {}", root.display()).into());
    }
    Ok(())
}

pub fn append_release_lock(archive: &Path, version: &str) -> Result<()> {
    let work = tempfile::tempdir()?;
    let extracted = work.path().join("extracted");
    fs::create_dir(&extracted)?;
    extract_tar(File::open(archive)?, &extracted)?;
    let package = extracted.join(format!("machineroom-{version}"));
    let package_json = fs::read_to_string(package.join("package.json"))?;
    let declared = serde_json::from_str::<Value>(&package_json)?["version"]
        .as_str()
        .ok_or("package.json version missing")?
        .to_owned();
    if declared != version {
        return Err("archive version differs from requested release".into());
    }
    if package.join(LOCK).exists() {
        return Err(format!("archive already includes {LOCK}").into());
    }
    let payload = lock_bytes(&package)?;
    append_member(
        archive,
        &format!("machineroom-{version}/{LOCK}"),
        &payload,
        0o644,
    )
}

fn collect(
    root: &Path,
    relative: &Path,
    inventory: &mut BTreeMap<String, (u32, String)>,
) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = relative.join(entry.file_name());
        let info = entry.path().symlink_metadata()?;
        let key = name
            .to_str()
            .ok_or("payload path must use UTF-8")?
            .replace('\\', "/");
        if info.file_type().is_symlink() {
            return Err(format!("unexpected release symlink: {key}").into());
        }
        if info.is_dir() {
            collect(root, &name, inventory)?;
        } else if info.is_file() {
            inventory.insert(key, (info.mode(), hash_file(&entry.path())?));
        } else {
            return Err(format!("unexpected payload entry: {key}").into());
        }
    }
    Ok(())
}

fn hash_file(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn extract_tar(archive: File, root: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(archive);
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = 0u64;
    for raw in archive.entries()? {
        let mut entry = raw?;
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
        let target = root.join(&path);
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
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(entry.header().mode()? & 0o777))?;
        }
    }
    Ok(())
}

fn append_member(archive: &Path, name: &str, payload: &[u8], mode: u32) -> Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(archive)?;
    let length = file.metadata()?.len();
    if length < 1024 || length % 512 != 0 {
        return Err("release archive is too small to append a lock".into());
    }
    // GNU tar pads the end of the archive to a 10 KiB record. Readers stop at the
    // first pair of zero blocks, so every trailing zero block must be stripped
    // before the lock member is written.
    let mut offset = length;
    let mut block = [0u8; 512];
    let mut saw_end = false;
    while offset >= 512 {
        offset -= 512;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut block)?;
        if block.iter().any(|byte| *byte != 0) {
            offset += 512;
            break;
        }
        saw_end = true;
        if offset == 0 {
            break;
        }
    }
    if !saw_end {
        return Err("release archive is missing its end marker".into());
    }
    file.set_len(offset)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut builder = tar::Builder::new(file);
    let mut header = tar::Header::new_gnu();
    header.set_path(name)?;
    header.set_size(payload.len() as u64);
    header.set_mode(mode);
    header.set_cksum();
    builder.append(&header, payload)?;
    builder.finish()?;
    Ok(())
}
