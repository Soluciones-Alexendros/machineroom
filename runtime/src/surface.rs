//! Coexistence materialization for client surfaces.
//!
//! `mr install` keeps the supported harness layouts. `mr surface` copies the
//! rendered tree of one surface into that client's discovery root, merges only
//! registered settings keys, and records a manifest so uninstall can remove
//! that surface without touching the others.

use crate::doctor::config::jsonc;
use crate::{Result, read_json};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST: &str = ".machineroom-surface.json";
const SCHEMA_VERSION: u64 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Spec {
    pub surface: &'static str,
    pub root: &'static str,
    pub rendered: &'static str,
}

pub const SPECS: [Spec; 6] = [
    Spec {
        surface: "claude-code",
        root: ".claude",
        rendered: "rendered/claude-code",
    },
    Spec {
        surface: "grok-tui",
        root: ".grok",
        rendered: "rendered/grok-tui",
    },
    Spec {
        surface: "grok-agents-window",
        root: ".grok",
        rendered: "rendered/grok-agents-window",
    },
    Spec {
        surface: "cursor",
        root: ".cursor",
        rendered: "rendered/cursor",
    },
    Spec {
        surface: "codex",
        root: ".agents",
        rendered: "rendered/codex",
    },
    Spec {
        surface: "opencode",
        root: ".opencode",
        rendered: "rendered/opencode",
    },
];

/// Discovery roots a single client may load. A component id that appears in
/// two roots of the same client is a duplicate.
pub const CLIENTS: [(&str, &[&str]); 6] = [
    ("claude-code", &[".claude"]),
    ("grok-tui", &[".grok"]),
    ("grok-agents-window", &[".grok"]),
    ("cursor", &[".cursor"]),
    ("codex", &[".agents", ".codex"]),
    ("opencode", &[".opencode"]),
];

pub struct Options {
    pub action: Action,
    pub surface: Option<String>,
    pub repo: PathBuf,
    pub source: PathBuf,
    pub json: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Install,
    Uninstall,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            action: Action::Install,
            surface: None,
            repo: PathBuf::from("."),
            source: PathBuf::from("."),
            json: false,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Options> {
    let mut options = Options::default();
    let mut index = 0;
    match args.first().map(String::as_str) {
        Some("install") => options.action = Action::Install,
        Some("uninstall") => options.action = Action::Uninstall,
        _ => {
            return Err(
                "usage: mr surface install|uninstall --surface NAME [--repo DIR] [--source DIR] [--json]"
                    .into(),
            );
        }
    }
    index += 1;
    while index < args.len() {
        match args[index].as_str() {
            "--json" => options.json = true,
            "--surface" => {
                index += 1;
                options.surface = Some(args.get(index).ok_or("missing --surface")?.clone());
            }
            "--repo" => {
                index += 1;
                options.repo = PathBuf::from(args.get(index).ok_or("missing --repo directory")?);
            }
            "--source" => {
                index += 1;
                options.source =
                    PathBuf::from(args.get(index).ok_or("missing --source directory")?);
            }
            other => return Err(format!("unknown surface flag '{other}'").into()),
        }
        index += 1;
    }
    if options.surface.is_none() {
        return Err("--surface is required".into());
    }
    Ok(options)
}

pub fn spec(surface: &str) -> Result<&'static Spec> {
    SPECS
        .iter()
        .find(|spec| spec.surface == surface)
        .ok_or_else(|| format!("unsupported surface '{surface}'").into())
}

pub fn run(options: Options) -> Result<u8> {
    let surface = options.surface.as_deref().ok_or("missing --surface")?;
    let report = match options.action {
        Action::Install => install(&options.repo, &options.source, surface)?,
        Action::Uninstall => uninstall(&options.repo, surface)?,
    };
    if options.json {
        println!("{report}");
    } else {
        println!(
            "surface {} {} ({})",
            surface,
            report["status"].as_str().unwrap_or("ok"),
            report["root"].as_str().unwrap_or("")
        );
    }
    Ok(0)
}

