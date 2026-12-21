//! Native harness installation: materialize versioned skill packages (M10)
//! instead of linking the checkout, and record every owned path in a manifest.
//!
//! The install is transactional: owned paths are staged and swapped through a
//! write-ahead journal, so a failure restores the previous tree. Uninstall only
//! removes recorded paths whose digest still matches.
use super::layout::{self, HarnessSpec};
use crate::{Result, packages, read_json};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MANIFEST: &str = ".machineroom-install.json";
pub const SKILL_MANIFEST: &str = ".machineroom-skill.json";
pub const LEGACY_MANIFEST: &str = ".machineroom-install-manifest.json";
pub const LEGACY_FULL_MANIFEST: &str = ".machineroom-full-manifest.json";
const JOURNAL: &str = ".machineroom-install-journal.json";
const BACKUPS: &str = ".machineroom-install-backups";
pub const SCHEMA_VERSION: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Components {
    Skills,
    Full,
    /// Harness configuration only (agents), no skill packages: the client
    /// discovers the single catalog that `claude-code` materializes.
    Config,
}

impl Components {
    pub fn parse(value: Option<&str>) -> Result<Self> {
        match value {
            None | Some("skills") => Ok(Self::Skills),
            Some("full") => Ok(Self::Full),
            Some("config") => Ok(Self::Config),
            Some(other) => {
                Err(format!("--components must be skills|full|config, got '{other}'").into())
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Skills => "skills",
            Self::Full => "full",
            Self::Config => "config",
        }
    }
}

pub struct Request {
    pub harness: String,
    pub source: PathBuf,
    pub repo: PathBuf,
    pub user: bool,
    pub home: Option<PathBuf>,
    pub components: Components,
    pub dry_run: bool,
}

struct Journal {
    path: PathBuf,
    backups: PathBuf,
    entries: Vec<Entry>,
}

struct Entry {
    destination: PathBuf,
    backup: Option<PathBuf>,
}

impl Journal {
    fn open(target: &Path) -> Result<Self> {
        let path = target.join(JOURNAL);
        let backups = target.join(BACKUPS);
        fs::create_dir_all(&backups)?;
        Ok(Self {
            path,
            backups,
            entries: Vec::new(),
        })
    }

    /// Recover before a real run. A dry run writes nothing, and simulating on top of a
    /// half-swapped tree would report the wrong plan, so it says what is pending.
    fn settle(target: &Path, dry_run: bool) -> Result<()> {
        if dry_run && target.join(JOURNAL).is_file() {
            return Err(format!(
                "interrupted install pending recovery in {}; run without --dry-run to recover it",
                target.display()
            )
            .into());
        }
        Self::recover(target)
    }

    /// Restore a journal left behind by an interrupted install.
    fn recover(target: &Path) -> Result<()> {
        let path = target.join(JOURNAL);
        if !path.is_file() {
            return Ok(());
        }
        let Ok(data) = read_json(&path) else {
            let _ = fs::remove_file(&path);
            return Ok(());
        };
        let backups = target.join(BACKUPS);
        let mut entries: Vec<&Value> = data["entries"].as_array().into_iter().flatten().collect();
        entries.reverse();
        for entry in entries {
            let Some(relative) = entry["dest"].as_str() else {
                continue;
            };
            if !safe_relative(relative) {
                continue;
            }
            let destination = target.join(relative);
            if let Some(backup) = entry["backup"]
                .as_str()
                .filter(|value| safe_relative(value))
            {
                let backup = backups.join(backup);
                if backup.exists() {
                    if destination.is_dir() && !destination.is_symlink() {
                        let _ = fs::remove_dir_all(&destination);
                    } else {
                        let _ = fs::remove_file(&destination);
                    }
                    let _ = fs::rename(&backup, &destination);
                }
            } else if destination.is_dir() && !destination.is_symlink() {
                let _ = fs::remove_dir_all(&destination);
            } else {
                let _ = fs::remove_file(&destination);
            }
        }
        let _ = fs::remove_dir_all(&backups);
        let _ = fs::remove_file(&path);
        Ok(())
    }

    fn record(&mut self, target: &Path, destination: &Path) -> Result<()> {
        let backup = if fs::symlink_metadata(destination).is_ok() {
            let name = format!(
                "{}-{}",
                self.entries.len(),
                destination
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("entry")
            );
            Some(self.backups.join(name))
        } else {
            None
        };
        self.entries.push(Entry {
            destination: destination.to_owned(),
            backup: backup.clone(),
        });
        // Write-ahead: the entry reaches the disk before the destination moves, so a
        // crash in between leaves a recorded backup that does not exist yet and
        // recovery keeps the destination as it is.
        self.persist(target)?;
        if let Some(backup) = backup {
            fs::rename(destination, backup)?;
        }
        Ok(())
    }

