//! Verified release acquisition and atomic runtime installation.
use crate::{
    Result, activation, plan_run, read_bounded, read_json, runtime_digest, validate_release,
};
use flate2::read::GzDecoder;
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const MAX_BYTES: u64 = 100 * 1024 * 1024;
const MAX_ENTRIES: usize = 10_000;
const BINARIES: &[&str] = &["bin/mr", "bin/mr-mcp"];

#[derive(Default)]
pub struct Options {
    pub version: Option<String>,
    pub source: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub harness: Option<String>,
    pub repo: Option<PathBuf>,
    pub user: bool,
    pub verify: bool,
    pub latest: bool,
    pub dry_run: bool,
    pub allow_downgrade: bool,
}

fn gh(args: &[&str]) -> Result<String> {
    let output = Command::new("gh").args(args).output()?;
    if !output.status.success() {
        return Err(format!("gh {} {} failed ({})", args[0], args[1], output.status).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn repository() -> String {
    std::env::var("MR_BOOTSTRAP_REPOSITORY")
        .or_else(|_| std::env::var("AW_BOOTSTRAP_REPOSITORY"))
        .unwrap_or_else(|_| "Soluciones-Alexendros/machineroom".into())
}

fn latest(repo: &str) -> Result<Version> {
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
        ".[] | select(.isPrerelease|not) | select(.isDraft|not) | .tagName",
    ])?;
    tags.lines()
        .filter_map(|line| Version::parse(line.trim().strip_prefix('v')?).ok())
        .find(|version| version.pre.is_empty() && version.build.is_empty())
        .ok_or_else(|| "no stable SemVer release found".into())
}

fn extract(archive: File, root: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    let mut seen = BTreeSet::new();
    let mut bytes = 0u64;
    for raw in archive.entries()? {
        let mut entry = raw?;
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

fn fetch(version: &Version, repo: &str, work: &Path) -> Result<PathBuf> {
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
    let known = String::from_utf8(read_bounded(
        File::open(work.join("SHA256SUMS"))?,
        1024 * 1024,
    )?)?;
    let mut matching = known.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let name = fields.next()?;
        (name.trim_start_matches('*') == archive_name && fields.next().is_none()).then_some(digest)
    });
    let expected = matching
        .next()
        .ok_or("release archive missing from SHA256SUMS")?;
    if matching.next().is_some() {
        return Err("duplicate release archive in SHA256SUMS".into());
    }
    let mut digest = Sha256::new();
    io::copy(&mut File::open(&archive)?.take(MAX_BYTES + 1), &mut digest)?;
    if fs::metadata(&archive)?.len() > MAX_BYTES || format!("{:x}", digest.finalize()) != expected {
        return Err("release archive checksum mismatch or compressed size limit exceeded".into());
    }
    gh(&[
        "attestation",
        "verify",
        archive.to_str().ok_or("archive path must be UTF-8")?,
        "-R",
        repo,
    ])?;
    let unpack = work.join("extract");
    fs::create_dir(&unpack)?;
    extract(File::open(&archive)?, &unpack)?;
    Ok(unpack.join(tree))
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

fn open_store(destination: &Path) -> Result<(PathBuf, File)> {
    let store = activation::store_path(destination)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&store)?;
    activation::directory(&store)?.ok_or("missing activation store")?;
    let lock = activation::lock(&store)?;
    Ok((store, lock))
}

fn absolute_hooks(stage: &Path, current: &Path) -> Result<()> {
    let path = stage.join(".cursor/hooks.json");
    let mut data = read_json(&path)?;
    let hooks = data["hooks"]
        .as_object_mut()
        .ok_or("missing hooks object")?;
    let root = current.join(".cursor");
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
            if let Some(script) = command.strip_prefix("python3 .cursor/") {
                entry["command"] = json!(format!("python3 {quoted}/{script}"));
            } else if let Some(script) = command.strip_prefix("python3 hooks/") {
                entry["command"] = json!(format!("python3 {quoted}/hooks/{script}"));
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
        validate_release(stage.path())?;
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
    validate_release(&bundle)?;
    Ok(Some(fingerprint))
}

fn materialize(source: &Path, current: &Path, stage: &Path, version: &Version) -> Result<Value> {
    let binaries = payload(source)?;
    for relative in activation::PATHS {
        copy_tree(&source.join(relative), &stage.join(relative))?;
    }
    for relative in activation::FILES.iter().chain(binaries) {
        copy_file(&source.join(relative), &stage.join(relative))?;
    }
    absolute_hooks(stage, current)?;
    let origin = format!("release:{version}");
    let mut manifest = json!({
        "schema_version": 1, "version": version.to_string(), "digest": runtime_digest(stage)?,
        "origin": origin, "source": origin
    });
    if let Some(bundle) = cache_operator_bundle(source, current)? {
        manifest["operator_bundle"] = json!(bundle);
    }
    let mut file = File::create(stage.join(".runtime-manifest.json"))?;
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
) -> Result<Value> {
    let (store, _guard) = open_store(current)?;
    let state = activation::read_state(current, &store)?;
    let active = read_json(&current.join(".runtime-manifest.json")).ok();
    if guard_downgrade {
        reject_downgrade(active.as_ref(), version)?;
    }
    let stage = new_slot(&store)?;
    let manifest = match materialize(source, current, &stage, version) {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
    };
    if active.as_ref() == Some(&manifest) && activation::verify(current).is_ok() {
        fs::remove_dir_all(&stage)?;
    } else {
        activation::activate(current, &store, &stage, &state)?;
    }
    let mut report = manifest;
    report["status"] = json!("ok");
    report["destination"] = json!(current);
    Ok(report)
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

fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(left, right)| left == right)
        .count();
    let mut path = PathBuf::new();
    for _ in common..from.len() {
        path.push("..");
    }
    for component in &to[common..] {
        path.push(component.as_os_str());
    }
    path
}

fn link_path(source: &Path, destination: &Path, user: bool) -> Result<()> {
    let expected = source.canonicalize()?;
    if destination.canonicalize().ok().as_ref() == Some(&expected) {
        return Ok(());
    }
    match fs::symlink_metadata(destination) {
        Ok(info) if info.file_type().is_symlink() => fs::remove_file(destination)?,
        Ok(_) => {
            return Err(format!(
                "refusing to replace non-symlink harness path: {}",
                destination.display()
            )
            .into());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let parent = destination.parent().ok_or("missing harness link parent")?;
    fs::create_dir_all(parent)?;
    let target = if user {
        relative_path(parent, &expected)
    } else {
        expected.clone()
    };
    symlink(&target, destination)?;
    if destination.canonicalize()? != expected {
        return Err(format!("harness link does not resolve: {}", destination.display()).into());
    }
    Ok(())
}

fn harness_root(
    harness: &str,
    target: &Path,
    user: bool,
    home: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let (root, skills) = match (harness, user) {
        ("grok-build", false) => (target.join(".cursor"), PathBuf::from("skills")),
        ("grok-build", true) => (home.join(".cursor"), PathBuf::from("skills")),
        ("codex", false) => (target.join(".agents"), PathBuf::from("skills")),
        ("codex", true) => (home.join(".agents"), PathBuf::from("skills")),
        ("opencode", false) => (target.join(".opencode"), PathBuf::from("skills")),
        ("opencode", true) => {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|value| value.is_absolute())
                .unwrap_or_else(|| home.join(".config"));
            (base.join("opencode"), PathBuf::from("skills"))
        }
        _ => return Err(format!("unsupported harness: {harness}").into()),
    };
    let skills = root.join(skills);
    Ok((root, skills))
}

fn link_matching(
    directory: &Path,
    suffix: Option<&str>,
    destination: &Path,
    user: bool,
    actions: &mut Vec<String>,
) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if suffix.is_some_and(|suffix| {
            !entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(suffix))
        }) {
            continue;
        }
        link_path(&entry.path(), &destination.join(entry.file_name()), user)?;
        actions.push(format!(
            "linked {}",
            destination.join(entry.file_name()).display()
        ));
    }
    Ok(())
}