pub fn install(repo: &Path, source: &Path, surface: &str) -> Result<Value> {
    let spec = spec(surface)?;
    let repo = std::path::absolute(repo)?;
    let source = std::path::absolute(source)?;
    let root = repo.join(spec.root);
    refuse_conflicts(&repo, spec)?;
    let rendered = source.join(spec.rendered);
    if !rendered.is_dir() {
        return Err(format!("rendered surface missing: {}", rendered.display()).into());
    }
    fs::create_dir_all(&root)?;
    let settings = merge_settings(&repo, spec, &source)?;
    let mut files = Vec::new();
    copy_rendered(&rendered, &rendered, &root, &mut files)?;
    files.sort_by(|left, right| left["path"].as_str().cmp(&right["path"].as_str()));
    let manifest = json!({
        "schema_version": SCHEMA_VERSION,
        "surface": surface,
        "root": spec.root,
        "files": files,
        "settings": settings,
    });
    fs::write(
        root.join(MANIFEST),
        serde_json::to_vec_pretty(&manifest)?
            .into_iter()
            .chain(*b"\n")
            .collect::<Vec<_>>(),
    )?;
    Ok(json!({
        "status": "ok",
        "surface": surface,
        "root": root,
        "files": files.len(),
    }))
}

pub fn uninstall(repo: &Path, surface: &str) -> Result<Value> {
    let spec = spec(surface)?;
    let repo = std::path::absolute(repo)?;
    let root = repo.join(spec.root);
    let manifest_path = root.join(MANIFEST);
    if !manifest_path.is_file() {
        return Ok(json!({
            "status": "absent",
            "surface": surface,
            "root": root,
        }));
    }
    let manifest = read_json(&manifest_path)?;
    if manifest["surface"].as_str() != Some(surface) {
        return Err(format!(
            "{MANIFEST} belongs to {}, not {surface}",
            manifest["surface"].as_str().unwrap_or("another surface")
        )
        .into());
    }
    let mut removed = Vec::new();
    for entry in manifest["files"].as_array().into_iter().flatten() {
        let Some(relative) = entry["path"].as_str() else {
            continue;
        };
        if !safe_relative(relative) {
            return Err(format!("unsafe surface path: {relative}").into());
        }
        let path = root.join(relative);
        if path.is_file() && digest_file(&path)? == entry["sha256"].as_str().unwrap_or("") {
            fs::remove_file(&path)?;
            removed.push(relative.to_owned());
        }
    }
    let harness_owns_mcp =
        surface == "claude-code" && root.join(crate::harness::install::MANIFEST).is_file();
    if !harness_owns_mcp {
        restore_settings(&repo, &manifest)?;
    }
    let _ = fs::remove_file(&manifest_path);
    prune_empty(&root)?;
    Ok(json!({
        "status": "ok",
        "surface": surface,
        "root": root,
        "removed": removed,
    }))
}

fn refuse_conflicts(repo: &Path, spec: &Spec) -> Result<()> {
    let root = repo.join(spec.root);
    let existing = root.join(MANIFEST);
    if existing.is_file() {
        let manifest = read_json(&existing)?;
        if manifest["surface"].as_str() != Some(spec.surface) {
            return Err(format!(
                "{} already holds surface {}",
                spec.root,
                manifest["surface"].as_str().unwrap_or("unknown")
            )
            .into());
        }
    }
    if spec.surface == "cursor" && root.join(".machineroom-install.json").is_file() {
        return Err(
            "cursor surface install refuses to rewrite a grok-build package install in .cursor"
                .into(),
        );
    }
    if spec.surface == "claude-code" && root.join(crate::harness::install::MANIFEST).is_file() {
        return Err(
            "claude-code surface install refuses to rewrite a harness package install in .claude"
                .into(),
        );
    }
    Ok(())
}

