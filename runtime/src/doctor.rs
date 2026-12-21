//! Read-only harness diagnostics with the existing JSON report contract.
use crate::{Result, activation, harness};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
mod claude;
pub(crate) mod config;
mod cursor;
mod guide;
mod integrity;
mod native;
mod skills;
mod surface;

pub(crate) use skills::version_of;

type Skills = BTreeSet<String>;

pub struct Options {
    pub harness: String,
    pub target: PathBuf,
    pub source: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub expected_version: Option<String>,
    pub full: bool,
    pub native: bool,
    pub check_home: bool,
    pub config_home: Option<PathBuf>,
    /// Diagnose the `mr install --user` destinations instead of `<target>/.<harness>`.
    pub user: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            harness: "all".into(),
            target: ".".into(),
            source: None,
            home: None,
            expected_version: None,
            full: false,
            native: false,
            check_home: false,
            config_home: None,
            user: false,
        }
    }
}

fn severity(outcome: &str, required: bool) -> &'static str {
    match (outcome, required) {
        ("pass" | "not_applicable", _) => "info",
        (_, true) => "error",
        (_, false) => "warning",
    }
}

pub(crate) fn check(id: &str, level: &str, outcome: &str, detail: impl AsRef<str>) -> Value {
    json!({
        "id": id, "level": level, "outcome": outcome, "detail": detail.as_ref(),
        "required": true, "severity": severity(outcome, true)
    })
}

fn verdict(pass: bool) -> &'static str {
    if pass { "pass" } else { "fail" }
}

fn read_json(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn package_version(source: &Path) -> Option<String> {
    read_json(source)["version"].as_str().map(str::to_owned)
}

pub(crate) fn skills(root: &Path) -> Skills {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            entry
                .path()
                .join("SKILL.md")
                .is_file()
                .then(|| entry.file_name().into_string().ok())
                .flatten()
        })
        .collect()
}

fn versions(options: &Options, source: &Path, package: Option<&str>, checks: &mut Vec<Value>) {
    let expected = options.expected_version.as_deref().or(package);
    let installed = source.join(".runtime-manifest.json").is_file();
    let suffix = if installed { " (runtime)" } else { "" };
    checks.push(check(
        "package-version",
        "contract",
        verdict(package.is_some_and(|version| Some(version) == expected)),
        format!(
            "package={} expected={}{suffix}",
            package.unwrap_or("missing"),
            expected.unwrap_or("unknown")
        ),
    ));
    if installed {
        return;
    }
    let plugin = package_version(&source.join(".cursor-plugin/plugin.json"));
    let label = expected.unwrap_or("unknown");
    checks.push(check(
        "cursor-plugin-version",
        "contract",
        verdict(plugin.is_some() && plugin.as_deref() == expected),
        format!(
            "cursor-plugin={} expected={label}",
            plugin.as_deref().unwrap_or("missing")
        ),
    ));
    checks.push(handoffs(source));
}

fn handoffs(source: &Path) -> Value {
    const KEYS: &[&str] = &[
        "define",
        "continue",
        "implement_front",
        "implement_back",
        "implement_linux",
        "validate",
        "integrate_release",
        "integrate_publish",
        "integrate_hooks",
        "libraries",
    ];
    let result = |outcome, detail: String| check("handoffs", "contract", outcome, detail);
    let product = source.join(".machineroom/project.yaml");
    let canon = source.join("config/project.yaml");
    let path = if product.is_file() {
        product
    } else if canon.is_file() {
        canon
    } else {
        return result("not_applicable", "no project.yaml".into());
    };
    let parsed = fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            yaml_serde::from_slice::<Value>(&bytes).map_err(|error| error.to_string())
        });
    let data = match parsed {
        Ok(data) => data,
        Err(error) => return result("fail", format!("cannot read project.yaml: {error}")),
    };
    if data["handoffs"].is_null() {
        return result("pass", "0 handoffs resolve".into());
    }
    let Some(entries) = data["handoffs"].as_object() else {
        return result("fail", "handoffs is not a mapping".into());
    };
    let available = skills(&source.join("skills"));
    let sorted: BTreeMap<_, _> = entries.iter().collect();
    let stale: Vec<_> = sorted
        .iter()
        .filter_map(|(key, value)| {
            let name = value.as_str()?;
            (!name.is_empty() && !available.contains(name)).then(|| format!("{key}={name}"))
        })
        .collect();
    if !stale.is_empty() {
        return result("fail", format!("stale: {}", stale.join(", ")));
    }
    let unused: Vec<_> = sorted
        .keys()
        .map(|key| key.as_str())
        .filter(|key| !KEYS.contains(key))
        .collect();
    let mut detail = format!("{} handoffs resolve", entries.len());
    if !unused.is_empty() {
        detail.push_str(&format!("; unknown keys: {}", unused.join(", ")));
    }
    result("pass", detail)
}

