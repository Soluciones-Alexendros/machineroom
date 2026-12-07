//! Read-only harness diagnostics with the existing JSON report contract.
use crate::{Result, activation};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
mod config;
mod native;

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
    pub fix: bool,
    pub verify: bool,
    pub skip_collision: bool,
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
            fix: false,
            verify: false,
            skip_collision: false,
        }
    }
}

fn check(id: &str, level: &str, outcome: &str, detail: impl AsRef<str>) -> Value {
    json!({"id": id, "level": level, "outcome": outcome, "detail": detail.as_ref(), "required": true})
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
    let installer = fs::read_to_string(source.join("scripts/lib/link-skills.sh"));
    let (outcome, detail) = match installer {
        Err(_) => ("fail", "installer missing".into()),
        Ok(text) => match text
            .lines()
            .find_map(|line| line.strip_prefix("VERSION="))
            .map(str::trim)
        {
            None => ("fail", "installer VERSION assignment missing".into()),
            Some(line) if line.contains("package.json") => (
                verdict(expected.is_some()),
                format!("installer=derived from package.json expected={label}"),
            ),
            Some(line) => {
                let literal = line
                    .strip_prefix('"')
                    .and_then(|line| line.strip_suffix('"'));
                if let Some(value) = literal.filter(|value| semver::Version::parse(value).is_ok()) {
                    (
                        verdict(Some(value) == expected),
                        format!("installer={value} expected={label}"),
                    )
                } else {
                    (
                        "fail",
                        format!(
                            "installer VERSION is neither literal nor package.json-derived: {line}"
                        ),
                    )
                }
            }
        },
    };
    checks.push(check("installer-version", "contract", outcome, detail));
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
    let path = source.join(".machineroom/project.yaml");
    if !path.is_file() {
        return result("not_applicable", "no .machineroom/project.yaml".into());
    }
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
        let manifest_path = root.join(".runtime-manifest.json");
        if manifest_path.is_file() {
            let expected = read_json(&manifest_path)["digest"]
                .as_str()
                .map(str::to_owned);
            let observed = crate::runtime_digest(&root).ok();
            let matched = observed.is_some() && observed == expected;
            checks.push(check(
                "runtime-digest",
                "contract",
                verdict(matched),
                format!(
                    "digest={} expected={}",
                    observed.as_deref().unwrap_or("missing"),
                    expected.as_deref().unwrap_or("missing")
                ),
            ));
        }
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

fn links(harness: &str, root: &Path, source: &Path, home: &Path, names: &Skills) -> Value {
    let id = format!("{harness}-skill-links");
    let report = |outcome, detail: String| check(&id, "A", outcome, detail);
    let mut destination = root.join(match harness {
        "codex" => ".agents/skills",
        "opencode" => ".opencode/skills",
        _ => ".cursor/skills",
    });
    if harness == "codex" {
        let legacy = root.join(".codex/skills");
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
    if names.is_empty() || !destination.is_dir() {
        return report("fail", "catalog or destination missing".into());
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

fn full_components(root: &Path) -> Value {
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
    if !["agents/mr-verifier.md", "hooks.json", "hooks/shell_gate.py"]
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

pub fn report(options: &Options) -> Result<(Value, u8)> {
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
    let mut checks = Vec::new();
    versions(options, &source, package.as_deref(), &mut checks);
    home_checks(options, &home, package.as_deref(), &mut checks);
    let names = skills(&source.join("skills"));
    for harness in ["grok-build", "opencode", "codex"] {
        if options.harness != "all" && options.harness != harness {
            continue;
        }
        if harness == "opencode" && !options.skip_collision {
            checks.push(config::opencode_collision(&target, &home, &names));
        }
        checks.push(links(harness, &target, &source, &home, &names));
        if options.full && harness == "grok-build" {
            checks.push(full_components(&target));
        }
        if options.native {
            checks.push(native::native_discovery(harness, &target, &names));
        }
    }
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
            "outcome": outcome, "reasons": reasons
        }),
        code,
    ))
}

fn selected_harnesses(harness: &str) -> impl Iterator<Item = &'static str> {
    ["grok-build", "opencode", "codex"]
        .into_iter()
        .filter(move |name| harness == "all" || harness == *name)
}