fn copy_rendered(
    rendered_root: &Path,
    current: &Path,
    destination_root: &Path,
    files: &mut Vec<Value>,
) -> Result<()> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let info = path.symlink_metadata()?;
        if info.file_type().is_symlink() {
            return Err(format!("rendered surface contains a symlink: {}", path.display()).into());
        }
        if info.is_dir() {
            copy_rendered(rendered_root, &path, destination_root, files)?;
            continue;
        }
        if !info.is_file() {
            return Err(format!("unexpected rendered entry: {}", path.display()).into());
        }
        let relative = path
            .strip_prefix(rendered_root)
            .map_err(|_| "rendered path escaped its surface")?;
        let relative = relative
            .to_str()
            .ok_or("rendered path must be UTF-8")?
            .replace('\\', "/");
        if relative == "mcp.json" || relative == "mcp.toml" {
            continue;
        }
        if !safe_relative(&relative) {
            return Err(format!("unsafe rendered path: {relative}").into());
        }
        let destination = destination_root.join(&relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = fs::read(&path)?;
        fs::write(&destination, &bytes)?;
        files.push(json!({
            "path": relative,
            "sha256": digest_bytes(&bytes),
        }));
    }
    Ok(())
}

struct SettingsTarget {
    path: &'static str,
    kind: SettingsKind,
}

enum SettingsKind {
    Json,
    Toml,
    OpenCode,
}

fn settings_targets(spec: &Spec) -> &'static [SettingsTarget] {
    match spec.surface {
        "claude-code" => &[SettingsTarget {
            path: ".mcp.json",
            kind: SettingsKind::Json,
        }],
        "cursor" => &[SettingsTarget {
            path: ".cursor/mcp.json",
            kind: SettingsKind::Json,
        }],
        "grok-agents-window" => &[SettingsTarget {
            path: ".grok/.mcp.json",
            kind: SettingsKind::Json,
        }],
        "grok-tui" => &[SettingsTarget {
            path: ".grok/config.toml",
            kind: SettingsKind::Toml,
        }],
        "codex" => &[SettingsTarget {
            path: ".codex/config.toml",
            kind: SettingsKind::Toml,
        }],
        "opencode" => &[SettingsTarget {
            path: "opencode.json",
            kind: SettingsKind::OpenCode,
        }],
        _ => &[],
    }
}

fn merge_settings(repo: &Path, spec: &Spec, source: &Path) -> Result<Vec<Value>> {
    let snippet = snippet_bytes(source, spec)?;
    let mut records = Vec::new();
    for target in settings_targets(spec) {
        let path = repo.join(target.path);
        let existed = path.is_file();
        let before = if existed {
            fs::read_to_string(&path)?
        } else {
            String::new()
        };
        let after = match target.kind {
            SettingsKind::Json => merge_json_mcp(&before, &snippet, None)?,
            SettingsKind::OpenCode => merge_opencode(&before, &snippet)?,
            SettingsKind::Toml => merge_toml_mcp(&before, &snippet)?,
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, after.as_bytes())?;
        records.push(json!({
            "path": target.path,
            "created": !existed,
            "owned": owned_label(&target.kind),
            "foreign_sha256": foreign_digest_kind(&after, &target.kind)?,
            "sha256": digest_bytes(after.as_bytes()),
        }));
    }
    Ok(records)
}

fn restore_settings(repo: &Path, manifest: &Value) -> Result<()> {
    for record in manifest["settings"].as_array().into_iter().flatten() {
        let Some(relative) = record["path"].as_str() else {
            continue;
        };
        if !safe_relative(relative) {
            return Err(format!("unsafe settings path: {relative}").into());
        }
        let path = repo.join(relative);
        if !path.is_file() {
            continue;
        }
        if digest_file(&path)? != record["sha256"].as_str().unwrap_or("") {
            continue;
        }
        if record["created"] == true {
            fs::remove_file(&path)?;
            continue;
        }
        let kind = match record["owned"].as_str() {
            Some("mcpServers.machineroom") => SettingsKind::Json,
            Some("mcp.machineroom") => SettingsKind::OpenCode,
            Some("mcp_servers.machineroom") => SettingsKind::Toml,
            _ => continue,
        };
        let current = fs::read_to_string(&path)?;
        let restored = strip_owned(&current, &kind)?;
        if restored.trim().is_empty() {
            fs::remove_file(&path)?;
        } else {
            fs::write(&path, restored)?;
        }
    }
    Ok(())
}