fn home_checks(options: &Options, home: &Path, package: Option<&str>, checks: &mut Vec<Value>) {
    let root = home.join(".machineroom");
    if root.is_dir() {
        let manifest = read_json(&root.join(".runtime-manifest.json"));
        let version = manifest["version"]
            .as_str()
            .filter(|value| !value.is_empty());
        let matched = version.is_some() && version == package;
        let detail = match (version, package) {
            (None, _) => format!("runtime manifest missing version at {}", root.display()),
            (_, None) => "checkout package.json version missing".into(),
            (Some(version), Some(package)) if matched => {
                format!("runtime={version} checkout={package}")
            }
            (Some(version), Some(package)) => format!("runtime {version} ≠ checkout {package}"),
        };
        checks.push(check(
            "runtime-version",
            "contract",
            verdict(matched),
            detail,
        ));
        let paths = if matched {
            activation::FILES
        } else {
            &[
                "package.json",
                ".cursor/hooks.json",
                "tools/execution/__init__.py",
                "tools/execution/deny_list.py",
            ]
        };
        let missing: Vec<_> = activation::PATHS
            .iter()
            .filter(|path| !root.join(path).is_dir())
            .chain(paths.iter().filter(|path| !root.join(path).is_file()))
            .collect();
        let detail = if let Some(first) = missing.first() {
            if missing.len() > 1 {
                format!("missing {first} (+{} more)", missing.len() - 1)
            } else {
                format!("missing {first}")
            }
        } else {
            let scope = if matched { "checkout" } else { "stable" };
            format!(
                "payload complete ({scope} set, {} paths)",
                activation::PATHS.len() + paths.len()
            )
        };
        checks.push(check(
            "runtime-payload",
            "contract",
            verdict(missing.is_empty()),
            detail,
        ));
    } else {
        for id in ["runtime-version", "runtime-payload"] {
            let mut item = check(
                id,
                "contract",
                "not_applicable",
                "no home runtime directory",
            );
            item["required"] = json!(false);
            checks.push(item);
        }
    }
    if options.check_home
        || options.home.is_some()
        || std::env::var("MR_CHECK_HOME_RUNTIME").as_deref() == Ok("1")
    {
        let legacy = home.join(concat!(".auto", "workspace"));
        let (outcome, detail) = match (root.is_dir(), legacy.is_dir()) {
            (true, true) => (
                "fail",
                format!(
                    "two runtimes present: {} and {}; call migrate_legacy_runtime / remove one",
                    legacy.display(),
                    root.display()
                ),
            ),
            (true, false) => ("pass", format!("runtime at {}", root.display())),
            (false, true) => (
                "fail",
                format!(
                    "legacy runtime at {}; call migrate_legacy_runtime",
                    legacy.display()
                ),
            ),
            _ => ("not_applicable", "no home runtime directory".into()),
        };
        let mut item = check("legacy-runtime-home", "contract", outcome, detail);
        item["required"] = json!(outcome != "not_applicable");
        checks.push(item);
    }
}

fn skills_check(
    harness: &str,
    root: &Path,
    source: &Path,
    home: &Path,
    names: &Skills,
    user: bool,
    user_home: Option<&Path>,
) -> Value {
    let id = format!("{harness}-skill-links");
    let report = |outcome, detail: String| check(&id, "A", outcome, detail);
    let mut target = match harness::layout::target(harness, root, user, user_home) {
        Ok(target) => target,
        Err(error) => return report("fail", error.to_string()),
    };
    if harness == "codex"
        && !target.join(harness::install::MANIFEST).is_file()
        && root
            .join(".codex")
            .join(harness::install::MANIFEST)
            .is_file()
    {
        target = root.join(".codex");
    }
    if target.join(harness::install::MANIFEST).is_file() {
        return match harness::verify::report(source, &target, harness) {
            Ok(verified) => report(verified.outcome(), verified.detail(harness)),
            Err(error) => report("fail", error.to_string()),
        };
    }
    if harness == "claude-code" {
        // Claude never had a legacy symlink install. A coexistence surface is
        // diagnosed by the surface checks, not by this harness gate.
        if target.join(crate::surface::MANIFEST).is_file() || !target.exists() {
            return report(
                "not_applicable",
                format!("claude-code is not installed at {}", target.display()),
            );
        }
        return report(
            "fail",
            format!(
                "no native claude-code install manifest at {}",
                target.display()
            ),
        );
    }
    legacy_links(harness, &target, source, home, names)
}