fn write_full_manifest(
    root: &Path,
    runtime: &Path,
    skills: &BTreeSet<String>,
    user: bool,
) -> Result<()> {
    let mut resources: Vec<String> = skills.iter().map(|name| format!("skills/{name}")).collect();
    resources.push("hooks.json".into());
    for (relative, suffix) in [
        (".cursor/agents", ".md"),
        (".cursor/hooks", ".py"),
        (".cursor/rules", ""),
    ] {
        if user && relative == ".cursor/rules" {
            continue;
        }
        let directory = runtime.join(relative);
        if !directory.is_dir() {
            continue;
        }
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            if !suffix.is_empty() && !name.to_string_lossy().ends_with(suffix) {
                continue;
            }
            let prefix = relative.trim_start_matches(".cursor/");
            resources.push(format!("{prefix}/{}", name.to_string_lossy()));
        }
    }
    resources.sort();
    resources.dedup();
    let manifest = json!({
        "schema_version": 1,
        "scope": if user { "user" } else { "project" },
        "source_root": runtime,
        "resources": resources.iter().map(|path| json!({"path": path, "kind": "symlink"})).collect::<Vec<_>>()
    });
    let path = root.join(".machineroom-full-manifest.json");
    let mut file = File::create(&path)?;
    writeln!(file, "{}", serde_json::to_string_pretty(&manifest)?)?;
    file.sync_all()?;
    Ok(())
}