fn snippet_bytes(source: &Path, spec: &Spec) -> Result<Vec<u8>> {
    let json = source.join(spec.rendered).join("mcp.json");
    let toml = source.join(spec.rendered).join("mcp.toml");
    if json.is_file() {
        Ok(fs::read(json)?)
    } else if toml.is_file() {
        Ok(fs::read(toml)?)
    } else {
        Err(format!("missing MCP snippet for {}", spec.surface).into())
    }
}

fn owned_label(kind: &SettingsKind) -> &'static str {
    match kind {
        SettingsKind::Json => "mcpServers.machineroom",
        SettingsKind::OpenCode => "mcp.machineroom",
        SettingsKind::Toml => "mcp_servers.machineroom",
    }
}

/// A server entry written by an older MachineRoom with the legacy command.
fn legacy_server(existing: &Value) -> bool {
    existing["command"].as_str() == Some(crate::render::mcp::LEGACY_MCP_COMMAND)
}

fn merge_json_mcp(before: &str, snippet: &[u8], command: Option<&str>) -> Result<String> {
    let mut owned = owned_json_server(snippet)?;
    if let Some(command) = command {
        owned["command"] = json!(command);
    }
    let mut document = parse_json_object(before)?;
    let servers = document
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("mcpServers must be an object")?;
    match servers.get("machineroom") {
        Some(existing) if legacy_server(existing) => {
            servers.insert("machineroom".into(), owned);
        }
        Some(existing) if existing != &owned => {
            return Err("settings conflict: mcpServers.machineroom already differs".into());
        }
        Some(_) => {}
        None => {
            servers.insert("machineroom".into(), owned);
        }
    }
    pretty_json(&Value::Object(document))
}

fn merge_opencode(before: &str, snippet: &[u8]) -> Result<String> {
    let owned = owned_json_server(snippet)?;
    let mut document = parse_json_object(before)?;
    let servers = document
        .entry("mcp")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("mcp must be an object")?;
    match servers.get("machineroom") {
        Some(existing) if legacy_server(existing) => {
            servers.insert("machineroom".into(), owned);
        }
        Some(existing) if existing != &owned => {
            return Err("settings conflict: mcp.machineroom already differs".into());
        }
        Some(_) => {}
        None => {
            servers.insert("machineroom".into(), owned);
        }
    }
    pretty_json(&Value::Object(document))
}

fn merge_toml_mcp(before: &str, snippet: &[u8]) -> Result<String> {
    let block = toml_block(std::str::from_utf8(snippet).map_err(|_| "MCP snippet must be UTF-8")?)?;
    if let Ok(existing) = toml_block(before) {
        if existing.contains(crate::render::mcp::LEGACY_MCP_COMMAND) {
            return Ok(ensure_newline(&before.replacen(&existing, &block, 1)));
        }
        if existing != block {
            return Err("settings conflict: mcp_servers.machineroom already differs".into());
        }
        return Ok(ensure_newline(before));
    }
    let mut out = ensure_newline(before);
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&block);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

fn strip_owned(current: &str, kind: &SettingsKind) -> Result<String> {
    match kind {
        SettingsKind::Json => strip_json_key(current, "mcpServers"),
        SettingsKind::OpenCode => strip_json_key(current, "mcp"),
        SettingsKind::Toml => Ok(strip_toml_block(current)),
    }
}