/// An OpenCode `config` install ships no skills: it is only valid next to the
/// claude-code install whose `.claude/skills` OpenCode discovers.
fn single_catalog(
    root: &Path,

    names: &Skills,
    user: bool,
    user_home: Option<&Path>,
) -> Option<Value> {
    let report = |outcome, detail: String| check("opencode-single-catalog", "A", outcome, detail);
    let opencode = harness::layout::target("opencode", root, user, user_home).ok()?;
    let manifest = read_json(&opencode.join(harness::install::MANIFEST));
    if manifest["components"].as_str() != Some("config") {
        return None;
    }
    let claude = harness::layout::target("claude-code", root, user, user_home).ok()?;
    if !claude.join(harness::install::MANIFEST).is_file() {
        return Some(report(
            "fail",
            format!(
                "opencode is config-only but no claude-code catalog is installed at {}",
                claude.display()
            ),
        ));
    }
    let missing: Vec<_> = names
        .difference(&skills(&claude.join("skills")))
        .cloned()
        .collect();
    Some(if missing.is_empty() {
        report(
            "pass",
            format!(
                "opencode discovers {} skills from {}",
                names.len(),
                claude.join("skills").display()
            ),
        )
    } else {
        report(
            "fail",
            format!("claude-code catalog misses: {}", missing.join(", ")),
        )
    })
}

/// OpenCode does not read `~/.claude.json`: MachineRoom's MCP server must be in
/// `opencode.json` and point at the installed runtime.
fn opencode_mcp(root: &Path, user: bool, user_home: Option<&Path>) -> Option<Value> {
    let report = |outcome, detail: String| check("opencode-mcp", "A", outcome, detail);
    let target = harness::layout::target("opencode", root, user, user_home).ok()?;
    let manifest = read_json(&target.join(harness::install::MANIFEST));
    // The entry points at the runtime the harness was installed from.
    let source = PathBuf::from(manifest["source_root"].as_str()?);
    let source = source.as_path();
    let path = crate::surface::opencode_config_path(root, user, user_home).ok()?;
    let expected = crate::surface::opencode_mcp_server(source).ok()?;
    let text = fs::read_to_string(&path).unwrap_or_default();
    let found = config::jsonc(&text)
        .ok()
        .map(|data| data["mcp"]["servers"]["machineroom"].clone());
    Some(match found {
        Some(server) if server == expected => report(
            "pass",
            format!("mcp.servers.machineroom in {}", path.display()),
        ),
        Some(Value::Null) | None => {
            let mut item = report(
                "fail",
                format!("mcp.servers.machineroom missing from {}", path.display()),
            );
            item["required"] = json!(false);
            item
        }
        Some(_) => report(
            "fail",
            format!(
                "mcp.servers.machineroom in {} does not point at {}",
                path.display(),
                source.join("bin/mr-mcp").display()
            ),
        ),
    })
}

/// Skill roots each client loads, from its current documentation: Grok Build's
/// terminal UI reads `.grok`, the Claude Code tree and `~/.agents`; OpenCode
/// reads its own root plus the `.claude` and `.agents` compatibility roots.
fn discovery_roots(
    root: &Path,
    home: &Path,
    user: bool,
    user_home: Option<&Path>,
) -> Vec<(&'static str, Vec<PathBuf>)> {
    let opencode = harness::layout::target("opencode", root, user, user_home)
        .unwrap_or_else(|_| root.join(".opencode"));
    let base = if user { home } else { root };
    vec![
        (
            "grok-tui",
            vec![
                base.join(".grok/skills"),
                base.join(".claude/skills"),
                home.join(".agents/skills"),
            ],
        ),
        (
            "opencode",
            vec![
                base.join(".claude/skills"),
                base.join(".agents/skills"),
                opencode.join("skills"),
            ],
        ),
    ]
}