    fn persist(&self, target: &Path) -> Result<()> {
        let entries: Vec<Value> = self
            .entries
            .iter()
            .map(|entry| {
                json!({
                    "dest": entry.destination.strip_prefix(target).unwrap_or(&entry.destination)
                        .to_string_lossy(),
                    "backup": entry.backup.as_ref().map(|backup| {
                        backup.strip_prefix(&self.backups).unwrap_or(backup)
                            .to_string_lossy().into_owned()
                    }),
                })
            })
            .collect();
        write_json_atomic(
            &self.path,
            &json!({"schema_version": 1, "entries": entries}),
        )
    }

    fn commit(self) {
        let _ = fs::remove_dir_all(&self.backups);
        let _ = fs::remove_file(&self.path);
    }

    fn rollback(self) {
        recover_entries(&self.entries);
        let _ = fs::remove_dir_all(&self.backups);
        let _ = fs::remove_file(&self.path);
    }
}

fn recover_entries(entries: &[Entry]) {
    for entry in entries.iter().rev() {
        let destination = &entry.destination;
        // A recorded backup that was never made means the original is still in place.
        if entry.backup.as_ref().is_some_and(|backup| !backup.exists()) {
            continue;
        }
        if destination.is_dir() && !destination.is_symlink() {
            let _ = fs::remove_dir_all(destination);
        } else {
            let _ = fs::remove_file(destination);
        }
        if let Some(backup) = &entry.backup {
            let _ = fs::rename(backup, destination);
        }
    }
}

fn safe_relative(path: &str) -> bool {
    let path = Path::new(path);
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0)
}

fn write_json_atomic(path: &Path, value: &Value) -> Result<()> {
    let parent = path.parent().ok_or("missing manifest parent")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("manifest"),
        std::process::id(),
        timestamp()
    ));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        writeln!(file, "{}", serde_json::to_string_pretty(value)?)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn write_file(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let parent = path.parent().ok_or("missing file parent")?;
    fs::create_dir_all(parent)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))?;
    Ok(())
}

fn skill_manifest_value(package: &packages::Package) -> Value {
    let files: Vec<Value> = package
        .files
        .iter()
        .map(|file| json!({"path": file.path, "sha256": file.sha256, "mode": file.mode}))
        .collect();
    json!({
        "schema_version": 1,
        "name": package.name,
        "version": package.version,
        "digest": packages::digest(package),
        "files": files,
    })
}

fn installed_digest(destination: &Path) -> Option<String> {
    if !destination.is_dir() || destination.is_symlink() {
        return None;
    }
    read_json(&destination.join(SKILL_MANIFEST))
        .ok()
        .and_then(|manifest| manifest["digest"].as_str().map(str::to_owned))
}

fn skill_matches(destination: &Path, package: &packages::Package) -> bool {
    installed_digest(destination).as_deref() == Some(packages::digest(package).as_str())
}

fn owned_skill(destination: &Path, source_skill: &Path) -> bool {
    if destination.is_symlink() {
        return fs::canonicalize(destination)
            .ok()
            .zip(fs::canonicalize(source_skill).ok())
            .is_some_and(|(left, right)| left == right);
    }
    installed_digest(destination).is_some()
}

fn owned_file(destination: &Path, previous: Option<&Value>, relative: &str) -> bool {
    if !destination.exists() && !destination.is_symlink() {
        return true;
    }
    let Some(previous) = previous else {
        return false;
    };
    previous["files"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|file| file["path"].as_str() == Some(relative))
        || previous["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|skill| skill["name"].as_str() == Some(relative))
}

fn shell_quote(value: &str) -> String {
    if value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&byte))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\"'\"'"))
    }
}

pub(crate) fn rewrite_mr_hook_command(runtime: &Path, command: &str) -> Result<Option<String>> {
    let Some(rest) = command.strip_prefix("mr hook ") else {
        return Ok(None);
    };
    let bin = shell_quote(
        runtime
            .join("bin/mr")
            .to_str()
            .ok_or("runtime hook path must be UTF-8")?,
    );
    Ok(Some(format!("{bin} hook {rest}")))
}