fn strip_json_key(current: &str, key: &str) -> Result<String> {
    let mut document = parse_json_object(current)?;
    if let Some(servers) = document.get_mut(key).and_then(Value::as_object_mut) {
        servers.remove("machineroom");
        if servers.is_empty() {
            document.remove(key);
        }
    }
    if document.is_empty() {
        Ok(String::new())
    } else {
        pretty_json(&Value::Object(document))
    }
}

/// Merge the registered Claude MCP key. Project installs write `<repo>/.mcp.json`;
/// user installs write `<home>/.claude.json`. A differing owned key aborts.
pub fn merge_claude_mcp(
    repo: &Path,
    user: bool,
    home: Option<&Path>,
    source: &Path,
) -> Result<Value> {
    let spec = spec("claude-code")?;
    let snippet = snippet_bytes(source, spec)?;
    let path = claude_mcp_path(repo, user, home)?;
    let existed = path.is_file();
    let before = if existed {
        fs::read_to_string(&path)?
    } else {
        String::new()
    };
    // `~/.claude.json` is read by Claude Code and Grok from any directory: the
    // absolute runtime path works there without any variable expansion.
    let absolute = if user {
        Some(
            std::path::absolute(source.join("bin/mr-mcp"))?
                .to_str()
                .ok_or("runtime MCP path must be UTF-8")?
                .to_owned(),
        )
    } else {
        None
    };
    let after = merge_json_mcp(&before, &snippet, absolute.as_deref())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, after.as_bytes())?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "created": !existed,
        "owned": "mcpServers.machineroom",
        "foreign_sha256": foreign_digest_kind(&after, &SettingsKind::Json)?,
        "sha256": digest_bytes(after.as_bytes()),
    }))
}

/// Restore a Claude MCP merge only when the file digest still matches.
pub fn restore_claude_mcp(record: &Value) -> Result<bool> {
    let Some(path) = record["path"].as_str().map(PathBuf::from) else {
        return Ok(false);
    };
    if !path.is_file() {
        return Ok(false);
    }
    let current = fs::read_to_string(&path)?;
    if digest_bytes(current.as_bytes()) != record["sha256"].as_str().unwrap_or_default() {
        return Ok(false);
    }
    if record["created"].as_bool() == Some(true) {
        let stripped = strip_owned(&current, &SettingsKind::Json)?;
        if stripped.trim().is_empty() {
            fs::remove_file(&path)?;
        } else {
            fs::write(&path, stripped)?;
        }
    } else {
        let stripped = strip_owned(&current, &SettingsKind::Json)?;
        // The file predates MachineRoom: keep it valid JSON for its client
        // instead of leaving a 0-byte `~/.claude.json`.
        if stripped.trim().is_empty() {
            fs::write(&path, "{}\n")?;
        } else {
            fs::write(&path, stripped)?;
        }
    }
    Ok(true)
}

/// OpenCode reads `opencode.json` from `${XDG_CONFIG_HOME:-~/.config}/opencode`
/// (user) or the project root.
pub fn opencode_config_path(repo: &Path, user: bool, home: Option<&Path>) -> Result<PathBuf> {
    if user {
        let target = crate::harness::layout::user_target("opencode", home)?;
        return Ok(target.join("opencode.json"));
    }
    Ok(std::path::absolute(repo)?.join("opencode.json"))
}

/// OpenCode's local MCP entry (`mcp.servers.<name>`, `command` as an array).
/// JSON strings are not shell-expanded, so the runtime path is absolute.
pub fn opencode_mcp_server(runtime: &Path) -> Result<Value> {
    let command = runtime
        .join("bin/mr-mcp")
        .to_str()
        .ok_or("runtime MCP path must be UTF-8")?
        .to_owned();
    Ok(json!({"type": "local", "command": [command, "--repo", "."]}))
}