/// Link one harness (or all) from the installed runtime and verify every link.
pub fn link_harnesses(
    runtime: &Path,
    harness: &str,
    target: &Path,
    user: bool,
    home: &Path,
) -> Result<Value> {
    let runtime = runtime.canonicalize()?;
    let skills = crate::doctor::skills(&runtime.join("skills"));
    if skills.is_empty() {
        return Err("runtime skill catalog is empty".into());
    }
    let selected: Vec<&str> = if harness == "all" {
        vec!["grok-build", "opencode", "codex"]
    } else {
        vec![harness]
    };
    let mut actions = Vec::new();
    for name in &selected {
        let (root, skills_dir) = harness_root(name, target, user, home)?;
        fs::create_dir_all(&skills_dir)?;
        for skill in &skills {
            link_path(
                &runtime.join("skills").join(skill),
                &skills_dir.join(skill),
                user,
            )?;
        }
        actions.push(format!("{name}: {} skills linked", skills.len()));
        if *name == "grok-build" {
            link_matching(
                &runtime.join(".cursor/agents"),
                Some(".md"),
                &root.join("agents"),
                user,
                &mut actions,
            )?;
            link_matching(
                &runtime.join(".cursor/hooks"),
                Some(".py"),
                &root.join("hooks"),
                user,
                &mut actions,
            )?;
            link_path(
                &runtime.join(".cursor/hooks.json"),
                &root.join("hooks.json"),
                user,
            )?;
            if !user {
                link_matching(
                    &runtime.join(".cursor/rules"),
                    None,
                    &root.join("rules"),
                    user,
                    &mut actions,
                )?;
            }
            write_full_manifest(&root, &runtime, &skills, user)?;
        }
    }
    Ok(json!({
        "outcome": "pass",
        "harness": harness,
        "scope": if user { "user" } else { "project" },
        "target": target,
        "actions": actions
    }))
}