fn skill_destination(harness: &str, root: &Path, names: &Skills) -> PathBuf {
    let mut destination = root.join(match harness {
        "codex" => ".agents/skills",
        "opencode" => ".opencode/skills",
        _ => ".cursor/skills",
    });
    if harness == "codex" {
        let legacy = root.join(".codex/skills");
        if legacy.is_dir()
            && !names
                .iter()
                .any(|name| fs::symlink_metadata(destination.join(name)).is_ok())
        {
            destination = legacy;
        }
    }
    destination
}

fn repair_links(
    harness: &str,
    target: &Path,
    source: &Path,
    home: &Path,
    names: &Skills,
) -> Result<Vec<String>> {
    let destination = skill_destination(harness, target, names);
    fs::create_dir_all(&destination)?;
    let mut actions = Vec::new();
    for name in names {
        let expected = source
            .join("skills")
            .join(name)
            .canonicalize()
            .or_else(|_| home.join(".machineroom/skills").join(name).canonicalize())?;
        let link = destination.join(name);
        if link.canonicalize().ok().as_ref() == Some(&expected) {
            continue;
        }
        match fs::symlink_metadata(&link) {
            Ok(info) if info.file_type().is_symlink() => fs::remove_file(&link)?,
            Ok(_) => {
                return Err(format!(
                    "refusing to replace non-symlink skill path: {}",
                    link.display()
                )
                .into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        symlink(&expected, &link)?;
        actions.push(format!("relinked {harness}:{name}"));
    }
    Ok(actions)
}

fn managed_runtime(home: &Path) -> Option<PathBuf> {
    let alias = home.join(".machineroom");
    if alias.is_symlink() || alias.is_dir() {
        alias.canonicalize().ok()
    } else {
        None
    }
}

fn seal(mut report: Value, status: &str, actions: Vec<String>) -> Value {
    let evidence = serde_json::to_vec(&report["checks"])
        .map(|bytes| format!("{:x}", Sha256::digest(bytes)))
        .unwrap_or_default();
    report["status"] = json!(status);
    report["actions_taken"] = json!(actions);
    report["evidence_sha256"] = json!(evidence);
    report
}

/// Inspect, repair idempotently and verify; roll back the runtime when verification still fails.
pub fn repair(options: &Options) -> Result<(Value, u8)> {
    let (before, code) = report(options)?;
    if before["outcome"] == "pass" {
        return Ok((seal(before, "pass", Vec::new()), 0));
    }
    if !options.fix {
        return Ok((seal(before, "fail", Vec::new()), code));
    }
    let target = options.target.canonicalize()?;
    let source = options
        .source
        .as_deref()
        .unwrap_or(&options.target)
        .canonicalize()?;
    let home = options
        .home
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_default();
    let home = home.canonicalize().unwrap_or(home);
    let names = skills(&source.join("skills"));
    let failed: BTreeSet<String> = before["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|check| check["outcome"] != "pass")
        .filter_map(|check| check["id"].as_str().map(str::to_owned))
        .collect();
    let mut actions = Vec::new();
    let mut errors = Vec::new();
    for harness in selected_harnesses(&options.harness) {
        if !failed.contains(&format!("{harness}-skill-links")) {
            continue;
        }
        match repair_links(harness, &target, &source, &home, &names) {
            Ok(mut repaired) => actions.append(&mut repaired),
            Err(error) => errors.push(format!("{harness}: {error}")),
        }
    }
    let mut rolled_back = false;
    if options.verify
        && (failed.contains("runtime-digest") || failed.contains("runtime-payload"))
        && let Some(runtime) = managed_runtime(&home)
    {
        match activation::rollback(Some(&runtime)) {
            Ok(report) => {
                rolled_back = true;
                actions.push(format!(
                    "rolled back runtime to {}",
                    report["version"].as_str().unwrap_or("previous")
                ));
            }
            Err(error) => errors.push(format!("rollback: {error}")),
        }
    }
    let (after, _) = report(options)?;
    let pass = after["outcome"] == "pass";
    let status = if pass { "repaired" } else { "fail" };
    let mut report = seal(after, status, actions);
    if !errors.is_empty() {
        report["repair_errors"] = json!(errors);
    }
    report["rolled_back"] = json!(rolled_back);
    Ok((report, if pass { 2 } else { 1 }))
}