/// Merge `mcp.servers.machineroom` into `opencode.json`. A differing owned key
/// aborts; a file with comments is left untouched (returns `None`) because
/// rewriting it would drop them.
pub fn merge_opencode_mcp(
    repo: &Path,
    user: bool,
    home: Option<&Path>,
    runtime: &Path,
) -> Result<Option<Value>> {
    let path = opencode_config_path(repo, user, home)?;
    let existed = path.is_file();
    let before = if existed {
        fs::read_to_string(&path)?
    } else {
        String::new()
    };
    let mut document = if before.trim().is_empty() {
        Map::new()
    } else {
        match serde_json::from_str::<Value>(&before) {
            Ok(Value::Object(map)) => map,
            Ok(_) => return Err(format!("{} must be a JSON object", path.display()).into()),
            Err(_) => return Ok(None),
        }
    };
    let owned = opencode_mcp_server(runtime)?;
    let servers = document
        .entry("mcp")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("opencode.json: mcp must be an object")?
        .entry("servers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("opencode.json: mcp.servers must be an object")?;
    match servers.get("machineroom") {
        Some(existing) if existing != &owned => {
            return Err("settings conflict: mcp.servers.machineroom already differs".into());
        }
        Some(_) => {}
        None => {
            servers.insert("machineroom".into(), owned);
        }
    }
    let after = pretty_json(&Value::Object(document))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, after.as_bytes())?;
    Ok(Some(json!({
        "path": path.to_string_lossy(),
        "created": !existed,
        "owned": "mcp.servers.machineroom",
        "sha256": digest_bytes(after.as_bytes()),
    })))
}

/// Remove the OpenCode MCP merge only when the file digest still matches.
pub fn restore_opencode_mcp(record: &Value) -> Result<bool> {
    let Some(path) = record["path"].as_str().map(PathBuf::from) else {
        return Ok(false);
    };
    if !path.is_file() {
        return Ok(false);
    }
    let current = fs::read_to_string(&path)?;
    if digest_bytes(current.as_bytes()) != record["sha256"].as_str().unwrap_or_default() {
        return Ok(false);
    }
    let mut document = parse_json_object(&current)?;
    if let Some(mcp) = document.get_mut("mcp").and_then(Value::as_object_mut) {
        if let Some(servers) = mcp.get_mut("servers").and_then(Value::as_object_mut) {
            servers.remove("machineroom");
            if servers.is_empty() {
                mcp.remove("servers");
            }
        }
        if mcp.is_empty() {
            document.remove("mcp");
        }
    }
    if document.is_empty() && record["created"].as_bool() == Some(true) {
        fs::remove_file(&path)?;
    } else {
        fs::write(&path, pretty_json(&Value::Object(document))?)?;
    }
    Ok(true)
}

/// Project hooks live in `<repo>/.claude/settings.json`; user hooks live in
/// `<home>/.claude/settings.json`.
pub fn claude_settings_path(repo: &Path, user: bool, home: Option<&Path>) -> Result<PathBuf> {
    let root = if user {
        match home {
            Some(home) => home.to_owned(),
            None => layout_home()?,
        }
        .join(".claude")
    } else {
        std::path::absolute(repo)?.join(".claude")
    };
    Ok(root.join("settings.json"))
}

fn claude_hook_handler(runtime: &Path, hook: &str) -> Result<Value> {
    let command = runtime
        .join("bin/mr")
        .to_str()
        .ok_or("runtime hook path must be UTF-8")?
        .to_owned();
    Ok(json!({
        "type": "command",
        "command": command,
        "args": ["hook", hook, "--protocol", "claude"],
    }))
}

fn owned_claude_hook(handler: &Value, hook: &str) -> bool {
    handler["type"].as_str() == Some("command")
        && handler["args"] == json!(["hook", hook, "--protocol", "claude"])
        && handler["command"]
            .as_str()
            .is_some_and(|command| command.ends_with("/bin/mr") || command == "mr")
}

fn claude_hook_specs(runtime: &Path) -> Result<[(&'static str, Option<&'static str>, Value); 3]> {
    Ok([
        (
            "SessionStart",
            None,
            claude_hook_handler(runtime, "session-start")?,
        ),
        (
            "UserPromptSubmit",
            None,
            claude_hook_handler(runtime, "route-context")?,
        ),
        (
            "PreToolUse",
            Some("Bash"),
            claude_hook_handler(runtime, "shell-gate")?,
        ),
    ])
}