fn attach_harness(mut report: Value, options: &Options) -> Result<Value> {
    let Some(harness) = options.harness.as_deref() else {
        return Ok(report);
    };
    let runtime = PathBuf::from(
        report["destination"]
            .as_str()
            .ok_or("installed runtime has no destination")?,
    );
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
    let home = home.canonicalize().unwrap_or(home);
    let target = options
        .repo
        .clone()
        .map(|path| path.canonicalize().unwrap_or(path))
        .unwrap_or(std::env::current_dir()?);
    let links = link_harnesses(&runtime, harness, &target, options.user, &home)?;
    report["harness_links"] = links;
    report["status"] = json!("installed");
    if options.verify {
        if options.user {
            report["verification"] =
                json!({"outcome": "pass", "scope": "user", "check": "link-resolution"});
        } else {
            let verification = crate::doctor::report(&crate::doctor::Options {
                harness: harness.to_owned(),
                target: target.clone(),
                source: Some(runtime.clone()),
                home: Some(home.clone()),
                full: true,
                // A single installer owns both link sets, so the Codex/OpenCode
                // compatibility directories are not a foreign catalog collision.
                skip_collision: harness == "all",
                ..Default::default()
            })?;
            let passed = verification.0["outcome"] == "pass";
            if !passed {
                return Err(
                    format!("harness verification failed: {}", verification.0["reasons"]).into(),
                );
            }
            report["verification"] = verification.0;
        }
    }
    Ok(report)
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
        (None, None) => latest(&repo)?,
    };
    let work = local.is_none().then(tempfile::tempdir).transpose()?;
    let source = match &work {
        Some(work) => fetch(&version, &repo, work.path())?,
        None => local.ok_or("missing release source")?,
    };
    if read_json(&source.join("package.json"))?["version"] != version.to_string() {
        return Err("release version does not match package.json".into());
    }
    if path_present(&source.join(".git"))? {
        return Err("development checkout refused as a release source".into());
    }
    // A missing inventory is supported only for historical releases authenticated by gh.
    if work.is_none() || path_present(&source.join("machineroom.lock"))? {
        validate_release(&source)?;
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
    let guard_downgrade = options.version.is_none() && work.is_some() && !options.allow_downgrade;
    if options.dry_run {
        if guard_downgrade {
            let active = alias
                .as_deref()
                .filter(|path| path.is_dir())
                .unwrap_or(&current);
            let manifest = read_json(&active.join(".runtime-manifest.json")).ok();
            reject_downgrade(manifest.as_ref(), &version)?;
        }
        return Ok(json!({
            "status": "simulated", "version": version.to_string(),
            "origin": format!("release:{version}"), "destination": current
        }));
    }
    let report = if let Some(alias) = &alias {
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
        let report = install_at(&source, &current, &version, guard_downgrade)?;
        if !alias.is_symlink() {
            publish_alias(alias, &current, &store)?;
        }
        report
    } else {
        install_at(&source, &current, &version, guard_downgrade)?
    };
    attach_harness(report, options)
}

fn directory_is_unsafe(current: &Path, source: &Path) -> bool {
    current.starts_with(source)
        || source.starts_with(current)
        || ["/", "/etc", "/usr", "/var", "/root"]
            .iter()
            .any(|path| current == Path::new(path))
}

fn text_file(path: &Path) -> Result<String> {
    if !path.is_file() {
        return Err(format!("missing file: {}", path.display()).into());
    }
    Ok(String::from_utf8(read_bounded(
        File::open(path)?,
        crate::LOCK_LIMIT,
    )?)?)
}

fn package_version(root: &Path) -> Result<String> {
    let version = read_json(&root.join("package.json"))?["version"]
        .as_str()
        .ok_or("package.json has no version")?
        .to_owned();
    Version::parse(&version)?;
    Ok(version)
}

fn readme_versions(root: &Path) -> Result<Vec<String>> {
    let text = text_file(&root.join("README.md"))?;
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some((_, tail)) = rest.split_once("Versión **") {
        let Some((version, tail)) = tail.split_once("**") else {
            break;
        };
        if Version::parse(version).is_ok() {
            found.push(version.to_owned());
        }
        rest = tail;
    }
    Ok(found)
}

fn table_version(path: &Path, table: &str) -> Result<String> {
    let text = text_file(path)?;
    let mut current = false;
    let mut version = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            current = line == table;
            continue;
        }
        if !current {
            continue;
        }
        if let Some(value) = line.strip_prefix("version")
            && let Some((_, value)) = value.split_once('=')
        {
            version = Some(value.trim().trim_matches('"').to_owned());
            break;
        }
    }
    version.ok_or_else(|| format!("{} has no {} version", path.display(), table).into())
}

fn lock_package_version(root: &Path) -> Result<String> {
    let path = root.join("runtime/Cargo.lock");
    let text = text_file(&path)?;
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            in_package = false;
            continue;
        }
        if line == "name = \"machineroom-runtime\"" {
            in_package = true;
            continue;
        }
        if in_package
            && let Some(value) = line.strip_prefix("version")
            && let Some((_, value)) = value.split_once('=')
        {
            return Ok(value.trim().trim_matches('"').to_owned());
        }
    }
    Err(format!("{} has no machineroom-runtime package", path.display()).into())
}