fn hooks_bytes(source: &Path) -> Result<Vec<u8>> {
    let mut data = read_json(&source.join(".cursor/hooks.json"))?;
    let hooks = data["hooks"]
        .as_object_mut()
        .ok_or("invalid .cursor/hooks.json")?;
    for entries in hooks.values_mut() {
        for entry in entries.as_array_mut().ok_or("invalid hook entries")? {
            let Some(command) = entry["command"].as_str() else {
                continue;
            };
            if let Some(rewritten) = rewrite_mr_hook_command(source, command)? {
                entry["command"] = json!(rewritten);
            }
        }
    }
    Ok(format!("{}\n", serde_json::to_string_pretty(&data)?).into_bytes())
}

struct FullFile {
    relative: String,
    bytes: Vec<u8>,
    mode: u32,
}

fn collect_dir(root: &Path, relative: &Path, out: &mut Vec<FullFile>) -> Result<()> {
    let directory = root.join(relative);
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let metadata = entry.path().symlink_metadata()?;
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "harness component rejects symlink: {}",
                entry.path().display()
            )
            .into());
        }
        let child = relative.join(entry.file_name());
        if metadata.is_dir() {
            collect_dir(root, &child, out)?;
            continue;
        }
        if !metadata.is_file() {
            return Err(format!("harness component is not a file: {}", child.display()).into());
        }
        out.push(FullFile {
            relative: child.to_string_lossy().into_owned(),
            bytes: fs::read(entry.path())?,
            mode: metadata.permissions().mode() & 0o777,
        });
    }
    Ok(())
}

fn full_files(source: &Path, user: bool) -> Result<(Vec<FullFile>, Vec<String>)> {
    let cursor = source.join(".cursor");
    for required in ["agents", "hooks", "hooks.json"] {
        if !cursor.join(required).is_dir() && !cursor.join(required).is_file() {
            return Err(format!("Grok Build payload missing .cursor/{required}").into());
        }
    }
    let mut files = Vec::new();
    collect_dir(&cursor, Path::new("agents"), &mut files)?;
    collect_dir(&cursor, Path::new("hooks"), &mut files)?;
    let mode = fs::metadata(cursor.join("hooks.json"))?
        .permissions()
        .mode()
        & 0o777;
    files.push(FullFile {
        relative: "hooks.json".into(),
        bytes: hooks_bytes(source)?,
        mode,
    });
    let mut omitted = Vec::new();
    if user {
        omitted.push("rules/machineroom.mdc".to_owned());
    } else {
        let rule = cursor.join("rules/machineroom.mdc");
        if !rule.is_file() {
            return Err("Grok Build payload missing .cursor/rules/machineroom.mdc".into());
        }
        collect_dir(&cursor, Path::new("rules"), &mut files)?;
    }
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok((files, omitted))
}

fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---\n")?;
    rest.split_once("\n---\n")
}

/// Derive OpenCode agent files from the generated Grok agents.
///
/// Both harnesses share the single `agents/` registry; `.cursor/agents` is
/// always present in the payload, so OpenCode does not need a second shipped
/// copy. Read-only profiles become subagents that deny edit and shell.
fn opencode_agents(source: &Path) -> Result<Vec<FullFile>> {
    let directory = source.join(".cursor/agents");
    let mut files = Vec::new();
    if !directory.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|value| value.to_str()) != Some("md") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        let (front, body) = split_frontmatter(&text)
            .ok_or_else(|| format!("{}: missing frontmatter", path.display()))?;
        let meta: Value = yaml_serde::from_str(front)?;
        let description = meta["description"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let readonly = meta["readonly"].as_bool().unwrap_or(false);
        let mut rendered = String::from("---\n");
        rendered.push_str(&format!(
            "description: {}\n",
            serde_json::to_string(&description)?
        ));
        rendered.push_str("mode: subagent\n");
        if readonly {
            rendered.push_str("permissions:\n");
            rendered.push_str("  - action: edit\n");
            rendered.push_str("    resource: \"*\"\n");
            rendered.push_str("    effect: deny\n");
            rendered.push_str("  - action: shell\n");
            rendered.push_str("    resource: \"*\"\n");
            rendered.push_str("    effect: deny\n");
        }
        rendered.push_str("---\n");
        rendered.push_str(body);
        files.push(FullFile {
            relative: format!("agents/{}", entry.file_name().to_string_lossy()),
            bytes: rendered.into_bytes(),
            mode: 0o644,
        });
    }
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok(files)
}