fn merge_claude_hook_document(before: &str, runtime: &Path) -> Result<String> {
    let mut document = parse_json_object(before)?;
    let hooks = document
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("hooks must be an object")?;
    for (event, matcher, expected) in claude_hook_specs(runtime)? {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("hooks.{event} must be an array"))?;
        let mut found = false;
        for group in groups.iter_mut() {
            let handlers = group
                .get_mut("hooks")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| format!("hooks.{event} entries must contain hooks"))?;
            for handler in handlers.iter_mut() {
                if handler["args"] != expected["args"] {
                    continue;
                }
                if handler != &expected {
                    if handler["command"]
                        .as_str()
                        .is_some_and(|command| command.ends_with("/bin/mr") || command == "mr")
                    {
                        *handler = expected.clone();
                    } else {
                        return Err(
                            format!("settings conflict: hooks.{event} already differs").into()
                        );
                    }
                }
                found = true;
            }
        }
        if !found {
            let mut group = json!({ "hooks": [expected] });
            if let Some(matcher) = matcher {
                group["matcher"] = json!(matcher);
            }
            groups.push(group);
        }
    }
    pretty_json(&Value::Object(document))
}

fn strip_claude_hooks(current: &str) -> Result<String> {
    let mut document = parse_json_object(current)?;
    if let Some(hooks) = document.get_mut("hooks").and_then(Value::as_object_mut) {
        let events: Vec<String> = hooks.keys().cloned().collect();
        for event in events {
            let Some(groups) = hooks.get_mut(&event).and_then(Value::as_array_mut) else {
                continue;
            };
            for group in groups.iter_mut() {
                if let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    handlers.retain(|handler| {
                        !["session-start", "route-context", "shell-gate"]
                            .iter()
                            .any(|hook| owned_claude_hook(handler, hook))
                    });
                }
            }
            groups.retain(|group| {
                group["hooks"]
                    .as_array()
                    .is_none_or(|handlers| !handlers.is_empty())
            });
            if groups.is_empty() {
                hooks.remove(&event);
            }
        }
        if hooks.is_empty() {
            document.remove("hooks");
        }
    }
    if document.is_empty() {
        Ok(String::new())
    } else {
        pretty_json(&Value::Object(document))
    }
}

/// Merge the registered Claude hook handlers. Foreign settings keys stay intact.
/// An owned handler that is not a previous `bin/mr` command aborts.
pub fn merge_claude_hooks(
    repo: &Path,
    user: bool,
    home: Option<&Path>,
    source: &Path,
) -> Result<Value> {
    let path = claude_settings_path(repo, user, home)?;
    let existed = path.is_file();
    let before = if existed {
        fs::read_to_string(&path)?
    } else {
        String::new()
    };
    let after = merge_claude_hook_document(&before, source)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, after.as_bytes())?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "created": !existed,
        "owned": "hooks.machineroom",
        "foreign_sha256": digest_bytes(strip_claude_hooks(&after)?.as_bytes()),
        "sha256": digest_bytes(after.as_bytes()),
    }))
}

/// Restore Claude hook merges only when the file digest still matches.
pub fn restore_claude_hooks(record: &Value) -> Result<bool> {
    let Some(path) = record["path"].as_str().map(PathBuf::from) else {
        return Ok(false);
    };
    if !path.is_file() {
        return Ok(false);
    }
    let current = fs::read_to_string(&path)?;
    if digest_bytes(current.as_bytes()) != record["sha256"].as_str().unwrap_or_default() {
        return Ok(false);
    }
    let stripped = strip_claude_hooks(&current)?;
    if stripped.trim().is_empty() {
        fs::remove_file(&path)?;
    } else {
        fs::write(&path, stripped)?;
    }
    Ok(true)
}