fn changelog_has(root: &Path, version: &str) -> Result<bool> {
    let text = text_file(&root.join("CHANGELOG.md"))?;
    Ok(text.lines().any(|line| {
        line.strip_prefix("## [")
            .and_then(|line| line.split_once(']'))
            .is_some_and(|(name, _)| name == version || name == "Unreleased")
    }))
}

fn parity_check(id: &str, observed: &str, expected: &str) -> Value {
    json!({
        "id": id,
        "outcome": if observed == expected { "pass" } else { "fail" },
        "detail": format!("{id}={observed} expected={expected}"),
        "required": true
    })
}

/// Verify the single semantic version shared by the release contract files.
pub fn versions(root: &Path) -> Result<Value> {
    let root = root.canonicalize()?;
    let package = package_version(&root)?;
    let mut checks = vec![parity_check("package-version", &package, &package)];
    let readme = readme_versions(&root)?;
    if readme.is_empty() {
        checks.push(json!({
            "id": "readme-version", "outcome": "fail",
            "detail": "README.md has no 'Versión **X.Y.Z**' line", "required": true
        }));
    } else {
        for value in readme {
            checks.push(parity_check("readme-version", &value, &package));
        }
    }
    let cargo = table_version(&root.join("runtime/Cargo.toml"), "[package]")?;
    checks.push(parity_check("cargo-version", &cargo, &package));
    let locked = lock_package_version(&root)?;
    checks.push(parity_check("cargo-lock-version", &locked, &package));
    let changelog = changelog_has(&root, &package)?;
    checks.push(json!({
        "id": "changelog-section", "outcome": if changelog { "pass" } else { "fail" },
        "detail": if changelog { format!("CHANGELOG.md covers {package}") }
                  else { format!("CHANGELOG.md has no [{package}] or [Unreleased] section") },
        "required": true
    }));
    let pass = checks.iter().all(|check| check["outcome"] == "pass");
    Ok(json!({
        "outcome": if pass { "pass" } else { "fail" },
        "version": package,
        "checks": checks
    }))
}

/// Verify a payload tree against its inventory and required release members.
pub fn verify(root: &Path) -> Result<Value> {
    let root = root.canonicalize()?;
    let lock = validate_release(&root)?;
    let binaries = payload(&root)?;
    Ok(json!({
        "outcome": "pass",
        "files": lock["files"],
        "binaries": binaries.len()
    }))
}

/// Generate the deterministic `machineroom.lock` inventory for a payload tree.
pub fn write_lock(root: &Path, output: Option<&Path>, overwrite: bool) -> Result<Value> {
    let root = root.canonicalize()?;
    if !root.is_dir() {
        return Err("release payload root must be a directory".into());
    }
    let inventory = crate::payload_inventory(&root)?;
    let mut files = BTreeMap::new();
    for (name, mode) in &inventory {
        if name == Path::new(crate::LOCK_NAME) {
            continue;
        }
        let path = name.to_str().ok_or("payload path must use UTF-8")?;
        let mut digest = Sha256::new();
        io::copy(&mut File::open(root.join(name))?, &mut digest)?;
        files.insert(
            path.to_owned(),
            json!([mode, format!("{:x}", digest.finalize())]),
        );
    }
    let document = json!({"files": files, "schema_version": 1});
    let text = format!("{}\n", serde_json::to_string_pretty(&document)?);
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(crate::LOCK_NAME));
    if target.exists() && !overwrite {
        return Err(format!("{} already exists", target.display()).into());
    }
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or("missing lock parent")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file()
        .set_permissions(Permissions::from_mode(0o644))?;
    file.as_file().sync_all()?;
    file.persist(&target)?;
    File::open(parent)?.sync_all()?;
    if target == root.join(crate::LOCK_NAME) {
        validate_release(&root)?;
    }
    Ok(json!({
        "outcome": "pass", "path": target, "files": inventory.len()
            - usize::from(inventory.contains_key(Path::new(crate::LOCK_NAME)))
    }))
}