fn claude_files(source: &Path, user: bool) -> Result<(Vec<FullFile>, Vec<String>)> {
    let rendered = source.join("rendered/claude-code");
    if !rendered.join("agents").is_dir() || !rendered.join("rules/machineroom.md").is_file() {
        return Err(format!(
            "Claude payload missing rendered/claude-code agents or rules: {}",
            rendered.display()
        )
        .into());
    }
    let mut files = Vec::new();
    collect_dir(&rendered, Path::new("agents"), &mut files)?;
    let mut omitted = Vec::new();
    if user {
        omitted.push("rules/machineroom.md".into());
    } else {
        collect_dir(&rendered, Path::new("rules"), &mut files)?;
    }
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok((files, omitted))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn source_version(source: &Path) -> Option<String> {
    read_json(&source.join("package.json"))
        .ok()
        .and_then(|value| value["version"].as_str().map(str::to_owned))
}

fn opencode_collision(source: &Path, repo: &Path, home: Option<&Path>) -> Result<()> {
    let names: Vec<String> = packages::names(source);
    if names.is_empty() {
        return Ok(());
    }
    let home = home.map(Path::to_owned).or_else(|| layout::home().ok());
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.as_ref().map(|home| home.join(".config")));
    let mut sources = Vec::new();
    if let Some(config_home) = config_home {
        for name in ["opencode.json", "opencode.jsonc"] {
            sources.push(config_home.join("opencode").join(name));
        }
    }
    for base in [repo.to_owned(), repo.join(".opencode")] {
        for name in ["opencode.json", "opencode.jsonc"] {
            sources.push(base.join(name));
        }
    }
    for path in sources.into_iter().filter(|path| path.is_file()) {
        let parsed = fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                crate::doctor::config::jsonc(&text).map_err(|error| error.to_string())
            });
        let data = match parsed {
            Ok(data) => data,
            Err(error) => return Err(format!("cannot parse {}: {error}", path.display()).into()),
        };
        for entry in data["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let expanded = entry
                .strip_prefix("~/")
                .and_then(|rest| home.as_ref().map(|home| home.join(rest)))
                .unwrap_or_else(|| {
                    let candidate = Path::new(entry);
                    if candidate.is_absolute() {
                        candidate.to_owned()
                    } else {
                        repo.join(candidate)
                    }
                });
            let duplicate: Vec<&str> = names
                .iter()
                .filter(|name| expanded.join(name).join("SKILL.md").is_file())
                .map(String::as_str)
                .collect();
            if !duplicate.is_empty() {
                return Err(format!(
                    "OpenCode config registers duplicate skill ids ({}) from {entry}; remove that 'skills' entry",
                    duplicate.join(", ")
                )
                .into());
            }
        }
    }
    Ok(())
}