pub fn claude_mcp_path(repo: &Path, user: bool, home: Option<&Path>) -> Result<PathBuf> {
    if user {
        let home = match home {
            Some(home) => home.to_owned(),
            None => layout_home()?,
        };
        return Ok(home.join(".claude.json"));
    }
    Ok(std::path::absolute(repo)?.join(".mcp.json"))
}

fn layout_home() -> Result<PathBuf> {
    crate::harness::layout::home()
}

pub fn foreign_digest(text: &str, kind_label: &str) -> Result<String> {
    if kind_label == "hooks.machineroom" {
        return Ok(digest_bytes(strip_claude_hooks(text)?.as_bytes()));
    }
    let kind = match kind_label {
        "mcpServers.machineroom" => SettingsKind::Json,
        "mcp.machineroom" => SettingsKind::OpenCode,
        "mcp_servers.machineroom" => SettingsKind::Toml,
        other => return Err(format!("unknown owned settings key '{other}'").into()),
    };
    foreign_digest_kind(text, &kind)
}

/// Owned Claude settings keys that a harness install recorded.
pub fn claude_owned_present(text: &str, owned: &str) -> bool {
    match owned {
        "mcpServers.machineroom" => text.contains("\"machineroom\""),
        "hooks.machineroom" => ["session-start", "route-context", "shell-gate"]
            .iter()
            .all(|hook| text.contains(&format!("\"{hook}\""))),
        _ => false,
    }
}

fn foreign_digest_kind(text: &str, kind: &SettingsKind) -> Result<String> {
    let stripped = strip_owned(text, kind)?;
    Ok(digest_bytes(stripped.as_bytes()))
}

fn owned_json_server(snippet: &[u8]) -> Result<Value> {
    let document: Value = serde_json::from_slice(snippet)?;
    document["mcpServers"]["machineroom"]
        .as_object()
        .map(|_| document["mcpServers"]["machineroom"].clone())
        .ok_or_else(|| "MCP snippet is missing mcpServers.machineroom".into())
}

fn parse_json_object(text: &str) -> Result<Map<String, Value>> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match jsonc(text)? {
        Value::Object(map) => Ok(map),
        _ => Err("settings file must be a JSON object".into()),
    }
}

fn pretty_json(value: &Value) -> Result<String> {
    Ok(String::from_utf8(serde_json::to_vec_pretty(value)?)? + "\n")
}

fn toml_block(text: &str) -> Result<String> {
    let mut lines = text.lines();
    let mut block = Vec::new();
    let mut capturing = false;
    for line in lines.by_ref() {
        let trimmed = line.trim();
        if trimmed == "[mcp_servers.machineroom]" {
            capturing = true;
            block.push(line.to_owned());
            continue;
        }
        if capturing {
            if trimmed.starts_with('[') {
                break;
            }
            block.push(line.to_owned());
        }
    }
    if block.is_empty() {
        return Err("mcp_servers.machineroom missing".into());
    }
    while block.last().is_some_and(|line| line.trim().is_empty()) {
        block.pop();
    }
    Ok(block.join("\n") + "\n")
}

fn strip_toml_block(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "[mcp_servers.machineroom]" {
            skipping = true;
            continue;
        }
        if skipping {
            if trimmed.starts_with('[') {
                skipping = false;
            } else {
                continue;
            }
        }
        out.push(line);
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

fn ensure_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_owned()
    } else {
        format!("{text}\n")
    }
}

fn safe_relative(path: &str) -> bool {
    let path = Path::new(path);
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn prune_empty(root: &Path) -> Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    let mut empty = true;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            prune_empty(&path)?;
        }
        if path.exists() {
            empty = false;
        }
    }
    if empty {
        fs::remove_dir(root)?;
    }
    Ok(())
}

pub fn digest_file(path: &Path) -> Result<String> {
    Ok(digest_bytes(&fs::read(path)?))
}

fn digest_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