/// A catalog skill materialized in two roots of the same client is loaded
/// twice (or silently shadowed) and costs context tokens for nothing.
fn discovery_duplicates(
    root: &Path,
    home: &Path,
    names: &Skills,
    user: bool,
    user_home: Option<&Path>,
) -> Value {
    let mut duplicates = Vec::new();
    for (client, roots) in discovery_roots(root, home, user, user_home) {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut unique = BTreeSet::new();
        for skills_root in roots {
            let canonical = skills_root.canonicalize().unwrap_or(skills_root.clone());
            if !unique.insert(canonical) {
                continue;
            }
            for name in skills(&skills_root).intersection(names) {
                *seen.entry(name.clone()).or_default() += 1;
            }
        }
        let repeated: Vec<_> = seen
            .into_iter()
            .filter(|(_, count)| *count > 1)
            .map(|(name, _)| name)
            .collect();
        if !repeated.is_empty() {
            duplicates.push(format!(
                "{client} loads {} skills more than once ({}...)",
                repeated.len(),
                repeated
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    let mut item = if duplicates.is_empty() {
        check(
            "discovery-duplicates",
            "B",
            "pass",
            "each client discovers the catalog once",
        )
    } else {
        check(
            "discovery-duplicates",
            "B",
            "fail",
            format!(
                "{}; reinstall with `mr install --harness all` and uninstall the extra harnesses",
                duplicates.join("; ")
            ),
        )
    };
    // Advisory: duplicates waste context but every copy is still verified.
    item["required"] = json!(false);
    item
}

/// Historical symlink install: retained so pre-M11 installations still pass.
fn legacy_links(harness: &str, target: &Path, source: &Path, home: &Path, names: &Skills) -> Value {
    let id = format!("{harness}-skill-links");
    let report = |outcome, detail: String| check(&id, "A", outcome, detail);
    let mut destination = target.join("skills");
    if harness == "codex" {
        let legacy = target.with_file_name(".codex").join("skills");
        let duplicates: Vec<_> = names
            .iter()
            .filter(|name| {
                fs::symlink_metadata(destination.join(name)).is_ok()
                    && fs::symlink_metadata(legacy.join(name)).is_ok()
            })
            .cloned()
            .collect();
        if !duplicates.is_empty() {
            return report(
                "fail",
                format!("duplicate Codex skill ids: {}", duplicates.join(", ")),
            );
        }
        if legacy.is_dir()
            && !names
                .iter()
                .any(|name| fs::symlink_metadata(destination.join(name)).is_ok())
        {
            destination = legacy;
        }
    }
    if names.is_empty() {
        return report("fail", "catalog is missing or empty".into());
    }
    if !destination.is_dir() {
        return report(
            "not_applicable",
            format!("{harness} is not installed at {}", target.display()),
        );
    }
    // A skills directory shared with other tools, without any catalog id, is
    // not a MachineRoom install: the harness was never installed or was removed.
    if !names
        .iter()
        .any(|name| fs::symlink_metadata(destination.join(name)).is_ok())
    {
        return report(
            "not_applicable",
            format!(
                "{harness} has no MachineRoom skills at {}",
                destination.display()
            ),
        );
    }
    let mut relative = 0;
    for name in names {
        let link = destination.join(name);
        let Ok(raw) = link.read_link() else {
            return report("fail", format!("not a symlink: {}", link.display()));
        };
        relative += usize::from(raw.is_relative());
        let Ok(resolved) = link.canonicalize() else {
            return report("fail", format!("broken target: {}", link.display()));
        };
        if source
            .join("skills")
            .join(name)
            .canonicalize()
            .ok()
            .as_ref()
            != Some(&resolved)
            && home
                .join(".machineroom/skills")
                .join(name)
                .canonicalize()
                .ok()
                .as_ref()
                != Some(&resolved)
        {
            return report(
                "fail",
                format!("wrong or broken target: {}", link.display()),
            );
        }
    }
    let mut detail = format!("{} links resolve to catalog", names.len());
    if relative != 0 {
        detail.push_str(&format!(" ({relative} relative)"));
    }
    report("pass", detail)
}

fn full_components(root: &Path, source: &Path) -> Value {
    let cursor = root.join(".cursor");
    if cursor.join(harness::install::MANIFEST).is_file() {
        return match harness::verify::report(source, &cursor, "grok-build") {
            Ok(verified) if verified.manifest => check(
                "cursor-full-components",
                "A",
                verified.outcome(),
                verified.detail("grok-build"),
            ),
            Ok(_) => check(
                "cursor-full-components",
                "A",
                "fail",
                "native full manifest missing",
            ),
            Err(error) => check("cursor-full-components", "A", "fail", error.to_string()),
        };
    }
    let report = |outcome, detail: String| check("cursor-full-components", "A", outcome, detail);
    let root = root.join(".cursor");
    let data = read_json(&root.join(".machineroom-full-manifest.json"));
    let Some(resources) = data["resources"].as_array() else {
        return report("fail", "full component manifest missing or invalid".into());
    };
    let user = data["scope"] == "user";
    let mut paths = BTreeSet::new();
    for resource in resources {
        let Some(name) = resource.as_str().or_else(|| resource["path"].as_str()) else {
            return report("fail", "full component manifest missing or invalid".into());
        };
        if !Path::new(name)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return report("fail", "full component manifest missing or invalid".into());
        }
        paths.insert(name);
        let target = root.join(name);
        if resource["kind"] == "generated" {
            if target.is_symlink() || !target.is_file() {
                return report("fail", format!("invalid generated component: {name}"));
            }
            continue;
        }
        let Ok(link) = target.read_link() else {
            return report("fail", format!("invalid full component: {name}"));
        };
        let Ok(resolved) = target.canonicalize() else {
            return report("fail", format!("invalid full component: {name}"));
        };
        if user {
            if link.is_absolute() {
                return report("fail", format!("user link must be relative: {name}"));
            }
            if let Some(source) = data["source_root"]
                .as_str()
                .filter(|source| !source.is_empty())
                && !Path::new(source)
                    .canonicalize()
                    .is_ok_and(|source| resolved.starts_with(source))
            {
                return report("fail", format!("user link escapes runtime: {name}"));
            }
        } else if link.is_relative() {
            return report("fail", format!("project link must be absolute: {name}"));
        }
    }
    if !["agents/mr-verifier.md", "hooks.json"]
        .iter()
        .all(|name| paths.contains(name))
        || (!user && !paths.contains("rules/machineroom.mdc"))
    {
        return report("fail", "full component manifest is incomplete".into());
    }
    let scope = if user { "user" } else { "project" };
    report(
        "pass",
        format!(
            "{} full components verified ({scope} scope)",
            resources.len()
        ),
    )
}

fn overall<'a>(checks: impl Iterator<Item = &'a Value> + Clone) -> &'static str {
    ["fail", "blocked", "not_run"]
        .into_iter()
        .find(|outcome| {
            checks
                .clone()
                .any(|check| check["required"] == true && check["outcome"] == *outcome)
        })
        .unwrap_or("pass")
}

fn finalize(checks: &mut [Value], context: &guide::Context) {
    for item in checks.iter_mut() {
        let outcome = item["outcome"].as_str().unwrap_or_default().to_owned();
        let required = outcome != "not_applicable" && item["required"].as_bool().unwrap_or(true);
        item["required"] = json!(required);
        item["severity"] = json!(severity(&outcome, required));
        guide::annotate(item, context);
    }
}

/// `mr` restores the default SIGPIPE so that `mr ... | head` ends quietly. The
/// diagnosis also writes to clients that may already be gone: there a broken pipe
/// is a finding, not a reason to die without a report. Children still start with
/// the default action, because `Command` resets it.
struct IgnoreBrokenPipe(libc::sighandler_t);

impl IgnoreBrokenPipe {
    fn new() -> Self {
        // SAFETY: SIG_IGN installs no handler code.
        Self(unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) })
    }
}