fn legacy_codex_links(
    target: &Path,
    repo: &Path,
    user: bool,
    home: Option<&Path>,
    names: &[String],
) -> Result<Vec<PathBuf>> {
    let Some(legacy) = layout::legacy_target("codex", repo, user, home)? else {
        return Ok(Vec::new());
    };
    if legacy == *target {
        return Ok(Vec::new());
    }
    let manifest_paths = [legacy.join(LEGACY_MANIFEST), legacy.join(MANIFEST)];
    let manifest = manifest_paths
        .iter()
        .find(|path| path.is_file())
        .and_then(|path| read_json(path).ok());
    let root = manifest
        .as_ref()
        .and_then(|manifest| manifest["source_root"].as_str())
        .and_then(|root| fs::canonicalize(root).ok());
    let owned: Vec<&str> = manifest
        .as_ref()
        .and_then(|manifest| manifest["resources"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|resource| resource.as_str().or_else(|| resource["path"].as_str()))
        .collect();
    let mut links = Vec::new();
    for name in names {
        let link = legacy.join("skills").join(name);
        if !link.exists() && !link.is_symlink() {
            continue;
        }
        let canonical = fs::canonicalize(&link).ok();
        let is_owned = owned.contains(&name.as_str())
            && canonical
                .as_ref()
                .zip(root.as_ref())
                .is_some_and(|(link, root)| link.starts_with(root));
        if !is_owned {
            return Err(format!(
                "codex: foreign skill collision in legacy directory: {}",
                link.display()
            )
            .into());
        }
        links.push(link);
    }
    Ok(links)
}

pub fn install(request: &Request) -> Result<Value> {
    let spec: &HarnessSpec = layout::spec(&request.harness)?;
    if request.components == Components::Full && !spec.full_components {
        return Err(format!(
            "--components full is only supported for grok-build and claude-code, not {}",
            request.harness
        )
        .into());
    }
    if request.components == Components::Config && request.harness != "opencode" {
        return Err(format!(
            "--components config is only supported for opencode, not {}",
            request.harness
        )
        .into());
    }
    let source = fs::canonicalize(&request.source)?;
    let names = packages::names(&source);
    if names.is_empty() {
        return Err(format!(
            "skill catalog is missing or empty: {}",
            source.join("skills").display()
        )
        .into());
    }
    let target = layout::target(
        &request.harness,
        &request.repo,
        request.user,
        request.home.as_deref(),
    )?;
    if target == Path::new("/")
        || matches!(target.to_str(), Some("/etc" | "/usr" | "/var" | "/root"))
    {
        return Err(format!("privileged harness target rejected: {}", target.display()).into());
    }
    if request.harness == "opencode" {
        opencode_collision(&source, &request.repo, request.home.as_deref())?;
    }
    if request.harness == "claude-code" && target.join(crate::surface::MANIFEST).is_file() {
        return Err(format!(
            "claude-code install refuses to rewrite a surface install in {}",
            target.display()
        )
        .into());
    }
    Journal::settle(&target, request.dry_run)?;

    let packages: Vec<packages::Package> = if request.components == Components::Config {
        Vec::new()
    } else {
        names
            .iter()
            .map(|name| packages::build_installed(&source, name, &request.harness))
            .collect::<Result<Vec<_>>>()?
    };
    let previous = fs::read(target.join(MANIFEST))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    // Skill packages this harness owned before and no longer ships (for
    // example a switch to `config`): removed through the journal.
    let pruned: Vec<PathBuf> = previous
        .as_ref()
        .and_then(|previous| previous["skills"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|skill| skill["name"].as_str())
        .filter(|name| safe_relative(name) && !packages.iter().any(|package| package.name == *name))
        .map(|name| target.join("skills").join(name))
        .filter(|directory| {
            directory.is_dir()
                && !directory.is_symlink()
                && directory.join(SKILL_MANIFEST).is_file()
        })
        .collect();
    let legacy_links = if request.harness == "codex" {
        legacy_codex_links(
            &target,
            &request.repo,
            request.user,
            request.home.as_deref(),
            &names,
        )?
    } else {
        Vec::new()
    };

    let mut changed = 0usize;
    let mut skipped = 0usize;
    for package in &packages {
        let destination = target.join("skills").join(&package.name);
        let source_skill = source.join("skills").join(&package.name);
        if (destination.exists() || destination.is_symlink())
            && !owned_skill(&destination, &source_skill)
        {
            return Err(format!(
                "{}: real file/dir conflict at {} (foreign resource preserved)",
                package.name,
                destination.display()
            )
            .into());
        }
        if skill_matches(&destination, package) {
            skipped += 1;
        } else {
            changed += 1;
        }
    }

    let (mut files, omitted) = if request.harness == "claude-code" {
        (Vec::new(), Vec::new())
    } else if request.components == Components::Full {
        full_files(&source, request.user)?
    } else {
        (Vec::new(), Vec::new())
    };
    if request.harness == "opencode" {
        // OpenCode receives the same agent profiles, derived from the single
        // registry output that ships in the payload.
        files = opencode_agents(&source)?;
    }
    let mut omitted_claude = Vec::new();
    if request.harness == "claude-code" {
        let (claude, omitted) = claude_files(&source, request.user)?;
        files = claude;
        omitted_claude = omitted;
    }
    for file in &files {
        let destination = target.join(&file.relative);
        if (destination.exists() || destination.is_symlink())
            && !owned_file(&destination, previous.as_ref(), &file.relative)
        {
            return Err(format!(
                "real file/dir conflict: {} (foreign resource preserved)",
                destination.display()
            )
            .into());
        }
        if destination.is_file()
            && fs::read(&destination).ok().as_deref() == Some(file.bytes.as_slice())
        {
            skipped += 1;
        } else {
            changed += 1;
        }
    }

    let mut result = json!({
        "status": "ok",
        "harness": request.harness,
        "components": request.components.as_str(),
        "scope": if request.user { "user" } else { "project" },
        "target": target,
        "source_root": source,
        "installed": packages.len(),
        "pruned": pruned.len(),
        "changed": changed,
        "skipped": skipped,
        "conflicts": 0,
        "migrated": legacy_links.len(),
        "omitted": if omitted_claude.is_empty() {
            omitted.clone()
        } else {
            omitted_claude.clone()
        },
        "dry_run": request.dry_run,
        "version": source_version(&source),
    });
    if request.user && request.components == Components::Full && request.harness == "grok-build" {
        result["notes"] = json!([
            "Cursor reads project rules only from <project>/.cursor/rules; \
             rules/machineroom.mdc is omitted at user scope"
        ]);
    }
    if request.dry_run {
        return Ok(result);
    }

    fs::create_dir_all(&target)?;
    let mut journal = Journal::open(&target)?;
    // The manifest is replaced in place, so a failure after that point restores it too.
    let mut snapshots = vec![(
        target.join(MANIFEST),
        target
            .join(MANIFEST)
            .is_file()
            .then(|| fs::read(target.join(MANIFEST)))
            .transpose()?,
    )];
    if request.harness == "opencode" {
        let config = crate::surface::opencode_config_path(
            &request.repo,
            request.user,
            request.home.as_deref(),
        )?;
        snapshots.push((
            config.clone(),
            config.is_file().then(|| fs::read(&config)).transpose()?,
        ));
    }
    if request.harness == "claude-code" {
        let mcp =
            crate::surface::claude_mcp_path(&request.repo, request.user, request.home.as_deref())?;
        snapshots.push((
            mcp.clone(),
            mcp.is_file().then(|| fs::read(&mcp)).transpose()?,
        ));
        if request.components == Components::Full {
            let settings = crate::surface::claude_settings_path(
                &request.repo,
                request.user,
                request.home.as_deref(),
            )?;
            snapshots.push((
                settings.clone(),
                settings
                    .is_file()
                    .then(|| fs::read(&settings))
                    .transpose()?,
            ));
        }
    }
    // A closure, so an error in any merge reaches the rollback below instead of
    // returning with the settings merged so far already written.
    let merge = || -> Result<Vec<Value>> {
        if request.harness == "opencode" {
            return crate::surface::merge_opencode_mcp(
                &request.repo,
                request.user,
                request.home.as_deref(),
                &source,
            )
            .map(|record| record.into_iter().collect());
        }
        if request.harness != "claude-code" {
            return Ok(Vec::new());
        }
        let mut records = vec![crate::surface::merge_claude_mcp(
            &request.repo,
            request.user,
            request.home.as_deref(),
            &source,
        )?];
        if request.components == Components::Full {
            records.push(crate::surface::merge_claude_hooks(
                &request.repo,
                request.user,
                request.home.as_deref(),
                &source,
            )?);
        }
        Ok(records)
    };
    let settings = match merge() {
        Ok(settings) => settings,
        Err(error) => {
            journal.rollback();
            cleanup_staging(&target);
            restore_snapshots(&snapshots);
            return Err(error);
        }
    };
    if request.harness == "opencode" && settings.is_empty() {
        result["notes"] = json!([
            "opencode.json has comments and was not rewritten; add mcp.servers.machineroom by hand \
             (see docs/harness-setup.md)"
        ]);
    }
    let staged = |target: &Path, name: &str| {
        target.join(format!(
            ".machineroom-stage-{}-{}-{name}",
            std::process::id(),
            timestamp()
        ))
    };
    let run = (|| -> Result<()> {
        for directory in &pruned {
            journal.record(&target, directory)?;
        }
        for package in &packages {
            let destination = target.join("skills").join(&package.name);
            let staging = staged(&target, &package.name);
            if staging.exists() {
                fs::remove_dir_all(&staging)?;
            }
            fs::create_dir_all(&staging)?;
            for file in &package.files {
                write_file(
                    &staging.join(&file.path),
                    &packages::installed_bytes(
                        &source,
                        &package.name,
                        &file.path,
                        &request.harness,
                    )?,
                    file.mode,
                )?;
            }
            write_json_atomic(
                &staging.join(SKILL_MANIFEST),
                &skill_manifest_value(package),
            )?;
            fs::create_dir_all(destination.parent().ok_or("missing skill parent")?)?;
            journal.record(&target, &destination)?;
            fs::rename(&staging, &destination)?;
        }
        for file in &files {
            let destination = target.join(&file.relative);
            let staging = staged(
                &target,
                &format!("file-{}", file.relative.replace('/', "-")),
            );
            write_file(&staging, &file.bytes, file.mode)?;
            fs::create_dir_all(destination.parent().ok_or("missing component parent")?)?;
            journal.record(&target, &destination)?;
            fs::rename(&staging, &destination)?;
        }
        let skills: Vec<Value> = packages
            .iter()
            .map(|package| {
                json!({
                    "name": package.name, "version": package.version,
                    "digest": packages::digest(package),
                })
            })
            .collect();
        let manifest_files: Vec<Value> = files
            .iter()
            .map(|file| {
                json!({
                    "path": file.relative, "sha256": sha256(&file.bytes), "mode": file.mode,
                })
            })
            .collect();
        let manifest = json!({
            "schema_version": SCHEMA_VERSION,
            "installer": "mr",
            "harness": request.harness,
            "scope": if request.user { "user" } else { "project" },
            "components": request.components.as_str(),
            "source_root": source,
            "source_version": source_version(&source),
            "skills": skills,
            "files": manifest_files,
            "omitted": if omitted_claude.is_empty() {
                omitted.clone()
            } else {
                omitted_claude.clone()
            },
            "settings": settings,
        });
        write_json_atomic(&target.join(MANIFEST), &manifest)?;
        for link in &legacy_links {
            fs::remove_file(link)?;
        }
        for manifest_name in [LEGACY_MANIFEST, LEGACY_FULL_MANIFEST] {
            let legacy = target.join(manifest_name);
            if legacy.is_file() {
                let _ = fs::remove_file(legacy);
            }
        }
        Ok(())
    })();
    match run {
        Ok(()) => {
            journal.commit();
            Ok(result)
        }
        Err(error) => {
            journal.rollback();
            cleanup_staging(&target);
            restore_snapshots(&snapshots);
            Err(error)
        }
    }
}

fn restore_snapshots(snapshots: &[(PathBuf, Option<Vec<u8>>)]) {
    for (path, previous) in snapshots {
        let _ = match previous {
            Some(bytes) => fs::write(path, bytes),
            None => fs::remove_file(path),
        };
    }
}

fn cleanup_staging(target: &Path) {
    let Ok(entries) = fs::read_dir(target) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(".machineroom-stage-") {
            let path = entry.path();
            if path.is_dir() && !path.is_symlink() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

fn remove_empty(path: &Path) {
    if path.is_dir()
        && !path.is_symlink()
        && fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
    {
        let _ = fs::remove_dir(path);
    }
}

/// The settings file of a record, unless a project manifest points out of its repository.
///
/// A project manifest travels with the repository, so it is not trusted to name files
/// elsewhere. The user manifest lives in the operator's own home.
fn owned_settings(record: &Value, repo: &Path, user: bool) -> bool {
    let Some(path) = record["path"].as_str() else {
        return false;
    };
    user || fs::canonicalize(path)
        .ok()
        .zip(fs::canonicalize(repo).ok())
        .is_some_and(|(path, repo)| path.starts_with(repo))
}

fn legacy_uninstall(target: &Path, manifest_path: &Path) -> Result<Value> {
    let manifest = read_json(manifest_path)?;
    let source_root = manifest["source_root"]
        .as_str()
        .and_then(|root| fs::canonicalize(root).ok());
    let mut removed = Vec::new();
    let mut retained = Vec::new();
    for resource in manifest["resources"].as_array().into_iter().flatten() {
        let (relative, kind) = match resource {
            Value::String(name) => (format!("skills/{name}"), "symlink"),
            Value::Object(_) => (
                resource["path"].as_str().unwrap_or_default().to_owned(),
                resource["kind"].as_str().unwrap_or("symlink"),
            ),
            _ => continue,
        };
        if relative.is_empty() || !safe_relative(&relative) {
            continue;
        }
        let destination = target.join(&relative);
        if !destination.exists() && !destination.is_symlink() {
            continue;
        }
        if kind == "generated" {
            retained.push(relative);
            continue;
        }
        let owned = destination.is_symlink()
            && source_root.as_ref().is_some_and(|root| {
                fs::canonicalize(&destination)
                    .is_ok_and(|destination| destination.starts_with(root))
            });
        if owned {
            fs::remove_file(&destination)?;
            removed.push(relative);
        } else {
            retained.push(relative);
        }
    }
    let _ = fs::remove_file(manifest_path);
    Ok(json!({
        "status": "ok", "target": target, "removed": removed,
        "retained": retained, "legacy": true,
    }))
}

pub fn uninstall(
    harness: &str,
    repo: &Path,
    user: bool,
    home: Option<&Path>,
    dry_run: bool,
) -> Result<Value> {
    let mut target = layout::target(harness, repo, user, home)?;
    if !target.join(MANIFEST).is_file()
        && !target.join(LEGACY_MANIFEST).is_file()
        && !target.join(LEGACY_FULL_MANIFEST).is_file()
        && let Some(legacy) = layout::legacy_target(harness, repo, user, home)?
        && (legacy.join(MANIFEST).is_file()
            || legacy.join(LEGACY_MANIFEST).is_file()
            || legacy.join(LEGACY_FULL_MANIFEST).is_file())
    {
        target = legacy;
    }
    Journal::settle(&target, dry_run)?;
    let manifest_path = target.join(MANIFEST);
    if !manifest_path.is_file() {
        for legacy in [LEGACY_MANIFEST, LEGACY_FULL_MANIFEST] {
            let path = target.join(legacy);
            if path.is_file() {
                if dry_run {
                    return Ok(json!({
                        "status": "simulated", "target": target, "dry_run": true,
                        "manifest": path,
                    }));
                }
                let mut report = legacy_uninstall(&target, &path)?;
                report["harness"] = json!(harness);
                return Ok(report);
            }
        }
        return Ok(json!({
            "status": "absent", "harness": harness, "target": target,
            "detail": "no harness install manifest found; nothing is registered to remove"
        }));
    }
    let manifest = read_json(&manifest_path)?;
    if manifest["schema_version"].as_u64() != Some(SCHEMA_VERSION) {
        let mut report = legacy_uninstall(&target, &manifest_path)?;
        report["harness"] = json!(harness);
        return Ok(report);
    }
    let mut removed: Vec<String> = Vec::new();
    let mut retained: Vec<String> = Vec::new();
    for skill in manifest["skills"].as_array().into_iter().flatten() {
        // The manifest of a project is repository content: a name that leaves
        // `skills/` or an entry without digest never authorizes a removal.
        let Some(name) = skill["name"].as_str().filter(|name| safe_relative(name)) else {
            continue;
        };
        let destination = target.join("skills").join(name);
        if !destination.exists() && !destination.is_symlink() {
            continue;
        }
        let matches = installed_digest(&destination)
            .is_some_and(|digest| skill["digest"].as_str() == Some(digest.as_str()))
            || (destination.is_symlink()
                && manifest["source_root"].as_str().is_some_and(|root| {
                    fs::canonicalize(&destination).is_ok_and(|destination| {
                        fs::canonicalize(root).is_ok_and(|root| destination.starts_with(root))
                    })
                }));
        if matches {
            if dry_run {
                removed.push(name.to_owned());
                continue;
            }
            if destination.is_symlink() {
                fs::remove_file(&destination)?;
            } else {
                fs::remove_dir_all(&destination)?;
            }
            removed.push(name.to_owned());
        } else {
            retained.push(name.to_owned());
        }
    }
    for file in manifest["files"].as_array().into_iter().flatten() {
        let Some(relative) = file["path"].as_str().filter(|path| safe_relative(path)) else {
            continue;
        };
        let destination = target.join(relative);
        if !destination.exists() {
            continue;
        }
        if destination.is_file()
            && sha256(&fs::read(&destination)?) == file["sha256"].as_str().unwrap_or_default()
        {
            if !dry_run {
                fs::remove_file(&destination)?;
            }
            removed.push(relative.to_owned());
        } else {
            retained.push(relative.to_owned());
        }
    }
    if dry_run {
        return Ok(json!({
            "status": "simulated", "harness": harness, "target": target,
            "removed": removed, "retained": retained, "dry_run": true,
        }));
    }
    for relative in ["skills", "agents", "hooks", "rules"] {
        remove_empty(&target.join(relative));
    }
    if harness == "claude-code" {
        let surface_owns_mcp = target.join(crate::surface::MANIFEST).is_file();
        if !surface_owns_mcp {
            for record in manifest["settings"].as_array().into_iter().flatten() {
                let label = if record["owned"].as_str() == Some("hooks.machineroom") {
                    "hooks"
                } else {
                    "mcp"
                };
                let restored = if !owned_settings(record, repo, user) {
                    false
                } else if label == "hooks" {
                    crate::surface::restore_claude_hooks(record)?
                } else {
                    crate::surface::restore_claude_mcp(record)?
                };
                if restored {
                    removed.push(label.into());
                } else {
                    retained.push(label.into());
                }
            }
        }
    }
    if harness == "opencode" {
        for record in manifest["settings"].as_array().into_iter().flatten() {
            if owned_settings(record, repo, user) && crate::surface::restore_opencode_mcp(record)? {
                removed.push("mcp".into());
            } else {
                retained.push("mcp".into());
            }
        }
    }
    let _ = fs::remove_dir_all(target.join(BACKUPS));
    fs::remove_file(&manifest_path)?;
    Ok(json!({
        "status": "ok", "harness": harness, "target": target,
        "removed": removed, "retained": retained,
    }))
}