impl Drop for IgnoreBrokenPipe {
    fn drop(&mut self) {
        // SAFETY: restores the disposition that `new` replaced.
        unsafe { libc::signal(libc::SIGPIPE, self.0) };
    }
}

pub fn report(options: &Options) -> Result<(Value, u8)> {
    let _broken_pipe = IgnoreBrokenPipe::new();
    let target = options.target.canonicalize()?;
    let source = options
        .source
        .as_deref()
        .unwrap_or(&target)
        .canonicalize()?;
    let home = options
        .home
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_default();
    let home = home.canonicalize().unwrap_or(home);
    let package = package_version(&source.join("package.json"));
    let config_home = options
        .config_home
        .clone()
        .unwrap_or_else(|| config::default_config_home(&home));
    let config_before = config::snapshot(&home, &config_home);
    let mut checks = Vec::new();
    versions(options, &source, package.as_deref(), &mut checks);
    home_checks(options, &home, package.as_deref(), &mut checks);
    let (digest, digest_check) = integrity::digest(&source, &home);
    checks.push(digest_check);
    let catalog = skills::catalog(&source);
    checks.extend(catalog.checks());
    let names = skills(&source.join("skills"));
    let harnesses: Vec<&str> = match options.harness.as_str() {
        "all" => vec!["grok-build", "opencode", "codex", "claude-code"],
        "cursor" => vec!["cursor"],
        "grok-build" | "opencode" | "codex" | "claude-code" => vec![options.harness.as_str()],
        other => return Err(format!("unsupported harness '{other}'").into()),
    };
    for harness in harnesses {
        if harness == "cursor" {
            // Cursor reads the Grok Build `.cursor` layout but is not an
            // install target; its checks own levels A, B and C.
            checks.extend(cursor::checks(&target, &names, options.native));
            continue;
        }
        if harness == "opencode" {
            checks.push(config::opencode_collision(
                &target,
                &home,
                &config_home,
                &names,
            ));
        }
        checks.push(skills_check(
            harness,
            &target,
            &source,
            &home,
            &names,
            options.user,
            options.home.as_deref(),
        ));
        if harness == "claude-code" {
            checks.extend(claude::checks(&target, &names, options.native, &home));
        }
        if options.full && harness == "grok-build" {
            checks.push(full_components(&target, &source));
            let mut trust = check(
                "grok-tui-project-trust",
                "harness",
                "not_applicable",
                "phase 3 installs .grok; grok-build full keeps the Cursor-compatible layout. Native grok-tui project hooks require folder trust.",
            );
            trust["required"] = json!(false);
            trust["severity"] = json!("info");
            checks.push(trust);
        }
        if options.native && harness != "claude-code" {
            checks.push(native::native_discovery(harness, &target, &names));
        }
    }
    if options.harness == "all" || options.harness == "opencode" {
        checks.extend(single_catalog(
            &target,
            &names,
            options.user,
            options.home.as_deref(),
        ));
        checks.extend(opencode_mcp(&target, options.user, options.home.as_deref()));
    }
    if options.harness == "all" {
        checks.push(discovery_duplicates(
            &target,
            &home,
            &names,
            options.user,
            options.home.as_deref(),
        ));
    }
    checks.extend(surface::checks(&target, options.native));
    let (user_config, config_check) = config::user_config(&home, &config_home, &config_before);
    checks.push(config_check);
    let target_text = target.display().to_string();
    finalize(
        &mut checks,
        &guide::Context {
            version: package.as_deref(),
            user: options.user,
            target: &target_text,
        },
    );
    let outcome = overall(checks.iter());
    let reasons: Vec<_> = checks
        .iter()
        .filter(|check| check["outcome"] != "pass")
        .map(|check| {
            format!(
                "{}: {}",
                check["id"].as_str().unwrap_or_default(),
                check["detail"].as_str().unwrap_or_default()
            )
        })
        .collect();
    let components: BTreeSet<_> = checks
        .iter()
        .filter_map(|check| check["id"].as_str())
        .collect();
    let capabilities: BTreeMap<_, _> = ["A", "B", "C"]
        .into_iter()
        .filter_map(|level| {
            let filtered = checks.iter().filter(|check| check["level"] == level);
            (filtered.clone().count() > 0).then(|| (level, overall(filtered)))
        })
        .collect();
    let code = match outcome {
        "pass" => 0,
        "fail" => 1,
        _ => 3,
    };
    Ok((
        json!({
            "schema_version": 1, "harness": options.harness, "harness_version": null,
            "package_version": package, "source": source, "ref": "", "target": target,
            "components": components, "checks": checks, "capabilities": capabilities,
            "digest": digest, "skill_catalog": catalog.report(), "config": user_config,
            "outcome": outcome, "reasons": reasons
        }),
        code,
    ))
}
